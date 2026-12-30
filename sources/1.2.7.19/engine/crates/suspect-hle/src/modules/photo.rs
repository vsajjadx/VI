//! The pictures of the title's photo mode: `XAppCaptureTakeScreenshot` saves
//! the frame on screen as `photo-<time>-<process>-<n>.png` in the folder of
//! the engine's own screenshots (`SUSPECT_SCREENSHOTS`, which the launcher's
//! button opens), or in `<data>\screenshots` where none is named.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use super::xgameruntime::{HRESULT, Object, put};

/// XAppCaptureTakeScreenshotResult from XAppCapture.h.
#[repr(C)]
pub(super) struct XAppCaptureTakeScreenshotResult {
    local_id: [u8; 250],
    available_formats: u16,
}

const _: () = assert!(size_of::<XAppCaptureTakeScreenshotResult>() == 252);
const _: () = assert!(align_of::<XAppCaptureTakeScreenshotResult>() == 2);
const _: () = assert!(std::mem::offset_of!(XAppCaptureTakeScreenshotResult, local_id) == 0);
const _: () = assert!(std::mem::offset_of!(XAppCaptureTakeScreenshotResult, available_formats) == 250);

impl XAppCaptureTakeScreenshotResult {
    fn sdr(id: &str) -> Option<Self> {
        const SDR: u16 = 1;
        let mut result = Self { local_id: [0; 250], available_formats: SDR };
        if id.len() >= result.local_id.len() {
            return None;
        }
        result.local_id[..id.len()].copy_from_slice(id.as_bytes());
        Some(result)
    }
}

pub(super) extern "system" fn take_screenshot(
    _: *const Object,
    _user: *const c_void,
    result: *mut XAppCaptureTakeScreenshotResult,
) -> HRESULT {
    screenshot_with(result, save_screenshot)
}

type Screenshot = Result<XAppCaptureTakeScreenshotResult, Box<dyn std::error::Error>>;

fn screenshot_with(result: *mut XAppCaptureTakeScreenshotResult, save: impl FnOnce() -> Screenshot) -> HRESULT {
    use windows_sys::Win32::Foundation::E_FAIL;

    if result.is_null() {
        return super::xasync::E_INVALIDARG;
    }
    match save() {
        Ok(value) => put(result, value),
        Err(e) => {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| tracing::warn!(error = %e, "photo mode: picture not saved (said once)"));
            E_FAIL
        }
    }
}

type Folder = Result<std::path::PathBuf, Box<dyn std::error::Error>>;

/// The folder of the pictures, made if it is not there: `asked`
/// (`SUSPECT_SCREENSHOTS`), or `data`'s where it names none.
fn folder(asked: Option<std::ffi::OsString>, data: impl FnOnce() -> Folder) -> Folder {
    let Some(asked) = asked.filter(|dir| !dir.to_string_lossy().trim().is_empty()) else { return data() };
    let dir = std::path::PathBuf::from(asked);
    suspect_core::policy::ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn pictures() -> Folder {
    folder(std::env::var_os("SUSPECT_SCREENSHOTS"), || {
        Ok(suspect_core::config::Config::load()?.data_subdir("screenshots")?)
    })
}

/// Saves a comparison of the F10 menu among the other pictures, as
/// `compare-<time>.png`: nothing in the name says whose it is. Its file name.
pub(crate) fn save_comparison(png: &[u8]) -> Result<String, Box<dyn std::error::Error>> {
    comparison_in(&pictures()?, png)
}

fn comparison_in(folder: &std::path::Path, png: &[u8]) -> Result<String, Box<dyn std::error::Error>> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let name = format!("compare-{time}.png");
    let path = folder.join(&name);
    suspect_core::policy::ensure_outside_repo(&path)?;
    write_new(&path, |file| file.write_all(png))?;
    tracing::info!(%name, "comparison saved in the screenshots folder");
    Ok(name)
}

fn save_screenshot() -> Screenshot {
    let folder = pictures()?;
    let (id, png) = suspect_gpu::capture::photo::capture_png()?;
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let local_id = format!("photo-{timestamp}-{}-{id}", std::process::id());
    let result = XAppCaptureTakeScreenshotResult::sdr(&local_id).ok_or("screenshot ID too long")?;
    let path = folder.join(format!("{local_id}.png"));
    suspect_core::policy::ensure_outside_repo(&path)?;
    write_new(&path, |file| file.write_all(&png))?;
    tracing::info!(%local_id, "photo mode: picture saved in the screenshots folder");
    Ok(result)
}

fn write_new(
    path: &std::path::Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut file = std::fs::File::create_new(path)?;
    if let Err(error) = write(&mut file) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::E_FAIL;

    #[test]
    fn screenshot_layout_and_sdr_id_are_exact() {
        type Output = XAppCaptureTakeScreenshotResult;
        let max = Output::sdr(&"a".repeat(249)).unwrap();
        assert_eq!(&max.local_id[..249], &[b'a'; 249]);
        assert_eq!(max.local_id[249], 0);
        assert_eq!(max.available_formats, 1);
        assert!(Output::sdr(&"a".repeat(250)).is_none());
    }

    #[test]
    fn screenshot_writes_only_on_success_and_preserves_guards() {
        assert_eq!(take_screenshot(null(), null(), null_mut()), super::super::xasync::E_INVALIDARG);
        let mut guarded = [0xA5A5u16; 128];
        let out = guarded[1..].as_mut_ptr().cast::<XAppCaptureTakeScreenshotResult>();
        assert_eq!(screenshot_with(out, || Err("readback failed".into())), E_FAIL);
        assert_eq!(guarded, [0xA5A5; 128]);
        assert_eq!(screenshot_with(out, || Ok(XAppCaptureTakeScreenshotResult::sdr("id").unwrap())), 0);
        assert_eq!(guarded[0], 0xA5A5);
        assert_eq!(guarded[1], u16::from_ne_bytes(*b"id"));
        assert_eq!(guarded[2..126], [0; 124]);
        assert_eq!(guarded[126], 1);
        assert_eq!(guarded[127], 0xA5A5);
    }

    /// The folder the launcher's button opens, where it names one.
    #[test]
    fn pictures_go_to_the_folder_of_the_other_screenshots() {
        let root = std::env::temp_dir().join(format!("photo-folder-test-{}", std::process::id()));
        let (asked, data) = (root.join("screenshots"), root.join("data"));
        assert_eq!(folder(Some(asked.clone().into()), || unreachable!()).unwrap(), asked);
        assert!(asked.is_dir(), "made for the first picture");
        for none in [None, Some(" ".into())] {
            assert_eq!(folder(none, || Ok(data.clone())).unwrap(), data);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A comparison's name has the time and nothing else.
    #[test]
    fn a_comparison_is_saved_beside_the_other_pictures() {
        let root = std::env::temp_dir().join(format!("compare-folder-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let name = comparison_in(&root, b"picture").unwrap();
        let time = name.strip_prefix("compare-").and_then(|n| n.strip_suffix(".png")).unwrap();
        assert!(time.len() >= 13 && time.bytes().all(|b| b.is_ascii_digit()), "{name}");
        assert_eq!(std::fs::read(root.join(&name)).unwrap(), b"picture");
        assert!(comparison_in(&root.join("missing"), b"picture").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn screenshot_collision_and_failed_writes_never_remove_another_file() {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("photo-test-{}-{nonce}.png", std::process::id()));
        let denied = std::io::ErrorKind::PermissionDenied;
        for bytes in [b"".as_slice(), b"partial"] {
            let failure = write_new(&path, |file| {
                file.write_all(bytes)?;
                Err(denied.into())
            });
            assert_eq!(failure.unwrap_err().kind(), denied);
            assert!(!path.exists());
        }
        write_new(&path, |file| file.write_all(b"complete")).unwrap();
        let collision = write_new(&path, |_| unreachable!()).unwrap_err();
        assert_eq!(collision.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"complete");
        std::fs::remove_file(path).unwrap();
    }
}
