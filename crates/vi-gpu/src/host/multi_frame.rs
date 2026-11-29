//! Motion-compensated presentation with distinct temporal phases between
//! two rendered frames. Inspired by the KytyPS5 Multi FG presentation path.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::*;
use crate::streamline::{self, plan};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;

const SOURCE: &str = include_str!("multi_frame.hlsl");
const MAX_FACTOR: u32 = 6;
const MAX_IN_FLIGHT: usize = 2 * MAX_FACTOR as usize;
const PHASE_LIMIT: Duration = Duration::from_millis(50);
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
static SHOWN: AtomicU32 = AtomicU32::new(1);

/// VI_MULTI_FRAMEGEN=1 uses this stage on the native D3D12 swap chain.
pub(crate) fn enabled() -> bool {
    crate::asked_for!("VI_MULTI_FRAMEGEN")
}

pub(crate) fn shown_per_frame() -> u32 {
    SHOWN.load(Ordering::Relaxed)
}

/// `VI_MULTI_FG_ANTI_STALL=1`: skip optional phases when the real-frame
/// arrival interval grows by over 50 ms, or an individual phase exceeds
/// that time. Normal VSync pacing and the real frame keep their order.
fn anti_stall() -> bool {
    crate::asked_for!("VI_MULTI_FG_ANTI_STALL")
}

fn past_phase_limit(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|since| now.saturating_duration_since(since) > PHASE_LIMIT)
}

fn late_real_frame(previous: Option<Duration>, current: Option<Duration>) -> bool {
    previous.zip(current).is_some_and(|(previous, current)| {
        current.saturating_sub(previous) > PHASE_LIMIT
    })
}

#[derive(Clone, Copy)]
struct View<'a> {
    texture: &'a ID3D12Resource,
    state: D3D12_RESOURCE_STATES,
    format: DXGI_FORMAT,
}

impl<'a> View<'a> {
    fn new(texture: &'a ID3D12Resource, state: u32, format: DXGI_FORMAT) -> Self {
        Self {
            texture,
            state: D3D12_RESOURCE_STATES(state as i32),
            format,
        }
    }
}

struct Flight {
    commands: HostList,
    descriptors: ID3D12DescriptorHeap,
    submitted: u64,
}

struct History {
    texture: ID3D12Resource,
    source: D3D12_RESOURCE_DESC,
    frame: Option<(u64, plan::Camera)>,
}

pub(super) struct MultiFrame {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    flights: Vec<Flight>,
    history: Option<History>,
    save: Option<(u64, plan::Camera)>,
    last_real_presented: Option<Instant>,
    last_arrival: Option<Duration>,
    descriptor_step: usize,
    reported: u32,
}

// SAFETY: the resources are free-threaded and the presenter lock owns reuse.
unsafe impl Send for MultiFrame {}

impl MultiFrame {
    pub(super) fn new(host: &Host, format: DXGI_FORMAT) -> Option<Self> {
        SHOWN.store(1, Ordering::Relaxed);
        if !enabled() || crate::hdr::active() {
            return None;
        }
        let (root, pipeline) = crate::compose::fullscreen_pipeline(host, format, SOURCE)
            .inspect_err(|error| tracing::warn!(%error, "Multi FG shader could not start"))
            .ok()?;
        // SAFETY: this is a query on a live device.
        let descriptor_step = unsafe {
            host.device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
        };
        Some(Self {
            root,
            pipeline,
            flights: Vec::new(),
            history: None,
            save: None,
            last_real_presented: None,
            last_arrival: None,
            descriptor_step: descriptor_step as usize,
            reported: 0,
        })
    }

    /// The present thread reads the title's scene, vectors and depth on the
    /// GPU. Each phase shades a swap-chain buffer directly. One GPU-local
    /// copy of the scene becomes next frame's history. No pixels cross PCIe.
    pub(super) fn generate(
        &mut self,
        host: &Host,
        chain: &IDXGISwapChain3,
        hwnd: HWND,
        scene: (&ID3D12Resource, u32),
        overlay: Option<(&ID3D12Resource, u32)>,
        frame: u64,
    ) -> bool {
        let count = self.generate_phases(host, chain, hwnd, scene, overlay, frame);
        SHOWN.store(count + 1, Ordering::Relaxed);
        if count != 0 && count != self.reported {
            tracing::info!(
                factor = count + 1,
                frame,
                "Multi FG: generated and submitted distinct temporal phases"
            );
        }
        self.reported = count;
        count != 0
    }

    /// Mark the successful real flip after it returns. Measuring from before
    /// its phases would count normal VSync pacing as a stall in 3× mode.
    pub(super) fn real_presented(&mut self) {
        if anti_stall() {
            self.last_real_presented = Some(Instant::now());
        }
    }

    /// The presenter has settled every flight before resizing its buffers.
    pub(super) fn resizing(&mut self) {
        self.flights.clear();
        self.history = None;
        self.save = None;
        self.last_real_presented = None;
        self.last_arrival = None;
        SHOWN.store(1, Ordering::Relaxed);
    }

    fn generate_phases(
        &mut self,
        host: &Host,
        chain: &IDXGISwapChain3,
        hwnd: HWND,
        scene: (&ID3D12Resource, u32),
        overlay: Option<(&ID3D12Resource, u32)>,
        frame: u64,
    ) -> u32 {
        self.save = None;
        let started = anti_stall().then(Instant::now);
        let arrival = started.zip(self.last_real_presented).map(|(now, last)| now.saturating_duration_since(last));
        let late = late_real_frame(self.last_arrival, arrival);
        self.last_arrival = arrival;
        let factor = streamline::framegen_wanted().min(MAX_FACTOR);
        // SAFETY: compares the current foreground window, no pointer access.
        if factor < 2
            || !crate::queue::line_on()
            || crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
            || unsafe { GetForegroundWindow() } != hwnd
        {
            return 0;
        }
        let Some(inputs) = streamline::fresh_inputs() else {
            return 0;
        };
        // SAFETY: all references hold live resources.
        let (source, motion, depth) = unsafe {
            (
                scene.0.GetDesc(),
                inputs.motion.0.GetDesc(),
                inputs.depth.0.GetDesc(),
            )
        };
        let (Some(colour_format), Some(motion_format), Some(depth_format)) = (
            crate::compose::view(&source),
            input_format(&motion, false),
            input_format(&depth, true),
        ) else {
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| {
                tracing::warn!(
                    colour = source.Format.0,
                    motion = motion.Format.0,
                    depth = depth.Format.0,
                    "Multi FG: display or motion/depth format cannot be sampled"
                )
            });
            return 0;
        };
        let current = View::new(scene.0, scene.1, colour_format);
        let overlay = overlay.and_then(|(texture, state)| {
            // SAFETY: the live overlay resource is held by the caller.
            crate::compose::view(&unsafe { texture.GetDesc() })
                .map(|format| View::new(texture, state, format))
        });
        let camera = inputs.camera;
        if !self
            .history
            .as_ref()
            .is_some_and(|h| same_size(h.source, source))
        {
            self.history = match new_history(host, source) {
                Ok(texture) => Some(History {
                    texture,
                    source,
                    frame: None,
                }),
                Err(error) => {
                    tracing::warn!(%error, "Multi FG: could not allocate scene history");
                    None
                }
            };
        }
        let Some(history) = self.history.as_ref() else {
            return 0;
        };
        self.save = Some((frame, camera));
        let Some((previous_frame, previous_camera)) = history.frame else {
            return 0;
        };
        if previous_frame.checked_add(1) != Some(frame)
            || camera.reset
            || previous_camera.output != camera.output
            || previous_camera.render != camera.render
        {
            return 0;
        }
        // Keep saving the current real scene even when its predecessor is
        // too old to interpolate. The next normal frame can use this one.
        if late {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| tracing::info!(frame, "Multi FG: skipped phases after a gap over 50 ms"));
            return 0;
        }
        let size = [source.Width as u32, source.Height];
        let old = history.texture.clone();
        let images = [
            View {
                texture: &old,
                state: READ,
                format: colour_format,
            },
            current,
            View::new(&inputs.motion.0, inputs.motion.1, motion_format),
            View::new(&inputs.depth.0, inputs.depth.1, depth_format),
            overlay.unwrap_or(current),
        ];
        if images[..4 + usize::from(overlay.is_some())]
            .iter()
            .enumerate()
            .any(|(i, view)| {
                images[..i]
                    .iter()
                    .any(|earlier| earlier.texture == view.texture)
            })
        {
            return 0;
        }
        let scale = camera.mvec_scale([1.0, 1.0]);
        let jitter = if camera.flags & plan::FFX_MOTION_VECTORS_JITTER_CANCELLATION != 0 {
            [0, 1].map(|i| {
                (previous_camera.jitter[i] - camera.jitter[i]) / camera.render[i].max(1) as f32
            })
        } else {
            [0.0; 2]
        };
        let fit = crate::compose::ui_band(size[0], size[1])
            .map_or(0.0, |(_, band)| band as f32 / size[0] as f32);
        // The plain present copies the sRGB byte values as-is. Sampling an
        // sRGB view decodes them, so re-encode when going directly to UNORM.
        let encode_srgb = overlay.is_none()
            && matches!(colour_format, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB);
        let mut shown = 0;
        let mut phase_started = started;
        for step in 1..factor {
            let constants = [
                scale[0].to_bits(),
                scale[1].to_bits(),
                jitter[0].to_bits(),
                jitter[1].to_bits(),
                (step as f32 / factor as f32).to_bits(),
                fit.to_bits(),
                u32::from(overlay.is_some()),
                u32::from(camera.flags & plan::FFX_DEPTH_INVERTED != 0),
                u32::from(encode_srgb),
            ];
            if !self.present_phase(host, chain, images, size, constants, phase_started) {
                break;
            }
            shown += 1;
            if let Some(since) = phase_started {
                let now = Instant::now();
                if past_phase_limit(Some(since), now) {
                    static FIRST: std::sync::Once = std::sync::Once::new();
                    FIRST.call_once(|| tracing::info!(frame, step, "Multi FG: skipped remaining phases after 50 ms"));
                    break;
                }
                phase_started = Some(now);
            }
        }
        shown
    }

    fn present_phase(
        &mut self,
        host: &Host,
        chain: &IDXGISwapChain3,
        images: [View<'_>; 5],
        size: [u32; 2],
        constants: [u32; 9],
        started: Option<Instant>,
    ) -> bool {
        let finished = FINISHED.load(Ordering::Acquire);
        let slot = self
            .flights
            .iter()
            .position(|f| f.submitted <= finished)
            .or_else(|| {
                if self.flights.len() == MAX_IN_FLIGHT {
                    return None;
                }
                // SAFETY: allocates a heap for one command-list slot.
                let descriptors = unsafe {
                    host.device
                        .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                            NumDescriptors: 5,
                            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                            NodeMask: 0,
                        })
                }
                .ok()?;
                let commands = host.new_list().ok()?;
                commands.close();
                self.flights.push(Flight {
                    commands,
                    descriptors,
                    submitted: 0,
                });
                Some(self.flights.len() - 1)
            });
        let Some(slot) = slot else { return false };
        let flight = &mut self.flights[slot];
        // SAFETY: the current buffer belongs to the swap chain, and this
        // slot's last GPU use finished before its list and descriptors are reused.
        unsafe {
            let Ok(back) = chain.GetBuffer::<ID3D12Resource>(chain.GetCurrentBackBufferIndex())
            else {
                return false;
            };
            flight.commands.reset();
            let list = &flight.commands.list;
            let cpu = flight.descriptors.GetCPUDescriptorHandleForHeapStart().ptr;
            for (i, view) in images.iter().enumerate() {
                let descriptor = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: view.format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MipLevels: 1,
                            ..Default::default()
                        },
                    },
                };
                host.device.CreateShaderResourceView(
                    Some(view.texture),
                    Some(&descriptor),
                    D3D12_CPU_DESCRIPTOR_HANDLE {
                        ptr: cpu + i * self.descriptor_step,
                    },
                );
                flight.commands.keep(view.texture);
            }
            flight.commands.keep(&back);
            let sampled = &images[..4 + constants[6] as usize];
            let mut before = Vec::with_capacity(6);
            let mut after = Vec::with_capacity(6);
            for view in sampled {
                if view.state != READ {
                    before.push(transition(view.texture, view.state, READ));
                    after.push(transition(view.texture, READ, view.state));
                }
            }
            before.push(transition(
                &back,
                D3D12_RESOURCE_STATE_PRESENT,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            ));
            after.push(transition(
                &back,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_PRESENT,
            ));
            list.ResourceBarrier(&before);
            list.SetDescriptorHeaps(&[Some(flight.descriptors.clone())]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pipeline);
            list.SetGraphicsRoot32BitConstants(
                0,
                constants.len() as u32,
                constants.as_ptr().cast(),
                0,
            );
            list.SetGraphicsRootDescriptorTable(
                1,
                flight.descriptors.GetGPUDescriptorHandleForHeapStart(),
            );
            list.OMSetRenderTargets(1, Some(&host.rtv(Some(&back), None)), false, None);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: size[0] as f32,
                Height: size[1] as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: size[0] as i32,
                bottom: size[1] as i32,
            }]);
            list.DrawInstanced(3, 1, 0, 0);
            list.ResourceBarrier(&after);
            flight.commands.close();
            flight.submitted = if late_free_present() {
                host.execute_own(&flight.commands)
            } else {
                host.execute(&[&flight.commands]);
                0
            };
            send_thread::wait_idle();
            if started.is_some_and(|since| past_phase_limit(Some(since), Instant::now())) {
                // Without a flip this buffer stays current. The phase list
                // restored PRESENT, and the real copy overwrites it on the
                // same queue. The phase's resources still retire by fence.
                static FIRST: std::sync::Once = std::sync::Once::new();
                FIRST.call_once(|| tracing::info!("Multi FG: skipped a phase flip after 50 ms"));
                return false;
            }
            // With sync interval zero DXGI can replace intermediate flips
            // with the final frame before scanout ever sees them.
            chain.Present(1, DXGI_PRESENT(0)).0 == 0
        }
    }

    /// Records the one history copy after the real frame's base is restored
    /// to its caller's state and before its list goes to the same queue.
    pub(super) fn save_scene(
        &mut self,
        list: &HostList,
        texture: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
    ) {
        let (Some(history), Some(frame)) = (self.history.as_mut(), self.save.take()) else {
            return;
        };
        let (from, to) = (
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        // SAFETY: a live texture and matching history on an open direct list.
        unsafe {
            if state != from {
                list.list
                    .ResourceBarrier(&[transition(texture, state, from)]);
            }
            list.list
                .ResourceBarrier(&[transition(&history.texture, READ, to)]);
            list.list.CopyResource(&history.texture, texture);
            list.list
                .ResourceBarrier(&[transition(&history.texture, to, READ)]);
            if state != from {
                list.list
                    .ResourceBarrier(&[transition(texture, from, state)]);
            }
        }
        list.keep(&history.texture);
        history.frame = Some(frame);
    }
}

fn same_size(a: D3D12_RESOURCE_DESC, b: D3D12_RESOURCE_DESC) -> bool {
    a.Width == b.Width && a.Height == b.Height && a.MipLevels == b.MipLevels && a.Format == b.Format
}

fn new_history(
    host: &Host,
    mut source: D3D12_RESOURCE_DESC,
) -> windows::core::Result<ID3D12Resource> {
    source.Flags = D3D12_RESOURCE_FLAG_NONE;
    let mut history = None;
    // SAFETY: a renderable 2D texture's dimensions, format and mip count
    // are preserved so the GPU can copy the entire resource into history.
    unsafe {
        host.device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            D3D12_HEAP_FLAG_NONE,
            &source,
            READ,
            None,
            &mut history,
        )?;
    }
    history.ok_or_else(windows::core::Error::empty)
}

fn input_format(desc: &D3D12_RESOURCE_DESC, depth: bool) -> Option<DXGI_FORMAT> {
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || desc.DepthOrArraySize != 1
        || desc.SampleDesc.Count != 1
        || desc
            .Flags
            .contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
    {
        return None;
    }
    match (depth, desc.Format) {
        (true, DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_R32_FLOAT) => Some(DXGI_FORMAT_R32_FLOAT),
        (true, DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_R24_UNORM_X8_TYPELESS) => {
            Some(DXGI_FORMAT_R24_UNORM_X8_TYPELESS)
        }
        (true, DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS) => {
            Some(DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS)
        }
        (true, DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_R16_UNORM) => Some(DXGI_FORMAT_R16_UNORM),
        (false, DXGI_FORMAT_R16G16_TYPELESS | DXGI_FORMAT_R16G16_FLOAT) => {
            Some(DXGI_FORMAT_R16G16_FLOAT)
        }
        (false, DXGI_FORMAT_R32G32_TYPELESS | DXGI_FORMAT_R32G32_FLOAT) => {
            Some(DXGI_FORMAT_R32G32_FLOAT)
        }
        (
            false,
            DXGI_FORMAT_R16G16_SNORM | DXGI_FORMAT_R16G16_UNORM | DXGI_FORMAT_R16G16B16A16_FLOAT,
        ) => Some(desc.Format),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_can_resume_after_the_real_frame_recovers_from_a_hitch() {
        let start = Instant::now();
        let recovered = start + Duration::from_millis(200);
        assert!(!past_phase_limit(None, recovered));
        assert!(!past_phase_limit(Some(start), start + Duration::from_millis(50)));
        assert!(past_phase_limit(Some(start), start + Duration::from_millis(51)));
        assert!(past_phase_limit(Some(start), recovered));
        assert!(!past_phase_limit(Some(recovered), recovered + Duration::from_millis(14)));
    }

    #[test]
    fn both_phases_of_regular_3x_fit_before_the_real_frame() {
        let start = Instant::now();
        let last_real = start + Duration::from_millis(34);
        let ready = last_real + Duration::from_millis(17);
        assert!(past_phase_limit(Some(start), ready));
        assert!(!past_phase_limit(Some(last_real), ready));
        assert!(!past_phase_limit(Some(ready), ready + Duration::from_millis(17)));
        assert!(!past_phase_limit(Some(ready), ready + Duration::from_millis(34)));
        assert!(past_phase_limit(Some(ready), ready + Duration::from_millis(65)));
    }

    #[test]
    fn a_slow_steady_real_frame_does_not_age_the_phases() {
        let ms = |n| Some(Duration::from_millis(n));
        assert!(!late_real_frame(None, ms(130)));
        assert!(!late_real_frame(ms(115), ms(130)));
        assert!(!late_real_frame(ms(90), ms(140)));
        assert!(late_real_frame(ms(90), ms(141)));
        assert!(!late_real_frame(ms(141), ms(90)));
    }
}
