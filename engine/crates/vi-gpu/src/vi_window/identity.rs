//! Native identity of the main Vi windows. Icon images come from the
//! executable's canonical Settings icon resource, not the system icon.
use std::ffi::c_void;
use std::sync::OnceLock;

pub const TITLE_W: [u16; 3] = [b'V' as u16, b'i' as u16, 0];
pub const TITLE_A: &[u8; 3] = b"Vi\0";
const ICON_RESOURCE: usize = 32512;
const WM_SETTEXT: u32 = 0x000c;
const WM_SETICON: u32 = 0x0080;
const WM_NCDESTROY: u32 = 0x0082;
const GCLP_HICON: i32 = -14;
const GCLP_HICONSM: i32 = -34;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn LoadImageW(instance: *mut c_void, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
    fn DestroyIcon(icon: *mut c_void) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SetWindowTextW(hwnd: *mut c_void, title: *const u16) -> i32;
    fn SetClassLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> usize;
    fn SendMessageW(hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
    fn SetPropW(hwnd: *mut c_void, name: *const u16, value: *mut c_void) -> i32;
    fn GetPropW(hwnd: *mut c_void, name: *const u16) -> *mut c_void;
    fn RemovePropW(hwnd: *mut c_void, name: *const u16) -> *mut c_void;
}

#[derive(Clone, Copy)]
pub struct Icons {
    pub big: usize,
    pub small: usize,
}

fn property() -> *const u16 {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    NAME.get_or_init(|| "Vi.window.identity".encode_utf16().chain([0]).collect()).as_ptr()
}

/// Each size is loaded once and kept for the process lifetime: registered
/// classes and live windows retain these handles. No per-frame work is done.
/// LR_SHARED is deliberately omitted so a cached large icon cannot satisfy
/// the small-size request. A partial failure releases its owned handle.
pub fn icons() -> Option<Icons> {
    static ICONS: OnceLock<Option<Icons>> = OnceLock::new();
    *ICONS.get_or_init(|| unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return None;
        }
        let resource = ICON_RESOURCE as *const u16;
        const IMAGE_ICON: u32 = 1;
        let big = LoadImageW(module, resource, IMAGE_ICON, GetSystemMetrics(11), GetSystemMetrics(12), 0);
        let small = LoadImageW(module, resource, IMAGE_ICON, GetSystemMetrics(49), GetSystemMetrics(50), 0);
        if big.is_null() || small.is_null() {
            if !big.is_null() { DestroyIcon(big); }
            if !small.is_null() { DestroyIcon(small); }
            return None;
        }
        Some(Icons { big: big as usize, small: small as usize })
    })
}

/// Called on the newly created main window's own thread. The property limits
/// future title normalization to these branded windows, leaving dialogs alone.
pub fn apply(hwnd: *mut c_void) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        if SetPropW(hwnd, property(), 1usize as *mut c_void) == 0 {
            return false;
        }
        let title_set = SetWindowTextW(hwnd, TITLE_W.as_ptr()) != 0;
        let Some(icons) = icons() else { return false };
        SetClassLongPtrW(hwnd, GCLP_HICON, icons.big as isize);
        SetClassLongPtrW(hwnd, GCLP_HICONSM, icons.small as isize);
        SendMessageW(hwnd, WM_SETICON, 1, icons.big as isize);
        SendMessageW(hwnd, WM_SETICON, 0, icons.small as isize);
        title_set
    }
}

/// The title may request a new caption later. Normalize only the WM_SETTEXT
/// payload for a branded main window; preserve every other message and dialog.
/// Release the marker before returning from the final destruction message.
pub fn title_lparam(hwnd: *mut c_void, message: u32, original: isize) -> isize {
    if message == WM_NCDESTROY {
        unsafe { RemovePropW(hwnd, property()); }
        original
    } else if message == WM_SETTEXT && !unsafe { GetPropW(hwnd, property()) }.is_null() {
        TITLE_W.as_ptr() as isize
    } else {
        original
    }
}
