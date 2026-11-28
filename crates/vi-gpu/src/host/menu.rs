//! The F1 settings menu. F1 shows and hides it while our window has the
//! focus; Up/Down pick a setting, Left/Right change it, Enter runs the line
//! picked (save, save and restart, preload shaders, reset, close), Esc
//! closes. Preloading saves, ends this run and has the launcher make every
//! shader before the title starts again (`VI_PRELOAD=1`, `vi
//! preload`); it asks for a second Enter first. While it is
//! shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the
//! input module); a pad still works.
//!
//! The settings are read once at start, so a change is saved at once (as well as by the save
//! lines) to the file
//! `VI_MENU_FILE` names (`scripts\vi-run-profile.ps1` sets it to
//! `vi-settings.txt` in the repository's folder and applies it at every
//! start) and takes effect at the next start; "SAVE AND RESTART" starts the
//! launcher again (`VI_MENU_PLAY`, with `VI_MENU_ARGS`) and ends
//! this run. The `VI_MENU_...` settings are the launcher's own choices
//! (DLSS mode, frame generation, frame rate, console, picture size), which it
//! turns into the layer's switches; the others are the switches themselves.
//!
//! After the settings come the keys of the keyboard's stand-in pad
//! (`crate::keybinds`): Enter on one waits for the next key pressed and
//! makes it that control's key at once (Esc gives up), Left/Right put the
//! default back. Those are saved as `VI_KEY_...` with the rest.
//!
//! The upper-left panel is painted on demand into a mapped upload buffer,
//! then kept on the card for copies onto subsequent back buffers.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::font::{colours, glyph};
use crate::keybinds::{self, BINDS};
use super::{Host, HostList, transition};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const COLUMNS: u32 = 60;
const ROWS: usize = 14;
const HEADER: u32 = 52;
const ROW_HEIGHT: u32 = 13;
const FOOTER: u32 = 28;
const PANEL_WIDTH: u32 = COLUMNS * CELL.0 + 8;
const PANEL_HEIGHT: u32 = HEADER + ROWS as u32 * ROW_HEIGHT + FOOTER;
const MARGIN: u32 = 10;
/// The action that preloads shaders.
const PRELOAD: usize = 2;
/// The note after the first Enter on it: the second one does it.
const CONFIRM_PRELOAD: &str = "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD";
const RIM: u32 = 4;
const UPLOADS: usize = 4;

/// A setting: the variable, its name in the menu, the values it takes
/// (`""`: not set, the build's own default), and whether a change applies at once.
struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
}

const ON_UNSET: &[(&str, &str)] = &[("1", "ON"), ("", "OFF")];
const UNSET_ON: &[(&str, &str)] = &[("", "OFF"), ("1", "ON")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 OFF")];

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // The launcher's own choices.
    Item { var: "VI_MENU_DLSS", label: "DLSS", values: &[("quality", "QUALITY"), ("balanced", "BALANCED"), ("performance", "PERFORMANCE"), ("dlaa", "DLAA (NATIVE)"), ("off", "OFF")], live: false },
    Item { var: "VI_MENU_FRAMEGEN", label: "FRAME GENERATION", values: &[("0", "OFF"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X")], live: false },
    Item { var: "VI_MENU_FPS", label: "FRAME RATE CAP", values: &[("1000", "NONE"), ("120", "120"), ("60", "60"), ("30", "30 (THE GAME)")], live: false },
    Item { var: "VI_FPS_LINE", label: "FPS AT THE TOP", values: &[("1", "ON"), ("0", "OFF")], live: true },
    Item { var: "VI_PANEL", label: "STATS PANEL (F3)", values: &[("0", "OFF"), ("1", "ON")], live: true },
    Item { var: "VI_FULLSCREEN", label: "FULLSCREEN (NO BORDER)", values: UNSET_ON, live: false },
    Item { var: "VI_MOUSE_CAPTURE", label: "MOUSE CAPTURE", values: UNSET_ON, live: false },
    Item { var: "VI_IME_ENGLISH", label: "ENGLISH KEYBOARD", values: UNSET_ON, live: false },
    Item { var: "VI_MENU_CONSOLE", label: "CONSOLE", values: &[("series-x", "SERIES X"), ("series-s", "SERIES S (FASTER)")], live: false },
    Item { var: "VI_MENU_RES", label: "SERIES X PICTURE", values: &[("1440", "2560X1440"), ("1080to1440", "1080P TO 1440P"), ("4k", "3840X2160"), ("wide", "5120X1440 (32:9)"), ("ultrawide", "3440X1440 (21:9)"), ("1080", "1920X1080")], live: false },
    // The layer's switches.
    // Both HDR items apply at the next start: the title is asked about HDR once at start and the swap chain's
    // format is fixed then. The paper white is the level the interface, intro videos and F1/F3 text sit at.
    Item { var: "VI_HDR", label: "HDR10 (WINDOWS HDR ON)", values: UNSET_ON, live: false },
    Item { var: "VI_HDR_WHITE", label: "HDR PAPER WHITE (NITS)", values: &[("", "203"), ("120", "120"), ("160", "160"), ("250", "250"), ("300", "300")], live: false },
    // the wide picture's runner defaults this to 16x9, and an empty saved value means unset, so the launcher drops the
    // key and the runner's default stands (16x9 is what the runner exports, so it shows the same); 0 is read by compose::ui_aspect as no letterbox.
    Item { var: "VI_UI_LETTERBOX", label: "INTERFACE ON A WIDE PICTURE", values: &[("", "16:9 IN THE MIDDLE"), ("0", "STRETCHED"), ("16x9", "16:9 IN THE MIDDLE")], live: false },
    Item { var: "VI_DLSS_PRESET", label: "DLSS MODEL", values: &[("", "DEFAULT"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], live: false },
    // DLSS Ray Reconstruction (`streamline`, `VI_DLSS_RR`): its plugin loads and reports beside DLSS; it does not draw yet
    // (the title's guide buffers are not identified), so Super Resolution still does the upscaling. Needs DLSS on.
    Item { var: "VI_DLSS_RR", label: "RAY RECONSTRUCTION (LOADS ONLY)", values: UNSET_ON, live: false },
    Item { var: "VI_AMBIENT", label: "LIGHT ESTIMATE", values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "OFF")], live: false },
    Item { var: "VI_AMBIENT_SPECULAR", label: "REFLECTION ESTIMATE", values: ON_UNSET, live: false },
    Item { var: "VI_AMBIENT_AIR", label: "FOG CAP", values: &[("1.5", "1.5"), ("1", "1"), ("2", "2"), ("", "NONE")], live: false },
    Item { var: "VI_BVH_BUILDER", label: "RAY TRACING (SLOW, BROKEN)", values: UNSET_ON, live: false },
    // The same builder, with the title's calls of it through `vi_hle::modules::bvh_builder`.
    Item { var: "VI_RT_NATIVE", label: "RAY TRACING NATIVE (UNTESTED)", values: UNSET_ON, live: false },
    // Reflex by itself (`streamline::reflex`): its sleep and the frame's own markers. Needs DLSS or frame
    // generation on, which load Streamline.
    Item { var: "VI_REFLEX", label: "REFLEX (UNTESTED)", values: &[("", "OFF"), ("on", "ON"), ("boost", "ON + BOOST")], live: false },
    // On unless "0": a file saved by an earlier version holds an empty value (its OFF) or "1",
    // and both start it on, so nobody keeps it off from before by accident (2026-11-27).
    Item { var: "VI_WATER_LIGHT", label: "WATER LIGHT", values: &[("", "ON"), ("0", "OFF")], live: false },
    Item { var: "VI_LEAVE_OUT", label: "HEAT HAZE AND DECAL DEFRAG", values: &[("02384a60fda6f2d0,731a39171b568298", "LEFT OUT"), ("", "RUN (SLOWER, SMEARS)")], live: false },
    Item { var: "VI_EARLY_DEPTH", label: "EARLY DEPTH TEST", values: ON_UNSET, live: false },
    Item { var: "VI_WC_NO_BACK", label: "SKIP BIG COPY-BACKS", values: ON_UNSET, live: false },
    Item { var: "VI_SOFT_VIEWS", label: "SOFT VIEWS (NO CUT FREEZES)", values: &[("copies", "ON"), ("", "OFF")], live: false },
    Item { var: "VI_TEXTURE_NO_WAIT", label: "TEXTURE NO WAIT", values: ON_UNSET, live: false },
    Item { var: "VI_RELAY", label: "RELAY (SPEED, TRIANGLES)", values: STAGES, live: false },
    Item { var: "VI_CARD_STEPS", label: "CARD STEPS", values: STAGES, live: false },
    Item { var: "VI_INDIRECT_BATCH", label: "INDIRECT BATCH", values: STAGES, live: false },
    Item { var: "VI_CARD_BUFFERS_MIN_KB", label: "CARD COMPARES FROM (KB)", values: &[("64", "64"), ("1024", "1024")], live: false },
    Item { var: "VI_PORT_CONSTANTS", label: "CONSTANTS HEAP IN PLACE", values: UNSET_ON, live: false },
];
/// The lines after the settings.
const ACTIONS: [&str; 5] =
    ["SAVE AND RESTART NOW", "SAVE FOR NEXT START", "PRELOAD SHADERS (RESTARTS THE GAME)", "RESET ALL TO PLAY DEFAULTS", "CLOSE"];

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Where the menu saves: the file `VI_MENU_FILE` names (`vi-runtime play` sets it); else,
/// however the game was started (a script, another launcher), the one `vi-runtime play` reads at
/// every start, `vi-settings.txt` in `VI_HOME` or `%LOCALAPPDATA%\VI`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VI_MENU_FILE")
        .or_else(|| set("VI_HOME").map(|home| home.join("vi-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("VI").join("vi-settings.txt")))
}

/// The first start of a new vi-runtime.exe: the seconds it plays before it starts
/// again by itself (`VI_WARMUP_RESTART`, set by the launcher while the exe
/// has no mark under `%LOCALAPPDATA%\VI\warmed`). On the RTX 5070, every
/// new build's first run stayed at a flat 14 fps (Present ~40 ms) for as long as
/// it ran, and every later run was normal (27-29 fps), even after a first run of
/// 45 seconds; a copy of an exe already run was fast at once (2026-11-27). Likely
/// the driver's cache of the program; not ours to fix, so it is run through once.
/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("VI_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    vec![
        "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
        format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
        "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
        "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
        "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
        String::new(),
    ]
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment and folder.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "VI_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`VI_FPS_LINE=0`: not; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VI_FPS_LINE").is_none_or(|v| v != "0")))
}

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
/// It also carries the loading lines (`crate::loading`).
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    let mut line = match crate::streamline::shown_per_frame() {
        1 => format!("FPS: {fps:.1}"),
        per => format!("FPS: {fps:.1}  FG: {:.1}", fps * f64::from(per)),
    };
    // a second line under it while host pipelines are still being made:
    // draws that need one are dropped until it is, so a dark or patchy
    // picture with this count up is the cache warming, not a fault (run 10:
    // 600 queued at world entry after a translator change, a black screen
    // for about a minute).
    let making = crate::pipeline::making();
    if making > 0 {
        line.push_str(&format!("\nSHADERS: {making}"));
    }
    // then what the title is loading or streaming, one line each and only
    // while its number is not zero (taken once a second by the meter, so this
    // is four atomic loads): directstorage rate and queue, textures waiting
    // for upload, uploads in flight. they are part of this line, so
    // VI_FPS_LINE=0 and the stats panel hide them with it.
    line.push_str(&crate::loading::lines());
    Some(line)
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// The menu waits for a key to give a control of the stand-in pad: the key
/// thread then also reports every key pressed, as `CAPTURED | vk`.
static CAPTURE: AtomicBool = AtomicBool::new(false);
/// Marks a key in the pressed list as one seen while [`CAPTURE`] was set.
const CAPTURED: u16 = 0x100;
/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without play.ps1) as
/// "NOT SET" rather than a blank.
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => item.values[i].1.to_owned(),
        None if value.is_empty() => "NOT SET".to_owned(),
        None => value.to_ascii_uppercase(),
    }
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame
/// lasts 50 ms and more, and a short press would fall between two frames.
fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 7] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE];
            let mut was = [false; WATCHED.len()];
            // while capturing, every key the input module reports; the
            // first scan only takes the keys' state, so that the Enter that
            // started the capture is not taken as the new key
            let mut all_was = [false; 256];
            let mut scanning = false;
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
                // about 240 queries every 10 ms, only while the menu waits for a key
                if ours && CAPTURE.load(Ordering::Relaxed) {
                    for vk in (0x08..=0xFE_u8).filter(|&vk| keybinds::usable(vk) || vk == 0x1B) {
                        // SAFETY: a plain query.
                        let down = unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                        if scanning && down && !all_was[usize::from(vk)] {
                            keys().lock().unwrap_or_else(|e| e.into_inner()).push(CAPTURED | u16::from(vk));
                        }
                        all_was[usize::from(vk)] = down;
                    }
                    scanning = true;
                } else {
                    scanning = false;
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

/// The shared texture footprint fits the largest panel as well as the FPS line.
const fn size(scale: u32) -> (u32, u32) {
    (PANEL_WIDTH * scale, PANEL_HEIGHT * scale)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Layout {
    margin: u32,
    scale: u32,
    width: u32,
    rows: usize,
}

impl Layout {
    fn fit(width: u32, height: u32) -> Option<Self> {
        let scale = (height / 540).max(1).min((width / (PANEL_WIDTH + 2 * MARGIN)).max(1));
        let smallest_height = HEADER + ROW_HEIGHT + FOOTER;
        if width < 96 * scale || height < smallest_height * scale {
            return None;
        }
        let margin = (MARGIN * scale)
            .min(width.saturating_sub(PANEL_WIDTH * scale) / 2)
            .min((height - smallest_height * scale) / 2);
        let width = ((width - 2 * margin) / scale).min(PANEL_WIDTH);
        let rows = (((height - 2 * margin) / scale - HEADER - FOOTER) / ROW_HEIGHT) as usize;
        Some(Self { margin, scale, width, rows: rows.min(ROWS) })
    }

    fn height(self) -> u32 {
        HEADER + self.rows as u32 * ROW_HEIGHT + FOOTER
    }

    fn first_row(self, at: usize) -> usize {
        at.saturating_sub(self.rows / 2).min(TOTAL.saturating_sub(self.rows))
    }
}

/// Coordinates are in unscaled dots. This is the mapped upload itself.
struct Canvas<'a> {
    pixels: &'a mut [u8],
    pitch: usize,
    bytes: usize,
    scale: u32,
}

impl Canvas<'_> {
    fn rect(&mut self, (x, y, width, height): (u32, u32, u32, u32), colour: &[u8]) {
        let x_end = (x + width).min(PANEL_WIDTH);
        let y_end = (y + height).min(PANEL_HEIGHT);
        if x >= x_end || y >= y_end {
            return;
        }
        let left = (x * self.scale) as usize * self.bytes;
        let right = (x_end * self.scale) as usize * self.bytes;
        let colour = &colour[..self.bytes];
        for line in y * self.scale..y_end * self.scale {
            let row = line as usize * self.pitch;
            for pixel in self.pixels[row + left..row + right].chunks_exact_mut(self.bytes) {
                pixel.copy_from_slice(colour);
            }
        }
    }

    fn text(&mut self, (x, y): (u32, u32), width: u32, text: &str, weight: u32, colour: &[u8]) {
        let advance = CELL.0 * weight;
        for (c, x) in text.bytes().zip((x..x + width).step_by(advance as usize).take((width / advance) as usize)) {
            for (yy, bits) in glyph(c.to_ascii_uppercase()).into_iter().enumerate() {
                for xx in 0..GLYPH.0 {
                    if bits >> (GLYPH.0 - 1 - xx) & 1 != 0 {
                        self.rect((x + xx * weight, y + yy as u32 * weight, weight, weight), colour);
                    }
                }
            }
        }
    }
}

fn text_width(text: &str) -> u32 {
    text.len() as u32 * CELL.0
}

fn corner_size(line: &str) -> (u32, u32) {
    let longest = line.split('\n').map(text_width).max().unwrap_or(0);
    let rows = line.split('\n').count() as u32;
    (
        (longest + 2 * RIM).min(PANEL_WIDTH),
        (rows * CELL.1 + 2 * RIM).min(PANEL_HEIGHT),
    )
}

fn paint_corner(canvas: &mut Canvas<'_>, line: &str, colours: [&[u8]; 2]) {
    let (width, height) = corner_size(line);
    canvas.rect((0, 0, width, height), colours[0]);
    for (i, row) in line.split('\n').enumerate() {
        canvas.text((RIM, RIM + i as u32 * CELL.1), width - 2 * RIM, row, 1, colours[1]);
    }
}

type Texel = [u8; 8];

fn texel(format: DXGI_FORMAT, rgb: [u8; 3]) -> Texel {
    let [r, g, b] = rgb;
    let mut pixel = [0_u8; 8];
    match format {
        DXGI_FORMAT_B8G8R8A8_UNORM => pixel[..4].copy_from_slice(&[b, g, r, 255]),
        DXGI_FORMAT_R10G10B10A2_UNORM => {
            let [r, g, b] = rgb.map(|v| f32::from(v) / 255.0);
            let rgb = if crate::hdr::active() {
                // Match the composition shader: Rec.709 gamma to linear Rec.2020
                // at the user's paper white, then encode the HDR10 signal.
                let [r, g, b] = [r, g, b].map(|v| v.powf(2.2));
                [
                    0.627_403_9 * r + 0.329_283 * g + 0.043_313_1 * b,
                    0.069_097_3 * r + 0.919_540_4 * g + 0.011_362_3 * b,
                    0.016_391_4 * r + 0.088_013_3 * g + 0.895_595_3 * b,
                ]
                .map(|v| crate::hdr::pq_encode(v * crate::hdr::paper_white_nits()))
            } else {
                [r, g, b]
            };
            let [r, g, b] = rgb.map(|v| (v * 1023.0).round() as u32);
            pixel[..4].copy_from_slice(&(r | g << 10 | b << 20 | 3 << 30).to_le_bytes());
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT => {
            let rgb = rgb.map(|v| (f32::from(v) / 255.0).powf(2.2));
            for (part, value) in pixel.chunks_exact_mut(2).zip(rgb.into_iter().chain([1.0])) {
                part.copy_from_slice(&crate::primitive::f32_to_half(value).to_le_bytes());
            }
        }
        _ => pixel[..4].copy_from_slice(&[r, g, b, 255]),
    }
    pixel
}

struct Theme {
    panel: Texel,
    header: Texel,
    border: Texel,
    selected: Texel,
    value: Texel,
    selected_value: Texel,
    text: Texel,
    muted: Texel,
    accent: Texel,
    warning: Texel,
}

impl Theme {
    fn new(format: DXGI_FORMAT) -> Self {
        let c = |rgb| texel(format, rgb);
        Self {
            panel: c([20, 26, 34]),
            header: c([26, 35, 46]),
            border: c([53, 68, 83]),
            selected: c([30, 58, 58]),
            value: c([34, 46, 59]),
            selected_value: c([39, 77, 71]),
            text: c([237, 245, 247]),
            muted: c([162, 181, 194]),
            accent: c([116, 228, 193]),
            warning: c([247, 197, 113]),
        }
    }
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    /// The card's buffer was copied into before (it is in the copy-source state;
    /// at first it is in the common state, promoted by the first copy).
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale);
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, paint: impl FnOnce(&mut Canvas<'_>)) {
        let Some(colours) = colours(self.format) else { return };
        self.turn = (self.turn + 1) % UPLOADS;
        let pitch = self.pitch as usize;
        // SAFETY: the mapped upload's footprint, in a ring slot last read frames ago.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(self.uploads[self.turn].1, pitch * size(self.scale).1 as usize)
        };
        paint(&mut Canvas { pixels, pitch, bytes: colours[0].len(), scale: self.scale });
        self.fresh = true;
    }
}

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed).
    values: Vec<String>,
    /// The values at start.
    started: Vec<String>,
    /// The line picked: an item, or an action after them.
    at: usize,
    note: String,
    changed: bool,
    /// What the buffer holds: the frame-rate line, or (none) the menu's lines.
    painted: Option<String>,
    layout: Option<Layout>,
    buffers: Option<Buffers>,
    failed: bool,
    /// The control (a place in `BINDS`) waiting for its new key.
    capturing: Option<usize>,
}

/// Lines of the menu: the settings, the keys, then the actions.
const TOTAL: usize = ITEMS.len() + BINDS.len() + ACTIONS.len();

/// The control of a line, if it is one of the keys' lines.
fn bind_at(row: usize) -> Option<usize> {
    row.checked_sub(ITEMS.len()).filter(|&j| j < BINDS.len())
}

/// The key a saved value stands for: the default when it is empty or not a usable key.
fn bound_key(j: usize, value: &str) -> u8 {
    keybinds::parse(value).unwrap_or(BINDS[j].default)
}

struct Row {
    label: &'static str,
    value: String,
    live: bool,
    changed: bool,
}

impl Menu {
    pub(super) fn new() -> Menu {
        // Start the key thread now: F1 must be seen while the menu is closed.
        let _ = keys();
        // `VI_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if std::env::var_os("VI_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS.iter().map(|i| i.var).chain(BINDS.iter().map(|b| b.var)).map(get).collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, painted: None, layout: None, buffers: None, failed: false, capturing: None }
    }

    pub(super) fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    fn row(&self, index: usize) -> Row {
        if let Some(item) = ITEMS.get(index) {
            let value = &self.values[index];
            Row {
                label: item.label,
                value: shown_value(item, value),
                live: live(item),
                changed: *value != self.started[index],
            }
        } else if let Some(j) = bind_at(index) {
            let value = if self.capturing == Some(j) {
                "PRESS A KEY".to_owned()
            } else {
                keybinds::name(bound_key(j, &self.values[index]))
            };
            Row { label: BINDS[j].label, value, live: true, changed: self.values[index] != self.started[index] }
        } else {
            Row {
                label: ACTIONS[index - ITEMS.len() - BINDS.len()],
                value: if index == self.at { "ENTER".to_owned() } else { String::new() },
                live: false,
                changed: false,
            }
        }
    }

    fn paint(&self, canvas: &mut Canvas<'_>, layout: Layout, format: DXGI_FORMAT) {
        let theme = Theme::new(format);
        let width = layout.width;
        let height = layout.height();
        canvas.rect((0, 0, width, height), &theme.border);
        canvas.rect((1, 1, width - 2, height - 2), &theme.panel);
        canvas.rect((1, 1, width - 2, 35), &theme.header);
        canvas.rect((1, 1, 2, 35), &theme.accent);
        let close_key = "F1 / ESC";
        let close_width = text_width(close_key);
        let close_x = width - close_width - 14;
        let title_width = if width >= 206 { close_x - 20 } else { width - 24 };
        canvas.text((12, 11), title_width, "SETTINGS", 2, &theme.text);
        if width >= 206 {
            canvas.rect((close_x - 5, 10, close_width + 10, 16), &theme.value);
            canvas.text((close_x, 15), close_width, close_key, 1, &theme.muted);
        }
        canvas.rect((1, 36, width - 2, 1), &theme.border);

        let section = if self.at < ITEMS.len() {
            "OPTIONS"
        } else if bind_at(self.at).is_some() {
            "KEY BINDINGS"
        } else {
            "ACTIONS"
        };
        let position = format!("{:02} / {TOTAL:02}", self.at + 1);
        let position_width = text_width(&position);
        canvas.text((12, 42), width.saturating_sub(24 + position_width), section, 1, &theme.accent);
        canvas.text((width - position_width - 12, 42), position_width, &position, 1, &theme.muted);

        let first = layout.first_row(self.at);
        for (i, index) in (first..(first + layout.rows).min(TOTAL)).enumerate() {
            self.paint_row(canvas, &theme, width, HEADER + i as u32 * ROW_HEIGHT, index);
        }
        let rail_height = layout.rows as u32 * ROW_HEIGHT;
        let thumb_height = (rail_height * layout.rows as u32 / TOTAL as u32).max(5);
        let thumb_y = HEADER + (rail_height - thumb_height) * first as u32 / (TOTAL - layout.rows) as u32;
        canvas.rect((width - 8, HEADER, 2, rail_height), &theme.value);
        canvas.rect((width - 8, thumb_y, 2, thumb_height), &theme.accent);

        let footer_y = HEADER + rail_height;
        canvas.rect((1, footer_y, width - 2, FOOTER - 1), &theme.header);
        canvas.rect((1, footer_y, width - 2, 1), &theme.border);
        let hint = if self.capturing.is_some() {
            "ESC CANCEL"
        } else if self.at < ITEMS.len() {
            "UP/DOWN SELECT     LEFT/RIGHT CHANGE"
        } else {
            "UP/DOWN SELECT     ENTER CONFIRM"
        };
        let note_color = if self.note == CONFIRM_PRELOAD { &theme.warning } else { &theme.text };
        let hint_y = footer_y + if self.note.is_empty() { 11 } else { 16 };
        canvas.text((12, hint_y), width - 24, hint, 1, &theme.muted);
        canvas.text((12, footer_y + 5), width - 24, &self.note, 1, note_color);
    }

    fn paint_row(&self, canvas: &mut Canvas<'_>, theme: &Theme, width: u32, y: u32, index: usize) {
        let selected = index == self.at;
        if selected {
            canvas.rect((6, y, width - 19, ROW_HEIGHT - 1), &theme.selected);
            canvas.rect((6, y, 2, ROW_HEIGHT - 1), &theme.accent);
        }
        let row = self.row(index);
        let mut right = width - 18;
        if width >= 275 && (row.live || row.changed) {
            let (status, colour) = if row.live {
                (if row.changed { "LIVE*" } else { "LIVE" }, &theme.accent)
            } else {
                ("NEXT", &theme.warning)
            };
            let status_width = text_width(status);
            right -= status_width;
            canvas.text((right, y + 3), status_width, status, 1, colour);
            right -= 8;
        }
        const LABEL_X: u32 = 13;
        if !row.value.is_empty() {
            let room = right - LABEL_X;
            let min_value = text_width(&row.value).min(7 * CELL.0) + 8;
            let label_width = text_width(row.label).min(room.saturating_sub(min_value + 8));
            let value_width = text_width(&row.value).min(room.saturating_sub(label_width + 16));
            let chip_x = right - value_width - 8;
            let (fill, ink) = if selected { (&theme.selected_value, &theme.text) } else { (&theme.value, &theme.muted) };
            canvas.rect((chip_x, y + 1, value_width + 8, ROW_HEIGHT - 3), fill);
            canvas.text((chip_x + 4, y + 3), value_width, &row.value, 1, ink);
            right = chip_x - 5;
        }
        canvas.text((LABEL_X, y + 3), right - LABEL_X, row.label, 1, &theme.text);
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        self.values[i] = item.values[next as usize].0.to_owned();
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
    }

    /// Gives control `j` the key `vk` (or its default, for `None`), at once,
    /// and says which other control has the same key if one does.
    fn bind(&mut self, j: usize, vk: Option<u8>) {
        let row = ITEMS.len() + j;
        self.values[row] = vk.filter(|&vk| vk != BINDS[j].default).map(keybinds::value).unwrap_or_default();
        let vk = bound_key(j, &self.values[row]);
        keybinds::set(j, vk);
        // the same key on two controls presses both; allowed, but said
        let other = (0..BINDS.len()).find(|&k| k != j && keybinds::key(k) == vk);
        self.note = match other {
            Some(k) => format!("{} IS ALSO {}", keybinds::name(vk), BINDS[k].label.trim_start_matches("KEY: ")),
            None => format!("{} IS NOW {}", BINDS[j].label.trim_start_matches("KEY: "), keybinds::name(vk)),
        };
    }

    /// A key pressed while the menu waited for one for control `j`.
    fn captured(&mut self, j: usize, vk: u8) {
        self.stop_capture();
        if vk == 0x1B {
            self.note = "KEY NOT CHANGED".to_owned();
        } else if keybinds::usable(vk) {
            self.bind(j, Some(vk));
        } else {
            self.note = "THAT KEY CANNOT BE USED".to_owned();
        }
    }

    /// Stops waiting for a key.
    fn stop_capture(&mut self) {
        self.capturing = None;
        CAPTURE.store(false, Ordering::Relaxed);
    }

    /// A setting the build reads at each use: changed in this run's environment at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Off (0) or the frames shown for each one rendered, from the next present on.
            "VI_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "VI_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VI_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = "NO FOLDER FOR THE SETTINGS FILE".to_owned();
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VI_"))
            .collect();
        // the settings, then the keys, by the same places as `values`
        let vars = ITEMS.iter().map(|i| i.var).chain(BINDS.iter().map(|b| b.var));
        for (i, var) in vars.enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != var);
            kept.push((var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("VI_MENU_FILE").is_some() {
                    "SAVED. APPLIES AT THE NEXT START"
                } else {
                    // Started some other way (a script, another launcher): the file `vi-runtime play`
                    // reads at every start, which this start did not.
                    "SAVED. APPLIES WHEN VI.EXE STARTS THE GAME"
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "COULD NOT SAVE THE SETTINGS FILE".to_owned();
                false
            }
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run.
    /// `preload`: the launcher makes every shader first (`VI_PRELOAD=1`, for that start alone).
    fn restart(&mut self, preload: bool) {
        let Some(play) = std::env::var_os("VI_MENU_PLAY") else {
            self.note = "SAVED. START THE LAUNCHER AGAIN YOURSELF".to_owned();
            return;
        };
        let play = play.to_string_lossy().replace('\'', "''");
        let args = get("VI_MENU_ARGS");
        // The preload is asked by VI_PRELOAD=1, which both launchers read (vi-runtime.exe's is
        // `--preload`, the script's `-Preload`: the script's flag given to vi-runtime.exe was refused,
        // and the window closed before it could be read, 2026-11-27). A launcher that fails keeps
        // its window until Enter.
        let command = format!(
            "Start-Sleep 3; {}& '{play}' {args}; if ($LASTEXITCODE) {{ Read-Host 'The start failed (see above). Press Enter to close this window' }}",
            if preload { "$env:VI_PRELOAD='1'; " } else { "" }
        );
        match new_console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"", command.replace('"', "\\\""))) {
            Ok(()) => {
                tracing::info!(command, preload, "settings menu: restarting");
                // Ended at once: std::process::exit runs the DLLs' unloading, which with
                // Streamline loaded did not come back (a windowless leftover process).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SAVED, BUT THE RESTART FAILED".to_owned();
            }
        }
    }

    /// The warm-up start ([`warmup_seconds`]): once the game has drawn whole
    /// scenes for that long, this exe is marked as warmed up
    /// (`VI_WARMUP_MARK`) and the game starts again. The time counts
    /// from the first frame of [`SCENE_DRAWS`] draws or more, not from the
    /// start: a player who waited on the title screen ("press A", about ten
    /// draws a frame) was restarted after 20 seconds and still had the 14 fps
    /// first run after it (2026-11-27).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("VI_WARMUP_MARK"));
        if !mark.as_os_str().is_empty() {
            if let Some(dir) = mark.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&mark, "this vi-runtime.exe was warmed up (its first start, then a restart)\r\n");
        }
        tracing::info!(seconds, mark = %mark.display(), "first start of this vi-runtime.exe: warmed up; the game starts again");
        self.restart(false);
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = "RESET. PLAY DEFAULTS AT THE NEXT START".to_owned();
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = "SAVED. ON NOW".to_owned();
        }
    }

    /// A frame was presented: the keys pressed since the last one.
    pub(super) fn frame(&mut self) {
        self.warmup();
        let pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        if pressed.is_empty() {
            return;
        }
        let total = TOTAL;
        for vk in pressed {
            let open = Self::open();
            // waiting for a key: only the keys the capture saw count, and F1
            if let Some(j) = self.capturing {
                if vk & CAPTURED != 0 {
                    self.captured(j, (vk & 0xFF) as u8);
                    self.changed = true;
                    continue;
                }
                if vk != VK_F1 {
                    continue;
                }
                self.stop_capture();
            }
            // (one seen by a capture that has just ended)
            if vk & CAPTURED != 0 {
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a preload.
            let confirmed = self.note == CONFIRM_PRELOAD;
            if confirmed {
                self.note.clear();
            }
            match vk {
                VK_UP => self.at = (self.at + total - 1) % total,
                VK_DOWN => self.at = (self.at + 1) % total,
                VK_LEFT if self.at < ITEMS.len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_LEFT | VK_RIGHT if bind_at(self.at).is_some() => self.bind(self.at - ITEMS.len(), None),
                VK_RETURN if bind_at(self.at).is_some() => {
                    self.capturing = bind_at(self.at);
                    CAPTURE.store(true, Ordering::Relaxed);
                    self.note = "PRESS THE NEW KEY. ESC KEEPS THE OLD ONE".to_owned();
                }
                VK_RETURN => match self.at - ITEMS.len() - BINDS.len() {
                    0 => {
                        if self.save() {
                            self.restart(false);
                        }
                    }
                    1 => {
                        self.save();
                    }
                    PRELOAD if !confirmed => self.note = CONFIRM_PRELOAD.to_owned(),
                    PRELOAD => {
                        if self.save() {
                            self.restart(true);
                        }
                    }
                    3 => self.reset(),
                    _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
                },
                _ => {}
            }
            self.changed = true;
        }
    }

    /// Records the copy of the box onto `back` (in the copy-destination state).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed {
            return;
        }
        // Closed: the frame-rate line in the top left corner, if it is wanted and there is a rate.
        let open = Self::open();
        let line = if open { None } else { fps_line() };
        if !open && line.is_none() {
            return;
        }
        let layout = if open {
            let Some(layout) = Layout::fit(width, height) else { return };
            Some(layout)
        } else {
            None
        };
        let (x, y, w, h, scale) = if let Some(layout) = layout {
            (layout.margin, layout.margin, layout.width * layout.scale, layout.height() * layout.scale, layout.scale)
        } else {
            let scale = (height / 540).max(1);
            let (w, h) = corner_size(line.as_deref().unwrap_or_default());
            (0, 0, (w * scale).min(width), (h * scale).min(height), scale)
        };
        if w == 0 || h == 0 {
            return;
        }
        // Our own copies are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        if self.painted != line {
            self.painted.clone_from(&line);
            self.changed = true;
        }
        if self.layout != layout {
            self.layout = layout;
            self.changed = true;
        }
        let Some(mut buffers) = self.buffers.take() else { return };
        if std::mem::take(&mut self.changed) {
            buffers.write(|canvas| {
                if let Some(layout) = layout {
                    self.paint(canvas, layout, format);
                } else if let (Some(line), Some(colours)) = (line.as_deref(), colours(format)) {
                    paint_corner(canvas, line, colours);
                }
            });
        }
        let list = &list.list;
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size(scale).0, Height: size(scale).1, Depth: 1, RowPitch: buffers.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
        self.buffers = Some(buffers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybinds::control as bind;

    fn fixture() -> Menu {
        let values = vec![String::new(); ITEMS.len() + BINDS.len()];
        Menu {
            started: values.clone(),
            values,
            at: 0,
            note: String::new(),
            changed: false,
            painted: None,
            layout: None,
            buffers: None,
            failed: false,
            capturing: None,
        }
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        let home = std::env::temp_dir().join(format!("vi-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("VI_MENU_FILE");
            std::env::set_var("VI_HOME", &home);
        }
        let mut menu = fixture();
        let dlss = ITEMS.iter().position(|i| i.var == "VI_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("vi-settings.txt")).expect("saved without a save line");
        assert!(text.contains("VI_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, "SAVED. APPLIES WHEN VI.EXE STARTS THE GAME");
        // Every note fits the box and has its letters.
        for note in [menu.note.as_str(), "SAVED. ON NOW", "SAVED. APPLIES AT THE NEXT START", "NO FOLDER FOR THE SETTINGS FILE"] {
            assert!(note.len() <= COLUMNS as usize, "{note}");
            assert!(note.bytes().all(|c| glyph(c) != glyph(b'#')), "{note}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_row_has_a_label_and_its_characters_have_a_picture() {
        let mut menu = fixture();
        for at in 0..TOTAL {
            menu.at = at;
            menu.capturing = bind_at(at);
            let row = menu.row(at);
            assert!(!row.label.is_empty());
            for line in [row.label, row.value.as_str()] {
                for c in line.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                }
            }
        }
    }

    #[test]
    fn loading_lines_have_a_picture_for_every_character() {
        // constructed numbers, all four lines shown
        let text = crate::loading::render([1234, 5, 6, 7]);
        for c in text.bytes().filter(|&c| c != b'\n') {
            assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{}", c as char);
        }
        let longest = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0);
        assert!(longest <= COLUMNS as usize, "{text}");
    }

    #[test]
    fn fits_in_the_upper_left_and_keeps_every_selected_row_visible() {
        let mut menu = fixture();
        for (width, height) in [(1920, 1080), (5120, 1440), (640, 360), (320, 180), (96, 93)] {
            let layout = Layout::fit(width, height).expect("fits");
            assert!(layout.width * layout.scale + 2 * layout.margin <= width);
            assert!(layout.height() * layout.scale + 2 * layout.margin <= height);
            assert!(layout.margin > 0 || width < PANEL_WIDTH + 2 * MARGIN);
            for at in 0..TOTAL {
                let first = layout.first_row(at);
                assert!((first..first + layout.rows).contains(&at), "{at} not in {layout:?}");
            }
            menu.at = TOTAL - ACTIONS.len() + PRELOAD;
            menu.note = CONFIRM_PRELOAD.to_owned();
            let (w, h) = size(layout.scale);
            let pitch = (w * 4).next_multiple_of(256) as usize;
            let mut pixels = vec![0; pitch * h as usize];
            let mut canvas = Canvas { pixels: &mut pixels, pitch, bytes: 4, scale: layout.scale };
            menu.paint(&mut canvas, layout, DXGI_FORMAT_R8G8B8A8_UNORM);
            let bottom = (layout.height() * layout.scale - 1) as usize * pitch;
            let last = (layout.width * layout.scale - 1) as usize * 4;
            assert_eq!(pixels[bottom + last + 3], 255);
        }
        assert!(Layout::fit(1, 1).is_none());
        assert_eq!(ACTIONS[PRELOAD], "PRELOAD SHADERS (RESTARTS THE GAME)");
        assert!(text_width(CONFIRM_PRELOAD) <= PANEL_WIDTH - 24);
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = fixture();
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).chain(BINDS.iter().map(|_| String::new())).collect();
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn every_key_name_and_note_has_a_picture() {
        let mut menu = fixture();
        // each usable key on the longest label, and the note it leaves
        for vk in (0..=0xFF_u8).filter(|&vk| keybinds::usable(vk)) {
            menu.values[ITEMS.len() + bind::RIGHT_STICK_RIGHT] = keybinds::value(vk);
            menu.at = ITEMS.len() + bind::RIGHT_STICK_RIGHT;
            menu.note = format!("{} IS ALSO {}", keybinds::name(vk), "RIGHT STICK RIGHT");
            let row = menu.row(menu.at);
            for line in [row.label, row.value.as_str(), &menu.note] {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                for c in line.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                }
            }
        }
    }

    #[test]
    fn a_saved_key_reads_back_and_the_default_saves_as_unset() {
        assert_eq!(bound_key(bind::A, ""), BINDS[bind::A].default);
        assert_eq!(bound_key(bind::A, &keybinds::value(b'P')), b'P');
        assert_eq!(bound_key(bind::A, "nonsense"), BINDS[bind::A].default);
    }
}
