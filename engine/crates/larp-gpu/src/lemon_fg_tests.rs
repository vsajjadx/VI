// SPDX-License-Identifier: GPL-2.0-or-later
use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

use crate::host::{Host, transition};
use crate::lemon_fg::Context;

const SIZE: [u32; 2] = [129, 97];
const WIDTH: usize = SIZE[0] as usize;
const HEIGHT: usize = SIZE[1] as usize;
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const COPY_DST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
const COPY_SRC: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;

struct Synthetic {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    input: ID3D12Resource,
    outputs: Vec<ID3D12Resource>,
    upload: ID3D12Resource,
    readback: ID3D12Resource,
    context: Context,
    submitted: u64,
    size: [u32; 2],
    pitch: usize,
    bytes: usize,
    image_span: usize,
    timestamps: ID3D12QueryHeap,
    timestamp_data: ID3D12Resource,
    ticks_per_second: u64,
    last_gpu_ms: f64,
    last_wall_ms: f64,
}

impl Synthetic {
    fn new(host: &Host, size: [u32; 2], count: usize) -> Self {
        let device = &host.device;
        let pitch = (size[0] as usize * 4).next_multiple_of(256);
        let bytes = pitch * size[1] as usize;
        let image_span = bytes.next_multiple_of(512);
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let picture = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: size[0].into(),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let buffer = |kind, state, size| {
            let properties = D3D12_HEAP_PROPERTIES {
                Type: kind, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: size,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut resource: Option<ID3D12Resource> = None;
            // SAFETY: committed buffer with a heap-compatible state.
            unsafe { device.CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut resource) }.unwrap();
            resource.unwrap()
        };
        // SAFETY: isolated direct-queue objects, initially idle.
        let (queue, allocator, list, fence, timestamps) = unsafe {
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
            }).unwrap();
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            list.Close().unwrap();
            let mut timestamps: Option<ID3D12QueryHeap> = None;
            device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC {
                Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0,
            }, &mut timestamps).unwrap();
            (queue, allocator, list, device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(), timestamps.unwrap())
        };
        let ticks_per_second = unsafe { queue.GetTimestampFrequency() }.unwrap();
        Self {
            queue, allocator, list, fence,
            input: crate::dlssfg::texture(&picture, READ).unwrap(),
            outputs: (0..count).map(|_| crate::dlssfg::texture(&picture, WRITE).unwrap()).collect(),
            upload: buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, bytes as u64),
            readback: buffer(D3D12_HEAP_TYPE_READBACK, COPY_DST, (image_span * count) as u64),
            context: Context::make(size, format).unwrap(),
            submitted: 0, size, pitch, bytes, image_span, timestamps,
            timestamp_data: buffer(D3D12_HEAP_TYPE_READBACK, COPY_DST, 16),
            ticks_per_second,
            last_gpu_ms: 0.0, last_wall_ms: 0.0,
        }
    }

    fn send(&mut self, input: &[u8], ms: f32, reset: bool) -> Option<Vec<u8>> {
        assert_eq!(self.outputs.len(), 1);
        self.send_many(input, ms, reset).and_then(|mut pictures| pictures.pop())
    }

    fn send_many(&mut self, input: &[u8], ms: f32, reset: bool) -> Option<Vec<Vec<u8>>> {
        self.submit(input, ms, reset, true).then(|| self.read_outputs())
    }

    /// Upload and run the actual interpolation queue. Timing runs omit only
    /// the synthetic output readbacks, which real presentation does not use.
    fn submit(&mut self, input: &[u8], ms: f32, reset: bool, readback: bool) -> bool {
        let started = Instant::now();
        let row_bytes = self.size[0] as usize * 4;
        assert_eq!(input.len(), row_bytes * self.size[1] as usize);
        let upload = footprint(&self.upload, self.size, self.pitch, 0);
        let source = subresource(&self.input);
        let mut bytes = std::ptr::null_mut();
        // SAFETY: upload and readback are mapped only on the CPU side of the
        // fence; all ranges and placement padding fit their allocated buffers.
        let generated = unsafe {
            self.upload.Map(0, Some(&D3D12_RANGE::default()), Some(&mut bytes)).unwrap();
            let mapped = std::slice::from_raw_parts_mut(bytes.cast::<u8>(), self.bytes);
            for (dst, src) in mapped.chunks_exact_mut(self.pitch).zip(input.chunks_exact(row_bytes)) {
                dst[..row_bytes].copy_from_slice(src);
            }
            self.upload.Unmap(0, None);
            self.allocator.Reset().unwrap();
            self.list.Reset(&self.allocator, None).unwrap();
            self.list.ResourceBarrier(&[transition(&self.input, READ, COPY_DST)]);
            self.list.CopyTextureRegion(&source, 0, 0, 0, &upload, None);
            self.list.ResourceBarrier(&[transition(&self.input, COPY_DST, READ)]);
            self.list.EndQuery(&self.timestamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            let generated = if self.outputs.len() == 1 {
                self.context.generate(&self.list, &self.input, &self.outputs[0], ms, reset)
            } else {
                self.context.generate_many(&self.list, &self.input, &self.outputs, ms, reset)
            }.unwrap();
            self.list.EndQuery(&self.timestamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            self.list.ResolveQueryData(&self.timestamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &self.timestamp_data, 0);
            if generated && readback {
                for (i, output) in self.outputs.iter().enumerate() {
                    let destination = footprint(&self.readback, self.size, self.pitch, i * self.image_span);
                    let source = subresource(output);
                    self.list.ResourceBarrier(&[transition(output, WRITE, COPY_SRC)]);
                    self.list.CopyTextureRegion(&destination, 0, 0, 0, &source, None);
                    self.list.ResourceBarrier(&[transition(output, COPY_SRC, WRITE)]);
                }
            }
            self.list.Close().unwrap();
            self.submitted += 1;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast::<ID3D12CommandList>().unwrap())]);
            self.queue.Signal(&self.fence, self.submitted).unwrap();
            let event = CreateEventW(None, false, false, None).unwrap();
            self.fence.SetEventOnCompletion(self.submitted, event).unwrap();
            let result = WaitForSingleObject(event, 10_000);
            CloseHandle(event).unwrap();
            assert_eq!(result, WAIT_OBJECT_0, "Lemon synthetic queue timed out");
            let completed = self.fence.GetCompletedValue();
            assert!(completed >= self.submitted && completed != u64::MAX);
            self.last_wall_ms = started.elapsed().as_secs_f64() * 1000.0;
            self.timestamp_data.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 16 }), Some(&mut bytes)).unwrap();
            let stamps = std::slice::from_raw_parts(bytes.cast::<u64>(), 2);
            self.last_gpu_ms = stamps[1].saturating_sub(stamps[0]) as f64 * 1000.0 / self.ticks_per_second as f64;
            self.timestamp_data.Unmap(0, Some(&D3D12_RANGE::default()));
            generated
        };
        generated
    }

    fn read_outputs(&self) -> Vec<Vec<u8>> {
        let row_bytes = self.size[0] as usize * 4;
        let image_bytes = row_bytes * self.size[1] as usize;
        let mut pictures = Vec::with_capacity(self.outputs.len());
        // SAFETY: the submitted copies have completed; every full row is mapped.
        unsafe {
            let end = self.image_span * self.outputs.len();
            let mut bytes = std::ptr::null_mut();
            self.readback.Map(0, Some(&D3D12_RANGE { Begin: 0, End: end }), Some(&mut bytes)).unwrap();
            for image in std::slice::from_raw_parts(bytes.cast::<u8>(), end).chunks_exact(self.image_span) {
                let mut tight = Vec::with_capacity(image_bytes);
                for row in image[..self.bytes].chunks_exact(self.pitch) {
                    tight.extend_from_slice(&row[..row_bytes]);
                }
                pictures.push(tight);
            }
            self.readback.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        pictures
    }
}

fn subresource(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

fn footprint(buffer: &ID3D12Resource, size: [u32; 2], pitch: usize, offset: usize) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: offset as u64,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM, Width: size[0],
                    Height: size[1], Depth: 1, RowPitch: pitch as u32,
                },
            },
        },
    }
}

fn picture(offset: usize) -> Vec<u8> {
    (0..WIDTH * HEIGHT).flat_map(|i| {
        let (x, y) = (i % WIDTH, i / WIDTH);
        if (offset..offset + 26).contains(&x) && (28..59).contains(&y) {
            let texture = ((19 * (x - offset) + 37 * y) % 70) as u8;
            [180 + texture, 150 + texture, 90 + texture, 255]
        } else if (10..110).contains(&x) && (5..13).contains(&y) {
            [35, 140, 225, 255]
        } else {
            [17, 26, 34, 255]
        }
    }).collect()
}

#[test]
#[ignore = "requires a Direct3D 12 GPU; run explicitly without the title"]
fn real_d3d12_interpolates_and_rejects_an_abrupt_cut() {
    let host = crate::host::host().expect("DX12 host required for the synthetic GPU test");
    let mut gpu = Synthetic::new(host, SIZE, 1);
    let first = picture(24);
    let second = picture(32);
    assert!(gpu.send(&first, 33.3, true).is_none());
    assert_eq!(gpu.send(&first, 33.3, false).unwrap(), first, "still frame");
    let moving = gpu.send(&second, 33.3, false).unwrap();
    assert_ne!(moving, first, "motion output repeated prior frame");
    assert_ne!(moving, second, "motion output repeated current frame");
    let screen_still = (9 * WIDTH + 60) * 4;
    assert_eq!(&moving[screen_still..screen_still + 4], &[35, 140, 225, 255]);
    let centroid = |rgba: &[u8]| {
        let (sum, count) = rgba.chunks_exact(4).enumerate()
            .filter(|(_, p)| p[0] > 155)
            .fold((0usize, 0usize), |(sum, count), (i, _)| (sum + i % WIDTH, count + 1));
        assert!(count > 300, "moving pattern lost too much foreground");
        sum as f64 / count as f64
    };
    let mid = (centroid(&first) + centroid(&second)) / 2.0;
    assert!((centroid(&moving) - mid).abs() <= 2.0, "foreground follows the midpoint");
    let cut = [241, 218, 198, 255].repeat(WIDTH * HEIGHT);
    assert_eq!(gpu.send(&cut, 33.3, false).unwrap(), cut, "abrupt cut output");
    assert!(gpu.send(&first, 135.0, false).is_none(), "late frame must reseed");
    assert_eq!(gpu.send(&first, 33.3, false).unwrap(), first, "new history after a late frame");

    // When the optional debug layer is present, also validate GPU state tracking.
    if let Ok(queue) = host.device.cast::<ID3D12InfoQueue>() {
        unsafe {
            let count = queue.GetNumStoredMessages();
            for index in 0..count {
                let mut bytes = 0usize;
                queue.GetMessage(index, None, &mut bytes).unwrap();
                let mut buffer = vec![0usize; bytes.div_ceil(size_of::<usize>())];
                let message = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
                queue.GetMessage(index, Some(message), &mut bytes).unwrap();
                let message = &*message;
                if matches!(message.Severity, D3D12_MESSAGE_SEVERITY_CORRUPTION | D3D12_MESSAGE_SEVERITY_ERROR) {
                    let description = std::ffi::CStr::from_ptr(message.pDescription.cast()).to_string_lossy();
                    panic!("D3D12 validation: {description}");
                }
            }
        }
    }
}

#[test]
#[ignore = "requires a Direct3D 12 GPU; run explicitly without the title"]
fn real_d3d12_limits_ghosts_at_crossing_motion_edges() {
    let host = crate::host::host().expect("DX12 host required for the synthetic GPU test");
    let picture = |red, blue| -> Vec<u8> {
        (0..WIDTH * HEIGHT).flat_map(|i| {
            let (x, y) = (i % WIDTH, i / WIDTH);
            if (red..red + 20).contains(&x) && (30..54).contains(&y) {
                [235, 31, 31, 255]
            } else if (blue..blue + 20).contains(&x) && (38..62).contains(&y) {
                [31, 31, 235, 255]
            } else {
                [31, 31, 31, 255]
            }
        }).collect()
    };
    let first = picture(17, 86);
    let second = picture(64, 39);
    for count in [1, 2, 3, 5] {
        let mut gpu = Synthetic::new(host, SIZE, count);
        assert!(gpu.send_many(&first, 33.3, true).is_none());
        let middle = gpu.send_many(&second, 33.3, false).unwrap();
        assert_eq!(middle.len(), count);
        let blended: Vec<_> = middle.iter().map(|pixels| {
            pixels.chunks_exact(4).filter(|pixel| {
                [pixel[0], pixel[2]].into_iter().any(|value| (82..185).contains(&value))
            }).count()
        }).collect();
        eprintln!("{}x intermediate edge pixels: {blended:?}", count+1);
        assert!(blended.iter().all(|count| *count < 180),
            "opposing high-contrast objects leave translucent silhouettes: {blended:?}");
    }
}

#[test]
#[ignore = "requires a Direct3D 12 GPU; run explicitly without the title"]
fn real_d3d12_disagreement_does_not_flip_at_the_midpoint() {
    // These colors have nearly identical luminance. The chroma boundary
    // cannot establish reliable motion, and the change is too small to cut.
    const OLDER: [u8; 4] = [225, 28, 44, 255];
    const NEWER: [u8; 4] = [29, 128, 45, 255];
    let with_patch = |mut image: Vec<u8>, color: [u8; 4]| {
        for y in 72..90 {
            for x in 95..116 {
                let at = (y * WIDTH + x) * 4;
                image[at..at + 4].copy_from_slice(&color);
            }
        }
        image
    };
    let first = with_patch(picture(24), OLDER);
    let second = with_patch(picture(36), NEWER);
    let sample = (81 * WIDTH + 105) * 4;
    let host = crate::host::host().expect("DX12 host required for the synthetic GPU test");
    for count in [1, 2, 3, 5] {
        let mut gpu = Synthetic::new(host, SIZE, count);
        assert!(gpu.send_many(&first, 33.3, true).is_none());
        let frames = gpu.send_many(&second, 33.3, false).unwrap();
        assert_eq!(frames.len(), count);
        let samples: Vec<_> = frames.iter().map(|pixels| &pixels[sample..sample + 4]).collect();
        assert!(samples.iter().all(|pixel| *pixel == OLDER),
            "Lemon {}x changed the same unresolved pixel within one pair: {samples:?}", count + 1);
    }
}

#[test]
#[ignore = "requires a Direct3D 12 GPU; run explicitly without the title"]
fn real_d3d12_lemon_distinguishes_coherent_panning_from_a_cut() {
    const SIZE: [u32; 2] = [1920, 1080];
    const PERIOD: usize = 320;

    let picture = |shift| {
        // Six repetitions of a continuous texture. Both pans preserve
        // everything except its position, including at the frame edges.
        let row: Vec<u8> = (0..SIZE[0] as usize).flat_map(|x| {
            let at = (x + PERIOD - shift) % PERIOD;
            let phase = std::f32::consts::TAU * at as f32 / PERIOD as f32;
            let color = ((0.5 + 0.45 * phase.sin()) * 255.0).round() as u8;
            [color, color, color, 255]
        }).collect();
        row.repeat(SIZE[1] as usize)
    };
    let first = picture(0);
    let host = crate::host::host().expect("DX12 host required for the synthetic GPU test");
    // Reject a frozen endpoint as well as a cut during ordinary pans.
    // Ignore disocclusion at the two outside borders.
    {
        let mut gpu = Synthetic::new(host, SIZE, 1);
        for shift in [16, 24] {
            let next = picture(shift);
            let expected = picture(shift / 2);
            assert!(gpu.send_many(&first, 33.3, true).is_none());
            let generated = gpu.send_many(&next, 33.3, false).expect("2x coherent pan");
            assert_eq!(generated.len(), 1);
            let width = SIZE[0] as usize;
            let error = |target: &[u8]| -> f64 {
                let mut sum = 0u64;
                for (a, b) in generated[0].chunks_exact(width * 4).zip(target.chunks_exact(width * 4)) {
                    for x in 32..width - 32 {
                        sum += u64::from(a[4 * x].abs_diff(b[4 * x]));
                    }
                }
                sum as f64 / ((width - 64) * SIZE[1] as usize) as f64
            };
            let (left, mid, right) = (error(&first), error(&expected), error(&next));
            eprintln!("2x pan {shift}px MAE: {left:.3} / {mid:.3} / {right:.3}");
            assert!(mid < left.min(right), "2x motion did not follow the expected midpoint");
        }
    }
    let mut gpu = Synthetic::new(host, SIZE, 5);
    for shift in [16, 24] {
        assert!(gpu.send_many(&first, 33.3, true).is_none());
        let next = picture(shift);
        let generated = gpu.send_many(&next, 33.3, false).expect("coherent pan pair");
        assert_eq!(generated.len(), 5);
        assert!(generated.iter().any(|frame| frame != &first && frame != &next),
            "Lemon 6x did not interpolate a coherent {shift}px pan");
        assert!(generated.iter().all(|frame| frame != &next),
            "Lemon 6x skipped to the current endpoint in a coherent {shift}px pan");
    }

    let cut = [241, 218, 198, 173].repeat(SIZE[0] as usize * SIZE[1] as usize);
    let generated = gpu.send_many(&cut, 33.3, false).expect("genuine cut fallback");
    assert_eq!(generated.len(), 5);
    assert!(generated.iter().all(|frame| frame == &cut), "genuine cut must keep the new scene unchanged");
}

#[test]
#[ignore = "requires a Direct3D 12 GPU and a captured RGBA8 pair manifest"]
fn real_d3d12_replays_captured_lemon_pair() {
    use std::{collections::HashSet, env, fs, path::{Path, PathBuf}};

    let Some(manifest) = env::var_os("VI_LEMON_REPLAY_MANIFEST").map(PathBuf::from) else {
        return;
    };
    let output_root = PathBuf::from(env::var_os("VI_LEMON_REPLAY_OUTPUT").expect("replay output directory"));
    let input_root = manifest.parent().expect("replay manifest directory");
    let rows = fs::read_to_string(&manifest).expect("UTF-8 replay manifest");
    let host = crate::host::host().expect("DX12 host required for the replay");
    let mut gpu: Option<Synthetic> = None;
    let mut seen = HashSet::new();
    let read = |file: &Path, bytes: usize| {
        let metadata = fs::metadata(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        assert!(metadata.is_file(), "{} is not a file", file.display());
        assert_eq!(metadata.len(), bytes as u64, "{} expected tightly packed RGBA8", file.display());
        let data = fs::read(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        assert_eq!(data.len(), bytes, "{} changed during replay", file.display());
        data
    };

    // Each TSV row is pair_id, width, height, frame_ms. The manifest's
    // sibling pair directory contains previous.rgba and current.rgba.
    for (index, row) in rows.lines().enumerate() {
        let row = row.trim();
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let line = index + 1;
        let columns: Vec<_> = row.split('\t').map(str::trim).collect();
        let [id, width, height, frame_ms] = columns.as_slice() else {
            panic!("replay line {line}: expected pair_id, width, height, frame_ms");
        };
        assert!(!id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
            "replay line {line}: invalid pair id {id}");
        assert!(seen.insert(*id), "replay line {line}: duplicate pair id {id}");
        let width: u32 = width.parse().unwrap_or_else(|_| panic!("replay line {line}: invalid width"));
        let height: u32 = height.parse().unwrap_or_else(|_| panic!("replay line {line}: invalid height"));
        let size = [width, height];
        assert!(size.iter().all(|value| (1..=D3D12_REQ_TEXTURE2D_U_OR_V_DIMENSION).contains(value)),
            "replay line {line}: invalid D3D12 texture extent {size:?}");
        let bytes = (width as usize).checked_mul(height as usize).and_then(|pixels| pixels.checked_mul(4))
            .expect("replay RGBA8 extent overflow");
        let frame_ms: f32 = frame_ms.parse().unwrap_or_else(|_| panic!("replay line {line}: invalid frame_ms"));
        assert!(crate::vi_fg::interval_valid(frame_ms), "replay line {line}: unsuitable frame interval {frame_ms}");
        let folder = input_root.join(id);
        let previous = read(&folder.join("previous.rgba"), bytes);
        let current = read(&folder.join("current.rgba"), bytes);

        if gpu.as_ref().is_none_or(|gpu| gpu.size != size) {
            gpu = Some(Synthetic::new(host, size, 5));
        }
        let gpu = gpu.as_mut().unwrap();
        assert!(gpu.send_many(&previous, frame_ms, true).is_none());
        let generated = gpu.send_many(&current, frame_ms, false).expect("captured pair did not interpolate");
        assert_eq!(generated.len(), 5);
        let destination = output_root.join(id);
        fs::create_dir_all(&destination).expect("replay pair output directory");
        for (index, frame) in generated.iter().enumerate() {
            assert_eq!(frame.len(), bytes);
            fs::write(destination.join(format!("generated-{:02}.rgba", index + 1)), frame)
                .expect("write replay output RGBA8");
        }
        println!("Lemon replay {id}: {width}x{height}, {frame_ms} ms, 5 images, GPU {:.3} ms", gpu.last_gpu_ms);
    }
    assert!(!seen.is_empty(), "replay manifest contained no pairs");
}

#[test]
#[ignore = "requires a Direct3D 12 GPU; run explicitly without the title"]
fn real_d3d12_full_hd_cost() {
    const SIZE: [u32; 2] = [1920, 1080];
    const WIDTH: usize = SIZE[0] as usize;
    const HEIGHT: usize = SIZE[1] as usize;
    const WARMUP: usize = 4;
    const SAMPLES: usize = 15;
    const HUD_COLOR: [u8; 4] = [35, 140, 225, 255];

    let host = crate::host::host().expect("DX12 host required for the synthetic GPU test");
    let triangle = |value: usize, half: usize| {
        let phase = value % (2 * half);
        phase.min(2 * half - phase)
    };
    let frame = |shift: usize| (0..WIDTH * HEIGHT).flat_map(|i| {
        let (x, y) = (i % WIDTH, i / WIDTH);
        let left = 760 + shift;
        if (64..392).contains(&x) && (58..113).contains(&y) {
            HUD_COLOR
        } else if (left..left + 272).contains(&x) && (412..624).contains(&y) {
            let texture = ((19 * (x - left) + 37 * y) % 54) as u8;
            [180 + texture, 163 + texture, 90 + texture, 255]
        } else {
            // The broad background changes by at most 12/255. The stronger
            // foreground motion occupies a small area and does not cut.
            let value = (triangle(x + shift, 64) + triangle(y, 52)) as u8;
            [21 + value, 16 + value, 13 + value, 255]
        }
    }).collect::<Vec<_>>();
    let originals = [frame(0), frame(12)];
    let abrupt = [241, 218, 198, 173].repeat(WIDTH * HEIGHT);
    let hud = (85 * WIDTH + 200) * 4;
    let timing = |samples: &mut [f64]| {
        assert!(samples.iter().all(|ms| ms.is_finite() && *ms > 0.0));
        samples.sort_by(f64::total_cmp);
        (samples[samples.len() / 2], samples[samples.len() - 1])
    };

    for generated_each in [1, 2, 3, 5] {
        let multiplier = generated_each + 1;
        let mut gpu = Synthetic::new(host, SIZE, generated_each);
        for output in &gpu.outputs {
            // SAFETY: a live committed RGBA8 texture.
            let desc = unsafe { output.GetDesc() };
            assert_eq!((desc.Width, desc.Height), (WIDTH as u64, HEIGHT as u32));
            assert_eq!(desc.Format, DXGI_FORMAT_R8G8B8A8_UNORM);
        }
        assert!(gpu.send_many(&originals[0], 33.3, true).is_none());
        let pictures = gpu.send_many(&originals[1], 33.3, false).expect("interpolated full-HD pair");
        assert_eq!(pictures.len(), generated_each);
        for (index, pixels) in pictures.iter().enumerate() {
            assert_eq!(pixels.len(), WIDTH * HEIGHT * 4);
            assert!(pixels != &originals[0] && pixels != &originals[1], "Lemon {multiplier}x output {index} repeated a title frame");
            assert_eq!(&pixels[hud..hud + 4], &HUD_COLOR);
        }
        assert!(pictures.windows(2).all(|pair| pair[0] != pair[1]), "Lemon {multiplier}x returned duplicate interpolations");
        drop(pictures);

        let mut gpu_samples = Vec::with_capacity(SAMPLES);
        let mut wall_samples = Vec::with_capacity(SAMPLES);
        for index in 0..WARMUP + SAMPLES {
            assert!(gpu.submit(&originals[index % 2], 33.3, false, false));
            if index >= WARMUP {
                gpu_samples.push(gpu.last_gpu_ms);
                wall_samples.push(gpu.last_wall_ms);
            }
        }
        let (gpu_median, gpu_max) = timing(&mut gpu_samples);
        let (wall_median, wall_max) = timing(&mut wall_samples);

        let cut = gpu.send_many(&abrupt, 33.3, false).expect("full-HD cut fallback");
        assert_eq!(cut.len(), generated_each);
        assert!(cut.iter().all(|pixels| pixels == &abrupt), "Lemon {multiplier}x modified the current RGBA image at a cut");
        println!(
            "Lemon 1080p {multiplier}x ({SAMPLES} samples, WaveOps {}): GPU generation median {gpu_median:.3} ms, max {gpu_max:.3} ms; synthetic upload/record/fence wall median {wall_median:.3} ms, max {wall_max:.3} ms; exact cut GPU {:.3} ms",
            gpu.context.wave_search(), gpu.last_gpu_ms,
        );
    }
}

#[test]
#[ignore = "requires a Direct3D 12 GPU; run explicitly without the title"]
fn real_d3d12_every_lemon_multiplier_has_distinct_ordered_outputs() {
    let host = crate::host::host().expect("DX12 host required for the synthetic GPU test");
    let first = picture(24);
    let second = picture(36);
    let centroid = |rgba: &[u8]| {
        let (sum, count) = rgba.chunks_exact(4).enumerate()
            .filter(|(_, pixel)| pixel[0] > 155)
            .fold((0usize, 0usize), |(sum, count), (i, _)| (sum + i % WIDTH, count + 1));
        assert!(count > 300);
        sum as f64 / count as f64
    };
    let cut = [241, 218, 198, 255].repeat(WIDTH * HEIGHT);
    let screen_still = (9 * WIDTH + 60) * 4;
    for count in [1, 2, 3, 5] {
        let mut gpu = Synthetic::new(host, SIZE, count);
        assert!(gpu.send_many(&first, 33.3, true).is_none());
        let middle = gpu.send_many(&second, 33.3, false).unwrap();
        assert_eq!(middle.len(), count);
        let mut previous = centroid(&first);
        for (index, frame) in middle.iter().enumerate() {
            assert_ne!(frame, &first);
            assert_ne!(frame, &second);
            let x = centroid(frame);
            assert!(x > previous && x < centroid(&second), "multiplier {} output {index}: {x} follows {previous}", count + 1);
            let expected = centroid(&first) + (centroid(&second) - centroid(&first)) * (index + 1) as f64 / (count + 1) as f64;
            assert!((x - expected).abs() <= 2.5, "multiplier {} output {index}: {x} vs {expected}", count + 1);
            assert_eq!(&frame[screen_still..screen_still + 4], &[35, 140, 225, 255]);
            previous = x;
        }
        assert!(gpu.send_many(&cut, 33.3, false).unwrap().iter().all(|frame| frame == &cut));
        println!("Lemon {}x: {count} distinct interpolations, static content and cut verified", count + 1);
    }
}
