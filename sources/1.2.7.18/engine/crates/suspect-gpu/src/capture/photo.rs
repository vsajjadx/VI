//! One-shot photo mode capture. The present supplies the frame it shows, read
//! back as an F11 screenshot is (`crate::hdrshot`). Mapping, pixel conversion
//! and PNG compression run on the thread that asked for the photo.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use windows::Win32::Graphics::Direct3D12::{D3D12_PLACED_SUBRESOURCE_FOOTPRINT, D3D12_RANGE, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::Common::*;

pub use crate::overlay::suspect::compare::Shot;

const PRESENT_TIMEOUT: Duration = Duration::from_secs(2);

struct PhotoFrame {
    buffer: ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    hdr_paper_white: Option<f32>,
}

struct PhotoRequests {
    /// The request that waits for a frame, 0 for none.
    pending: AtomicU64,
    last: AtomicU64,
    slot: Mutex<Option<(u64, Sender<PhotoFrame>)>>,
}

impl PhotoRequests {
    const fn new() -> Self {
        Self { pending: AtomicU64::new(0), last: AtomicU64::new(0), slot: Mutex::new(None) }
    }

    fn request(&self) -> Result<(u64, Receiver<PhotoFrame>)> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        ensure!(slot.is_none(), "a photo is already waiting for a frame");
        let id = self.last.fetch_add(1, Relaxed) + 1;
        let (send, receive) = mpsc::channel();
        *slot = Some((id, send));
        self.pending.store(id, Relaxed);
        Ok((id, receive))
    }

    fn wait(&self, id: u64, receive: Receiver<PhotoFrame>, timeout: Duration) -> Result<PhotoFrame> {
        match receive.recv_timeout(timeout) {
            Ok(photo) => Ok(photo),
            Err(RecvTimeoutError::Disconnected) => bail!("could not read back the presented frame"),
            Err(RecvTimeoutError::Timeout) => {
                // The present may already own our sender and a retry may be queued.
                drop(self.take(id));
                bail!("no photo frame read back within {} seconds", timeout.as_secs());
            }
        }
    }

    /// Ends the wait of request `id`, if it is the one that waits.
    fn take(&self, id: u64) -> Option<Sender<PhotoFrame>> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|(pending, _)| *pending == id) {
            self.pending.store(0, Relaxed);
            return slot.take().map(|(_, sender)| sender);
        }
        None
    }
}

static PHOTOS: PhotoRequests = PhotoRequests::new();

/// The photo that waits for a frame, 0 for none: the present that asks reads
/// its frame back.
pub(crate) fn pending() -> u64 {
    PHOTOS.pending.load(Relaxed)
}

/// Hands photo `id` the frame as shown, read back at a present (the copy done).
#[inline(never)]
pub(crate) fn taken(id: u64, buffer: &ID3D12Resource, footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
    if let Some(photo) = PHOTOS.take(id) {
        let hdr_paper_white = crate::hdr::hdr_active().then(|| crate::hdrshot::active_hdr_nits().0);
        let _ = photo.send(PhotoFrame { buffer: buffer.clone(), footprint: *footprint, hdr_paper_white });
    }
}

/// Wait up to two seconds for a presented frame, then encode it at full
/// resolution as an SDR PNG. Returns the request number and file bytes.
pub fn capture_png() -> Result<(u64, Vec<u8>)> {
    let (id, photo) = capture_rgb()?;
    Ok((id, png(&photo)))
}

/// A frame as it was presented, as 8-bit SDR and without the engine's own
/// panels. It waits as [`capture_png`] does.
pub fn capture_rgb() -> Result<(u64, Shot)> {
    let (id, receive) = PHOTOS.request()?;
    let photo = PHOTOS.wait(id, receive, PRESENT_TIMEOUT)?;
    let f = photo.footprint.Footprint;
    Ok((id, Shot { width: f.Width, height: f.Height, rgb: photo.rgb()? }))
}

/// The bytes of `shot`'s file.
pub fn png(shot: &Shot) -> Vec<u8> {
    super::png_bytes(shot.width, shot.height, &shot.rgb)
}

fn pixel_size(format: DXGI_FORMAT) -> Result<usize> {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM
        | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        | DXGI_FORMAT_R8G8B8A8_TYPELESS
        | DXGI_FORMAT_B8G8R8A8_UNORM
        | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        | DXGI_FORMAT_B8G8R8A8_TYPELESS
        | DXGI_FORMAT_R10G10B10A2_UNORM
        | DXGI_FORMAT_R10G10B10A2_TYPELESS => Ok(4),
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => Ok(8),
        _ => bail!("unsupported screenshot format {}", format.0),
    }
}

fn pixel_span(width: u32, height: u32, pitch: usize, pixel_size: usize) -> Option<usize> {
    let row = (width as usize).checked_mul(pixel_size)?;
    if row == 0 || row > pitch {
        return None;
    }
    (height.checked_sub(1)? as usize).checked_mul(pitch)?.checked_add(row)
}

/// The rows of a picture as 8-bit RGB with nothing between them.
fn rgb_rows(
    width: u32,
    height: u32,
    pitch: usize,
    rows: &[u8],
    pixel_size: usize,
    rgb: impl Fn(&[u8]) -> [u8; 3],
) -> Result<Vec<u8>> {
    let span = pixel_span(width, height, pitch, pixel_size)
        .filter(|&len| len <= rows.len())
        .context("invalid capture dimensions or row pitch")?;
    let size = (width as usize * 3).checked_mul(height as usize).context("capture is too large")?;
    let mut out = Vec::new();
    out.try_reserve_exact(size)?;
    for row in rows[..span].chunks(pitch) {
        for pixel in row.chunks_exact(pixel_size).take(width as usize) {
            out.extend(rgb(pixel));
        }
    }
    Ok(out)
}

impl PhotoFrame {
    fn rgb(&self) -> Result<Vec<u8>> {
        let f = self.footprint.Footprint;
        let pixel_size = pixel_size(f.Format)?;
        let pitch = f.RowPitch as usize;
        let len = pixel_span(f.Width, f.Height, pitch, pixel_size).context("invalid capture footprint")?;
        let offset = usize::try_from(self.footprint.Offset)?;
        let end = offset
            .checked_add(len)
            .filter(|&n| n <= isize::MAX as usize)
            .context("capture readback range overflow")?;
        let pq = self.hdr_paper_white.map(pq_table);

        // SAFETY: the copy finished before the frame was handed over. The checked
        // footprint fits the mapped buffer and the borrow ends before Unmap.
        unsafe {
            ensure!(end as u64 <= self.buffer.GetDesc().Width, "short capture readback buffer");
            let mut data = std::ptr::null_mut();
            self.buffer.Map(0, Some(&D3D12_RANGE { Begin: offset, End: end }), Some(&mut data))?;
            let result = if data.is_null() {
                Err(anyhow::anyhow!("empty capture readback mapping"))
            } else {
                let rows = std::slice::from_raw_parts(data.cast::<u8>().add(offset), len);
                rgb_rows(f.Width, f.Height, pitch, rows, pixel_size, |p| photo_pixel(f.Format, p, pq.as_ref()))
            };
            self.buffer.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            result
        }
    }
}

fn photo_pixel(format: DXGI_FORMAT, p: &[u8], pq: Option<&[f32; 1024]>) -> [u8; 3] {
    match format {
        DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
            let word = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            let rgb = [word & 1023, (word >> 10) & 1023, (word >> 20) & 1023];
            if let Some(pq) = pq {
                return hdr_to_sdr(rgb.map(|code| pq[code as usize]));
            }
            rgb.map(|code| ((code * 255 + 511) / 1023) as u8)
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
            [0, 2, 4].map(|i| quantize(crate::primitive::half_to_f32(u16::from_le_bytes([p[i], p[i + 1]]))))
        }
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
            [p[2], p[1], p[0]]
        }
        _ => [p[0], p[1], p[2]],
    }
}

fn pq_table(paper_white: f32) -> [f32; 1024] {
    std::array::from_fn(|i| {
        let p = (i as f32 / 1023.0).powf(1.0 / 78.84375);
        ((p - 0.8359375).max(0.0) / (18.851_563 - 18.6875 * p)).powf(1.0 / 0.1593017578125)
            * (10_000.0 / paper_white)
    })
}

fn hdr_to_sdr([r, g, b]: [f32; 3]) -> [u8; 3] {
    let rgb = [
        1.660_491 * r - 0.587_641 * g - 0.072_850 * b,
        -0.124_550 * r + 1.132_900 * g - 0.008_349 * b,
        -0.018_151 * r - 0.100_579 * g + 1.118_730 * b,
    ];
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    const KNEE: f32 = 0.75;
    let scale = if peak > KNEE {
        (1.0 - (1.0 - KNEE).powi(2) / (peak + 1.0 - 2.0 * KNEE)) / peak
    } else {
        1.0
    };
    rgb.map(|c| {
        let linear = (c * scale).clamp(0.0, 1.0);
        quantize(if linear <= 0.003_130_8 { 12.92 * linear } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 })
    })
}

fn quantize(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_keeps_the_full_size_and_leaves_the_row_padding_out() {
        let pixels = [
            0, 0, 255, 0, 0, 255, 0, 1, 255, 0, 0, 2, 99, 99, 99, 99, 30, 20, 10, 3, 60, 50, 40, 4, 90, 80, 70, 5,
        ];
        let rgb = |data| rgb_rows(3, 2, 16, data, 4, |p| photo_pixel(DXGI_FORMAT_B8G8R8A8_UNORM, p, None));
        let rows = rgb(&pixels).unwrap();
        assert_eq!(rows, [255, 0, 0, 0, 255, 0, 0, 0, 255, 10, 20, 30, 40, 50, 60, 70, 80, 90]);
        assert!(rgb(&pixels[..27]).is_err());
        let png = crate::capture::png_bytes(3, 2, &rows);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..29], b"IHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0");
    }

    #[test]
    fn screenshot_pixel_decodes_sdr_and_hdr_ranges() {
        let rgb10 = (1023_u32 | 512 << 10 | 3 << 30).to_le_bytes();
        assert_eq!(photo_pixel(DXGI_FORMAT_R10G10B10A2_UNORM, &rgb10, None), [255, 128, 0]);
        let half = [0, 0x3c, 0, 0x38, 0, 0, 0, 0x3c];
        assert_eq!(photo_pixel(DXGI_FORMAT_R16G16B16A16_FLOAT, &half, None), [255, 128, 0]);
        let pq = pq_table(100.0);
        // ST 2084 code 520 is 100 nits and 1023 is 10,000 nits.
        assert!((0.99..1.02).contains(&pq[520]));
        assert!((99.99..100.01).contains(&pq[1023]));
        assert_eq!(hdr_to_sdr([pq[0]; 3]), [0; 3]);
        assert_eq!(hdr_to_sdr([pq[520]; 3]), [241; 3]);
        let gray = (520_u32 | 520 << 10 | 520 << 20).to_le_bytes();
        assert_eq!(photo_pixel(DXGI_FORMAT_R10G10B10A2_UNORM, &gray, Some(&pq)), [241; 3]);
    }

    #[test]
    fn invalid_footprints_and_unsupported_formats_are_rejected() {
        assert_eq!(pixel_span(0, 1, 4, 4), None);
        assert_eq!(pixel_span(1, 0, 4, 4), None);
        assert_eq!(pixel_span(2, 2, 7, 4), None);
        assert_eq!(pixel_span(2, 2, usize::MAX, 4), None);
        assert_eq!(pixel_span(2, 3, usize::MAX, 4), None);
        assert_eq!(pixel_span(2, 2, 256, 8), Some(272));
        assert!(pixel_size(DXGI_FORMAT_UNKNOWN).is_err());
        assert_eq!(pixel_size(DXGI_FORMAT_R16G16B16A16_FLOAT).unwrap(), 8);
        assert_eq!(pixel_size(DXGI_FORMAT_R10G10B10A2_UNORM).unwrap(), 4);
        for (format, expected) in [
            (DXGI_FORMAT_R8G8B8A8_UNORM, [1, 2, 3]),
            (DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, [1, 2, 3]),
            (DXGI_FORMAT_R8G8B8A8_TYPELESS, [1, 2, 3]),
            (DXGI_FORMAT_B8G8R8A8_UNORM, [3, 2, 1]),
            (DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, [3, 2, 1]),
            (DXGI_FORMAT_B8G8R8A8_TYPELESS, [3, 2, 1]),
        ] {
            assert_eq!(pixel_size(format).unwrap(), 4);
            assert_eq!(photo_pixel(format, &[1, 2, 3, 4], None), expected);
        }
    }

    #[test]
    fn a_present_reads_its_frame_back_only_while_a_photo_waits() {
        use crate::hdrshot::Reads;
        assert_eq!(pending(), 0);
        assert_eq!(crate::hdrshot::reads(false), Reads::default());
        let (id, receive) = PHOTOS.request().unwrap();
        let reads = crate::hdrshot::reads(false);
        assert_eq!((reads.photo, reads.now, reads.shown()), (id, true, true));
        assert!(!reads.shot && !reads.scene, "an F11 screenshot was not asked for");
        assert!(PHOTOS.wait(id, receive, Duration::ZERO).is_err());
        assert_eq!(crate::hdrshot::reads(false), Reads::default());
    }

    #[test]
    #[ignore = "requires a D3D12 adapter with enhanced barriers"]
    fn late_readback_is_rejected_and_the_retry_maps_its_own_frame() {
        let host = crate::host::host().unwrap();
        let buffer = host.read_back_buffer(crate::hostmem::Pool::Diagnostics, 1024).unwrap();
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 512, ..Default::default() };
        footprint.Footprint.Width = 1;
        footprint.Footprint.Height = 2;
        footprint.Footprint.Depth = 1;
        footprint.Footprint.RowPitch = 256;
        footprint.Footprint.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        // SAFETY: the test owns this 1024-byte buffer and no GPU work references it.
        unsafe {
            let mut data = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut data)).unwrap();
            let bytes = std::slice::from_raw_parts_mut(data.cast::<u8>(), 1024);
            bytes.fill(0);
            bytes[512..516].copy_from_slice(&[1, 2, 3, 255]);
            bytes[768..772].copy_from_slice(&[4, 5, 6, 255]);
            buffer.Unmap(0, None);
        }
        let frame = || PhotoFrame { buffer: buffer.clone(), footprint, hdr_paper_white: None };
        let requests = PhotoRequests::new();
        let (old, receive) = requests.request().unwrap();
        let late = requests.take(old).unwrap();
        assert!(requests.wait(old, receive, Duration::ZERO).is_err());
        let (id, next) = requests.request().unwrap();
        assert!(late.send(frame()).is_err());
        assert!(requests.take(old).is_none(), "a frame read for the old photo is not the retry's");
        let sender = requests.take(id).unwrap();
        std::thread::scope(|scope| {
            let photo = frame();
            scope.spawn(move || assert!(sender.send(photo).is_ok()));
            let mut received = requests.wait(id, next, PRESENT_TIMEOUT).unwrap();
            assert_eq!(received.rgb().unwrap(), [1, 2, 3, 4, 5, 6]);
            received.footprint.Offset = 1024;
            assert!(received.rgb().is_err());
            received.footprint.Offset = u64::MAX;
            assert!(received.rgb().is_err());
        });
    }

    #[test]
    fn timeout_before_claim_frees_the_slot_and_disconnect_reports_failure() {
        let requests = PhotoRequests::new();
        let (id, receive) = requests.request().unwrap();
        assert!(requests.request().is_err());
        assert!(requests.wait(id, receive, Duration::ZERO).is_err());
        assert!(requests.take(id).is_none());
        let (retry, receive) = requests.request().unwrap();
        assert_ne!(id, retry);
        drop(requests.take(retry).unwrap());
        let error = requests.wait(retry, receive, Duration::ZERO).err().unwrap();
        assert!(error.to_string().contains("could not read back"));
    }

    #[test]
    fn timeout_after_claim_cannot_cancel_or_complete_a_retry() {
        let requests = PhotoRequests::new();
        let (old, receive) = requests.request().unwrap();
        let late = requests.take(old).unwrap();
        assert!(requests.take(old).is_none());
        let (retry, next) = requests.request().unwrap();
        assert_ne!(old, retry);
        assert!(requests.wait(old, receive, Duration::ZERO).is_err());
        drop(late);
        assert!(matches!(next.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(requests.take(retry).is_some());
        assert!(matches!(next.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
    }
}
