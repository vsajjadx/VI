//! VIctory Suspect's settings menu over the game: opened with F10 or the key of `menu_key`, or with View and Menu on
//! a pad; driven by the arrows, Enter, Escape, Tab and the page keys, by a pad's d-pad or left stick, A, B, X, Y and
//! the shoulders, or by the mouse (`crate::modules::gameinput::menu` gives what is held at each of its polls). It
//! takes the input while open and through release of the closing press. Drawn by `suspect_gpu::overlay::suspect`.
//!
//! What the player changes is prepared and applied together ([`draft`]); what one tries as one changes it, the keys
//! and the mouse, the achievements and the field of view, is in force at once ([`rows::at_once`]). Every change goes
//! through the engine's own settings ([`held`]), which keep the file.
//!
//! The state is this module's, under its own lock. Only [`input`] takes it, from the thread that polls the input:
//! the settings and the engine's overlay take locks of their own while it is held and never call in here.

mod bench;
mod clipboard;
mod compare;
mod culprit;
mod draft;
mod held;
mod mods;
mod mouse;
mod optimize;
mod pages;
mod picture;
mod reasons;
mod rows;
mod saved;
mod share;
mod stable;
mod tuner;
mod view;
mod words;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use suspect_gpu::overlay::suspect as panel;
use suspect_ingame_ui::settings::value;
use suspect_ingame_ui::{SettingId, When};
use suspect_settings_core::own::OwnDef;

use self::held::{Failure, Held};
use self::rows::{PAGES, Page, Row, at_once};
use self::view::Shown;
use self::words::{label, say, t};
pub(crate) use self::compare::key as compare_key;
pub(crate) use self::words::option_name;
use crate::modules::gameinput::mouse::rebind;
use crate::{autotune, benchmark};

/// The menu's actions, as bits of what is held.
pub(crate) const UP: u32 = 1;
pub(crate) const DOWN: u32 = 2;
pub(crate) const LEFT: u32 = 4;
pub(crate) const RIGHT: u32 = 8;
pub(crate) const CONFIRM: u32 = 0x10;
pub(crate) const BACK: u32 = 0x20;
pub(crate) const PREV_PAGE: u32 = 0x40;
pub(crate) const NEXT_PAGE: u32 = 0x80;
pub(crate) const TOGGLE: u32 = 0x100;
/// Apply what is prepared, or discard it, from anywhere in the menu.
pub(crate) const APPLY: u32 = 0x200;
pub(crate) const DISCARD: u32 = 0x400;
/// B on each pad, one bit a slot from here on, apart from Escape until the navigation is worked out: only the press
/// that closed the menu is held back afterwards.
pub(crate) const PAD_BACK: u32 = 0x1000;
pub(crate) const BACK_PADS: u32 = 4;
const BACK_SOURCES: u32 = BACK | (((1 << BACK_PADS) - 1) * PAD_BACK);

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// How long a press that closed the menu can hold all input back while something else is held too (#1078,
/// @oVolkra's #1118).
const SWALLOW_MAX: Duration = Duration::from_secs(2);
/// How often the menu is drawn again while it is open and untouched.
const REFRESH: Duration = Duration::from_secs(1);

const DELETE: u8 = 0x2E;
const ESCAPE: u8 = 0x1B;

/// What one poll of the host's input has for the menu.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Poll<'a> {
    /// The menu's actions held.
    pub held: u32,
    /// Something is held, one of the menu's or not.
    pub anything: bool,
    /// The keyboard's keys held, for a new binding.
    pub keys: &'a [u8],
    /// The mouse's five buttons, by their virtual keys' order (left, right, middle, and the two of the side).
    pub buttons: [bool; 5],
    /// Where the cursor is in the game's window, each side from 0 to 1.
    pub pointer: Option<[f32; 2]>,
    /// Notches of the wheel since the last poll, away from the player positive.
    pub wheel: i32,
}

/// What the menu takes of a poll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Taken {
    /// The title gets nothing of it.
    pub all: bool,
    /// The actions whose press closed the menu and is still held: hidden from the title one by one.
    pub closing: u32,
}

static MENU: Mutex<Option<Menu>> = Mutex::new(None);
/// The panel is over the game (a press that closed it may still have the input).
static OPEN: AtomicBool = AtomicBool::new(false);
/// A new key is waited for, or a name typed: every key is the menu's, the engine's own included.
static CAPTURING: AtomicBool = AtomicBool::new(false);
/// View and Menu together open the menu (`PadChord`).
static CHORD: AtomicBool = AtomicBool::new(true);
/// The menu's key, as a virtual key.
static KEY: AtomicU8 = AtomicU8::new(0x79);

fn lock() -> MutexGuard<'static, Option<Menu>> {
    MENU.lock().unwrap_or_else(|e| e.into_inner())
}

/// The key that opens and closes the menu.
pub(crate) fn key() -> u8 {
    KEY.load(Ordering::Relaxed)
}

/// Follows the menu's key, the monitor's and the comparison's from now on.
fn follow_keys() {
    fn vk(def: &OwnDef, word: &str) -> u8 {
        def.number(word).unwrap_or_default() as u8
    }
    super::own::on_change("menu_key", |def, word| KEY.store(vk(def, word), Ordering::Relaxed));
    super::own::on_change("monitor_key", |_, _| suspect_gpu::overlay::perf::ask_key(super::monitor::keys().1));
    super::monitor::follow_compare_key();
}

pub(crate) fn chord() -> bool {
    CHORD.load(Ordering::Relaxed)
}

pub(crate) fn capturing() -> bool {
    CAPTURING.load(Ordering::Acquire)
}

pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// The menu's share of a poll. Nothing before the settings are read.
pub(crate) fn input(poll: &Poll) -> Taken {
    let mut guard = lock();
    if guard.is_none() {
        if !super::overlay_ready() {
            return Taken::default();
        }
        follow_keys();
        *guard = Some(Menu::at_start());
    }
    let Some(menu) = guard.as_mut() else { return Taken::default() };
    let all = menu.poll(poll);
    CAPTURING.store(menu.rebind.is_some() || bench::is_typing(menu) || mods::is_typing(menu), Ordering::Release);
    panel::set_menu_open(all);
    Taken { all, closing: menu.swallow.as_ref().map_or(0, |hold| hold.sources) }
}

struct Rebind {
    bind: usize,
    /// The press that began it is still held.
    wait_release: bool,
    /// Keys and buttons already down when the wait for a key began are not the player's next press.
    ignored: Vec<u8>,
}

impl Rebind {
    fn next_key(&mut self, down: &[u8]) -> Option<u8> {
        self.ignored.retain(|key| down.contains(key));
        let fresh = || down.iter().copied().filter(|vk| *vk != 0 && !self.ignored.contains(vk));
        // A modifier alone only when nothing else is pressed with it.
        fresh().find(|&vk| !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)).or_else(|| fresh().next())
    }
}

struct CloseHold {
    /// The closing presses held without a break since the menu closed.
    sources: u32,
    deadline: Instant,
}

/// What the player last used: the keys named at the foot of the menu are its.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Device {
    #[default]
    Keyboard,
    Pad,
    Mouse,
}

struct Repeat {
    direction: u32,
    next: Instant,
    /// How many times it has repeated: a long list of values goes by faster the longer the key is held.
    times: u32,
}

pub(super) struct Menu {
    held: Held,
    open: bool,
    page: Page,
    /// Per page: the row the cursor is on and the first one shown.
    cursor: [usize; PAGES.len()],
    top: [usize; PAGES.len()],
    /// The value being chosen on the selected row.
    edit: Option<u16>,
    /// The value it had, while the one being chosen is already seen in the game.
    tried: Option<(SettingId, u16)>,
    rebind: Option<Rebind>,
    /// The actions held at the last poll.
    actions: u32,
    repeat: Option<Repeat>,
    swallow: Option<CloseHold>,
    /// What just happened, shown beside the actions.
    note: Option<String>,
    mouse: mouse::Mouse,
    shown: Shown,
    /// The choices made and not applied.
    draft: Vec<(Row, u16)>,
    /// What else is prepared: options without a row, and values that are none of a row's choices.
    beside: Vec<saved::Loose>,
    /// What the last ones applied took the place of.
    undo: Vec<(Row, u16)>,
    undo_beside: Vec<saved::Loose>,
    /// The action with the focus, when the rows do not have it.
    bar: Option<usize>,
    dialog: Option<draft::Dialog>,
    device: Device,
    /// When the menu was last drawn.
    drawn: Option<Instant>,
    /// What the pages of the recommendations and of the benchmark keep.
    tune: optimize::Desk,
    bench: bench::Desk,
    mods: mods::Desk,
    /// Before and after, and which of the two is in force.
    compare: compare::Desk,
    /// The search for the option that spoils the picture.
    culprit: culprit::Desk,
    /// How long the settings have held, and whether there are stable ones to go back to.
    watch: stable::Watch,
    has_stable: bool,
}

impl Menu {
    fn at_start() -> Menu {
        let menu = Menu {
            held: Held::at_start(),
            open: false,
            page: Page::Display,
            cursor: [0; PAGES.len()],
            top: [0; PAGES.len()],
            edit: None,
            tried: None,
            rebind: None,
            actions: 0,
            repeat: None,
            swallow: None,
            note: None,
            mouse: mouse::Mouse::default(),
            shown: Shown::default(),
            draft: Vec::new(),
            beside: Vec::new(),
            undo: Vec::new(),
            undo_beside: Vec::new(),
            bar: None,
            dialog: None,
            device: Device::default(),
            drawn: None,
            tune: optimize::Desk::default(),
            bench: bench::Desk::default(),
            mods: mods::Desk::at_start(),
            compare: compare::Desk::default(),
            culprit: culprit::Desk::default(),
            watch: stable::Watch::at_start(),
            has_stable: false,
        };
        menu.follow_switches();
        menu
    }

    /// The switches of the engine's that this menu itself obeys.
    fn follow_switches(&self) {
        CHORD.store(self.held.value(Row::Engine(SettingId::PadChord)) != Some(value::OFF), Ordering::Relaxed);
    }

    /// The rows of the shown page.
    fn rows(&self) -> Vec<Row> {
        match self.page {
            Page::Optimize => optimize::lines(self),
            Page::Bench => bench::lines(self),
            Page::Mods => mods::lines(self),
            page => {
                let mut rows = rows::on_page(page, self.held.raw_fields(), self.held.medals());
                rows.retain(|&row| !self.held.launcher_only(row));
                if page == Page::Game && crate::settings::vi_limits().is_some()
                    && matches!(crate::discord::status(), crate::discord::Status::Unavailable(_))
                {
                    rows.retain(|&row| !matches!(row, Row::Own(i) if suspect_settings_core::own::OWN[i].key == "discord_presence"));
                }
                rows
            }
        }
    }

    fn cursor(&self) -> usize {
        self.cursor[self.page as usize]
    }

    fn set_cursor(&mut self, to: usize) {
        self.cursor[self.page as usize] = to;
    }

    fn selected(&self) -> Option<Row> {
        self.rows().get(self.cursor()).copied()
    }

    // ---- A poll --------------------------------------------------------------------

    /// `true` if the title gets nothing of it.
    fn poll(&mut self, poll: &Poll) -> bool {
        // Going from Escape to B without letting go of both is still one way back.
        let mut pressed = poll.held & !self.actions & !BACK_SOURCES;
        if poll.held & BACK_SOURCES != 0 && self.actions & BACK_SOURCES == 0 {
            pressed |= BACK;
        }
        self.actions = poll.held;
        if !poll.keys.is_empty() {
            self.device = Device::Keyboard;
        } else if poll.held != 0 {
            self.device = Device::Pad;
        }
        stable::tick(self);
        if let Some(all) = culprit::tick(self, poll, pressed) {
            return all;
        }
        if compare::tick(self, pressed) {
            self.repeat = None;
            return true;
        }
        if suspect_gpu::overlay::ingame::take_open_achievements() {
            self.open_on(Page::Achievements);
            return true;
        }

        // The menu's key stays its own while a new key is waited for: nothing can trap the player in it.
        if pressed & TOGGLE != 0 {
            if self.open {
                draft::leave(self, TOGGLE);
                self.show_if_open();
            } else if benchmark::running() || autotune::running() {
                // The same press stops a run; the menu opens with the next.
                benchmark::cancel();
                autotune::cancel();
                self.swallow = Some(CloseHold { sources: TOGGLE, deadline: Instant::now() + SWALLOW_MAX });
            } else {
                self.open();
                tuner::offer(self);
            }
            return true;
        }
        if self.open && mods::is_typing(self) {
            if mods::typed(self, poll.keys, pressed & BACK != 0) { self.show(); }
            return true;
        }
        if self.open && bench::is_typing(self) {
            let changed = if pressed & BACK != 0 {
                self.bench.stop_typing();
                true
            } else {
                bench::typed(self, poll.keys)
            };
            if changed {
                self.show();
            }
            return true;
        }
        if self.open && self.rebind.is_some() {
            self.wait_for_a_key(poll, pressed & BACK != 0);
            return true;
        }
        if !self.open {
            return self.hold_the_closing_press(poll);
        }

        let now = Instant::now();
        let act = pressed | self.repeated(poll.held, pressed, now);
        if act != 0 {
            self.act_on(act);
            self.show_if_open();
        } else {
            let due = self.drawn.is_none_or(|at| now.saturating_duration_since(at) >= REFRESH);
            let moved = mouse::poll(self, poll);
            let back = draft::tick(self, now);
            let arrived = bench::arrived(self);
            if moved || back || arrived || due {
                if due && self.edit.is_none() {
                    let rows = self.rows();
                    self.held.glance(&rows);
                    if self.page == Page::Mods { self.mods.refresh(); }
                }
                self.show_if_open();
            }
        }
        true
    }

    /// The direction that repeats at this poll.
    fn repeated(&mut self, held: u32, pressed: u32, now: Instant) -> u32 {
        let direction = pressed & DIRECTIONS;
        if direction != 0 {
            self.repeat = Some(Repeat { direction: direction & direction.wrapping_neg(), next: now + REPEAT_AFTER, times: 0 });
            return 0;
        }
        match &mut self.repeat {
            Some(repeat) if held & repeat.direction == 0 => self.repeat = None,
            Some(repeat) if now >= repeat.next => {
                repeat.next = now + REPEAT_EVERY;
                repeat.times += 1;
                return repeat.direction;
            }
            _ => {}
        }
        0
    }

    /// How many places a value moves at once: more, on a long list, the longer the key is held.
    fn stride(&self, choices: usize) -> usize {
        match self.repeat.as_ref().map_or(0, |repeat| repeat.times) {
            0..=8 => 1,
            _ if choices < 40 => 1,
            9..=20 => 3,
            _ => 8,
        }
    }

    /// After the menu closed: all input stays back while something is held, for at most [`SWALLOW_MAX`]; then only
    /// the press that closed it, until it is let go.
    fn hold_the_closing_press(&mut self, poll: &Poll) -> bool {
        let Some(hold) = &mut self.swallow else { return false };
        hold.sources &= poll.held;
        if poll.anything && Instant::now() < hold.deadline {
            return true;
        }
        if hold.sources == 0 {
            self.swallow = None;
        }
        false
    }

    // ---- Opening and closing ---------------------------------------------------------

    fn open(&mut self) {
        benchmark::cancel();
        autotune::cancel();
        culprit::go_home(self);
        compare::go_home(self);
        super::monitor::settle_compare_key();
        self.held.read();
        self.mods.refresh();
        self.follow_switches();
        self.open = true;
        OPEN.store(true, Ordering::Release);
        self.has_stable = stable::there();
        optimize::look(self);
        bench::look(self);
        self.swallow = None;
        self.mouse = mouse::Mouse::default();
        self.bar = None;
        self.show();
    }

    fn open_on(&mut self, page: Page) {
        self.leave_row();
        self.dialog = None;
        let ended = autotune::dismiss();
        self.open();
        self.page = page;
        if ended {
            self.note = Some(t(autotune::Stop::Cancelled.key()).to_owned());
        }
        self.show();
    }

    fn close_with(&mut self, sources: u32) {
        self.leave_row();
        super::monitor::settle_compare_key();
        self.mouse = mouse::Mouse::default();
        self.open = false;
        OPEN.store(false, Ordering::Release);
        self.repeat = None;
        self.note = None;
        self.draft.clear();
        self.beside.clear();
        self.dialog = None;
        self.drawn = None;
        self.swallow = Some(CloseHold { sources: self.actions & sources, deadline: Instant::now() + SWALLOW_MAX });
        panel::hide_menu();
    }

    /// Leaves what was being done on a row: a value being chosen, a key waited for.
    fn leave_row(&mut self) {
        self.edit = None;
        self.rebind = None;
        self.bench.stop_typing();
        self.mods.stop_typing();
        if let Some((id, was)) = self.tried.take() {
            let _ = self.held.preview(id, was);
        }
    }

    fn forget_undo_of(&mut self, row: Row) {
        self.undo.retain(|(of, _)| *of != row);
        self.undo_beside.retain(|loose| Some((loose.0, loose.1)) != saved::place(row));
    }

    // ---- What a press does -------------------------------------------------------------

    fn act_on(&mut self, act: u32) {
        if self.dialog.is_some() {
            draft::act_on_dialog(self, act);
            return;
        }
        self.note = None;
        if self.edit.is_some() {
            self.act_on_edit(act);
            return;
        }
        if self.page == Page::Mods && draft::prepared(self) == 0 && act & (APPLY | DISCARD) != 0 {
            mods::jump(self, act & DISCARD != 0);
        } else if act & APPLY != 0 {
            draft::request_apply(self);
        } else if act & DISCARD != 0 {
            draft::act(self, 1);
        } else if let Some(bar) = self.bar {
            draft::act_on_bar(self, bar, act);
        } else if !self.navigate(act) {
            if act & (LEFT | RIGHT) != 0 {
                self.step_row(act & RIGHT != 0);
            } else if act & CONFIRM != 0 {
                self.confirm();
            }
        }
    }

    /// Moves between the rows, the actions under them and the categories, or out. `true` if it was one of these.
    fn navigate(&mut self, act: u32) -> bool {
        let last = self.rows().len().saturating_sub(1);
        let at = self.cursor().min(last);
        self.set_cursor(at);
        if act & UP != 0 {
            if at == 0 && self.page == Page::Mods { self.set_cursor(last); }
            else if at == 0 { self.bar = Some(0) } else { self.set_cursor(at - 1) }
        } else if act & DOWN != 0 {
            if at == last && self.page == Page::Mods { self.set_cursor(0); }
            else if at == last { self.bar = Some(0) } else { self.set_cursor(at + 1) }
        } else if act & (PREV_PAGE | NEXT_PAGE) != 0 {
            self.step_page(act & NEXT_PAGE != 0);
        } else if act & BACK != 0 {
            draft::leave(self, BACK_SOURCES);
        } else {
            return false;
        }
        true
    }

    fn step_page(&mut self, forward: bool) {
        let pages: Vec<_> = self.held.pages().map(|def| def.page).collect();
        let n = pages.len();
        if n == 0 { return; }
        let at = pages.iter().position(|&page| page == self.page).unwrap_or(0);
        self.page = pages[if forward { (at + 1) % n } else { (at + n - 1) % n }];
    }

    /// Enter or a click on the selected row.
    fn confirm(&mut self) {
        let Some(row) = self.selected() else { return };
        if let Some(lock) = self.held.lock(row) {
            self.note = Some(reasons::of_lock(lock));
            return;
        }
        match row {
            Row::Press(press) => draft::press_row(self, press),
            Row::Bind(bind) => self.rebind = Some(Rebind { bind, wait_release: true, ignored: Vec::new() }),
            Row::Medal(_) => {}
            Row::Tune(line) => optimize::act(self, line, CONFIRM),
            Row::Bench(line) => bench::act(self, line, CONFIRM),
            Row::Mod(line) => mods::act(self, line, CONFIRM),
            _ if draft::choices(self, row).len() == 2 => self.step_row(true),
            _ => {
                let choices = draft::choices(self, row);
                self.edit = draft::chosen(self, row).or(choices.first().copied());
            }
        }
    }

    /// One step of the selected row's value, prepared or at once.
    fn step_row(&mut self, forward: bool) {
        let Some(row) = self.selected() else { return };
        let way = if forward { RIGHT } else { LEFT };
        match row {
            _ if self.edit.is_some() => return self.act_on_edit(way),
            Row::Tune(line) => return optimize::act(self, line, way),
            Row::Bench(line) => return bench::act(self, line, way),
            Row::Mod(line) => return mods::act(self, line, way),
            _ => {}
        }
        let to = draft::chosen(self, row);
        if let Some(v) = self.next(row, to, forward) {
            self.set(row, v);
        }
    }

    /// Gives `row` the value `v`: in force now, or prepared.
    fn set(&mut self, row: Row, v: u16) {
        if at_once(row) {
            draft::change(self, row, v);
        } else {
            draft::stage(self, row, v);
        }
    }

    /// The value next to `from`; a list of levels ends at its ends, the others go round.
    fn next(&self, row: Row, from: Option<u16>, forward: bool) -> Option<u16> {
        let choices = draft::choices(self, row);
        let n = choices.len();
        if n == 0 {
            return None;
        }
        let Some(at) = from.and_then(|v| choices.iter().position(|c| *c == v)) else {
            return if forward { choices.first() } else { choices.last() }.copied();
        };
        let by = self.stride(n);
        let to = match (pages::is_level(row), forward) {
            (true, true) => (at + by).min(n - 1),
            (true, false) => at.saturating_sub(by),
            (false, true) => (at + 1) % n,
            (false, false) => (at + n - 1) % n,
        };
        choices.get(to).copied()
    }

    fn act_on_edit(&mut self, act: u32) {
        let (Some(row), Some(now)) = (self.selected(), self.edit) else {
            self.edit = None;
            return;
        };
        if act & DIRECTIONS != 0 {
            // Down goes on through the words of a list, up goes up a level.
            let up_is_more = pages::is_level(row);
            let forward = act & RIGHT != 0 || act & if up_is_more { UP } else { DOWN } != 0;
            if let Some(v) = self.next(row, Some(now), forward) {
                self.try_value(row, v);
            }
        } else if act & CONFIRM != 0 {
            self.edit = None;
            self.keep_tried(row, now);
        } else if act & BACK != 0 {
            self.leave_row();
        }
    }

    /// Shows `v` as the value being chosen; the field of view is seen in the game as it changes.
    fn try_value(&mut self, row: Row, v: u16) {
        self.edit = Some(v);
        if let Row::Engine(id @ SettingId::FirstPersonFov) = row {
            if self.tried.is_none() {
                self.tried = self.held.value(row).map(|was| (id, was));
            }
            let _ = self.held.preview(id, v);
        }
    }

    /// The value chosen is the one wanted.
    fn keep_tried(&mut self, row: Row, v: u16) {
        let tried = self.tried.take();
        if row != Row::Engine(SettingId::FirstPersonFov) {
            return self.set(row, v);
        }
        match self.held.apply(row, v) {
            Ok(_) if !draft::on_disk() => self.note = Some(t("menu.note.not_saved").to_owned()),
            Ok(_) => self.note = Some(say("menu.note.set", &[&label(row), &self.held.text(row, Some(v))])),
            Err(why) => {
                // Not kept in the file: the game goes back to what the file has.
                if let Some((id, was)) = tried {
                    let _ = self.held.preview(id, was);
                }
                self.note = Some(match why {
                    Failure::NotSaved => t("menu.note.not_saved").to_owned(),
                    Failure::Refused => say("menu.note.refused", &[&label(row)]),
                });
            }
        }
        self.watch.restart();
        self.held.read();
    }

    // ---- A new key ---------------------------------------------------------------------

    fn wait_for_a_key(&mut self, poll: &Poll, back: bool) {
        const BUTTONS: [u8; 5] = [1, 2, 4, 5, 6];
        let mut down = poll.keys.to_vec();
        down.extend(BUTTONS.into_iter().zip(poll.buttons).filter(|(_, held)| *held).map(|(vk, _)| vk));
        let Some(rebind) = &mut self.rebind else { return };
        // Escape or B cancels at the very poll that lets go of Enter too.
        if rebind.wait_release && !back {
            if poll.held & CONFIRM == 0 {
                rebind.wait_release = false;
                rebind.ignored = down;
                self.show();
            }
            return;
        }
        let bind = rebind.bind;
        let Some(vk) = (if back { Some(ESCAPE) } else { rebind.next_key(&down) }) else { return };
        self.rebind = None;
        self.repeat = None;
        // The click that chose a button is not a click on the menu.
        self.mouse.forget_press();
        self.note = Some(bound(bind, vk));
        self.held.read();
        self.show();
    }

    // ---- Drawing -----------------------------------------------------------------------

    fn show_if_open(&mut self) {
        if self.open {
            self.show();
        }
    }

    /// The menu as it stands, from the next present on.
    fn show(&mut self) {
        if !self.held.pages().any(|def| def.page == self.page) {
            self.page = Page::Display;
            self.edit = None;
        }
        self.drawn = Some(Instant::now());
        panel::show_menu(pages::scene(self));
    }
}

/// Whether the engine keeps `vk` for itself: F5 to F8, F11, and the menu's, the monitor's and the comparison's keys.
fn reserved(vk: u8) -> bool {
    matches!(vk, 0x74..=0x77 | 0x7A) || [key(), suspect_gpu::overlay::perf::key_code(), super::monitor::compare_key()].contains(&vk)
}

/// Gives action `bind` the key `vk`, none with Delete, and says what came of it.
fn bound(bind: usize, vk: u8) -> String {
    let what = label(Row::Bind(bind));
    let Some(&action) = rebind::binds().get(bind) else { return String::new() };
    if vk == ESCAPE {
        return t("menu.note.cancelled").to_owned();
    }
    if vk == DELETE {
        return match rebind::bind(action, None) {
            Ok(path) => say("menu.note.cleared", &[&what, &file_name(&path)]),
            Err(e) => say("menu.note.clear_failed", &[&what, &e]),
        };
    }
    let name = rebind::name(vk);
    if reserved(vk) {
        return say("menu.note.key_reserved", &[&name]);
    }
    match rebind::bind(action, Some(vk)) {
        Ok(path) => {
            let name = words::keys(&rebind::keys_of(action));
            let others: Vec<&str> = rebind::also_on(action, vk)
                .into_iter()
                .filter_map(|other| rebind::binds().iter().position(|key| *key == other))
                .map(|i| label(Row::Bind(i)))
                .take(3)
                .collect();
            if others.is_empty() {
                say("menu.note.bound", &[&what, &name, &file_name(&path)])
            } else {
                say("menu.note.bound_shared", &[&what, &name, &others.join(", ")])
            }
        }
        Err(e) => say("menu.note.bind_failed", &[&what, &name, &e]),
    }
}

fn file_name(path: &std::path::Path) -> &str {
    path.file_name().and_then(|name| name.to_str()).unwrap_or("suspect.toml")
}

/// The words of when a change is in force.
fn when_words(when: When) -> &'static str {
    match when {
        When::Now => t("menu.effect.now"),
        When::Reset => t("menu.effect.reset"),
        When::Start => t("menu.effect.start"),
    }
}

#[cfg(test)]
mod tests;
