//! Full Mouse & Keyboard support for `larp` (`LARP_CONTROLS=auto|mnk|pad`).
//!
//! - Raw Input (`WM_INPUT`) mouse look mapped smoothly to the right analog stick
//! - Mouse buttons: LMB = Right Trigger (Shoot/Gas), RMB = Left Trigger (Aim/Brake),
//!   MMB = Right Stick Click, XButton1 = LB, XButton2 = RB
//! - Scroll wheel (`WM_MOUSEWHEEL`) for weapon/radio cycling (`LARP_WHEEL_SENS`, `LARP_WHEEL_SCROLL_INVERT`)
//! - Natural PC GTA keybinds + customizable `controls.ini` beside `larp`
//! - Auto cursor capture on window click (when in `mnk` mode or no controller used),
//!   auto release on focus loss, `F10` menu open, or `Alt+Tab`

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK,
    UP, VIEW, X, Y, KeyState,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ControlsMode {
    Auto,
    Mnk,
    Pad,
}

pub fn controls_mode() -> ControlsMode {
    static MODE: OnceLock<ControlsMode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let v = std::env::var("LARP_CONTROLS")
            .or_else(|_| std::env::var("DARNER_CONTROLS"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match v.as_str() {
            "mnk" | "kbm" | "kb" | "mouse" | "keyboard" => ControlsMode::Mnk,
            "pad" | "controller" | "gamepad" => ControlsMode::Pad,
            _ => ControlsMode::Auto,
        }
    })
}

pub fn mnk_enabled() -> bool {
    controls_mode() != ControlsMode::Pad
}

/// Keep the two axes and their acquisition time in one snapshot. A stalled
/// consumer must not replay seconds of old camera movement on recovery.
const RAW_MAX_AGE: Duration = Duration::from_millis(40);
#[derive(Default)]
struct RawMotion { dx:i32, dy:i32, first:Option<Instant>, last:Option<Instant> }
impl RawMotion {
    fn push(&mut self,dx:i32,dy:i32,at:Instant) {
        if dx==0&&dy==0{return}
        if self.first.is_none_or(|t|at.saturating_duration_since(t)>RAW_MAX_AGE) {
            *self=Self::default();self.first=Some(at);
        }
        self.dx=self.dx.saturating_add(dx);self.dy=self.dy.saturating_add(dy);self.last=Some(at);
    }
    fn take(&mut self,at:Instant)->(f32,f32) {
        let v=if self.last.is_some_and(|t|at.saturating_duration_since(t)<=RAW_MAX_AGE) {
            (self.dx as f32,self.dy as f32)
        }else{(0.,0.)};
        *self=Self::default();v
    }
}
static RAW_MOTION:Mutex<RawMotion>=Mutex::new(RawMotion{dx:0,dy:0,first:None,last:None});
#[path="weapon_wheel.rs"]
mod weapon_wheel;
const WHEEL_PAIR_MS:u64=24;
#[derive(Clone,Copy,PartialEq,Eq)]
enum WheelSource{Raw,Legacy}
#[derive(Clone,Copy)]
struct WheelEvent{source:WheelSource,delta:i32,at:Instant}
struct WheelInput{
    state:weapon_wheel::WeaponWheel,
    total:i64,
    unmatched:std::collections::VecDeque<WheelEvent>,
}
impl Default for WheelInput{
    fn default()->Self{
        let mut state=weapon_wheel::WeaponWheel::default();
        let _=state.pad(Some(0),0,false,0);
        Self{state,total:0,unmatched:Default::default()}
    }
}
impl WheelInput{
    fn push(&mut self,source:WheelSource,delta:i32,now:Instant,invert:bool){
        if delta==0{return}
        self.unmatched.retain(|e|now.saturating_duration_since(e.at)<=Duration::from_millis(WHEEL_PAIR_MS));
        if let Some(i)=self.unmatched.iter().position(|e|e.source!=source&&e.delta==delta){
            self.unmatched.remove(i);return
        }
        if self.unmatched.len()>=32{self.unmatched.pop_front();}
        self.unmatched.push_back(WheelEvent{source,delta,at:now});
        self.total=self.total.saturating_add(i64::from(if invert{-delta}else{delta}));
    }
}
static WHEEL:Mutex<Option<WheelInput>>=Mutex::new(None);
static WHEEL_OPEN:AtomicBool=AtomicBool::new(false);
fn push_wheel(source:WheelSource,delta:i32){
    let mut w=WHEEL.lock().unwrap_or_else(|e|e.into_inner());
    w.get_or_insert_with(WheelInput::default).push(source,delta,Instant::now(),WHEEL_INVERT.load(Ordering::Relaxed));
}
fn wheel_update(mb:u32,keys:&[KeyState])->(u32,Option<PadState>){
    let mut guard=WHEEL.lock().unwrap_or_else(|e|e.into_inner());
    let Some(w)=guard.as_mut()else{return(mb,None)};
    static CLOCK:OnceLock<Instant>=OnceLock::new();
    let now=CLOCK.get_or_init(Instant::now).elapsed().as_micros().min(u128::from(u64::MAX))as u64;
    let cancel=key_held(keys,0x1b)||key_held(keys,0x09)||!INPUT_ALLOWED.load(Ordering::Acquire);
    let allowed=CAPTURED.load(Ordering::Relaxed)&&!larp_gpu::vi_window::cursor_released()&&
        !(controls_mode()==ControlsMode::Auto&&super::HOST_PAD_USED.load(Ordering::Relaxed));
    let before=w.state.is_open();
    let result=w.state.pad(allowed.then_some(w.total),mb,cancel,now);
    let open=w.state.is_open();WHEEL_OPEN.store(open,Ordering::Release);
    if before!=open{
        crate::mousehook::clear_motion();
        tracing::info!(open,"VI mouse weapon wheel changed");
    }
    (mb&!w.state.captured_buttons(),result)
}
fn apply_wheel(p:&mut PadState,wheel:Option<PadState>){
    if let Some(w)=wheel{
        p.buttons|=w.buttons;
        p.right_x=w.right_x;p.right_y=w.right_y;
        p.left_trigger=0.;p.right_trigger=0.;
    }
}
static MOUSE_BUTTONS: AtomicU32 = AtomicU32::new(0);
static CAPTURED: AtomicBool = AtomicBool::new(false);
static INPUT_ALLOWED:AtomicBool=AtomicBool::new(true);
pub(super) fn allow_input(on:bool){INPUT_ALLOWED.store(on,Ordering::Release);}
static REGISTERED_WINDOW: AtomicUsize = AtomicUsize::new(0);
static SENS_BITS: AtomicU32 = AtomicU32::new(0);
static INVERT_Y: AtomicBool = AtomicBool::new(false);
static WHEEL_INVERT: AtomicBool = AtomicBool::new(false);
static VEHICLE_AUTO_CENTER: AtomicBool = AtomicBool::new(true);

const MB_LEFT: u32 = 1 << 0;
const MB_RIGHT: u32 = 1 << 1;
const MB_MIDDLE: u32 = 1 << 2;
const MB_X1: u32 = 1 << 3;
const MB_X2: u32 = 1 << 4;

struct Bindings {
    // Map of virtual key code -> button bit
    buttons: Vec<(u8, u32)>,
    left_trigger_vk: u8,
    right_trigger_vk: u8,
    move_up: u8,
    move_down: u8,
    move_left: u8,
    move_right: u8,
}

fn parse_vk(name: &str) -> Option<u8> {
    let s = name.trim().to_ascii_uppercase();
    if s.len() == 1 {
        let b = s.as_bytes()[0];
        if b.is_ascii_alphanumeric() {
            return Some(b);
        }
    }
    if let Some(hex) = s.strip_prefix("0X") {
        if let Ok(v) = u8::from_str_radix(hex, 16) {
            return Some(v);
        }
    }
    match s.as_str() {
        "SPACE" | "SPACEBAR" => Some(0x20),
        "SHIFT" => Some(0x10),
        "LSHIFT" | "LEFT_SHIFT" | "LEFTSHIFT" => Some(0xA0),
        "RSHIFT" | "RIGHT_SHIFT" | "RIGHTSHIFT" => Some(0xA1),
        "CTRL" | "CONTROL" => Some(0x11),
        "LCTRL" | "LCONTROL" | "LEFT_CTRL" | "LEFTCTRL" => Some(0xA2),
        "RCTRL" | "RCONTROL" | "RIGHT_CTRL" | "RIGHTCTRL" => Some(0xA3),
        "ALT" | "MENU" => Some(0x12),
        "LALT" | "LMENU" | "LEFT_ALT" | "LEFTALT" => Some(0xA4),
        "RALT" | "RMENU" | "RIGHT_ALT" | "RIGHTALT" => Some(0xA5),
        "TAB" => Some(0x09),
        "ENTER" | "RETURN" => Some(0x0D),
        "ESC" | "ESCAPE" => Some(0x1B),
        "BACKSPACE" | "BACK" => Some(0x08),
        "UP" | "ARROW_UP" => Some(0x26),
        "DOWN" | "ARROW_DOWN" => Some(0x28),
        "LEFT" | "ARROW_LEFT" => Some(0x25),
        "RIGHT" | "ARROW_RIGHT" => Some(0x27),
        "CAPSLOCK" | "CAPS" => Some(0x14),
        "INSERT" | "INS" => Some(0x2D),
        "DELETE" | "DEL" => Some(0x2E),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" | "PGUP" => Some(0x21),
        "PAGEDOWN" | "PGDN" => Some(0x22),
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        "NUM0" | "NUMPAD0" => Some(0x60),
        "NUM1" | "NUMPAD1" => Some(0x61),
        "NUM2" | "NUMPAD2" => Some(0x62),
        "NUM3" | "NUMPAD3" => Some(0x63),
        "NUM4" | "NUMPAD4" => Some(0x64),
        "NUM5" | "NUMPAD5" => Some(0x65),
        "NUM6" | "NUMPAD6" => Some(0x66),
        "NUM7" | "NUMPAD7" => Some(0x67),
        "NUM8" | "NUMPAD8" => Some(0x68),
        "NUM9" | "NUMPAD9" => Some(0x69),
        "MINUS" | "-" => Some(0xBD),
        "EQUALS" | "PLUS" | "=" => Some(0xBB),
        "COMMA" | "," => Some(0xBC),
        "PERIOD" | "DOT" | "." => Some(0xBE),
        "SLASH" | "/" => Some(0xBF),
        "SEMICOLON" | ";" => Some(0xBA),
        "LBRACKET" | "[" => Some(0xDB),
        "RBRACKET" | "]" => Some(0xDD),
        "BACKSLASH" | "\\" => Some(0xDC),
        "GRAVE" | "TILDE" | "`" => Some(0xC0),
        "QUOTE" | "'" => Some(0xDE),
        _ => None,
    }
}

fn parse_ini_text(text: &str) -> HashMap<String, String> {
    let mut custom = HashMap::new();
    for line in text.trim_start_matches('\u{FEFF}').lines() {
        let t = line.split([';', '#']).next().unwrap_or("").trim();
        if t.is_empty() || t.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            let key = k.trim().trim_start_matches('\u{FEFF}').to_ascii_lowercase();
            let val = v.trim().to_owned();
            if !key.is_empty() && !val.is_empty() {
                custom.insert(key, val);
            }
        }
    }
    custom
}

fn key_held(keys: &[KeyState], vk: u8) -> bool {
    // `gameinput::host::keys()` intentionally omits generic VK_SHIFT/CONTROL/MENU
    // (0x10..=0x12) and reports left/right virtual keys (0xA0..=0xA5) instead.
    match vk {
        0x10 => keys.iter().any(|k| matches!(k.virtual_key, 0x10 | 0xA0 | 0xA1)),
        0x11 => keys.iter().any(|k| matches!(k.virtual_key, 0x11 | 0xA2 | 0xA3)),
        0x12 => keys.iter().any(|k| matches!(k.virtual_key, 0x12 | 0xA4 | 0xA5)),
        _ => keys.iter().any(|k| k.virtual_key == vk),
    }
}

fn load_config() -> &'static Bindings {
    static CONFIG: OnceLock<Bindings> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let mut sens = std::env::var("LARP_MOUSE_SENS")
            .or_else(|_| std::env::var("DARNER_MOUSE_SENS"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.05)
            .unwrap_or(1.0);
        let mut invert_y = std::env::var("LARP_MOUSE_INVERT_Y")
            .or_else(|_| std::env::var("DARNER_MOUSE_INVERT_Y"))
            .is_ok_and(|v| v.trim() == "1");
        let mut wheel_inv = std::env::var("LARP_WHEEL_SCROLL_INVERT")
            .or_else(|_| std::env::var("DARNER_WHEEL_SCROLL_INVERT"))
            .is_ok_and(|v| v.trim() == "1");
        let mut auto_center = std::env::var("LARP_VEHICLE_AUTO_CENTER")
            .or_else(|_| std::env::var("DARNER_VEHICLE_AUTO_CENTER"))
            .map_or(true, |v| v.trim() != "0");

        let mut custom: HashMap<String, String> = HashMap::new();
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(explicit) = std::env::var("LARP_CONTROLS_INI") {
            let trimmed = explicit.trim();
            if !trimmed.is_empty() {
                candidates.push(std::path::PathBuf::from(trimmed));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(root) = exe.parent().and_then(|p| p.parent()) {
                candidates.push(root.join("controls.ini"));
                candidates.push(root.join("data").join("7952987A").join("controls.ini"));
            }
            if let Some(bin) = exe.parent() {
                candidates.push(bin.join("controls.ini"));
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("controls.ini"));
        }
        for path in candidates {
            if let Ok(text) = std::fs::read_to_string(&path) {
                custom = parse_ini_text(&text);
                tracing::info!(
                    path = %path.display(),
                    entries = custom.len(),
                    "loaded custom controls.ini"
                );
                break;
            }
        }

        if let Some(v) = custom
            .get("sensitivity")
            .or_else(|| custom.get("mouse_sensitivity"))
            .and_then(|s| s.parse::<f32>().ok())
        {
            if v.is_finite() && v >= 0.01 {
                sens = v;
            }
        }
        if let Some(v) = custom.get("invert_y") {
            invert_y = v == "1" || v.eq_ignore_ascii_case("true");
        }
        if let Some(v) = custom.get("wheel_invert") {
            wheel_inv = v == "1" || v.eq_ignore_ascii_case("true");
        }
        if let Some(v) = custom.get("vehicle_auto_center") {
            auto_center = !(v == "0" || v.eq_ignore_ascii_case("false"));
        }

        SENS_BITS.store(sens.to_bits(), Ordering::Relaxed);
        INVERT_Y.store(invert_y, Ordering::Relaxed);
        WHEEL_INVERT.store(wheel_inv, Ordering::Relaxed);
        VEHICLE_AUTO_CENTER.store(auto_center, Ordering::Relaxed);

        let key_for = |names: &[&str], default: u8| -> Vec<u8> {
            for &name in names {
                if let Some(raw) = custom.get(name) {
                    let parsed: Vec<u8> = raw
                        .split(',')
                        .filter_map(|part| parse_vk(part.trim()))
                        .collect();
                    if !parsed.is_empty() {
                        return parsed;
                    }
                }
            }
            vec![default]
        };

        // Supports both larp controls.ini names (sprint, jump, enter_vehicle, ...)
        // and Darner bindings.ini names (A, X, Y, B, LB, RB, LS, RS, Menu, View, DpadUp, MoveUp, ...),
        // including comma-separated multi-key binds (e.g. `A = Shift, Enter`).
        let mut buttons: Vec<(u8, u32)> = Vec::new();
        let mut push_bind = |names: &[&str], default: u8, bit: u32| {
            for vk in key_for(names, default) {
                buttons.push((vk, bit));
            }
        };
        push_bind(&["menu", "start"], 0x1B, MENU);
        push_bind(&["pause"], b'P', MENU);
        push_bind(&["view", "back", "select"], b'V', VIEW);
        push_bind(&["map"], b'M', MENU);
        push_bind(&["a", "sprint"], 0x10, A);
        push_bind(&["confirm"], 0x0D, A);
        push_bind(&["x", "jump"], 0x20, X);
        push_bind(&["b", "reload"], b'R', B);
        push_bind(&["cancel"], 0x08, B);
        push_bind(&["y", "enter_vehicle"], b'F', Y);
        push_bind(&["interact"], b'E', RIGHT);
        push_bind(&["lb", "weapon_wheel"], 0x09, LEFT_SHOULDER);
        push_bind(&["rb", "cover"], b'Q', RIGHT_SHOULDER);
        push_bind(&["ls", "crouch"], 0x11, LEFT_STICK);
        push_bind(&["rs", "look_behind"], b'C', RIGHT_STICK);
        push_bind(&["dpadup", "dpad_up"], 0x26, UP);
        push_bind(&["dpaddown", "dpad_down"], 0x28, DOWN);
        push_bind(&["dpadleft", "dpad_left"], 0x25, LEFT);
        push_bind(&["dpadright", "dpad_right"], 0x27, RIGHT);
        buttons.push((b'1', UP));
        buttons.push((b'2', DOWN));
        buttons.push((b'3', LEFT));
        buttons.push((b'4', RIGHT));

        let single_key = |names: &[&str], default: u8| -> u8 {
            key_for(names, default).into_iter().next().unwrap_or(default)
        };

        tracing::info!(
            sensitivity = sens,
            invert_y,
            wheel_invert = wheel_inv,
            binds = buttons.len(),
            "mouse & keyboard config ready"
        );

        Bindings {
            buttons,
            left_trigger_vk: single_key(&["lt", "aim_key"], b'Z'),
            right_trigger_vk: single_key(&["rt", "shoot_key"], b'X'),
            move_up: single_key(&["moveup", "move_up"], b'W'),
            move_down: single_key(&["movedown", "move_down"], b'S'),
            move_left: single_key(&["moveleft", "move_left"], b'A'),
            move_right: single_key(&["moveright", "move_right"], b'D'),
        }
    })
}

pub fn mouse_captured() -> bool {
    CAPTURED.load(Ordering::Relaxed)
}

#[cfg(windows)]
pub fn register_raw_mouse(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RegisterRawInputDevices};
    if !mnk_enabled() || hwnd.is_null() || REGISTERED_WINDOW.load(Ordering::Acquire)==hwnd as usize {
        return;
    }
    let _ = load_config();
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x01, // HID_USAGE_PAGE_GENERIC
        usUsage: 0x02,     // HID_USAGE_GENERIC_MOUSE
        dwFlags: 0,
        hwndTarget: hwnd,
    };
    let ok = unsafe { RegisterRawInputDevices(&rid, 1, size_of::<RAWINPUTDEVICE>() as u32) };
    if ok == 0 {
        tracing::warn!("mouse: RegisterRawInputDevices failed");
    } else {
        REGISTERED_WINDOW.store(hwnd as usize,Ordering::Release); tracing::info!("mouse: Raw Input registered for KB+M camera control");
    }
}

#[cfg(windows)]
pub fn set_capture(hwnd: windows_sys::Win32::Foundation::HWND, capture: bool) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ClipCursor, GetClientRect, SetCursor};
    if capture{register_raw_mouse(hwnd);} let prev = CAPTURED.swap(capture, Ordering::Relaxed);
    if prev == capture {
        return;
    }
    unsafe {
        if capture {
            let mut rc = RECT::default();
            if GetClientRect(hwnd, &mut rc) != 0 {
                let mut tl = windows_sys::Win32::Foundation::POINT { x: rc.left, y: rc.top };
                let mut br = windows_sys::Win32::Foundation::POINT { x: rc.right, y: rc.bottom };
                ClientToScreen(hwnd, &mut tl);
                ClientToScreen(hwnd, &mut br);
                let clip = RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y };
                ClipCursor(&clip);
            }
            if !larp_gpu::vi_window::cursor_released(){SetCursor(std::ptr::null_mut());}
            tracing::info!("mouse: captured for camera look");
        } else {
            ClipCursor(std::ptr::null());
            clear_pending();
            tracing::info!("mouse: released");
        }
    }
}

#[cfg(windows)]
fn english_input() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse as kb;
    if !std::env::var_os("LARP_VI_IME_ENGLISH").is_some_and(|v|v=="1") {
        return;
    }
    // SAFETY: enumerate loaded layouts; activate only on the window's thread.
    unsafe {
        static ENGLISH: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let layout = *ENGLISH.get_or_init(|| {
            let mut layouts = vec![std::ptr::null_mut(); kb::GetKeyboardLayoutList(0, std::ptr::null_mut()).max(0) as usize];
            let count = kb::GetKeyboardLayoutList(layouts.len() as i32, layouts.as_mut_ptr()).max(0) as usize;
            let found = layouts.iter().take(count).find(|&&h| h as usize & 0xffff_ffff == 0x0409_0409).copied();
            if found.is_none() { tracing::warn!("en-US keyboard layout unavailable; keeping current input language"); }
            found.unwrap_or(std::ptr::null_mut()) as usize
        });
        if layout != 0 { kb::ActivateKeyboardLayout(layout as kb::HKL, 0); }
    }
}

#[cfg(windows)]
pub fn handle_window_message(
    hwnd: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> bool {
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEMOUSE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    if message==wm::WM_ACTIVATE && wparam&0xffff!=0 {english_input();}
    if message==larp_gpu::vi_window::WM_VI_BRAND && controls_mode()==ControlsMode::Mnk && super::host::focused()&&!larp_gpu::vi_window::cursor_released(){set_capture(hwnd,true);}
    if message==larp_gpu::vi_window::WM_VI_CURSOR{
        if larp_gpu::vi_window::cursor_released(){set_capture(hwnd,false);}
        else if mnk_enabled()&&!super::HOST_PAD_USED.load(Ordering::Relaxed)&&super::host::focused(){set_capture(hwnd,true);}
        clear_pending();
        return false;
    }
    if message==wm::WM_KILLFOCUS || (message==wm::WM_ACTIVATE&&wparam&0xffff==0){
        set_capture(hwnd,false);
        clear_pending();
    }
    if larp_gpu::vi_window::cursor_released(){return false;}

    if !mnk_enabled() {
        return false;
    }
    if REGISTERED_WINDOW.load(Ordering::Acquire)==0 && (message==wm::WM_ACTIVATE && wparam&0xffff!=0 || message==wm::WM_LBUTTONDOWN) {
        register_raw_mouse(hwnd);
    }

    match message {
        wm::WM_KILLFOCUS => {
            set_capture(hwnd, false);
            false
        }
        wm::WM_ACTIVATE => {
            if (wparam & 0xFFFF) != 0 && controls_mode()==ControlsMode::Mnk && super::host::focused() { set_capture(hwnd,true); } else if (wparam & 0xFFFF) == 0 {
                set_capture(hwnd, false);
            }
            false
        }
        wm::WM_LBUTTONDOWN => {
            if !CAPTURED.load(Ordering::Relaxed)
                && (controls_mode() == ControlsMode::Mnk
                    || !super::HOST_PAD_USED.load(Ordering::Relaxed))
            {
                set_capture(hwnd, true);
                return true;
            }
            MOUSE_BUTTONS.fetch_or(MB_LEFT, Ordering::Relaxed);
            false
        }
        wm::WM_LBUTTONUP => {
            MOUSE_BUTTONS.fetch_and(!MB_LEFT, Ordering::Relaxed);
            false
        }
        wm::WM_RBUTTONDOWN => {
            MOUSE_BUTTONS.fetch_or(MB_RIGHT, Ordering::Relaxed);
            false
        }
        wm::WM_RBUTTONUP => {
            MOUSE_BUTTONS.fetch_and(!MB_RIGHT, Ordering::Relaxed);
            false
        }
        wm::WM_MBUTTONDOWN => {
            MOUSE_BUTTONS.fetch_or(MB_MIDDLE, Ordering::Relaxed);
            false
        }
        wm::WM_MBUTTONUP => {
            MOUSE_BUTTONS.fetch_and(!MB_MIDDLE, Ordering::Relaxed);
            false
        }
        wm::WM_XBUTTONDOWN => {
            let hi = (wparam >> 16) as u16;
            if hi == 1 {
                MOUSE_BUTTONS.fetch_or(MB_X1, Ordering::Relaxed);
            } else if hi == 2 {
                MOUSE_BUTTONS.fetch_or(MB_X2, Ordering::Relaxed);
            }
            false
        }
        wm::WM_XBUTTONUP => {
            let hi = (wparam >> 16) as u16;
            if hi == 1 {
                MOUSE_BUTTONS.fetch_and(!MB_X1, Ordering::Relaxed);
            } else if hi == 2 {
                MOUSE_BUTTONS.fetch_and(!MB_X2, Ordering::Relaxed);
            }
            false
        }
        wm::WM_MOUSEWHEEL => {
            if look_allowed(){
                push_wheel(WheelSource::Legacy,((wparam>>16)as u16)as i16 as i32);
            }
            false
        }
        wm::WM_INPUT => {
            if !CAPTURED.load(Ordering::Relaxed)||!INPUT_ALLOWED.load(Ordering::Acquire)||
                larp_gpu::vi_window::cursor_released()||
                (controls_mode()==ControlsMode::Auto&&super::HOST_PAD_USED.load(Ordering::Relaxed)){
                return false;
            }
            let mut raw = std::mem::MaybeUninit::<RAWINPUT>::zeroed();
            let mut size = size_of::<RAWINPUT>() as u32;
            let got = unsafe {
                GetRawInputData(
                    lparam as HRAWINPUT,
                    RID_INPUT,
                    raw.as_mut_ptr().cast(),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                )
            };
            if got != u32::MAX {
                let raw = unsafe { raw.assume_init() };
                if raw.header.dwType == RIM_TYPEMOUSE as u32 {
                    let m = unsafe { raw.data.mouse };
                    let buttons=unsafe{m.Anonymous.Anonymous};
                    // RI_MOUSE_WHEEL: signed vertical wheel delta in the button union.
                    if buttons.usButtonFlags&0x0400!=0 {
                        push_wheel(WheelSource::Raw,buttons.usButtonData as i16 as i32);
                    }
                    if (m.usFlags & 1) == 0 {
                        // Relative motion
                        RAW_MOTION.lock().unwrap_or_else(|e|e.into_inner()).push(m.lLastX,m.lLastY,Instant::now());
                        crate::mousehook::add_motion(m.lLastX,m.lLastY);

                    }
                }
            }
            false
        }
        _ => false,
    }
}

pub(super) fn clear_pending(){
    #[cfg(windows)] crate::mousehook::clear_motion();
    *RAW_MOTION.lock().unwrap_or_else(|e|e.into_inner())=RawMotion::default();

    *WHEEL.lock().unwrap_or_else(|e|e.into_inner())=None;
    WHEEL_OPEN.store(false,Ordering::Release);
    MOUSE_BUTTONS.store(0,Ordering::Relaxed);
    let mut f=LOOK_FILTER.lock().unwrap_or_else(|e|e.into_inner());
    f.vx=0.;f.vy=0.;f.last=None;f.last_motion=None;
}
fn take_mouse_delta()->(f32,f32){
    if !CAPTURED.load(Ordering::Relaxed)||!super::host::focused()||
       !INPUT_ALLOWED.load(Ordering::Acquire)||larp_gpu::vi_window::cursor_released()||
       (controls_mode()==ControlsMode::Auto&&super::HOST_PAD_USED.load(Ordering::Relaxed)){
        clear_pending();
        return(0.,0.);
    }
    RAW_MOTION.lock().unwrap_or_else(|e|e.into_inner()).take(Instant::now())
}
struct LookFilter {
    vx: f32,
    vy: f32,
    last: Option<Instant>,
    last_motion: Option<Instant>,
}

static LOOK_FILTER: Mutex<LookFilter> = Mutex::new(LookFilter {
    vx: 0.0,
    vy: 0.0,
    last: None,
    last_motion: None,
});

/// Converts raw mouse counts into a responsive right-stick vector using Darner's
/// velocity-filtered radial deadzone-clear curve (`0.24 + 0.76 * len.min(1.0)`).
/// Clearing the game's ~0.24 right-stick deadzone radially preserves exact aim
/// direction while keeping slow and fast mouse sweeps responsive (Issues #11, #30).
fn smooth_mouse_stick(dx: f32, dy: f32, sens: f32, invert_y: bool) -> (f32, f32) {
    let mut f=LOOK_FILTER.lock().unwrap_or_else(|e|e.into_inner());
    f.update(dx,dy,sens,invert_y,Instant::now())
}
impl LookFilter {
fn update(&mut self,dx:f32,dy:f32,sens:f32,invert_y:bool,now:Instant)->(f32,f32) {
    let elapsed=self.last.replace(now).map(|t|now.saturating_duration_since(t).as_secs_f32()).unwrap_or(0.004);
    let interrupted=elapsed>0.100;
    if interrupted {
        // Discard the old filter, NOT the fresh packet. RawMotion has
        // independently removed stale accumulated input.
        self.vx=0.;self.vy=0.;self.last_motion=None;
    }
    let dt=if interrupted{0.008}else{elapsed.clamp(0.001,0.050)};
    if dx==0.0&&dy==0.0{
        // A 250+ Hz poll may occur between real mouse reports. Bridge only
        // a short sampling gap, then return exactly neutral (no drift).
        if self.last_motion.is_none_or(|t|now.saturating_duration_since(t)>=Duration::from_millis(8)){
            self.vx=0.;self.vy=0.;self.last_motion=None;return(0.,0.);
        }
        let decay=(-dt/0.008).exp();self.vx*=decay;self.vy*=decay;
    }else{
        self.last_motion=Some(now);
        let scale=sens*0.00125/dt;
        let tx=dx*scale;let ty=dy*if invert_y{scale}else{-scale};
        // Direction changes should not inherit the previous camera vector.
        if self.vx*tx+self.vy*ty<0.0{self.vx=0.;self.vy=0.;}
        let weight=1.0-(-dt/0.012).exp();
        self.vx+=weight*(tx-self.vx);self.vy+=weight*(ty-self.vy);
    }
    let (vx,vy)=(self.vx,self.vy);
    let length = vx.hypot(vy);
    if length <= 0.001 {
        return (0.0, 0.0);
    }
    // Darner radial deadzone clear (0.24 floor, linear to 1.0) preserving exact angle.
    let gain = (0.24 + 0.76 * length.min(1.0)) / length;
    ((vx * gain).clamp(-1.0, 1.0), (vy * gain).clamp(-1.0, 1.0))
}
}

/// Builds a `PadState` from PC Mouse & Keyboard when `LARP_CONTROLS=mnk` or mouse is captured.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum ViAction { Button(u32), LT, RT, LU, LD, LL, LR, RU, RD, RL, RR }
fn vi_action(s:&str)->Option<ViAction>{use ViAction::*;Some(match s{
    "A"=>Button(A),"B"=>Button(B),"X"=>Button(X),"Y"=>Button(Y),"LB"=>Button(LEFT_SHOULDER),"RB"=>Button(RIGHT_SHOULDER),
    "L3"=>Button(LEFT_STICK),"R3"=>Button(RIGHT_STICK),"Menu"=>Button(MENU),"View"=>Button(VIEW),"Up"=>Button(UP),"Down"=>Button(DOWN),"Left"=>Button(LEFT),"Right"=>Button(RIGHT),
    "LT"=>LT,"RT"=>RT,"LeftUp"=>LU,"LeftDown"=>LD,"LeftLeft"=>LL,"LeftRight"=>LR,"RightUp"=>RU,"RightDown"=>RD,"RightLeft"=>RL,"RightRight"=>RR,_=>return None})}
fn parse_vi_bindings(raw:&str)->Option<Vec<(u8,ViAction)>>{
    if raw=="none" {return Some(Vec::new())} let mut v=Vec::new();let mut seen=[false;256];
    for item in raw.split(','){let (k,a)=item.split_once(':')?;let k=k.parse::<u8>().ok()?;let a=vi_action(a)?;if k==0||seen[k as usize]{return None}seen[k as usize]=true;v.push((k,a));}Some(v)
}
fn vi_bindings()->Option<&'static [(u8,ViAction)]>{
    static V:OnceLock<Option<Vec<(u8,ViAction)>>>=OnceLock::new();
    V.get_or_init(|| std::env::var("LARP_VI_BINDINGS").ok().map(|raw|{
        let v=parse_vi_bindings(&raw).unwrap_or_else(||{tracing::warn!("invalid VI binding map; no keyboard actions mapped");Vec::new()});tracing::info!(bindings=v.len(),"VI launcher exact keyboard bindings active");v
    })).as_deref()
}
fn vi_pad(bindings:&[(u8,ViAction)],keys:&[KeyState],mb:u32)->PadState{
    use ViAction::*;let mut p=PadState::default();let mut axes=[false;8];
    for &(k,a) in bindings {let on=match k {1=>mb&MB_LEFT!=0,2=>mb&MB_RIGHT!=0,4=>mb&MB_MIDDLE!=0,5=>mb&MB_X1!=0,6=>mb&MB_X2!=0,_=>key_held(keys,k)};if !on{continue}
        match a{Button(b)=>p.buttons|=b,LT=>p.left_trigger=1.,RT=>p.right_trigger=1.,LU=>axes[0]=true,LD=>axes[1]=true,LL=>axes[2]=true,LR=>axes[3]=true,RU=>axes[4]=true,RD=>axes[5]=true,RL=>axes[6]=true,RR=>axes[7]=true}
    }let f=|i:usize|if axes[i]{1.0}else{0.0};p.left_y=f(0)-f(1);p.left_x=f(3)-f(2);p.right_y=f(4)-f(5);p.right_x=f(7)-f(6);p
}
pub(super) fn vi_has_bindings()->bool{vi_bindings().is_some()}
pub(super) fn mapped_game_key(vk:u8)->bool{
    vi_bindings().is_some_and(|bindings|bindings.iter().any(|&(key,_)|key==vk))
}

static VI_MOUSE_PCT:AtomicU32=AtomicU32::new(0);
static VI_AIM_PCT:AtomicU32=AtomicU32::new(0);
fn vi_percent(slot:&AtomicU32,name:&str,default:u32,lo:u32,hi:u32)->u32{
    let value=slot.load(Ordering::Relaxed);if value!=0{return value}
    let val=std::env::var(name).ok().and_then(|s|s.parse::<f32>().ok()).filter(|v|v.is_finite()).map(|v|(v*100.).round() as u32).unwrap_or(default).clamp(lo,hi);
    let _=slot.compare_exchange(0,val,Ordering::Relaxed,Ordering::Relaxed);slot.load(Ordering::Relaxed)
}
pub(super) fn vi_sensitivity()->(u32,u32){(vi_percent(&VI_MOUSE_PCT,"LARP_MOUSE_SENS",100,25,650),vi_percent(&VI_AIM_PCT,"LARP_VI_AIM_SCALE",100,10,200))}
pub(super) fn vi_set_sensitivity(mouse:u32,aim:u32){VI_MOUSE_PCT.store(mouse.clamp(25,650),Ordering::Relaxed);VI_AIM_PCT.store(aim.clamp(10,200),Ordering::Relaxed);}
fn vi_aim_scale()->f32{vi_sensitivity().1 as f32/100.}
#[cfg(test)]
#[test]
fn vi_exact_keyboard_map_does_not_add_defaults(){
    let v=parse_vi_bindings("32:A,13:A,71:A,1:RT,81:RT,2:LT,4:RB,67:LB,73:RightUp,87:LeftUp").unwrap();
    let key=|virtual_key| KeyState{virtual_key,scan_code:0,code_point:0,dead_key:false};
    let p=vi_pad(&v,&[key(71),key(81),key(73),key(87),key(69),key(9)],MB_MIDDLE|MB_RIGHT);
    assert_eq!(p.buttons,A|RIGHT_SHOULDER);assert_eq!(p.left_trigger,1.);assert_eq!(p.right_trigger,1.);assert_eq!(p.left_y,1.);assert_eq!(p.right_y,1.);
    assert!(parse_vi_bindings("32:A,32:B").is_none());assert_eq!(vi_pad(&parse_vi_bindings("none").unwrap(),&[key(32)],MB_LEFT).buttons,0);
}

/// Direct camera and emulated-stick fallback share the same focus,
/// capture, live sensitivity and input ownership conditions.
#[cfg(windows)]
pub fn look_allowed()->bool{
    CAPTURED.load(Ordering::Acquire)&&INPUT_ALLOWED.load(Ordering::Acquire)
    && super::host::focused()&&!larp_gpu::vi_window::cursor_released()
    && !(controls_mode()==ControlsMode::Auto&&super::HOST_PAD_USED.load(Ordering::Relaxed))
}
#[cfg(windows)]
pub fn right_stick_mouse_active()->bool{
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    WHEEL_OPEN.load(Ordering::Acquire)||(look_allowed() && unsafe{GetAsyncKeyState(0x12)}<0)
}
#[cfg(windows)]
pub fn look_sensitivity()->f32{
    let base=vi_sensitivity().0 as f32/100.0;
    if MOUSE_BUTTONS.load(Ordering::Relaxed)&MB_RIGHT!=0{base*vi_aim_scale()}else{base}
}
#[cfg(windows)]
pub fn look_invert_y()->bool{INVERT_Y.load(Ordering::Relaxed)}
#[cfg(windows)]
fn direct_camera_live()->bool{crate::mousehook::camera_live()&&look_allowed()}
#[cfg(not(windows))]
fn direct_camera_live()->bool{false}
fn normalize_unit_circle(x:f32,y:f32)->(f32,f32){
    let len=x.hypot(y);
    if len>1.0{(x/len,y/len)}else{(x,y)}
}
fn vi_camera_axes(rx:f32,ry:f32,key_x:f32,key_y:f32)->(f32,f32){
    if rx!=0.0||ry!=0.0{(rx,ry)}else{normalize_unit_circle(key_x,key_y)}
}
#[cfg(test)]
#[test]
fn vi_camera_axes_do_not_mix_mouse_and_key_directions(){
    assert_eq!(vi_camera_axes(0.0,0.5,1.0,0.0),(0.0,0.5));
    let (x,y)=vi_camera_axes(0.0,0.0,1.0,1.0);
    assert!((x.hypot(y)-1.0).abs()<0.00001);
}
pub(super) fn mnk_pad(keys: &[KeyState]) -> PadState {
    let cfg = load_config();
    let on = |vk: u8| -> f32 {
        if key_held(keys, vk) {
            1.0
        } else {
            0.0
        }
    };

    let mut buttons = cfg
        .buttons
        .iter()
        .filter(|(vk, _)| on(*vk) != 0.0)
        .fold(0u32, |all, (_, bit)| all | bit);

    let mb = if CAPTURED.load(Ordering::Relaxed) {
        MOUSE_BUTTONS.load(Ordering::Relaxed)
    } else {
        0
    };
    if !super::host::focused(){clear_pending();return PadState::default()}
    let(mb,wheel)=wheel_update(mb,keys);
    if let Some(exact)=vi_bindings(){
        let mut p=vi_pad(exact,keys,mb);
        let(dx,dy)=take_mouse_delta();
        let aim=if p.left_trigger>0.0{vi_aim_scale()}else{1.0};
        let sens=vi_sensitivity().0 as f32/100.*aim;
        let (rx,ry)=if direct_camera_live(){smooth_mouse_stick(0.,0.,sens,INVERT_Y.load(Ordering::Relaxed));(0.,0.)}else{smooth_mouse_stick(dx,dy,sens,INVERT_Y.load(Ordering::Relaxed))};
        let (x,y)=vi_camera_axes(rx,ry,p.right_x,p.right_y);p.right_x=x;p.right_y=y;
        apply_wheel(&mut p,wheel);
        return p;
    }
    if mb & MB_MIDDLE != 0 {
        buttons |= RIGHT_STICK;
    }
    if mb & MB_X1 != 0 {
        buttons |= LEFT_SHOULDER;
    }
    if mb & MB_X2 != 0 {
        buttons |= RIGHT_SHOULDER;
    }



    let left_trigger = if mb & MB_RIGHT != 0 { 1.0 } else { on(cfg.left_trigger_vk) };
    let right_trigger = if mb & MB_LEFT != 0 { 1.0 } else { on(cfg.right_trigger_vk) };

    let(dx,dy)=take_mouse_delta();
    let sens = f32::from_bits(SENS_BITS.load(Ordering::Relaxed)).max(0.01);
    let (mut rx, mut ry) = smooth_mouse_stick(dx, dy, sens, INVERT_Y.load(Ordering::Relaxed));

    // If vehicle auto-center is disabled, keep tiny deadzone-breaking nudge only when moving
    if !VEHICLE_AUTO_CENTER.load(Ordering::Relaxed) && rx.abs() < 0.02 && ry.abs() < 0.02 {
        // Leave stick neutral
    }

    (rx,ry)=vi_camera_axes(rx,ry,on(b'L')-on(b'J'),on(b'I')-on(b'K'));

    let mut p=PadState {
        buttons,
        left_trigger,
        right_trigger,
        left_x: on(cfg.move_right) - on(cfg.move_left),
        left_y: on(cfg.move_up) - on(cfg.move_down),
        right_x: rx,
        right_y: ry,
    };
    apply_wheel(&mut p,wheel);p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ks(vk: u8) -> KeyState {
        KeyState {
            virtual_key: vk,
            ..Default::default()
        }
    }

    #[test]
    fn ini_parses_with_utf8_bom_comments_and_sections() {
        let raw = "\u{FEFF}sensitivity = 2.5 ; fast\r\n[Controls]\r\njump = E # remap jump\r\nsprint = LSHIFT\r\n";
        let map = parse_ini_text(raw);
        assert_eq!(map.get("sensitivity").map(String::as_str), Some("2.5"));
        assert_eq!(map.get("jump").map(String::as_str), Some("E"));
        assert_eq!(map.get("sprint").map(String::as_str), Some("LSHIFT"));
    }

    #[test]
    fn modifier_vks_match_left_and_right_host_keys() {
        // Host reports VK_LSHIFT (0xA0), VK_RCONTROL (0xA3), VK_LMENU (0xA4)
        let keys = [ks(0xA0), ks(0xA3), ks(0xA4)];
        assert!(key_held(&keys, 0x10), "generic SHIFT must match VK_LSHIFT");
        assert!(key_held(&keys, 0xA0), "explicit LSHIFT must match VK_LSHIFT");
        assert!(!key_held(&keys, 0xA1), "explicit RSHIFT must not match VK_LSHIFT");
        assert!(key_held(&keys, 0x11), "generic CTRL must match VK_RCONTROL");
        assert!(key_held(&keys, 0x12), "generic ALT must match VK_LMENU");
    }

    #[test]
    fn parse_vk_supports_extended_keys() {
        assert_eq!(parse_vk("SHIFT"), Some(0x10));
        assert_eq!(parse_vk("LSHIFT"), Some(0xA0));
        assert_eq!(parse_vk("RCTRL"), Some(0xA3));
        assert_eq!(parse_vk("F5"), Some(0x74));
        assert_eq!(parse_vk("NUM0"), Some(0x60));
        assert_eq!(parse_vk("0x45"), Some(0x45));
    }
}

// Caps Lock toggles keyboard driving without changing configured bindings.
// Only the virtual keyboard pad is transformed; physical pads are untouched.
static DRIVING:AtomicBool=AtomicBool::new(false);
pub(super) fn vehicle_hotkey_enabled()->bool{
    static ON:OnceLock<bool>=OnceLock::new();
    *ON.get_or_init(||std::env::var("LARP_VI_CAPS_DRIVING").as_deref()!=Ok("0"))
}
pub(super) fn vehicle_hotkey(keys:&[KeyState]){
    static HELD:AtomicBool=AtomicBool::new(false);
    if !vehicle_hotkey_enabled(){return}
    let down=keys.iter().any(|k|k.virtual_key==0x14);
    let was=HELD.swap(down,Ordering::Relaxed);
    if down&&!was&&!super::HOST_PAD_USED.load(Ordering::Relaxed){
        let enabled=!DRIVING.fetch_xor(true,Ordering::Relaxed);
        tracing::info!(enabled,"VI keyboard driving mode");
    }
}
fn driving_pad(mut p:PadState,driving:bool)->PadState{
    if driving{
        p.right_trigger=p.right_trigger.max(p.left_y.max(0.));
        p.left_trigger=p.left_trigger.max((-p.left_y).max(0.));
        p.left_y=0.;
    }
    p
}
pub(super) fn vehicle_pad(p:PadState)->PadState{
    driving_pad(p,vehicle_hotkey_enabled()&&DRIVING.load(Ordering::Relaxed))
}

#[cfg(test)]
mod vi_mouse_latency_tests {
    use super::*;
    fn filter()->LookFilter{LookFilter{vx:0.,vy:0.,last:None,last_motion:None}}
    #[test] fn fresh_motion_after_long_poll_gap_survives(){
        let t=Instant::now();let mut f=filter();
        assert!(f.update(6.,0.,1.,false,t).0>0.);
        assert!(f.update(-5.,0.,1.,false,t+Duration::from_millis(250)).0<0.);
    }
    #[test] fn short_sampling_gap_then_exact_neutral(){
        let t=Instant::now();let mut f=filter();
        let initial=f.update(4.,0.,1.,false,t).0;assert!(initial>0.);
        assert!(f.update(0.,0.,1.,false,t+Duration::from_millis(2)).0>0.);
        assert_eq!(f.update(0.,0.,1.,false,t+Duration::from_millis(8)),(0.,0.));
    }
    #[test] fn raw_motion_never_replays_stale_packets(){
        let t=Instant::now();let mut m=RawMotion::default();
        m.push(100,50,t);m.push(2,-3,t+Duration::from_millis(200));
        assert_eq!(m.take(t+Duration::from_millis(201)),(2.,-3.));
        m.push(50,20,t+Duration::from_millis(202));
        assert_eq!(m.take(t+Duration::from_millis(260)),(0.,0.));
    }
    #[test] fn invert_and_reverse_preserve_direction(){
        let t=Instant::now();let mut f=filter();
        assert!(f.update(0.,5.,1.,false,t).1<0.);
        assert!(f.update(0.,5.,1.,true,t+Duration::from_millis(4)).1>0.);
    }
}
#[cfg(test)]
mod vi_wheel_tests{
    use super::*;
    #[test]fn paired_events_and_partial_notches_restore_old_radial_state(){
        let t=Instant::now();let mut w=WheelInput::default();
        w.push(WheelSource::Raw,60,t,false);
        w.push(WheelSource::Legacy,60,t+Duration::from_millis(1),false);
        assert_eq!(w.total,60);
        assert!(w.state.pad(Some(w.total),0,false,1000).is_none());
        w.push(WheelSource::Raw,60,t+Duration::from_millis(30),false);
        assert_eq!(w.total,120);
        let opening=w.state.pad(Some(w.total),0,false,30000).unwrap();
        assert_eq!(opening.buttons,LEFT_SHOULDER);
        assert_eq!((opening.right_x,opening.right_y),(0.,0.));
        let selection=w.state.pad(Some(w.total),0,false,250000).unwrap();
        assert!(selection.right_x>0.&&selection.right_y>0.);
        assert!(w.state.pad(Some(w.total),0,false,1000000).is_some());
        assert!(w.state.pad(Some(w.total),MB_LEFT,false,1010000).is_none());
        assert_eq!(w.state.captured_buttons(),MB_LEFT);
    }
    #[test]fn selection_overrides_camera_and_triggers(){
        let mut p=PadState{right_x:0.1,right_y:0.3,left_trigger:1.,right_trigger:1.,..Default::default()};
        apply_wheel(&mut p,Some(PadState{buttons:LEFT_SHOULDER,right_x:-1.,right_y:0.,..Default::default()}));
        assert_eq!((p.right_x,p.right_y,p.left_trigger,p.right_trigger),(-1.,0.,0.,0.));
        assert_eq!(p.buttons,LEFT_SHOULDER);
    }
}