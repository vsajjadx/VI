//! Vi: the user's own picture behind every panel: `background.png` or
//! `.jpg` next to `vi.exe` or one folder up, decoded by Windows (WIC).

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// RGB pixels, rows top to bottom.
pub(crate) struct Image {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
}

impl Image {
    /// The pixel for `(x, y)` of a panel `w` x `h`: the picture sized to
    /// fill the panel, its shape and its middle kept.
    pub(crate) fn fit(&self, x: u32, y: u32, w: u32, h: u32) -> [u8; 3] {
        let k = (w as f32 / self.width as f32).max(h as f32 / self.height as f32);
        let at = |p: u32, panel: u32, image: u32| {
            let v = (p as f32 + 0.5 - panel as f32 / 2.0) / k + image as f32 / 2.0;
            (v.max(0.0) as u32).min(image - 1)
        };
        self.pixels[(at(y, h, self.height) * self.width + at(x, w, self.width)) as usize]
    }
}

const NAMES: [&str; 6] =
    ["background.png", "background.jpg", "background.jpeg", "background.bmp", "background.webp", "background.gif"];

/// Where the picked file's path is kept: beside the layer's other data.
fn picked_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("VI_DATA_DIR")?).join("background.txt"))
}

/// Windows' own Open window, over the game; `None` if it was closed. The
/// path picked is kept for the next starts. Blocks until then.
pub(crate) fn browse() -> Option<PathBuf> {
    let filter: Vec<u16> = "Pictures\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp\0All files\0*.*\0\0".encode_utf16().collect();
    let title = HSTRING::from("Vi: pick a menu background");
    let mut name = [0u16; 1024];
    let mut open = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        // SAFETY: a plain query; the game's window while its menu is used.
        hwndOwner: unsafe { GetForegroundWindow() },
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(name.as_mut_ptr()),
        nMaxFile: name.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        // The title's current folder stays as it is.
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: the buffers named outlive the call.
    if !unsafe { GetOpenFileNameW(&mut open) }.as_bool() {
        return None;
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(0);
    let path = PathBuf::from(String::from_utf16_lossy(&name[..end]));
    if let Some(keep) = picked_file()
        && let Err(e) = std::fs::write(&keep, path.to_string_lossy().as_bytes())
    {
        tracing::warn!("menu background: the pick was not kept: {e}");
    }
    Some(path)
}

/// The picked file, else a `background.*` in the build's folder.
fn find() -> Option<PathBuf> {
    let kept = picked_file().and_then(|file| std::fs::read_to_string(file).ok()).map(|text| PathBuf::from(text.trim()));
    if let Some(path) = kept.filter(|path| path.is_file()) {
        return Some(path);
    }
    let exe = std::env::current_exe().ok()?;
    let bin = exe.parent()?;
    [Some(bin), bin.parent()]
        .into_iter()
        .flatten()
        .flat_map(|folder| NAMES.map(|name| folder.join(name)))
        .find(|path| path.is_file())
}

/// Reads the picture, on a thread of its own (COM's apartment is the thread's).
pub(crate) fn load() -> Option<Image> {
    let Some(path) = find() else {
        tracing::warn!("menu background: no background.png or background.jpg in the build's folder");
        return None;
    };
    std::thread::spawn(move || match decode(&path) {
        Ok(image) => Some(image),
        Err(e) => {
            tracing::warn!("menu background: {} not read: {e}", path.display());
            None
        }
    })
    .join()
    .ok()
    .flatten()
}

/// Widest and highest kept: a larger picture is made smaller first.
const LIMIT: u32 = 2048;

pub(crate) fn decode(path: &Path) -> windows::core::Result<Image> {
    // SAFETY: COM calls on this thread with live arguments; the buffer is
    // `stride * height` bytes, which CopyPixels is told.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let shrink = (LIMIT as f32 / width.max(height).max(1) as f32).min(1.0);
        let (width, height) = (((width as f32 * shrink) as u32).max(1), ((height as f32 * shrink) as u32).max(1));
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        // Converted after the scaler, which may hand on another channel order.
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(&scaler, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bytes = vec![0u8; (width * height * 4) as usize];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
        let pixels = bytes.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
        Ok(Image { width, height, pixels })
    }
}
