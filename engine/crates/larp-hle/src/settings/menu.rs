//! The settings menu over the game: toggled with F1, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). While it is open, and
//! until everything is let go after it closes, the title is given no pad
//! or keyboard input. Drawn by `larp_gpu::overlay`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use larp_game::settings::{Page, SpeakerControl, Target, When};
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use crate::modules::gameinput::mnk;
use crate::vehicle::AutoCenterMode;

use super::{Pick, QUEUED, State, file, save, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F6 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;
/// Circle/B closes the menu even during an edit or rebind.
pub const PAD_CLOSE: u32 = 0x400;
// Win32 delivers each press even when it begins and ends between input polls.
static FRAME_GENERATION_TOGGLE: AtomicBool = AtomicBool::new(false);

pub(crate) fn queue_frame_generation_toggle() {
    FRAME_GENERATION_TOGGLE.fetch_xor(true, Ordering::Relaxed);
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 2;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

const PAGES: [Page; 2] = [Page::Picture, Page::Untested];
const CONTROLS_PAGE: usize = 2;
const PAGE_COUNT: usize = 3;

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050,
    0.0060,
];

const STICK_SENS_STEPS: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];

#[derive(Clone, Copy, Debug)]
enum ControlRow {
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    PromptStyle,
    Bind(usize),
    ResetDefaults,
}

fn control_rows() -> Vec<ControlRow> {
    let mut rows = vec![
        ControlRow::AimSensitivity,
        ControlRow::StickSensitivity,
        ControlRow::InvertY,
        ControlRow::SprintMode,
        ControlRow::KeyboardDriving,
        ControlRow::VehicleAutoCenter,
        ControlRow::NativeActions,
        ControlRow::WheelWeaponSwitch,
        ControlRow::PromptStyle,
    ];
    for i in 0..mnk::CONTROLS.len() {
        rows.push(ControlRow::Bind(i));
    }
    rows.push(ControlRow::ResetDefaults);
    rows
}

fn nearest_idx(steps: &[f32], cur: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - cur).abs().total_cmp(&(*b - cur).abs()))
        .map_or(0, |(i, _)| i)
}

#[derive(Clone, Copy, Debug)]
struct Rebind {
    control_idx: usize,
    /// Wait for the Enter/A press that started rebinding to be released first.
    wait_release: bool,
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; PAGE_COUNT],
    top: [usize; PAGE_COUNT],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default on settings pages).
    edit: Option<usize>,
    /// While listening for a key or Mouse1..Mouse5 click to rebind.
    rebind: Option<Rebind>,
    /// Swallow keys until all keys are released after a rebind finishes.
    rebind_swallow: bool,
    previous_frame_generation: u32,
    lemon_resume_count: u32,
    /// Header keyboard focus, and whether the restart confirmation is armed.
    restart: Option<bool>,
    /// What was held at the last poll.
    held: u32,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    /// A line for the next panel (status / feedback note).
    note: Option<String>,
}

fn lemon_resume_from_launch(value: &str) -> u32 {
    match value.trim().parse::<u32>() {
        Ok(multiplier @ (2 | 3 | 4 | 6)) => multiplier - 1,
        _ => 1,
    }
}

impl Menu {
    pub(super) fn with_launch_preferences() -> Self {
        let resume = std::env::var("VI_FG_RESUME_MULTIPLIER").unwrap_or_default();
        Self { lemon_resume_count: lemon_resume_from_launch(&resume), ..Self::default() }
    }
}

fn frame_control(target: Target) -> bool {
    matches!(target, Target::FrameGenerator | Target::FrameGeneration)
}

fn live_control(target: Target) -> bool {
    frame_control(target) || matches!(target, Target::Speaker(_))
}

fn on_page(s: &State, page: usize) -> Vec<usize> {
    let mut list: Vec<_> = (0..s.opts.len())
        .filter(|&i| s.opts[i].def.page == PAGES[page] && !s.opts[i].def.at_launch())
        .collect();
    list.sort_by_key(|&i| match s.opts[i].def.target {
        Target::FrameGenerator => 0,
        Target::FrameGeneration => 1,
        Target::Speaker(SpeakerControl::Output) => 2,
        Target::Speaker(SpeakerControl::Gain) => 3,
        Target::Speaker(SpeakerControl::Scanner) => 4,
        _ => 5,
    });
    list
}

fn pinned_rows(s: &State, list: &[usize]) -> usize {
    list.iter().take_while(|&&i| frame_control(s.opts[i].def.target)).count()
}

/// The header controls stay put while rendering and hit-testing the ordinary rows.
fn visible_option_at(slot: usize, top: usize, pinned: usize) -> usize {
    if slot < pinned { slot } else { top + slot }
}

fn settings_scroll_top(at: usize, top: usize, pinned: usize) -> usize {
    if at < pinned { top } else { top.clamp((at + 1).saturating_sub(VISIBLE), at - pinned) }
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

fn xess_choice(opt: &super::Opt) -> bool {
    opt.def.target == Target::FrameGenerator
        && opt.env.as_ref().map(|(_, value)| *value)
            .or_else(|| opt.wanted.map(|i| opt.def.choices[i].value)) == Some(4.0)
}

fn xess_pending(s: &State) -> bool {
    s.opts.iter().any(xess_choice)
}

fn control_when(s: &State, opt: &super::Opt) -> When {
    let uses_xess = match opt.def.target {
        Target::FrameGenerator => xess_choice(opt),
        Target::FrameGeneration => xess_pending(s),
        _ => false,
    };
    if frame_control(opt.def.target) && (uses_xess || larp_gpu::dlssfg::xess_requires_restart()) {
        return When::Start("XeSS frame generation configures the swap chain at startup");
    }
    opt.when(s.live)
}

/// Lemon accepts its supported SDR counts while its worker prepares pipelines.
/// For XeSS, the driver clamps the saved count to the adapter's limit at startup.
fn frame_generation_cap(s: &State) -> u32 {
    use larp_gpu::dlssfg;
    if xess_pending(s) {
        return 3;
    }
    if !dlssfg::can_enable_now() {
        return 0;
    }
    match dlssfg::offered() {
        Ok((_, cap)) => cap,
        Err(_) if dlssfg::lemon_selected() => dlssfg::resume_count(u32::MAX),
        Err(_) => 0,
    }
}

/// Show the factor within the current backend's limit. The saved request
/// stays independent, so selecting another method does not overwrite it.
fn displayed_pick(opt: &super::Opt, fg_cap: u32) -> Pick {
    if opt.def.target != Target::FrameGeneration {
        return opt.wanted;
    }
    let wanted = opt.wanted.unwrap_or(0);
    if fg_cap == 0 {
        return Some(wanted);
    }
    let count = opt.def.choices[wanted].value.min(f64::from(fg_cap));
    opt.def.choices.iter().rposition(|choice| choice.value <= count)
}

/// Native / DLAA asserts on Series S. Generated factors depend on the
/// selected backend, and Off already represents the factor's default.
fn hidden(def: &larp_game::settings::Setting, at: usize, fg_cap: u32) -> bool {
    match def.target {
        Target::Speaker(_) => at == 0,
        Target::FrameGeneration => pick(at).is_none_or(|i| def.choices[i].value > f64::from(fg_cap)),
        Target::UpscalerScale => {
            pick(at).is_some_and(|i| def.choices[i].value >= 0.98)
                && larp_gpu::console::current() == larp_gpu::console::Console::SeriesS
        }
        _ => false,
    }
}

fn option_text(opt: &super::Opt, selection: Pick) -> String {
    use larp_gpu::dlssfg::Generator;
    if opt.def.key == "frame_rate" {
        match selection.map(|i| opt.def.choices[i].text) {
            Some("0") => return "Display refresh".to_owned(),
            Some("1000") => return "Uncapped".to_owned(),
            _ => {}
        }
    }
    match opt.def.target {
        Target::FrameGenerator => {
            match selection.map(|i| opt.def.choices[i].value as u32) {
                Some(1) => Generator::Dlss.name(),
                Some(2) => Generator::Fsr.name(),
                Some(3) => Generator::Lemon.name(),
                Some(4) => "XeSS FG",
                _ => "Auto",
            }
            .to_owned()
        }
        Target::FrameGeneration if selection.is_none_or(|i| opt.def.choices[i].value == 0.0) => {
            "Off".to_owned()
        }
        _ => opt.text(selection),
    }
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those
/// the menu leaves out.
fn step_choice(def: &larp_game::settings::Setting, from: usize, step: usize, n: usize, fg_cap: u32) -> usize {
    // A held arrow should never jump from the quietest level to maximum.
    if def.target == Target::Speaker(SpeakerControl::Gain) {
        return if step == 1 { (from + 1).min(n - 1) } else { from.saturating_sub(1).max(1) };
    }
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(def, at, fg_cap) {
            break;
        }
    }
    at
}

/// The menu's share of a poll of the input (without raw keyboard keys).
pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

/// The menu's share of a poll of the input: `held` actions, `anything` pressed,
/// and `raw_vks` (currently held keyboard virtual keys for live key rebinding).
/// Returns true if the title is to get no input from this poll.
pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    let toggle_frame_generation = FRAME_GENERATION_TOGGLE.swap(false, Ordering::Relaxed);
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };

    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if s.menu.open && pressed & (PAD_CLOSE | TOGGLE) != 0 {
        close(s);
        return true;
    }

    // While listening for a rebind, capture the next keyboard key or Mouse1..Mouse5 click.
    if s.menu.open
        && let Some(mut rb) = s.menu.rebind
    {
        if rb.wait_release {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if (held & CONFIRM) == 0 && raw_vks.is_empty() {
                rb.wait_release = false;
                s.menu.rebind = Some(rb);
                mnk::set_capturing_rebind(true);
            }
            return true;
        }
        let is_modifier = |vk: u8| matches!(vk, 0x10..=0x12 | 0xA0..=0xA5);
        let key_vk = mnk::take_rebind_mouse_vk()
            .or_else(|| raw_vks.iter().copied().find(|&vk| vk != 0 && !is_modifier(vk)))
            .or_else(|| raw_vks.iter().copied().find(|&vk| vk != 0));
        if let Some(vk) = key_vk {
            mnk::set_capturing_rebind(false);
            if vk == 0x70 /* VK_F1 */ {
                close(s);
                return true;
            }
            s.menu.rebind = None;
            s.menu.rebind_swallow = true;
            let meta = mnk::CONTROLS[rb.control_idx];
            if vk == 0x1B /* Esc */ {
                s.menu.note = Some("Rebind cancelled.".to_owned());
            } else if vk == 0x2E /* Delete */ {
                s.menu.note = Some(match mnk::set_binding(meta.key, None) {
                    Ok(path) => format!(
                        "Cleared {} (saved {}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Cleared {}, could not save ({e}).", meta.label),
                });
            } else {
                let name = mnk::vk_name(vk);
                s.menu.note = Some(match mnk::set_binding(meta.key, Some(vk)) {
                    Ok(path) => format!(
                        "Bound {} -> {name} ({}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not bind {} -> {name} ({e}).", meta.label),
                });
            }
            show(s);
        }
        return true;
    }

    if s.menu.open && s.menu.rebind_swallow {
        let _ = mnk::take_rebind_mouse_vk();
        if raw_vks.is_empty() && held == 0 {
            s.menu.rebind_swallow = false;
        }
        return true;
    }

    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if toggle_frame_generation
        && std::env::var("VI_FG_HOTKEY").or_else(|_| std::env::var("LARP_FG_HOTKEY")).as_deref() != Ok("0")
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FrameGeneration && o.env.is_none())
    {
        if larp_gpu::dlssfg::xess_requires_restart() || xess_pending(s) {
            s.menu.note = Some("Change XeSS frame generation in F1 and restart the game.".to_owned());
            if s.menu.open {
                show(s);
            } else {
                println!("settings       F2: XeSS frame generation needs a restart.");
            }
        } else {
            toggle_live_frame_generation(s, o);
        }
    }
    if pressed & TOGGLE != 0 {
        s.menu.open = true;
        s.menu.swallow = false;
        show(s);
        return true;
    }
    if !s.menu.open {
        if s.menu.swallow && anything {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        if let Some(armed) = s.menu.restart {
            if act & CONFIRM != 0 {
                if armed {
                    drop(guard);
                    crate::modules::lifecycle::restart();
                    return true;
                }
                s.menu.restart = Some(true);
            } else if act & (BACK | DIRECTIONS | PREV_PAGE | NEXT_PAGE) != 0 {
                s.menu.restart = None;
            }
            show(s);
            return true;
        }
        if act & UP != 0
            && s.menu.edit.is_none()
            && s.menu.cursor[s.menu.page] == 0
            && restart_available()
        {
            s.menu.restart = Some(false);
            show(s);
            return true;
        }
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    }
    true
}

fn restart_available() -> bool {
    static AVAILABLE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("VI_RESTART_THROUGH_LAUNCHER").as_deref() == Ok("1"));
    *AVAILABLE
}

pub(crate) fn click_vi_menu(hit: overlay::MenuHit) {
    use overlay::MenuHit;
    let mut guard = state();
    let Some(s) = guard.as_mut().filter(|s| s.menu.open) else { return };
    if hit == MenuHit::Close {
        close(s);
        return;
    }
    if s.menu.rebind.is_some() {
        return;
    }
    if hit == MenuHit::Restart && restart_available() {
        if s.menu.restart == Some(true) {
            drop(guard);
            crate::modules::lifecycle::restart();
            return;
        }
        s.menu.edit = None;
        s.menu.restart = Some(true);
        show(s);
        return;
    }
    s.menu.restart = None;
    let page = s.menu.page;
    let editing = s.menu.edit.is_some();
    match hit {
        MenuHit::Tab(tab) if tab < PAGE_COUNT => {
            s.menu.edit = None;
            s.menu.note = None;
            s.menu.page = tab;
        }
        MenuHit::Row(row) if row < VISIBLE => {
            let (len, pinned) = if page == CONTROLS_PAGE {
                (control_rows().len(), 0)
            } else {
                let list = on_page(s, page);
                (list.len(), pinned_rows(s, &list))
            };
            let at = visible_option_at(row, s.menu.top[page], pinned);
            if at >= len {
                return;
            }
            if s.menu.cursor[page] == at {
                act_on(s, CONFIRM);
            } else {
                s.menu.cursor[page] = at;
                s.menu.edit = None;
                s.menu.note = None;
            }
        }
        MenuHit::Previous => act_on(s, PREV_PAGE | if editing { LEFT } else { 0 }),
        MenuHit::Apply => act_on(s, CONFIRM),
        MenuHit::Next => act_on(s, NEXT_PAGE | if editing { RIGHT } else { 0 }),
        _ => return,
    }
    if s.menu.open {
        show(s);
    }
}

fn close(s: &mut State) {
    mnk::set_capturing_rebind(false);
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.rebind = None;
    s.menu.rebind_swallow = false;
    s.menu.restart = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = true;
    overlay::hide();
}

fn control_choice_count(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => AIM_SENS_STEPS.len(),
        ControlRow::StickSensitivity => STICK_SENS_STEPS.len(),
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::WheelWeaponSwitch => 2,
        ControlRow::SprintMode => mnk::SprintMode::ALL.len(),
        ControlRow::VehicleAutoCenter => 3,
        ControlRow::PromptStyle => mnk::PromptMode::ALL.len(),
        ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_current_idx(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => nearest_idx(AIM_SENS_STEPS, mnk::aim_sensitivity()),
        ControlRow::StickSensitivity => nearest_idx(STICK_SENS_STEPS, mnk::stick_sensitivity()),
        ControlRow::InvertY => usize::from(mnk::invert_y()),
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .iter()
            .position(|&m| m == mnk::sprint_mode())
            .unwrap_or(0),
        ControlRow::KeyboardDriving => usize::from(mnk::keyboard_driving_setting()),
        ControlRow::VehicleAutoCenter => match mnk::vehicle_auto_center_mode() {
            AutoCenterMode::Off => 0,
            AutoCenterMode::Auto => 1,
            AutoCenterMode::On => 2,
        },
        ControlRow::NativeActions => usize::from(mnk::native_actions_enabled()),
        ControlRow::WheelWeaponSwitch => usize::from(mnk::wheel_weapon_switch_enabled()),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .iter()
            .position(|&m| m == mnk::prompt_mode())
            .unwrap_or(0),
        ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_choice_text(row: ControlRow, idx: usize) -> String {
    match row {
        ControlRow::AimSensitivity => {
            format!("{:.4}", AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)])
        }
        ControlRow::StickSensitivity => {
            format!("{:.3}", STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)])
        }
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::WheelWeaponSwitch => {
            if idx != 0 { "on" } else { "off" }.to_owned()
        }
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::VehicleAutoCenter => match idx {
            0 => "off",
            1 => "auto (1.5s)",
            _ => "on",
        }
        .to_owned(),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::Bind(_) | ControlRow::ResetDefaults => String::new(),
    }
}

fn apply_control_choice(s: &mut State, row: ControlRow, idx: usize) {
    let file_label = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bindings.ini")
            .to_owned()
    };
    let res = match row {
        ControlRow::AimSensitivity => {
            let v = AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)];
            mnk::set_aim_sensitivity(v).map(|p| format!("AimSensitivity -> {v:.4} ({})", file_label(&p)))
        }
        ControlRow::StickSensitivity => {
            let v = STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)];
            mnk::set_stick_sensitivity(v).map(|p| format!("Sensitivity -> {v:.3} ({})", file_label(&p)))
        }
        ControlRow::InvertY => {
            let on = idx != 0;
            mnk::set_invert_y(on).map(|p| {
                format!("InvertY -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::SprintMode => {
            let mode = mnk::SprintMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_sprint_mode(mode)
                .map(|p| format!("SprintMode -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::KeyboardDriving => {
            let on = idx != 0;
            mnk::set_keyboard_driving(on).map(|p| {
                format!("KeyboardDriving -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::VehicleAutoCenter => {
            let mode = match idx {
                0 => AutoCenterMode::Off,
                1 => AutoCenterMode::Auto,
                _ => AutoCenterMode::On,
            };
            mnk::set_vehicle_auto_center_mode(mode)
                .map(|p| format!("VehicleAutoCenter -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::NativeActions => {
            let on = idx != 0;
            mnk::set_native_actions_enabled(on).map(|p| {
                format!("NativeActions -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::WheelWeaponSwitch => {
            let on = idx != 0;
            mnk::set_wheel_weapon_switch_enabled(on).map(|p| {
                format!(
                    "WheelWeaponSwitch -> {} ({})",
                    if on { "on" } else { "off" },
                    file_label(&p)
                )
            })
        }
        ControlRow::PromptStyle => {
            let mode = mnk::PromptMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_prompt_mode(mode).map(|p| {
                format!("Prompts -> {} (next start, {})", mode.as_str(), file_label(&p))
            })
        }
        ControlRow::Bind(_) | ControlRow::ResetDefaults => return,
    };
    s.menu.note = Some(match res {
        Ok(msg) => msg,
        Err(e) => format!("Could not save bindings.ini ({e})."),
    });
}

fn act_on_controls(s: &mut State, act: u32) {
    let list = control_rows();
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let Some(&row) = list.get(at) else { return };
    s.menu.note = None;

    if let Some(e) = s.menu.edit {
        let n = control_choice_count(row).max(1);
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            apply_control_choice(s, row, e);
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }

    if act & UP != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (s.menu.page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (s.menu.page + 1) % PAGE_COUNT;
    } else if act & CONFIRM != 0 {
        if !mnk::enabled() {
            s.menu.note = Some("Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax).".to_owned());
            return;
        }
        match row {
            ControlRow::Bind(i) => {
                s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true });
                return;
            }
            ControlRow::ResetDefaults => {
                s.menu.note = Some(match mnk::reset_defaults() {
                    Ok(p) => format!(
                        "Reset controls to defaults ({}).",
                        p.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not reset bindings.ini ({e})."),
                });
            }
            _ => s.menu.edit = Some(control_current_idx(row)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }

    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

fn act_on(s: &mut State, act: u32) {
    let page = s.menu.page;
    if page == CONTROLS_PAGE {
        act_on_controls(s, act);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let opt = &s.opts[o];
        let def = opt.def;
        let live = live_control(def.target);
        let fg_cap = if def.target == Target::FrameGeneration { frame_generation_cap(s) } else { 0 };
        let n = def.choices.len() + 1;
        let from = if live { index(displayed_pick(opt, fg_cap)) } else { e };
        let step = if act & (UP | LEFT) != 0 {
            Some(n - 1)
        } else if act & (DOWN | RIGHT) != 0 {
            Some(1)
        } else {
            None
        };
        if let Some(step) = step {
            let next = step_choice(def, from, step, n, fg_cap);
            if live && next != from {
                change(s, o, pick(next));
            }
            s.menu.edit = Some(next);
        } else if act & (CONFIRM | BACK) != 0 {
            s.menu.edit = None;
            if !live && act & CONFIRM != 0 && !hidden(def, e, fg_cap) {
                change(s, o, pick(e));
            }
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (page + 1) % PAGE_COUNT;
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => s.menu.edit = Some(index(s.opts[o].wanted)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    if page == s.menu.page {
        let pinned = pinned_rows(s, &list);
        s.menu.top[page] = settings_scroll_top(s.menu.cursor[page], s.menu.top[page], pinned);
    }
}

fn toggle_live_frame_generation(s: &mut State, o: usize) {
    let asked = larp_gpu::dlssfg::asked();
    let wanted = if asked != 0 {
        0
    } else {
        let previous = if larp_gpu::dlssfg::lemon_selected() {
            s.menu.lemon_resume_count
        } else {
            s.menu.previous_frame_generation
        };
        larp_gpu::dlssfg::resume_count(previous)
    };
    if (wanted == 0 || larp_gpu::dlssfg::can_enable_now())
        && let Some(pick) = s.opts[o].def.choices.iter().position(|c| c.value == f64::from(wanted))
    {
        change(s, o, Some(pick));
        if wanted == 0 {
            println!("settings       F2: Frame generation off.");
        } else {
            println!("settings       F2: {}", larp_gpu::dlssfg::status());
        }
        if s.menu.open {
            show(s);
        }
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let xess = xess_pending(s);
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    let from = opt.wanted;
    opt.wanted = to;
    if matches!(def.target, Target::Speaker(_)) {
        opt.running = to;
        super::speaker::apply(&s.opts);
        println!("settings       menu: {} {} -> {} (live)", def.key, was, s.opts[o].text(to));
        return;
    }
    if def.target == Target::FrameGeneration {
        let count = |pick: Pick| pick.map_or(0, |index| def.choices[index].value as u32);
        let asked = count(to);
        let remember = if asked == 0 { count(from) } else { asked };
        let multiplier = if asked == 0 {
            0
        } else if xess {
            asked.min(3) + 1
        } else {
            larp_gpu::dlssfg::resume_count(asked) + 1
        };
        if xess {
            overlay::persist_live_values(&[("VI_FRAMEGEN", multiplier)]);
        } else if larp_gpu::dlssfg::lemon_selected() {
            if remember != 0 {
                s.menu.lemon_resume_count = larp_gpu::dlssfg::resume_count(remember);
            }
            overlay::persist_live_values(&[
                ("VI_FRAMEGEN", multiplier),
                ("VI_FG_RESUME_MULTIPLIER", s.menu.lemon_resume_count.max(1) + 1),
            ]);
        } else {
            if remember != 0 {
                s.menu.previous_frame_generation = larp_gpu::dlssfg::resume_count(remember);
            }
            overlay::persist_live_values(&[("VI_FRAMEGEN", multiplier)]);
        }
    }
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = match save(&s.path, &s.file.text()) {
        Ok(()) => format!("written to {}", s.path.display()),
        Err(e) => format!("not written to {} ({e})", s.path.display()),
    };
    let when = control_when(s, &s.opts[o]);
    let opt = &mut s.opts[o];
    let when = match when {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

fn title_bar(s: &State, page: usize) -> [Row; 2] {
    let mut header = vec![span(1, "VI Settings", Tone::Heading)];
    if restart_available() {
        let label = if s.menu.restart == Some(true) { "Confirm restart" } else { "Restart now" };
        let tone = if s.menu.restart.is_some() { Tone::Value } else { Tone::Text };
        header.push(span(54, label, tone));
    }
    [
        row(Band::Header, header),
        row(Band::Tabs { column: page as u16 }, ["Picture", "Untested", "Controls"]
            .into_iter().enumerate()
            .map(|(i, name)| span(i as u16, name, if i == page { Tone::Value } else { Tone::Dim }))
            .collect()),
    ]
}

fn control_row_view(r: ControlRow) -> (&'static str, String, &'static str, &'static str) {
    match r {
        ControlRow::AimSensitivity => (
            "Aim sensitivity",
            format!("{:.4}", mnk::aim_sensitivity()),
            "now",
            "1:1 native mouse sensitivity (rad/count). Hotkeys: [ / ] adjust live.",
        ),
        ControlRow::StickSensitivity => (
            "Stick sensitivity",
            format!("{:.3}", mnk::stick_sensitivity()),
            "now",
            "Mouse-to-right-stick speed (used on weapon wheel and Alt RightStickMouse).",
        ),
        ControlRow::InvertY => (
            "Invert Y",
            if mnk::invert_y() { "on" } else { "off" }.to_owned(),
            "now",
            "Invert vertical 1:1 mouse aiming.",
        ),
        ControlRow::SprintMode => (
            "Sprint mode",
            mnk::sprint_mode().as_str().to_owned(),
            "now",
            "Optional Auto-Sprint mode: tap (auto-tap A), holda (hold A), click/hold (LS for Standard FPS).",
        ),
        ControlRow::KeyboardDriving => (
            "Keyboard driving",
            if mnk::keyboard_driving_setting() { "on" } else { "off" }.to_owned(),
            "now",
            "W/S gas/brake, Shift/Ctrl lean, Space handbrake (boats keep jump), Q/E aircraft yaw. F5 toggles.",
        ),
        ControlRow::VehicleAutoCenter => (
            "Vehicle auto-center",
            match mnk::vehicle_auto_center_mode() {
                AutoCenterMode::Off => "off",
                AutoCenterMode::Auto => "auto (1.5s)",
                AutoCenterMode::On => "on",
            }
            .to_owned(),
            if crate::vehicle::auto_center_hook_active() { "now" } else { "next start" },
            "Vehicle follow camera: auto (1.5s mouse hold), off (never), or on (stock). F8 cycles live.",
        ),
        ControlRow::NativeActions => (
            "Native PC actions",
            if mnk::native_actions_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "VI controls: wheel weapon switch, H headlights, G quick-throw, X shoulder, Ctrl dive, RMB car aim.",
        ),
        ControlRow::WheelWeaponSwitch => (
            "Wheel weapon switch",
            if mnk::wheel_weapon_switch_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Scroll wheel cycles weapons on foot and items inside Weapon Wheel (Map zoom and Menus unaffected).",
        ),
        ControlRow::PromptStyle => (
            "Button prompts",
            mnk::prompt_mode().as_str().to_owned(),
            "next start",
            "Auto follows the last input device. PlayStation, Xbox and keyboard keep a fixed icon style.",
        ),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            (m.label, mnk::format_binding(m.key), "rebind", m.about)
        }
        ControlRow::ResetDefaults => (
            "Reset controls to defaults",
            "press Enter".to_owned(),
            "now",
            "Restore all default Mouse & Keyboard settings and bindings in bindings.ini.",
        ),
    }
}

fn show_controls(s: &State) {
    let list = control_rows();
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let top = s.menu.top[CONTROLS_PAGE];
    let mut rows = Vec::new();
    rows.extend(title_bar(s, CONTROLS_PAGE));
    rows.push(row(
        Band::Plain,
        vec![
            span(1, "Live Mouse & Keyboard (set in-game Controls preset to Classic).", Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());

    for slot in 0..VISIBLE {
        let Some(&item) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = top + slot == at && s.menu.restart.is_none();
        let (label, value, when, _) = control_row_view(item);
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let when_tone = match when {
            "next start" => Tone::Later,
            "rebind" => Tone::Dim,
            _ => Tone::Now,
        };
        let mut spans = vec![span(LABEL_AT, label, label_tone)];
        if selected && s.menu.rebind.is_some() {
            spans.push(span(VALUE_AT, "[ Press key... ]", Tone::Later));
            spans.push(span(WHEN_AT, "listening", Tone::Later));
        } else if let Some(e) = s.menu.edit.filter(|_| selected) {
            spans.push(span(VALUE_AT, format!("< {} >", control_choice_text(item, e)), Tone::Value));
            spans.push(span(WHEN_AT, when, when_tone));
        } else {
            spans.push(span(VALUE_AT, value, Tone::Value));
            spans.push(span(WHEN_AT, when, when_tone));
        }
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }

    rows.push(rule());
    let about_text = list.get(at).map_or("", |&item| control_row_view(item).3);
    let mut about = wrap(about_text, (COLUMNS - 2) as usize);
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }

    let effect_text = if s.menu.rebind.is_some() {
        "Press any keyboard key or Mouse1..Mouse5 to bind. Esc cancels; Delete clears.".to_owned()
    } else if let Some(ControlRow::Bind(i)) = list.get(at).copied() {
        format!("Default: {}. Applies immediately and saves to bindings.ini.", mnk::CONTROLS[i].default_text)
    } else {
        "Applies immediately and saves to bindings.ini. Hotkeys: F5 on-foot, F3 cursor, F8 auto-center, [/] sens.".to_owned()
    };
    let mut effect = wrap(&effect_text, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(
            Band::Plain,
            vec![span(1, line, if s.menu.rebind.is_some() { Tone::Later } else { Tone::Now })],
        ));
    }

    let status = s.menu.note.clone().unwrap_or_else(|| match mnk::bindings_path() {
        Some(p) => format!("File: {}", p.display()),
        None => "Mouse & Keyboard is disabled. Check Controls or bindings.ini.".to_owned(),
    });
    let max_status = (COLUMNS - 2) as usize;
    let status = if status.chars().count() > max_status {
        let tail: String = status
            .chars()
            .rev()
            .take(max_status - 3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("...{tail}")
    } else {
        status
    };
    rows.push(row(Band::Plain, vec![span(1, status, Tone::Later)]));
    rows.push(rule());
    let hints = if s.menu.rebind.is_some() {
        "Press key or Mouse1-5   Esc cancel   Delete clear   B close"
    } else if s.menu.edit.is_some() {
        "Left/Right choose   A/Enter set   Esc cancel   B close"
    } else {
        "Up/Down move  Left/Right tab  Enter edit/rebind  B/Esc close"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &State) {
    let page = s.menu.page;
    if page == CONTROLS_PAGE {
        show_controls(s);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let pinned = pinned_rows(s, &list);
    let mut rows = Vec::new();
    rows.extend(title_bar(s, page));
    let about_page = match PAGES[page] {
        Page::Picture => "Read in the title's code.",
        Page::Untested => "Read by the title; their effect on this host is not known.",
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let at_slot = visible_option_at(slot, top, pinned);
        let Some(&o) = list.get(at_slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = at_slot == at && s.menu.restart.is_none();
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let label = match opt.def.target {
            Target::FrameGenerator => "Frame generation method",
            Target::FrameGeneration => "Frame generation multiplier",
            _ => opt.def.label,
        };
        let fg_cap = if opt.def.target == Target::FrameGeneration { frame_generation_cap(s) } else { 0 };
        let mut spans = vec![span(LABEL_AT, label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            (None, Some(e)) => {
                let choice = if live_control(opt.def.target) { displayed_pick(opt, fg_cap) } else { pick(e) };
                spans.push(span(
                    VALUE_AT,
                    format!("< {} >", option_text(opt, choice)),
                    Tone::Value,
                ));
                let (w, t) = when_text(control_when(s, opt));
                spans.push(span(WHEN_AT, w, t));
            }
            (None, None) => {
                let value = option_text(opt, displayed_pick(opt, fg_cap));
                spans.push(span(VALUE_AT, value, Tone::Value));
                let (w, t) = when_text(control_when(s, opt));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    let selected = list.get(at).map(|&o| &s.opts[o]);
    let mut about = selected.map_or_else(Vec::new, |o| wrap(o.def.about, (COLUMNS - 2) as usize));
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (
                format!("Fixed by {var}={text} in the environment; the file's value is not used."),
                Tone::Fixed,
                String::new(),
            ),
            _ => {
                let when = control_when(s, o);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    super::ours_status(o.def.target)
                };
                (file::when(when), tone, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    if s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                "No hooks for this build: the title's settings are not changed.",
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    let hints = if s.menu.edit.is_none() {
        "Up/Down move   Left/Right page   A/Enter change   B/Esc close"
    } else if selected.is_some_and(|o| live_control(o.def.target)) {
        "Left/Right apply live   A/Enter or Esc done   B close"
    } else {
        "Left/Right choose   A/Enter set   Esc cancel   B close"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaker_menu() -> State {
        let mut opts = larp_game::settings::SETTINGS.iter().map(|def| super::super::Opt {
            def, wanted: None, running: None, queued: None, title: None, env: None,
        }).collect::<Vec<_>>();
        super::super::speaker::append(&mut opts, (true, 0, true));
        State {
            path: std::path::PathBuf::new(),
            file: file::File::parse(""),
            opts,
            menu: Menu::default(),
            manager: None,
            live: false,
            applied: false,
        }
    }

    #[test]
    fn speaker_menu_follows_frame_generation_and_volume_never_wraps() {
        let s = speaker_menu();
        let list = on_page(&s, 0);
        let head = list.iter().take(5).map(|&i| s.opts[i].def.target).collect::<Vec<_>>();
        assert_eq!(head, [
            Target::FrameGenerator, Target::FrameGeneration,
            Target::Speaker(SpeakerControl::Output), Target::Speaker(SpeakerControl::Gain),
            Target::Speaker(SpeakerControl::Scanner),
        ]);
        assert_eq!(pinned_rows(&s, &list), 2);
        for &i in &list[2..5] {
            let o = &s.opts[i];
            assert_eq!(control_when(&s, o), When::Now);
            assert!(live_control(o.def.target));
            assert!(hidden(o.def, 0, 0));
            assert!(o.def.label.len() < usize::from(VALUE_AT - LABEL_AT));
            assert!(wrap(o.def.about, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS);
        }
        let gain = s.opts[list[3]].def;
        let n = gain.choices.len() + 1;
        assert_eq!(step_choice(gain, 1, n - 1, n, 0), 1);
        assert_eq!(step_choice(gain, n - 1, 1, n, 0), n - 1);
        assert_eq!(step_choice(gain, 31, 1, n, 0), 32);
        assert_eq!(step_choice(gain, 31, n - 1, n, 0), 30);
    }

    #[test]
    #[ignore = "requires an isolated VI_LIVE_FILE inside a VI-speaker-test-* directory"]
    fn speaker_menu_changes_apply_before_confirm_and_save_to_launcher() {
        let path = std::path::PathBuf::from(std::env::var_os("VI_LIVE_FILE").unwrap());
        assert_eq!(path.file_name().unwrap(), "vi-live-settings.txt");
        assert!(path.parent().unwrap().file_name().unwrap().to_string_lossy().starts_with("VI-speaker-test-"));
        assert!(!path.exists());
        std::fs::write(&path, "VI_FRAMEGEN=4\n").unwrap();
        let mut s = speaker_menu();
        let list = on_page(&s, 0);
        for key in [DOWN, DOWN, CONFIRM, LEFT] {
            act_on(&mut s, key);
        }
        assert_eq!(s.opts[list[2]].written(), Some(0.0));
        assert!(s.menu.edit.is_some());
        for key in [RIGHT, CONFIRM, DOWN, CONFIRM, LEFT] {
            act_on(&mut s, key);
        }
        assert_eq!(s.opts[list[3]].written(), Some(-1.0));
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("VI_DS_SPEAKER_GAIN_DB=-1\n"));
        for _ in 0..27 {
            act_on(&mut s, RIGHT);
        }
        assert_eq!(s.opts[list[3]].written(), Some(24.0));
        assert!(std::fs::read_to_string(&path).unwrap().contains("VI_DS_SPEAKER_GAIN_DB=24\n"));
        for _ in 0..8 {
            act_on(&mut s, LEFT);
        }
        for key in [CONFIRM, DOWN, CONFIRM, LEFT] {
            act_on(&mut s, key);
        }
        assert_eq!(s.opts[list[4]].written(), Some(0.0));
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(saved, "VI_FRAMEGEN=4\nVI_DS_SPEAKER=1\nVI_DS_SPEAKER_GAIN_DB=16\nVI_DS_SPEAKER_RADIO=0\n");
        assert!(s.file.text().trim().is_empty());
    }

    #[test]
    fn frame_controls_stay_visible_while_ordinary_rows_scroll() {
        let top = settings_scroll_top(20, 0, 2);
        assert_eq!(top, 7);
        assert_eq!(visible_option_at(0, top, 2), 0);
        assert_eq!(visible_option_at(1, top, 2), 1);
        assert_eq!(visible_option_at(2, top, 2), 9);
        assert_eq!(visible_option_at(VISIBLE - 1, top, 2), 20);
        assert_eq!(settings_scroll_top(0, top, 2), top);
        assert_eq!(settings_scroll_top(4, top, 2), 2);
    }

    #[test]
    fn frame_factor_choices_include_off_and_only_the_supported_counts() {
        let factor = larp_game::settings::SETTINGS.iter().find(|def| def.target == Target::FrameGeneration).unwrap();
        let n = factor.choices.len() + 1;
        for (cap, expected) in [(0, vec![0]), (1, vec![0, 1]), (3, vec![0, 1, 2, 3]), (5, vec![0, 1, 2, 3, 5])] {
            let offered: Vec<_> = (0..n)
                .filter(|&at| !hidden(factor, at, cap))
                .map(|at| factor.choices[pick(at).unwrap()].value as u32)
                .collect();
            assert_eq!(offered, expected);
        }
        assert_eq!(step_choice(factor, 2, 1, n, 1), 1);
        assert_eq!(step_choice(factor, 1, n - 1, n, 5), n - 1);
    }

    /// The screen effects' help texts carry their warnings: each is shown whole in the
    /// panel's rows for it, and each label fits before the value's column.
    #[test]
    fn the_screen_effects_help_fits_the_panel() {
        for key in ["depth_of_field", "vignette", "aim_vignette", "dark_edges", "heat_haze"] {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).expect(key);
            let about = wrap(def.about, (COLUMNS - 2) as usize);
            assert!(about.len() <= ABOUT_ROWS, "{key}: {about:?}");
            assert!(def.about.starts_with("Experimental"), "{key}");
            assert!(def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT), "{key}");
        }
    }
}

#[cfg(test)]
#[test]
fn lemon_launch_resume_uses_only_the_supported_multipliers() {
    for (text, count) in [("2", 1), ("3", 2), ("4", 3), (" 6 ", 5), ("", 1), ("0", 1), ("5", 1)] {
        assert_eq!(lemon_resume_from_launch(text), count);
    }
}
