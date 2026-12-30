//! The settings menu's share of a poll (`crate::settings::menu`): what of the pads and the keyboard is one of its
//! actions, and what the title does not get of them while it is open or its closing press is still held.
//!
//! View and Menu together open it from a pad. Menu alone goes straight to the title; View alone waits
//! [`CHORD_WINDOW`] for its partner, and is given back when it stays alone.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use suspect_ingame_ui::GamePauseState;

use super::{A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, MENU, PADS, PadState, RIGHT, RIGHT_SHOULDER, UP, VIEW, X, Y, mouse};
use crate::settings::menu::{self, Poll, Taken};

const _: () = assert!(PADS as u32 == menu::BACK_PADS);

/// How long after the other a button of the chord still makes it.
const CHORD_WINDOW: Duration = Duration::from_millis(80);
/// How long a View given back is held for the title at least: past a frame of its.
const GIVEN_BACK: Duration = Duration::from_millis(50);
/// How far the left stick goes before it is a direction.
const STICK: f32 = 0.5;

/// Virtual keys: the arrows, Enter, Escape, Tab, Page Up, Page Down, Space, Backspace.
const KEYS: [(u8, u32); 11] = [
    (0x26, menu::UP),
    (0x28, menu::DOWN),
    (0x25, menu::LEFT),
    (0x27, menu::RIGHT),
    (0x0D, menu::CONFIRM),
    (0x1B, menu::BACK),
    (0x09, menu::NEXT_PAGE),
    (0x21, menu::PREV_PAGE),
    (0x22, menu::NEXT_PAGE),
    (0x20, menu::APPLY),
    (0x08, menu::DISCARD),
];
const BUTTONS: [(u32, u32); 9] = [
    (UP, menu::UP),
    (DOWN, menu::DOWN),
    (LEFT, menu::LEFT),
    (RIGHT, menu::RIGHT),
    (A, menu::CONFIRM),
    (LEFT_SHOULDER, menu::PREV_PAGE),
    (RIGHT_SHOULDER, menu::NEXT_PAGE),
    (X, menu::APPLY),
    (Y, menu::DISCARD),
];
const BOTH: u32 = VIEW | MENU;

/// View and Menu of one pad. (Both on one pad: after readmet3xt-lab/Beer-by-Foxhound 58ac30e, GPL-3.0-or-later.)
#[derive(Clone, Copy, Default)]
struct Chord {
    /// Of the two, what was held at the last poll.
    was: u32,
    /// When Menu went down.
    menu_at: Option<Instant>,
    /// When View went down alone and is kept from the title for now.
    waiting: Option<Instant>,
    /// The title gets View until then, held or not: its wait ended, let go or over.
    given_back: Option<Instant>,
    /// The two opened or closed the menu: the title gets neither until both are let go.
    made: bool,
}

impl Chord {
    /// Whether the two open or close the menu now. `waits`: View alone waits for its partner.
    fn step(&mut self, buttons: u32, waits: bool, now: Instant) -> bool {
        let held = buttons & BOTH;
        let new = held & !self.was;
        self.was = held;
        if new & MENU != 0 {
            self.menu_at = Some(now);
        }
        let partner_just_came = self.menu_at.is_some_and(|at| now.saturating_duration_since(at) <= CHORD_WINDOW);
        if held == BOTH && (new & MENU != 0 || new & VIEW != 0 && partner_just_came) {
            (self.made, self.waiting, self.given_back) = (true, None, None);
        }
        let over = held == 0 || self.waiting.is_some_and(|since| now.saturating_duration_since(since) > CHORD_WINDOW);
        if held == 0 {
            self.made = false;
        }
        if held == VIEW && new == VIEW && waits && !self.made {
            self.waiting = Some(now);
        } else if over && self.waiting.take().is_some() {
            // (Let go right after its wait, it would be down for less than a frame of the title's.)
            self.given_back = Some(now + GIVEN_BACK);
        }
        self.made && held == BOTH
    }

    /// `buttons` as the title gets them.
    fn left(&mut self, buttons: u32, now: Instant) -> u32 {
        let mut out = buttons;
        if self.made {
            out &= !BOTH;
        }
        if self.waiting.is_some() {
            out &= !VIEW;
        }
        match self.given_back {
            Some(until) if now < until => out |= VIEW,
            _ => self.given_back = None,
        }
        out
    }
}

/// The menu's actions held on the pads and the keyboard.
fn actions(pads: &[Option<PadState>; PADS], keys: &[KeyState], chord: bool) -> u32 {
    let mut held = KEYS
        .iter()
        .chain([&(menu::key(), menu::TOGGLE)])
        .filter(|(vk, _)| keys.iter().any(|key| key.virtual_key == *vk))
        .fold(0, |all, (_, action)| all | action);
    for (slot, pad) in pads.iter().enumerate() {
        let Some(pad) = pad else { continue };
        held |= BUTTONS.iter().filter(|(bit, _)| pad.buttons & bit != 0).fold(0, |all, (_, action)| all | action);
        if pad.buttons & B != 0 {
            held |= menu::PAD_BACK << slot;
        }
        let ways = [
            (pad.left_y > STICK, menu::UP),
            (pad.left_y < -STICK, menu::DOWN),
            (pad.left_x < -STICK, menu::LEFT),
            (pad.left_x > STICK, menu::RIGHT),
        ];
        held |= ways.into_iter().filter(|(on, _)| *on).fold(0, |all, (_, action)| all | action);
    }
    if chord { held | menu::TOGGLE } else { held }
}

/// Takes the press that closed the menu out of what the title gets, while it is held.
fn hide_closing(pads: &mut [Option<PadState>; PADS], keys: &mut Vec<KeyState>, closing: u32) {
    if closing == 0 {
        return;
    }
    keys.retain(|key| match key.virtual_key {
        vk if vk == menu::key() => closing & menu::TOGGLE == 0,
        0x1B => closing & menu::BACK == 0,
        _ => true,
    });
    for (slot, pad) in pads.iter_mut().enumerate() {
        if let Some(pad) = pad
            && closing & (menu::PAD_BACK << slot) != 0
        {
            pad.buttons &= !B;
        }
    }
}

static CHORDS: Mutex<[Chord; PADS]> = Mutex::new([Chord { was: 0, menu_at: None, waiting: None, given_back: None, made: false }; PADS]);

/// Gives one poll to the menu and takes what is its own out of `pads` and `keys`. `true` while it has all of it: the
/// title gets nothing then.
pub(super) fn frame(pads: &mut [Option<PadState>; PADS], keys: &mut Vec<KeyState>) -> bool {
    if benchmark() {
        return false;
    }
    let open = suspect_gpu::overlay::suspect::menu_open();
    let sample = if open { sample_mouse() } else { Mouse::default() };
    let playing = matches!(crate::mousehook::pause_state(), GamePauseState::Playing | GamePauseState::Frontend);
    let taken = step(&mut super::lock(&CHORDS), pads, keys, &sample, focused(), open, playing, Instant::now());
    taken.all
}

#[derive(Default)]
struct Mouse {
    buttons: [bool; 5],
    pointer: Option<[f32; 2]>,
    wheel: i32,
}

#[allow(clippy::too_many_arguments)]
fn step(
    chords: &mut [Chord; PADS],
    pads: &mut [Option<PadState>; PADS],
    keys: &mut Vec<KeyState>,
    sample: &Mouse,
    focused: bool,
    open: bool,
    playing: bool,
    now: Instant,
) -> Taken {
    let mut chord = false;
    for (state, pad) in chords.iter_mut().zip(pads.iter()) {
        // With another window in front, a press is not the menu's.
        let buttons = pad.filter(|_| focused && menu::chord()).map_or(0, |pad| pad.buttons);
        chord |= state.step(buttons, playing && !open, now);
    }
    let vks: Vec<u8> = keys.iter().map(|key| key.virtual_key).collect();
    let taken = menu::input(&Poll {
        held: if focused { actions(pads, keys, chord) } else { 0 },
        anything: !keys.is_empty() || pads.iter().flatten().any(PadState::pressed) || sample.buttons.contains(&true),
        keys: &vks,
        buttons: sample.buttons,
        pointer: sample.pointer.filter(|_| focused),
        wheel: sample.wheel,
    });
    if taken.all {
        // The pads stay there for the title, at rest.
        pads.iter_mut().flatten().for_each(|pad| *pad = PadState::default());
        keys.clear();
        return taken;
    }
    hide_closing(pads, keys, taken.closing);
    for (state, pad) in chords.iter_mut().zip(pads.iter_mut()) {
        if let Some(pad) = pad {
            pad.buttons = state.left(pad.buttons, now);
        }
    }
    taken
}

/// A benchmark or a script plays: no menu (`suspect_gpu::overlay::ingame::bench_mode`).
fn benchmark() -> bool {
    static BENCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BENCH.get_or_init(|| {
        suspect_gpu::overlay::ingame::bench_mode(
            std::env::vars_os().map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned())),
        )
    })
}

#[cfg(windows)]
fn focused() -> bool {
    mouse::game_window_focused()
}

#[cfg(not(windows))]
fn focused() -> bool {
    true
}

/// The mouse over the open menu. The buttons are those the window's messages would name, whichever hand the player
/// uses.
#[cfg(windows)]
fn sample_mouse() -> Mouse {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // SAFETY: plain queries of the buttons and a system metric.
    let mut buttons = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2].map(|vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0);
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        buttons.swap(0, 1);
    }
    let wheel = i32::from(mouse::overlay_wheel_notches(true));
    let pointer = mouse::overlay_pointer().map(|p| [p.x / p.client.0, p.y / p.client.1]);
    if focused() { Mouse { buttons, pointer, wheel } } else { Mouse::default() }
}

#[cfg(not(windows))]
fn sample_mouse() -> Mouse {
    Mouse::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(buttons: u32) -> [Option<PadState>; PADS] {
        let mut pads = [None; PADS];
        pads[0] = Some(PadState { buttons, ..PadState::default() });
        pads
    }

    fn keys(vks: &[u8]) -> Vec<KeyState> {
        vks.iter().map(|&virtual_key| KeyState { virtual_key, ..KeyState::default() }).collect()
    }

    /// The buttons the title gets at each of `polls`, (time in ms, buttons), and when the chord is made.
    fn chord(polls: &[(u64, u32)]) -> (Vec<u32>, Vec<bool>) {
        let start = Instant::now();
        let mut chord = Chord::default();
        polls
            .iter()
            .map(|&(ms, buttons)| {
                let now = start + Duration::from_millis(ms);
                let made = chord.step(buttons, true, now);
                (chord.left(buttons, now), made)
            })
            .unzip()
    }

    #[test]
    fn menu_alone_passes_at_once_and_view_alone_a_moment_later() {
        let (title, made) = chord(&[(0, MENU), (10, MENU), (20, 0), (30, VIEW), (60, VIEW), (120, VIEW), (175, 0)]);
        assert_eq!(title, [MENU, MENU, 0, 0, 0, VIEW, 0]);
        assert!(!made.contains(&true));
        // A short press of View is given back when it ends.
        let (title, _) = chord(&[(0, VIEW), (40, 0), (60, 0), (95, 0)]);
        assert_eq!(title, [0, VIEW, VIEW, 0]);
    }

    /// View waits for Menu for 80 ms, and a title at 30 frames a second looks at the pad every 33.
    #[test]
    fn a_press_of_view_of_any_length_reaches_the_title_once() {
        const POLL: u64 = 2;
        for frame in [8, 16, 33, 40] {
            for held in 5..=250 {
                for phase in (0..frame).step_by(POLL as usize) {
                    let polls: Vec<(u64, u32)> =
                        (0..500).step_by(POLL as usize).map(|ms| (ms, if (100..100 + held).contains(&ms) { VIEW } else { 0 })).collect();
                    let (title, made) = chord(&polls);
                    assert!(!made.contains(&true));
                    let seen: Vec<bool> =
                        (phase..500).step_by(frame as usize).map(|ms| title[(ms / POLL) as usize] == VIEW).collect();
                    let presses = seen.windows(2).filter(|pair| !pair[0] && pair[1]).count();
                    assert_eq!((presses, seen.last()), (1, Some(&false)), "held for {held} ms, frames of {frame} ms from {phase}");
                }
            }
        }
        // Menu right after the wait makes the chord, and the title gets neither.
        let (title, made) = chord(&[(0, VIEW), (90, VIEW), (100, BOTH), (120, VIEW), (130, 0)]);
        assert_eq!((title, made[2]), (vec![0, VIEW, 0, 0, 0], true));
    }

    #[test]
    fn the_two_together_are_the_menus_until_both_are_let_go() {
        for first in [&[(0, VIEW), (50, BOTH)][..], &[(0, MENU), (50, BOTH)], &[(0, BOTH)], &[(0, VIEW), (500, BOTH)]] {
            let mut polls = first.to_vec();
            polls.extend([(600, BOTH), (610, VIEW), (620, 0), (630, 0)]);
            let (title, made) = chord(&polls);
            let at = first.len() - 1;
            assert!(made[at] && made[at + 1] && !made[at + 2], "{first:?}");
            assert!(title[at..].iter().all(|buttons| *buttons == 0), "{first:?}: {title:?}");
        }
        // Menu held for long is the title's: View after it is no chord.
        let (_, made) = chord(&[(0, MENU), (200, BOTH)]);
        assert_eq!(made, [false, false]);
    }

    #[test]
    fn keys_and_buttons_are_the_actions_the_foot_of_the_menu_names() {
        assert_eq!(actions(&pad(0), &keys(&[0x79]), false), menu::TOGGLE);
        assert_eq!(actions(&pad(0), &[], true), menu::TOGGLE);
        assert_eq!(actions(&pad(A | X), &keys(&[0x26]), false), menu::CONFIRM | menu::APPLY | menu::UP);
        assert_eq!(actions(&pad(B), &keys(&[0x1B]), false), menu::PAD_BACK | menu::BACK);
        let mut pads = pad(0);
        pads[2] = Some(PadState { buttons: B, left_x: -0.9, left_y: 0.2, ..PadState::default() });
        assert_eq!(actions(&pads, &[], false), menu::PAD_BACK << 2 | menu::LEFT);
        assert_eq!(actions(&pad(MENU | VIEW), &keys(b"W"), false), 0);
    }

    #[test]
    fn only_the_press_that_closed_the_menu_is_hidden_afterwards() {
        let hidden = |closing| {
            let (mut pads, mut keys) = (pad(A | B), keys(&[0x79, 0x1B, b'W']));
            pads[1] = Some(PadState { buttons: B, ..PadState::default() });
            hide_closing(&mut pads, &mut keys, closing);
            (pads[0].unwrap().buttons, pads[1].unwrap().buttons, keys.iter().map(|key| key.virtual_key).collect::<Vec<_>>())
        };
        assert_eq!(hidden(0), (A | B, B, vec![0x79, 0x1B, b'W']));
        assert_eq!(hidden(menu::TOGGLE), (A | B, B, vec![0x1B, b'W']));
        assert_eq!(hidden(menu::BACK), (A | B, B, vec![0x79, b'W']));
        assert_eq!(hidden(menu::PAD_BACK), (A, B, vec![0x79, 0x1B, b'W']));
        assert_eq!(hidden(menu::PAD_BACK << 1), (A | B, 0, vec![0x79, 0x1B, b'W']));
    }

    #[test]
    fn the_title_gets_nothing_from_the_opening_press_to_the_release_of_the_closing_one() {
        // The menu and the settings are the process's: give this one of its own.
        const CHILD: &str = "SUSPECT_TEST_MENU_INPUT";
        const NAME: &str = "modules::gameinput::menu::tests::the_title_gets_nothing_from_the_opening_press_to_the_release_of_the_closing_one";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", NAME]).env(CHILD, "1").status().unwrap();
            assert!(status.success());
            return;
        }
        let dir = std::env::temp_dir().join(format!("suspect-menu-input-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::settings::load(dir.join("settings.ini"));
        let mut chords = [Chord::default(); PADS];
        let mut now = Instant::now();
        let mut poll = |vks: &[u8], buttons: u32| {
            now += Duration::from_millis(100);
            let (mut pads, mut keys) = (pad(buttons), keys(vks));
            let open = suspect_gpu::overlay::suspect::menu_open();
            let taken = step(&mut chords, &mut pads, &mut keys, &Mouse::default(), true, open, true, now);
            assert_eq!(taken.all, suspect_gpu::overlay::ingame::is_open());
            let pad = pads[0].expect("the pad stays connected");
            assert!(!taken.all || (pad == PadState::default() && keys.is_empty()));
            (taken.all, pad.buttons, keys.iter().map(|key| key.virtual_key).collect::<Vec<_>>())
        };
        assert_eq!(poll(b"W", A), (false, A, vec![b'W']));
        assert!(poll(&[0x79, b'W'], A).0, "the menu's key opens it");
        assert!(poll(b"W", A).0);
        assert!(poll(&[0x0D], 0).0);
        assert!(poll(&[], 0).0);
        assert!(poll(&[0x1B], 0).0, "Escape leaves the value, or the menu");
        assert!(poll(&[], 0).0 || !suspect_gpu::overlay::ingame::is_open());
        while suspect_gpu::overlay::ingame::is_open() {
            poll(&[0x1B], 0);
            assert!(poll(&[0x1B], 0).0, "a closing key still held is not the title's");
            poll(&[], 0);
        }
        assert_eq!(poll(b"W", B), (false, B, vec![b'W']));
        assert_eq!(poll(&[], 0), (false, 0, vec![]));
        assert!(poll(&[], BOTH).0, "View and Menu open it too");
        assert!(poll(&[], 0).0);
        assert!(poll(&[], BOTH).0);
        assert!(poll(&[], BOTH).0, "still held");
        assert_eq!(poll(&[], 0), (false, 0, vec![]));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
