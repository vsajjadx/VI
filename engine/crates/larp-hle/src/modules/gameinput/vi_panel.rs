//! Compact, native, owned settings window. Its message loop and file writes
//! are on a UI thread, not the title's rendering or input threads.
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as kb;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;
use windows_sys::core::w;
use super::mouse;
use larp_gpu::{dlssfg,overlay::perf};

const W: i32 = 568;
const H: i32 = 412;
const BG: u32 = rgb(16, 20, 29);
const SURFACE: u32 = rgb(29, 35, 48);
const BORDER: u32 = rgb(52, 65, 81);
const TEXT: u32 = rgb(241, 245, 249);
const MUTED: u32 = rgb(157, 176, 199);
const ACCENT: u32 = rgb(68, 208, 192);
const DARK: u32 = rgb(9, 32, 35);
const DIM: u32 = rgb(87, 100, 115);
const TRACK_X: i32 = 273;
const TRACK_W: i32 = 206;
const FIRST_Y: i32 = 115;
const ROW_H: i32 = 56;
const APPLY_Y: i32 = 355;
const PANEL_CLASS: windows_sys::core::PCWSTR = w!("VI.LiveSettings.Panel.v1");

const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | g << 8 | b << 16 }
static ACTIVE: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static SWALLOW: AtomicBool=AtomicBool::new(false);
static SETTINGS_WRITER:std::sync::Mutex<()>=std::sync::Mutex::new(());
static LAST_FG:std::sync::atomic::AtomicU32=std::sync::atomic::AtomicU32::new(1);
fn settings_file()->Option<std::path::PathBuf>{std::env::var_os("LARP_VI_LIVE_FILE").filter(|p|!p.is_empty()).map(std::path::PathBuf::from)}
fn fg_kind()->Option<&'static str>{dlssfg::offered().ok().map(|(g,_)|g.name())}
fn fg_values()->&'static [u32]{const ALL:[u32;6]=[0,2,3,4,5,6];&ALL[..1+dlssfg::offered().ok().map(|(_,n)|n.min(5)as usize).unwrap_or(0)]}
pub(super) fn is_open() -> bool { ACTIVE.load(Ordering::Acquire) }
pub(super) fn blocks_input(anything:bool)->bool{
    if ACTIVE.load(Ordering::Acquire){SWALLOW.store(true,Ordering::Relaxed);return true}
    if SWALLOW.load(Ordering::Relaxed){if anything{return true} SWALLOW.store(false,Ordering::Relaxed);return true}false
}
pub(super) fn hotkeys(keys:&[super::KeyState]){
    static HELD:[AtomicBool;3]=[const{AtomicBool::new(false)};3];
    for (i,key) in [0x70u8,0x71,0x79].into_iter().enumerate(){
        let down=keys.iter().any(|k|k.virtual_key==key);let was=HELD[i].swap(down,Ordering::Relaxed);
        if !down||was{continue}
        if i==0 {
            // SAFETY: the foreground HWND is checked again by the popup thread.
            let owner=unsafe{wm::GetForegroundWindow()};let mut pid=0;unsafe{wm::GetWindowThreadProcessId(owner,&mut pid);}
            if pid==std::process::id()&&!crate::settings::is_open()&&!larp_gpu::pipeline::holding_input(){
                 if !ACTIVE.load(Ordering::Acquire){mouse::discard_motion();crate::mousehook::clear_motion();}
                 toggle(owner);
             }continue
        }
        if ACTIVE.load(Ordering::Acquire)||crate::settings::is_open()||larp_gpu::pipeline::holding_input(){continue}
        if i==1&&std::env::var("LARP_VI_F2_FG").is_ok_and(|v|v=="0"){continue}
        if i==2{let on=!perf::fps_line_visible();if save_values(&[("VI_FPS_HUD",if on{"1"}else{"0"}.into())]).is_ok(){perf::set_fps_line(on);}continue}
        let current=dlssfg::vi_requested_multiplier();let next=if current>0{LAST_FG.store(current-1,Ordering::Relaxed);0}else{let max=dlssfg::offered().ok().map(|(_,n)|n).unwrap_or(0);if max==0{continue}LAST_FG.load(Ordering::Relaxed).clamp(1,max)+1};
        match crate::settings::vi_set_multiplier(next){Ok(n)=>{if let Err(e)=save_values(&[("VI_FRAMEGEN",n.to_string())]){tracing::warn!(error=%e,"VI F2 preference not saved");}tracing::info!(multiplier=n,"VI F2 frame generation requested");},Err(e)=>tracing::warn!(error=%e,"VI F2 unavailable")}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Values {
    mouse: u32,
    aim: u32,
    fg: u32,
    hud: bool,
}
impl Values {
    fn current() -> Self {
        let (mouse,aim)=mouse::vi_sensitivity();
        Self {mouse,aim,fg:dlssfg::vi_requested_multiplier(),hud:perf::fps_line_visible()}
    }
}

struct Panel {
    applied: Values,
    pending: Values,
    row: usize,
    mouse_on: bool,
    fg_kind: Option<&'static str>,
    note: String,
    drag: Option<usize>,
}
impl Panel {
    fn new() -> Self {
        let values = Values::current();
        Self {
            applied: values, pending: values, row: 0,
            mouse_on: !std::env::var_os("LARP_VI_DISABLE_KEYBOARD").is_some_and(|v|v=="1") && mouse::mnk_enabled(),
            fg_kind: fg_kind(),
            note: "Choose settings, then Apply. No game restart.".into(),
            drag: None,
        }
    }
    fn editable(&self, row: usize) -> bool {
        match row {
            0 | 1 => self.mouse_on,
            2 => self.fg_kind.is_some(),
            3 => true,
            _ => false,
        }
    }
    fn fg_values(&self) -> &'static [u32] {fg_values()}
    fn step(&mut self, step: i32) {
        if !self.editable(self.row) { return; }
        match self.row {
            0 => self.pending.mouse = (self.pending.mouse as i32 + step * 5).clamp(25, 650) as u32,
            1 => self.pending.aim = (self.pending.aim as i32 + step * 5).clamp(10, 200) as u32,
            2 => {
                let v = self.fg_values();
                let i = v.iter().position(|&n| n == self.pending.fg).unwrap_or(0) as i32;
                self.pending.fg = v[(i + step).rem_euclid(v.len() as i32) as usize];
            }
            3 => self.pending.hud = !self.pending.hud,
            _ => {}
        }
        self.note = "Unsaved changes. Apply to use now.".into();
    }
    fn point(&mut self, row: usize, x: i32) {
        if !self.editable(row) { return; }
        self.row = row;
        match row {
            0 => self.pending.mouse = slider_value(x, 25, 650),
            1 => self.pending.aim = slider_value(x, 10, 200),
            2 | 3 => self.step(1),
            _ => {}
        }
        self.note = "Unsaved changes. Apply to use now.".into();
    }
    fn apply(&mut self) {
        if self.pending == self.applied {
            self.note = "Already applied.".into();
            return;
        }
        if self.pending.fg != self.applied.fg && fg_kind() != self.fg_kind {
            self.note = "Frame generation backend changed. Reopen this panel.".into();
            return;
        }
        if self.pending.fg!=self.applied.fg && self.pending.fg>0 && (!fg_values().contains(&self.pending.fg)){self.note="Frame generation unavailable with the current upscaler.".into();return;}
        let mut updates = Vec::new();
        if self.mouse_on && self.pending.mouse != self.applied.mouse {
            updates.push(("VI_MOUSE_PERCENT", self.pending.mouse.to_string()));
        }
        if self.mouse_on && self.pending.aim != self.applied.aim {
            updates.push(("VI_AIM_PERCENT", self.pending.aim.to_string()));
        }
        if self.pending.hud != self.applied.hud {
            updates.push(("VI_FPS_HUD", if self.pending.hud {"1"} else {"0"}.to_owned()));
        }
        if self.pending.fg != self.applied.fg {
            updates.push(("VI_FRAMEGEN", self.pending.fg.to_string()));
            if !fg_values().contains(&self.pending.fg){self.note="Frame generation unavailable.".into();return;}
        }
        if let Err(e) = save_values(&updates) {
            tracing::warn!(error = %e, "live settings could not be saved");
            self.note = "Could not save settings. Nothing applied.".into();
            return;
        }
        if self.mouse_on {
            if let Err(e)=mouse::vi_set_sensitivity(self.pending.mouse,self.pending.aim){self.note=format!("Mouse settings: {e}");return;}
        }
        if self.pending.fg != self.applied.fg {
            if let Err(e)=crate::settings::vi_set_multiplier(self.pending.fg){self.note=format!("FG not applied: {e}");return;}
            if self.pending.fg>0{LAST_FG.store(self.pending.fg-1,Ordering::Relaxed);}
        }
        perf::set_fps_line(self.pending.hud);
        self.applied = self.pending;
        self.note = "Applied and saved. Changes are active now.".into();
        tracing::info!(mouse = self.pending.mouse, aim = self.pending.aim, fg = self.pending.fg,
            hud = self.pending.hud, "live settings applied");
    }
}
fn slider_value(x: i32, min: u32, max: u32) -> u32 {
    let fraction = (x - TRACK_X).clamp(0, TRACK_W) as u32;
    min + ((max - min) * fraction + TRACK_W as u32 / 2) / TRACK_W as u32
}

fn merge_settings(old: &str, updates: &[(&str, String)]) -> String {
    let mut text = String::new();
    for line in old.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        if !updates.iter().any(|(k, _)| Some(*k) == key) {
            text.push_str(line);
            text.push_str("\r\n");
        }
    }
    for (key, value) in updates {
        text.push_str(&format!("{key}={value}\r\n"));
    }
    text
}

fn save_values(updates: &[(&str, String)]) -> std::io::Result<()> {
    use std::io::ErrorKind;
    if updates.is_empty() { return Ok(()); }
    let _writer=SETTINGS_WRITER.lock().unwrap_or_else(|e|e.into_inner());
    let path = settings_file().ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "settings path"))?;
    let old = match std::fs::read_to_string(&path) {
        Ok(v) => v,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let pending = path.with_extension(format!("vi-live-{}.tmp", std::process::id()));
    std::fs::write(&pending, merge_settings(old.trim_start_matches('\u{feff}'), updates))?;
    let result = std::fs::rename(&pending, &path);
    if result.is_err() { let _ = std::fs::remove_file(pending); }
    result
}

thread_local! {
    static STATE: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static OWNER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static RESTORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Only the game's foreground window can open the panel. The UI thread owns
/// the popup and all GDI objects; a closed popup costs no rendering work.
fn toggle(owner: HWND) {
    if ACTIVE.load(Ordering::Acquire) {
        let hwnd = WINDOW.load(Ordering::Acquire) as HWND;
        // SAFETY: posting an ordinary close message, never calling a foreign procedure.
        if !hwnd.is_null() { unsafe { wm::PostMessageW(hwnd, wm::WM_CLOSE, 0, 0); } }
        return;
    }
    if owner.is_null() || ACTIVE.swap(true, Ordering::AcqRel) { return; }
    SWALLOW.store(true,Ordering::Relaxed);
    let owner = owner as usize;
    if std::thread::Builder::new().name("VI live settings".into()).spawn(move || {
        run(owner as HWND);
        WINDOW.store(0, Ordering::Release);

        ACTIVE.store(false, Ordering::Release);
        tracing::info!("live settings closed");
    }).is_err() {

        ACTIVE.store(false, Ordering::Release);
    }
}

fn run(owner: HWND) {
    // SAFETY: this new thread owns the UI window, handles, and message loop.
    unsafe {
        let mut pid = 0;
        if wm::GetWindowThreadProcessId(owner, &mut pid) == 0 || pid != std::process::id() { return; }
        let instance = GetModuleHandleW(std::ptr::null());
        static CLASS: OnceLock<bool> = OnceLock::new();
        if !*CLASS.get_or_init(|| {
            let class = wm::WNDCLASSW {
                style: wm::CS_HREDRAW | wm::CS_VREDRAW,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: wm::LoadCursorW(null_mut(), wm::IDC_ARROW),
                lpszClassName: PANEL_CLASS,
                ..std::mem::zeroed()
            };
            wm::RegisterClassW(&class) != 0
        }) { tracing::warn!("live settings class registration failed"); return; }
        STATE.with(|s| *s.borrow_mut() = Some(Panel::new()));
        OWNER.with(|s| s.set(owner as usize));
        let mut rect = RECT::default();
        if wm::GetWindowRect(owner, &mut rect) == 0 { return; }
        let x = rect.left + ((rect.right - rect.left - W) / 2).max(0);
        let y = rect.top + ((rect.bottom - rect.top - H) / 2).max(0);
        let hwnd = wm::CreateWindowExW(wm::WS_EX_TOOLWINDOW, PANEL_CLASS, w!("VI - Live settings"),
            wm::WS_POPUP | wm::WS_BORDER, x, y, W, H, owner, null_mut(), instance, std::ptr::null());
        if hwnd.is_null() { tracing::warn!("live settings window creation failed"); return; }
        WINDOW.store(hwnd as usize, Ordering::Release);
        wm::ShowWindow(hwnd, wm::SW_SHOW);
        wm::SetForegroundWindow(hwnd);
        wm::SetTimer(hwnd, 1, 500, None);
        tracing::info!(window = hwnd as usize, "live settings opened");
        let mut msg: wm::MSG = std::mem::zeroed();
        while wm::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            wm::TranslateMessage(&msg);
            wm::DispatchMessageW(&msg);
        }
        if wm::IsWindow(hwnd) != 0 { wm::DestroyWindow(hwnd); }

        if RESTORE.with(|r| r.get()) && wm::IsWindow(owner) != 0 {
            wm::SetForegroundWindow(owner);
        }
        STATE.with(|s| *s.borrow_mut() = None);
    }
}

fn fill(dc: gdi::HDC, x: i32, y: i32, width: i32, height: i32, colour: u32) {
    // SAFETY: DC is valid in WM_PAINT; temporary brush is freed after use.
    unsafe {
        let brush = gdi::CreateSolidBrush(colour);
        if !brush.is_null() {
            gdi::FillRect(dc, &RECT { left: x, top: y, right: x + width, bottom: y + height }, brush);
            gdi::DeleteObject(brush);
        }
    }
}
fn text(dc: gdi::HDC, x: i32, y: i32, value: &str, size: i32, bold: bool, colour: u32) {
    let wide: Vec<u16> = value.encode_utf16().collect();
    // SAFETY: live DC and UTF-16 buffer; restore the selected font before freeing it.
    unsafe {
        let font = gdi::CreateFontW(-size, 0, 0, 0, if bold { 650 } else { 400 }, 0, 0, 0,
            1, 0, 0, 5, 0, w!("Segoe UI"));
        let previous = if font.is_null() { null_mut() } else { gdi::SelectObject(dc, font) };
        gdi::SetBkMode(dc, 1);
        gdi::SetTextColor(dc, colour);
        gdi::TextOutW(dc, x, y, wide.as_ptr(), wide.len() as i32);
        if !previous.is_null() {
            gdi::SelectObject(dc, previous);
            gdi::DeleteObject(font);
        }
    }
}

fn draw(dc: gdi::HDC, p: &Panel) {
    fill(dc, 0, 0, W, H, BG);
    fill(dc, 0, 0, W, 4, ACCENT);
    text(dc, 23, 16, "VI / Settings", 27, true, TEXT);
    text(dc, 24, 50, "LIVE CONTROLS  /  DX12", 13, true, MUTED);
    fill(dc, 516, 16, 32, 32, SURFACE);
    text(dc, 525, 21, "X", 17, true, MUTED);
    fill(dc, 20, 78, 526, 31, SURFACE);
    let (fps,fg_display)=perf::fps_rates();
    let displayed=if fg_display>0.{fg_display}else{fps};
    text(dc, 30, 83, &format!("Render  {fps:.1} FPS    |    Display  {displayed:.1} FPS"), 15, true, ACCENT);
    for row in 0..4 {
        let y = FIRST_Y + row as i32 * ROW_H;
        fill(dc, 20, y, 526, 50, if p.row == row { BORDER } else { SURFACE });
        if p.row == row { fill(dc, 20, y, 3, 50, ACCENT); }
        let active = p.editable(row);
        let colour = if active { TEXT } else { DIM };
        let (title, help) = match row {
            0 => ("Mouse sensitivity", "Camera movement"),
            1 => ("Aim sensitivity", "Precision while aiming"),
            2 => ("Frame generation", p.fg_kind.unwrap_or("Set backend in VI-Settings")),
            _ => ("FPS counter", "Display performance overlay"),
        };
        text(dc, 33, y + 6, title, 18, true, colour);
        text(dc, 33, y + 29, help, 12, false, MUTED);
        if row < 2 {
            let (val, min, max) = if row == 0 {(p.pending.mouse,25,650)} else {(p.pending.aim,10,200)};
            let offset = ((val - min) * TRACK_W as u32 / (max - min)) as i32;
            fill(dc, TRACK_X, y + 23, TRACK_W, 5, BG);
            fill(dc, TRACK_X, y + 23, offset, 5, if active {ACCENT} else {DIM});
            fill(dc, TRACK_X + offset - 5, y + 18, 10, 15, if active {TEXT} else {DIM});
            text(dc, 489, y + 15, &format!("{val}%"), 15, true, colour);
        } else {
            let value = if row == 2 { if p.pending.fg == 0 {"Off".to_owned()} else {format!("{}x", p.pending.fg)} }
                else if p.pending.hud {"On".to_owned()} else {"Off".to_owned()};
            fill(dc, 375, y + 10, 150, 30, if active {BG} else {SURFACE});
            text(dc, 386, y + 15, "<", 16, true, colour);
            text(dc, 425, y + 15, &value, 16, true, if active {ACCENT} else {DIM});
            text(dc, 503, y + 15, ">", 16, true, colour);
        }
    }
    text(dc, 24, 338, &p.note, 12, false, MUTED);
    fill(dc, 337, APPLY_Y, 98, 36, SURFACE);
    text(dc, 357, APPLY_Y + 7, "Close", 17, true, TEXT);
    fill(dc, 445, APPLY_Y, 101, 36, ACCENT);
    text(dc, 469, APPLY_Y + 7, "Apply", 17, true, DARK);
    text(dc, 24, 372, "TAB / arrows   Enter apply   Esc close", 12, false, MUTED);
}

fn coord(lparam: LPARAM) -> (i32, i32) {
    (lparam as u16 as i16 as i32, (lparam >> 16) as u16 as i16 as i32)
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: all window/GDI calls are for the panel on its own UI thread.
    unsafe {
        match msg {
            wm::WM_PAINT => {
                let mut paint: gdi::PAINTSTRUCT = std::mem::zeroed();
                let dc = gdi::BeginPaint(hwnd, &mut paint);
                if !dc.is_null() {
                    let memory = gdi::CreateCompatibleDC(dc);
                    let bitmap = if memory.is_null() { null_mut() } else { gdi::CreateCompatibleBitmap(dc, W, H) };
                    let prior = if bitmap.is_null() { null_mut() } else { gdi::SelectObject(memory, bitmap) };
                    let target = if prior.is_null() { dc } else { memory };
                    STATE.with(|s| if let Some(p) = s.borrow().as_ref() { draw(target, p); });
                    if !prior.is_null() {
                        gdi::BitBlt(dc,0,0,W,H,memory,0,0,gdi::SRCCOPY);
                        gdi::SelectObject(memory, prior);
                    }
                    if !bitmap.is_null() { gdi::DeleteObject(bitmap); }
                    if !memory.is_null() { gdi::DeleteDC(memory); }
                    gdi::EndPaint(hwnd, &paint);
                }
                return 0;
            }
            wm::WM_ERASEBKGND => return 1,
            wm::WM_TIMER => {
                let owner = OWNER.with(|o| o.get()) as HWND;
                if wm::IsWindow(owner) == 0 { wm::DestroyWindow(hwnd); }
                else { gdi::InvalidateRect(hwnd, std::ptr::null(), 0); }
                return 0;
            }
            wm::WM_KEYDOWN => {
                let key = wparam as u16;
                if key == kb::VK_ESCAPE || key == kb::VK_F1 { wm::PostMessageW(hwnd, wm::WM_CLOSE, 0, 0); return 0; }
                STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    let Some(p) = state.as_mut() else { return };
                    match key {
                        kb::VK_UP => p.row = (p.row + 3) % 4,
                        kb::VK_DOWN | kb::VK_TAB => p.row = (p.row + 1) % 4,
                        kb::VK_LEFT => p.step(-1),
                        kb::VK_RIGHT | kb::VK_SPACE => p.step(1),
                        kb::VK_RETURN => p.apply(),
                        _ => {}
                    }
                });
                gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            wm::WM_LBUTTONDOWN => {
                let (x,y) = coord(lparam);
                if (516..548).contains(&x) && (16..48).contains(&y) ||
                    (337..435).contains(&x) && (APPLY_Y..APPLY_Y+36).contains(&y) {
                    wm::PostMessageW(hwnd, wm::WM_CLOSE,0,0); return 0;
                }
                STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    let Some(p) = state.as_mut() else { return };
                    if (445..546).contains(&x) && (APPLY_Y..APPLY_Y+36).contains(&y) { p.apply(); }
                    else if (20..546).contains(&x) && (FIRST_Y..FIRST_Y+4*ROW_H).contains(&y) {
                        let row = ((y-FIRST_Y)/ROW_H) as usize;
                        p.row = row;
                        if row < 2 && x >= TRACK_X - 10 && x <= TRACK_X + TRACK_W + 10 && p.editable(row) {
                            p.point(row,x); p.drag=Some(row); kb::SetCapture(hwnd);
                        } else if row >= 2 && x >= 375 {
                            p.step(if x < 410 {-1} else {1});
                        }
                    }
                });
                gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            wm::WM_MOUSEMOVE => {
                let (x,_) = coord(lparam);
                let changed = STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    if let Some(p) = state.as_mut() {
                        if let Some(row) = p.drag { p.point(row,x); return true; }
                    }
                    false
                });
                if changed { gdi::InvalidateRect(hwnd, std::ptr::null(), 0); }
                return 0;
            }
            wm::WM_LBUTTONUP | wm::WM_CAPTURECHANGED => {
                let dragged = STATE.with(|s| s.borrow_mut().as_mut().and_then(|p| p.drag.take()).is_some());
                if dragged && msg == wm::WM_LBUTTONUP { kb::ReleaseCapture(); }
                return 0;
            }
            wm::WM_CLOSE => {
                RESTORE.with(|r| r.set(wm::GetForegroundWindow() == hwnd));
                wm::DestroyWindow(hwnd); return 0;
            }
            wm::WM_DESTROY => {
                wm::KillTimer(hwnd, 1);
                wm::PostQuitMessage(0); return 0;
            }
            _ => {}
        }
        wm::DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sliders_clamp_to_launcher_ranges() {
        assert_eq!(slider_value(-100,25,650),25);
        assert_eq!(slider_value(TRACK_X+TRACK_W,25,650),650);
        assert_eq!(slider_value(TRACK_X+TRACK_W/2,10,200),105);
    }
    #[test]
    fn live_panel_save_preserves_unrelated_settings() {
        let old="# existing\r\nVICTORY_CARD_BUFFERS_MIN_KB=64\r\nVI_MOUSE_PERCENT=100\r\nVI_FRAMEGEN=2\r\n";
        let result=merge_settings(old,&[("VI_MOUSE_PERCENT","250".into())]);
        assert!(result.contains("VICTORY_CARD_BUFFERS_MIN_KB=64"));
        assert!(result.contains("VI_FRAMEGEN=2"));
        assert!(result.contains("VI_MOUSE_PERCENT=250"));
        assert!(!result.contains("VI_MOUSE_PERCENT=100"));
    }
}
