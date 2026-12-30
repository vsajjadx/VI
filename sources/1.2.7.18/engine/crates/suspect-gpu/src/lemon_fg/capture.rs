//! Opt-in, one-pair readback from Lemon's actual presentation inputs and outputs.

use super::{COLOR, COPY_DST, COPY_SRC, Extent, READ, WORK, WRITE, transition};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

const MAX_BYTES: usize = 64 * 1024 * 1024;
const IDLE: u8 = 0;
const ARMED: u8 = 1;
const IN_FLIGHT: u8 = 2;

struct Trace {
    folder: PathBuf,
    state: AtomicU8,
}

impl Trace {
    fn poll(&self) {
        let trigger = self.folder.join("capture-now");
        let mut warned = false;
        loop {
            if self.state.load(Ordering::Acquire) == IDLE {
                match std::fs::remove_file(&trigger) {
                    Ok(()) => {
                        warned = false;
                        self.state.store(ARMED, Ordering::Release);
                    }
                    Err(error) if error.kind() != io::ErrorKind::NotFound && !warned => {
                        tracing::warn!(%error, trigger = %trigger.display(), "Lemon trace trigger could not be read");
                        warned = true;
                    }
                    Err(_) => {}
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct Claim(&'static Trace);

impl Claim {
    fn take() -> Option<Self> {
        static TRACE: OnceLock<Option<Arc<Trace>>> = OnceLock::new();
        let trace = TRACE.get_or_init(|| {
            let folder = std::env::var_os("LEMON_TRACE_DIRECTORY")
                .or_else(|| std::env::var_os("VI_LEMON_TRACE"))
                .filter(|folder| !folder.is_empty())?;
            let trace = Arc::new(Trace { folder: folder.into(), state: AtomicU8::new(IDLE) });
            let poller = Arc::clone(&trace);
            if let Err(error) = std::thread::Builder::new().name("vi-lemon-trace".into()).spawn(move || poller.poll()) {
                tracing::warn!(%error, "Lemon trace cannot monitor its trigger");
                return None;
            }
            Some(trace)
        }).as_deref()?;
        trace.state.compare_exchange(ARMED, IN_FLIGHT, Ordering::AcqRel, Ordering::Relaxed).ok()?;
        Some(Self(trace))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.0.state.store(IDLE, Ordering::Release);
    }
}

/// Owns the mapped output's backing. The caller retains it until its submission fence passes.
pub(crate) struct CaptureBatch {
    claim: Claim,
    buffer: ID3D12Resource,
    size: Extent,
    pitch: usize,
    image_stride: usize,
    cut_offset: usize,
    total: usize,
    generated: usize,
    previous_frame: u64,
    title_frame: u64,
}

impl CaptureBatch {
    pub(super) fn begin(size: Extent, generated: usize, previous_frame: u64, title_frame: u64) -> Option<Self> {
        let claim = Claim::take()?;
        let pitch_alignment = D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize;
        let placement_alignment = D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT as usize;
        let pitch = (size[0] as usize * 4).next_multiple_of(pitch_alignment);
        let image_stride = pitch.checked_mul(size[1] as usize)?.next_multiple_of(placement_alignment);
        let cut_offset = image_stride.checked_mul(generated + 2)?;
        let total = cut_offset.checked_add(pitch_alignment)?;
        if total > MAX_BYTES {
            tracing::warn!(title_frame, total, limit = MAX_BYTES, "Lemon trace exceeded the readback budget");
            return None;
        }
        let host = crate::host::host()?;
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: total as u64,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: a valid readback heap and buffer description, with an output slot.
        if let Err(error) = unsafe {
            host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, COPY_DST, None, &mut buffer)
        } {
            tracing::warn!(%error, title_frame, "Lemon trace could not allocate its readback buffer");
            return None;
        }
        let buffer = buffer?;
        crate::hostmem::committed(crate::hostmem::Pool::Diagnostics, &heap, &buffer);
        Some(Self { claim, buffer, size, pitch, image_stride, cut_offset, total, generated, previous_frame, title_frame })
    }

    pub(super) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        previous: &ID3D12Resource,
        current: &ID3D12Resource,
        generated: &[ID3D12Resource],
        cut: &ID3D12Resource,
    ) {
        let sources = || [previous, current].into_iter().map(|texture| (texture, READ))
            .chain(generated.iter().map(|texture| (texture, WRITE)))
            .chain(std::iter::once((cut, READ)));
        let to_copy: Vec<_> = sources().map(|(texture, state)| transition(texture, state, COPY_SRC)).collect();
        let copied: Vec<_> = sources().map(|(texture, state)| transition(texture, COPY_SRC, state)).collect();
        // SAFETY: the live nonaliasing textures have the specified starting states and the
        // readback buffer can hold every aligned footprint. Restore all original states.
        unsafe { list.ResourceBarrier(&to_copy) };
        for (index, (texture, _)) in sources().enumerate() {
            let footprint = if index == self.generated + 2 {
                D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: self.cut_offset as u64,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: WORK, Width: 1, Height: 1, Depth: 1, RowPitch: D3D12_TEXTURE_DATA_PITCH_ALIGNMENT,
                    },
                }
            } else {
                D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: (index * self.image_stride) as u64,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: COLOR, Width: self.size[0], Height: self.size[1], Depth: 1, RowPitch: self.pitch as u32,
                    },
                }
            };
            // SAFETY: both resources outlive the list's execution. The locations borrow
            // their COM pointers and the placed footprints describe disjoint buffer ranges.
            unsafe {
                let source = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let destination = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&self.buffer),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
                };
                list.CopyTextureRegion(&destination, 0, 0, 0, &source, None);
            }
        }
        // SAFETY: the source transitions above succeeded and the list is still open.
        unsafe { list.ResourceBarrier(&copied) };
    }

    /// Call on the background writer after the command list's submission fence passes.
    pub(crate) fn save(&self) -> io::Result<()> {
        let mut data = std::ptr::null_mut();
        // SAFETY: the caller checked completion and the read range is inside the buffer.
        unsafe { self.buffer.Map(0, Some(&D3D12_RANGE { Begin: 0, End: self.total }), Some(&mut data)) }
            .map_err(io::Error::other)?;
        let result = NonNull::new(data.cast::<u8>())
            .ok_or_else(|| io::Error::other("Lemon readback mapped to a null pointer"))
            .and_then(|data| self.save_rows(data));
        // SAFETY: the preceding map succeeded and its mapped range was read-only.
        unsafe { self.buffer.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 })) };
        result
    }

    fn save_rows(&self, data: NonNull<u8>) -> io::Result<()> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let folder = self.claim.0.folder.join(format!("lemon-{}-{}-{stamp}", std::process::id(), self.title_frame));
        std::fs::create_dir(&folder)?;
        let mut slots = Vec::with_capacity(self.generated);
        for index in 0..self.generated + 2 {
            let name = match index {
                0 => "previous.png".to_owned(),
                1 => "current.png".to_owned(),
                _ => {
                    let slot = index - 1;
                    let name = format!("generated-{slot:02}.png");
                    slots.push(format!("{name} = {slot}/{}", self.generated + 1));
                    name
                }
            };
            let start = index * self.image_stride;
            let row_len = self.size[0] as usize * 4;
            let rows = (0..self.size[1] as usize).map(|row| {
                // SAFETY: the memory is still mapped and each row's RGBA pixels were filled
                // by the GPU. Skip the D3D12 row padding and gaps between footprints.
                unsafe { std::slice::from_raw_parts(data.as_ptr().add(start + row * self.pitch), row_len) }
            });
            save_png(&folder.join(name), self.size, rows)?;
        }
        // SAFETY: the 1x1 cut texture filled the first 8 bytes of its footprint.
        let bits = u16::from_le_bytes(unsafe { data.as_ptr().add(self.cut_offset).cast::<[u8; 2]>().read() });
        let cut = (0x3800..0x7c00).contains(&bits); // Positive finite half-float at least 0.5.
        std::fs::write(folder.join("capture.txt"), format!(
            "previous_title_frame = {}\ncurrent_title_frame = {}\nwidth = {}\nheight = {}\ngpu_cut = {cut}\ngpu_cut_half_bits = {bits:#06x}\n{}\n",
            self.previous_frame, self.title_frame, self.size[0], self.size[1], slots.join("\n"),
        ))?;
        tracing::info!(path = %folder.display(), frame = self.title_frame, previous = self.previous_frame, gpu_cut = cut,
                       "Lemon trace saved the real pair and generated slots");
        Ok(())
    }
}

// CaptureBatch is retired only after the presentation submission fence passes.
// Save here so the mapped readback is never inspected while the GPU is writing it.
impl Drop for CaptureBatch {
    fn drop(&mut self) {
        if let Err(error) = self.save() {
            tracing::warn!(%error, frame = self.title_frame, "Lemon trace capture failed");
        }
    }
}

fn save_png<'a>(path: &Path, [width, height]: Extent, rows: impl Iterator<Item = &'a [u8]>) -> io::Result<()> {
    let row_len = width as usize * 4;
    let mut raw = Vec::with_capacity((row_len + 1) * height as usize);
    for row in rows {
        raw.push(0); // PNG filter None.
        raw.extend_from_slice(row);
    }
    let mut compressed = vec![0; zlib_rs::compress_bound(raw.len())];
    let (data, status) = zlib_rs::compress_slice(&mut compressed, &raw, zlib_rs::DeflateConfig::new(1));
    if status != zlib_rs::ReturnCode::Ok {
        return Err(io::Error::other("could not compress the Lemon image"));
    }
    let mut header = [0; 13];
    header[..4].copy_from_slice(&width.to_be_bytes());
    header[4..8].copy_from_slice(&height.to_be_bytes());
    header[8] = 8;
    header[9] = 6; // Preserve all four RGBA channels.
    let mut file = io::BufWriter::new(std::fs::File::create(path)?);
    file.write_all(b"\x89PNG\r\n\x1a\n")?;
    png_chunk(&mut file, b"IHDR", &header)?;
    png_chunk(&mut file, b"IDAT", data)?;
    png_chunk(&mut file, b"IEND", &[])?;
    file.flush()
}

fn png_chunk(file: &mut impl Write, kind: &[u8; 4], bytes: &[u8]) -> io::Result<()> {
    use zlib_rs::crc32::crc32;
    let crc = crc32(crc32(0, kind), bytes);
    file.write_all(&(bytes.len() as u32).to_be_bytes())?;
    file.write_all(kind)?;
    file.write_all(bytes)?;
    file.write_all(&crc.to_be_bytes())
}
