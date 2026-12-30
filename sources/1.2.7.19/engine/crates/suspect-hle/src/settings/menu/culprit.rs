//! Which option spoils the picture. The options that are not at their default are put there a few at a time, and some of
//! those that are at it are tried the other way; the player says each time whether it is better, and [`search`] what to
//! try next. It finds a fault that one of these options causes, or two of them, and nothing else: most faults of a
//! picture are none's.
//!
//! What is tried is only in force, as one tries a value before keeping it, through the same doors as the comparison
//! ([`super::compare`]). The settings file has nothing of it until the player says "leave it so" at the end, which is a
//! change like any other. Every other way out puts the player's own values back, and so does opening the menu.
//!
//! The menu is closed meanwhile and a card at the foot of the picture asks ([`card`]). It has the input while it asks;
//! "look around first" gives that back to the title until the menu's key.

mod card;
mod search;

use std::time::{Duration, Instant};

use suspect_gpu::overlay::suspect::scene::{Area, Scene};
use suspect_gpu::overlay::suspect::{self as panel, theme};
use suspect_ingame_ui::settings::value;
use suspect_ingame_ui::{GamePauseState, SettingId, When};
use suspect_settings_core::own::OWN;

use self::card::Card;
use self::search::{Answer, Set, Step, Verdict};
use super::compare::{self, Change, Game};
use super::rows::{self, Page, Row, page_of};
use super::view::{Fact, Help, inside};
use super::words::{label, own_words, say, t};
use super::{BACK, BACK_SOURCES, CONFIRM, CloseHold, Device, LEFT, Menu, Poll, RIGHT, SWALLOW_MAX, TOGGLE, draft, reasons};

/// Suspect's own options that are of the picture and in force as they change.
const OWN_ONES: [&str; 8] = [
    "dark_edges",
    "draw_scale",
    "frame_warp_reach",
    "neural_rendering_scale",
    "neural_rendering_style",
    "game_hdr_peak",
    "game_hdr_black_level",
    "game_hdr_brightness",
];

/// What is tried of an option that is at its default: effects that some see as a fault, and what draws the frame.
const THE_OTHER_WAY: [(SettingId, u16); 5] = [
    (SettingId::Vignette, value::OFF),
    (SettingId::DepthOfField, value::OFF),
    (SettingId::MotionBlur, value::OFF),
    (SettingId::RainFix, value::OFF),
    (SettingId::Upscaler, value::UPSCALER_OFF),
];

// ---- What is tried -------------------------------------------------------------------

/// An option and the value it is tried with.
struct Suspect {
    row: Row,
    to: u16,
    /// What that is for the engine: the option, and the rows that go with it. None for one of Suspect's own.
    changes: Vec<Change>,
    /// How long the picture takes to be as it will be.
    rest: Duration,
}

impl Suspect {
    /// Puts it in force; `false` where the engine refuses it, or would only take it at the next start.
    fn put(&self, game: &dyn Game) -> bool {
        match self.row {
            Row::Own(i) => own_words(&OWN[i]).get(usize::from(self.to)).is_some_and(|word| game.try_own(OWN[i].key, Some(word))),
            _ => self.changes.iter().all(|c| matches!(game.put(c.id, c.to), Some(When::Now | When::Reset))),
        }
    }

    /// The player's own again. `false` if it did not go back.
    fn back(&self, game: &dyn Game) -> bool {
        match self.row {
            Row::Own(i) => game.try_own(OWN[i].key, None),
            _ => compare::bring_back(game, &self.changes).is_empty(),
        }
    }

    /// Its name in the file, for the log.
    fn key(&self) -> String {
        match self.row {
            Row::Own(i) => OWN[i].key.to_owned(),
            Row::Engine(id) => format!("{id:?}={}", self.to),
            _ => String::new(),
        }
    }
}

/// The options to try, and the names of those of the picture that are not at their default either and cannot be.
#[derive(Default)]
struct Plan {
    suspects: Vec<Suspect>,
    groups: Vec<Set>,
    /// They wait for the next start.
    restart: Vec<&'static str>,
    /// Their value is none of the menu's, which could not put it back.
    custom: Vec<&'static str>,
}

/// Whether `row` is one of those that can be tried.
fn is_tried(row: Row) -> bool {
    match row {
        Row::Engine(id) => compare::is_seen(id) || id == SettingId::FrameGen,
        Row::Own(i) => OWN_ONES.contains(&OWN[i].key),
        _ => false,
    }
}

/// Whether `row` is one of Suspect's own that go into the title's settings, and the title takes those at its start alone.
fn waits_for_the_title(row: Row) -> bool {
    matches!(row, Row::Own(i) if OWN[i].key == "draw_scale" || OWN[i].key.starts_with("game_hdr_")) && !crate::settings::live()
}

/// Whether `row` has to do with the picture, for the names of those that wait for a restart.
fn is_of_the_picture(row: Row) -> bool {
    use SettingId as S;
    match row {
        Row::Engine(S::Language) => false,
        Row::Engine(S::WeatherFix | S::WaterDisturberOrder) => true,
        _ if rows::is_a_set(row) => false,
        _ => matches!(page_of(row), Some(Page::Display | Page::Upscaling | Page::Performance | Page::Image | Page::RayTracing | Page::Textures | Page::Advanced)),
    }
}

fn is_of_hdr(row: Row) -> bool {
    use SettingId as S;
    match row {
        Row::Engine(S::HdrPeak | S::HdrPaperWhite | S::HdrBrightness | S::HdrTonemap) => true,
        Row::Engine(id) => id.game_key().is_some_and(|key| key.starts_with("hdr_")),
        Row::Own(i) => OWN[i].key.starts_with("game_hdr_"),
        _ => false,
    }
}

/// How long the picture takes to be as it will be once `row` has `v`.
fn rest_of(menu: &Menu, row: Row, v: u16) -> Duration {
    let far = matches!(row, Row::Own(i) if OWN[i].key == "draw_scale");
    match row {
        // Read from the disk again, or put in and taken out as the title goes through the world.
        Row::Engine(SettingId::TextureDetail | SettingId::TextureBias) => compare::TEXTURES,
        _ if far => compare::TEXTURES,
        _ if menu.held.timing(row, v) == When::Reset => compare::AFTER_RESET,
        _ => compare::SETTLE,
    }
}

/// `row` tried with `to`, with the rows that go with it; `None` where the engine would not take it, or not in this run.
fn suspect(menu: &Menu, row: Row, to: u16) -> Option<Suspect> {
    let mut parts = vec![(row, to)];
    if let Row::Engine(id) = row {
        let with = draft::linked(menu, id, to)?;
        parts.extend(with.into_iter().map(|(id, v)| (Row::Engine(id), v)).filter(|&(row, v)| menu.held.value(row) != Some(v)));
    }
    parts.sort_by_key(|&(row, _)| draft::turn(row));
    if parts.iter().any(|&(row, v)| menu.held.lock(row).is_some() || menu.held.pending(row) || menu.held.timing(row, v) == When::Start) {
        return None;
    }
    let rest = parts.iter().map(|&(row, v)| rest_of(menu, row, v)).max()?;
    let change = |&(row, v): &(Row, u16)| if let Row::Engine(id) = row { Some(compare::change_of(&menu.held, id, v)) } else { None };
    let changes = parts.iter().filter_map(change).collect::<Option<Vec<Change>>>()?;
    Some(Suspect { row, to, changes, rest })
}

fn plan(menu: &Menu) -> Plan {
    let mut plan = Plan::default();
    let held = &menu.held;
    let (prepared, truth) = (reasons::as_prepared(menu), reasons::truth(menu));
    // What does nothing as things stand spoils nothing.
    let unheard = |row: Row| matches!(row, Row::Own(i) if OWN[i].key == "draw_scale") && !crate::settings::draw_scale_counts();
    let idle = |row: Row| (is_of_hdr(row) && !reasons::hdr_out()) || unheard(row) || reasons::why_not(menu, row, &prepared, truth.as_ref()).is_some_and(|why| why.marked);
    let mut all: Vec<Row> = rows::options().filter(|&row| !held.launcher_only(row) && held.lock(row).is_none()).collect();
    all.sort_by_key(|&row| draft::turn(row));
    let mut group: Set = 0;
    let add = |plan: &mut Plan, group: &mut Set, row: Row, to: u16| {
        // One that goes with another of them is tried with it.
        let known = matches!(row, Row::Engine(id) if plan.suspects.iter().any(|s| s.changes.iter().any(|c| c.id == id)));
        if known || plan.suspects.len() >= search::ROOM || idle(row) {
            return;
        }
        if let Some(suspect) = suspect(menu, row, to) {
            *group |= 1 << plan.suspects.len();
            plan.suspects.push(suspect);
        }
    };
    for (row, usual) in all.into_iter().filter_map(|row| Some((row, held.default_of(row)?))) {
        // (What nobody chose may show another value than its default: the title's own.)
        let chosen = held.value(row) != Some(usual) && held.before(row) != Some(usual);
        if held.pending(row) || held.timing(row, usual) == When::Start || waits_for_the_title(row) {
            if crate::settings::vi_limits().is_some() { continue; }
            // It is what runs that is seen: a choice that waits for the next start does nothing yet.
            if is_of_the_picture(row) && held.running(row) != Some(usual) && (chosen || held.value(row) == Some(usual)) && !idle(row) {
                plan.restart.push(label(row));
            }
        } else if is_tried(row) && chosen {
            if held.value(row).is_some() {
                add(&mut plan, &mut group, row, usual);
            } else if !idle(row) {
                plan.custom.push(label(row));
            }
        }
    }
    plan.groups.push(group);
    group = 0;
    for (id, to) in THE_OTHER_WAY {
        let row = Row::Engine(id);
        if held.lock(row).is_none() && held.value(row).is_some_and(|v| v != to) && held.before(row) == held.default_of(row) {
            add(&mut plan, &mut group, row, to);
        }
    }
    plan.groups.push(group);
    plan.groups.retain(|&group| group != 0);
    plan
}

// ---- A search ------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// What is tried was put in force at `put`; since when the title has it, and the frames until then.
    Settle { put: Instant, taken: Option<(Instant, u64)> },
    Ask,
    /// The title has the input, until the menu's key.
    Look,
    End(Verdict),
}

/// Why it ended before its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Cancelled,
    /// The title went to its first menu.
    Left,
    Refused(Row),
    /// The frame reset did not come: of this option, or of none of those tried.
    NotTaken(Option<Row>),
}

impl Stop {
    fn says(self) -> String {
        match self {
            Stop::Cancelled | Stop::NotTaken(None) => t("culprit.stopped.about").to_owned(),
            Stop::Left => t("compare.moved").to_owned(),
            Stop::Refused(row) => say("compare.refused", &[&label(row)]),
            Stop::NotTaken(Some(row)) => say("culprit.not_taken", &[&label(row)]),
        }
    }
}

/// What a poll came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Nothing,
    Draw,
    Stop(Stop),
    /// Everything back, and the menu.
    Menu,
    /// The one found stays, and is saved.
    Keep,
    Report,
    Again,
    Close,
}

struct Run {
    plan: Plan,
    said: Vec<Answer>,
    /// The options that are in force as they are tried.
    tried: Set,
    rest: Duration,
    /// The one of the last put or taken back that the title takes at its frame reset.
    resets: Option<Row>,
    stage: Stage,
    /// The button with the focus, and where they are on the card, as it was last drawn.
    at: usize,
    areas: Vec<Area>,
    mouse: Mouse,
    device: Device,
    /// An option that did not go back.
    lost: Option<&'static str>,
}

/// The cursor on the card: a click acts when the button is let go where it went down.
#[derive(Default)]
struct Mouse {
    last: Option<[f32; 2]>,
    held: Option<bool>,
    pressed: Option<usize>,
}

impl Run {
    fn new(plan: Plan, device: Device, now: Instant) -> Run {
        let stage = Stage::Settle { put: now, taken: None };
        Run { plan, said: Vec::new(), tried: 0, rest: compare::SETTLE, resets: None, stage, at: 0, areas: Vec::new(), mouse: Mouse::default(), device, lost: None }
    }

    fn of(&self, set: Set) -> impl Iterator<Item = &Suspect> {
        self.plan.suspects.iter().enumerate().filter(move |(i, _)| set >> i & 1 == 1).map(|(_, suspect)| suspect)
    }

    /// Has the options of `set` in force as they are tried, and the others as the player has them.
    fn put_in_force(&mut self, game: &dyn Game, set: Set) -> Result<(), Stop> {
        let (back, on) = (self.tried & !set, set & !self.tried);
        self.rest = self.of(back | on).map(|suspect| suspect.rest).max().unwrap_or(compare::SETTLE);
        let resets = self.of(back | on).find(|suspect| suspect.changes.iter().any(|c| compare::is_of_the_upscaler(c.id))).map(|suspect| suspect.row);
        self.resets = resets;
        self.stage = Stage::Settle { put: game.now(), taken: None };
        // Every one goes back, whatever becomes of the others.
        let lost = self.of(back).filter(|suspect| !suspect.back(game)).map(|suspect| label(suspect.row)).last();
        let refused = self.of(on).find(|suspect| !suspect.put(game)).map(|suspect| suspect.row);
        self.lost = self.lost.or(lost);
        self.tried = set;
        refused.map_or(Ok(()), |row| Err(Stop::Refused(row)))
    }

    /// Goes on with what the answers until now ask for.
    fn go_on(&mut self, game: &dyn Game) -> Result<(), Stop> {
        match search::next(&self.plan.groups, &self.said) {
            Step::Try(set) => self.put_in_force(game, set),
            Step::Done(verdict) => {
                // The one found is seen while the player says what to do with it.
                self.put_in_force(game, set_of(verdict))?;
                let names: Vec<String> = self.of(self.tried).map(Suspect::key).collect();
                tracing::info!(?verdict, ?names, questions = self.said.len(), tried = self.plan.suspects.len(), restart = ?self.plan.restart, custom = ?self.plan.custom, "culprit: over");
                (self.stage, self.at) = (Stage::End(verdict), 1);
                Ok(())
            }
        }
    }

    fn answer(&mut self, game: &dyn Game, better: bool) -> Next {
        let names: Vec<String> = self.of(self.tried).map(Suspect::key).collect();
        self.said.push(Answer { tried: self.tried, better });
        tracing::info!(question = self.said.len(), tried = ?names, better, "culprit: answered");
        self.go_on(game).map_or_else(Next::Stop, |()| Next::Draw)
    }

    /// Whether the picture is as it will be with what is tried.
    fn settled(&mut self, game: &dyn Game) -> Result<bool, Stop> {
        let Stage::Settle { put, taken } = &mut self.stage else { return Ok(false) };
        let now = game.now();
        if !game.focused() {
            // The title may not even draw: it begins anew when the player is back.
            (*put, *taken) = (now, None);
            return Ok(false);
        }
        if game.resetting() {
            let late = now.saturating_duration_since(*put) > compare::MOST;
            return if late { Err(Stop::NotTaken(self.resets)) } else { Ok(false) };
        }
        let (at, frames) = *taken.get_or_insert((now, game.frames()));
        let since = now.saturating_duration_since(at);
        let busy = (game.making() && since < compare::MOST) || game.state() == GamePauseState::Loading;
        Ok(since >= self.rest && !busy && game.frames().saturating_sub(frames) >= compare::FRAMES)
    }

    /// The buttons of the card as it stands.
    fn buttons(&self) -> &'static [&'static str] {
        match self.stage {
            Stage::Settle { .. } | Stage::Look => &[],
            Stage::Ask => &["culprit.yes", "culprit.no", "culprit.look"],
            Stage::End(Verdict::One(_) | Verdict::Both(..)) => &["culprit.leave", "culprit.back"],
            Stage::End(Verdict::Nothing) => &["culprit.report", "culprit.close"],
            Stage::End(Verdict::Unsure) => &["culprit.again", "culprit.close"],
        }
    }

    fn press(&mut self, game: &dyn Game, i: usize) -> Next {
        match (self.stage, i) {
            (Stage::Ask, 0 | 1) => self.answer(game, i == 0),
            (Stage::Ask, _) => {
                self.stage = Stage::Look;
                Next::Draw
            }
            (Stage::End(Verdict::One(_) | Verdict::Both(..)), 0) => Next::Keep,
            (Stage::End(Verdict::Nothing), 0) => Next::Report,
            (Stage::End(Verdict::Unsure), 0) => Next::Again,
            (Stage::End(_), _) => Next::Close,
            _ => Next::Nothing,
        }
    }

    /// The cursor at `point` of the card, with its left button `down` or not: what was clicked, and whether the focus
    /// moved.
    fn point(&mut self, point: Option<[f32; 2]>, down: bool) -> (Option<usize>, bool) {
        let held = self.mouse.held.replace(down).unwrap_or(down);
        let moved = std::mem::replace(&mut self.mouse.last, point) != point;
        let on = point.and_then(|point| self.areas.iter().position(|&area| inside(area, point)));
        let focus = on.filter(|&i| moved && i != self.at);
        self.at = focus.unwrap_or(self.at);
        if down && !held {
            self.mouse.pressed = on;
        }
        let clicked = if !down && held { self.mouse.pressed.take().filter(|&i| on == Some(i)) } else { None };
        (clicked, focus.is_some())
    }

    fn step(&mut self, game: &dyn Game, poll: &Poll, pressed: u32) -> Next {
        let over = matches!(self.stage, Stage::End(_));
        if !over && game.state() == GamePauseState::Frontend {
            return Next::Stop(Stop::Left);
        }
        if pressed & TOGGLE != 0 {
            if self.stage != Stage::Look {
                return Next::Menu;
            }
            self.ask();
            return Next::Draw;
        }
        if self.stage == Stage::Look {
            return Next::Nothing;
        }
        if pressed & BACK != 0 {
            return if over { Next::Close } else { Next::Stop(Stop::Cancelled) };
        }
        match self.settled(game) {
            Err(stop) => return Next::Stop(stop),
            Ok(true) => {
                self.ask();
                return Next::Draw;
            }
            Ok(false) => {}
        }
        let of = self.buttons().len();
        let point = poll.pointer.and_then(|[x, y]| panel::scene_point(x, y));
        let (clicked, focused) = self.point(point, poll.buttons[0]);
        if of == 0 {
            return Next::Nothing;
        }
        if let Some(i) = clicked {
            return self.press(game, i);
        }
        if pressed & LEFT != 0 {
            self.at = (self.at + of - 1) % of;
        } else if pressed & RIGHT != 0 {
            self.at = (self.at + 1) % of;
        } else if pressed & CONFIRM != 0 {
            return self.press(game, self.at);
        } else if !focused {
            return Next::Nothing;
        }
        Next::Draw
    }

    /// The question, with the focus on the button that answers nothing.
    fn ask(&mut self) {
        (self.stage, self.at) = (Stage::Ask, 2);
        self.mouse.pressed = None;
    }
}

fn set_of(verdict: Verdict) -> Set {
    match verdict {
        Verdict::One(i) => 1 << i,
        Verdict::Both(a, b) => 1 << a | 1 << b,
        Verdict::Nothing | Verdict::Unsure => 0,
    }
}

// ---- What the menu keeps -------------------------------------------------------------

#[derive(Default)]
pub(super) struct Desk {
    run: Option<Run>,
}

pub(super) fn is_running(menu: &Menu) -> bool {
    menu.culprit.run.is_some()
}

/// The row was pressed: begins, or says why not.
pub(super) fn ask(menu: &mut Menu) {
    match begin(menu) {
        Ok(run) => {
            menu.close_with(CONFIRM);
            start(menu, run);
        }
        Err(why) => menu.note = Some(why),
    }
}

fn begin(menu: &Menu) -> Result<Run, String> {
    let game = &*menu.compare.game;
    if draft::prepared(menu) > 0 {
        return Err(t("bench.staged").to_owned());
    }
    if compare::is_busy(menu) {
        return Err(t("compare.busy").to_owned());
    }
    if !compare::is_playing(game) {
        return Err(t("compare.not_playing").to_owned());
    }
    let plan = plan(menu);
    if plan.groups.is_empty() {
        return Err(t("culprit.nothing").to_owned());
    }
    Ok(Run::new(plan, menu.device, game.now()))
}

fn start(menu: &mut Menu, mut run: Run) {
    let names: Vec<String> = run.plan.suspects.iter().map(Suspect::key).collect();
    tracing::info!(?names, restart = ?run.plan.restart, custom = ?run.plan.custom, "culprit: begins");
    match run.go_on(&*menu.compare.game) {
        Ok(()) => {
            show(menu, &mut run);
            menu.culprit.run = Some(run);
        }
        Err(stop) => stopped(menu, run, stop),
    }
}

/// At each poll of the input. `None` while nothing is searched for; otherwise whether the title gets nothing of it.
pub(super) fn tick(menu: &mut Menu, poll: &Poll, pressed: u32) -> Option<bool> {
    let mut run = menu.culprit.run.take()?;
    compare::forget_the_key();
    if suspect_gpu::overlay::ingame::take_open_achievements() {
        put_back(menu, &mut run);
        menu.open_on(Page::Achievements);
        return Some(true);
    }
    let looked = run.stage == Stage::Look;
    let next = run.step(&*menu.compare.game, poll, pressed);
    let turned = std::mem::replace(&mut run.device, menu.device) != menu.device;
    match next {
        Next::Nothing | Next::Draw => {
            if next == Next::Draw || turned {
                show(menu, &mut run);
            }
            let looking = run.stage == Stage::Look;
            menu.culprit.run = Some(run);
            if looking && !looked {
                hold_the_press(menu);
            }
            // The press that gave the input back is not the title's.
            return Some(!looking || menu.hold_the_closing_press(poll));
        }
        Next::Stop(stop) => stopped(menu, run, stop),
        Next::Menu => {
            let over = matches!(run.stage, Stage::End(_));
            let lost = put_back(menu, &mut run);
            menu.open();
            menu.note = lost.or_else(|| (!over).then(|| Stop::Cancelled.says()));
            menu.show();
        }
        Next::Keep => keep(menu, run),
        Next::Report => {
            close(menu, run);
            if !suspect_gpu::overlay::ingame::bug_bundle_key() {
                compare::show_card(menu, t("menu.note.bundle_refused").to_owned(), String::new(), None);
            }
        }
        Next::Again => {
            close(menu, run);
            match begin(menu) {
                Ok(run) => start(menu, run),
                Err(why) => compare::show_card(menu, t("press.culprit.label").to_owned(), why, None),
            }
        }
        Next::Close => close(menu, run),
    }
    Some(true)
}

/// What is held now stays the menu's until it is let go.
fn hold_the_press(menu: &mut Menu) {
    let sources = menu.actions & (CONFIRM | BACK_SOURCES);
    menu.swallow = Some(CloseHold { sources, deadline: Instant::now() + SWALLOW_MAX });
}

/// The player's own values, and everything that follows them. A line for the player where one did not go back.
fn put_back(menu: &mut Menu, run: &mut Run) -> Option<String> {
    // (Nothing is tried in place of them, so nothing is refused.)
    let _ = run.put_in_force(&*menu.compare.game, 0);
    menu.held.read();
    menu.watch.restart();
    run.lost.map(|name| say("compare.not_back", &[&name]))
}

/// The same before the menu opens, or anything else that reads the settings.
pub(super) fn go_home(menu: &mut Menu) {
    if let Some(mut run) = menu.culprit.run.take() {
        put_back(menu, &mut run);
    }
}

fn close(menu: &mut Menu, mut run: Run) {
    let lost = put_back(menu, &mut run);
    panel::hide_menu();
    hold_the_press(menu);
    if let Some(lost) = lost {
        compare::show_card(menu, t("press.culprit.label").to_owned(), lost, None);
    }
}

fn stopped(menu: &mut Menu, run: Run, stop: Stop) {
    tracing::info!(?stop, "culprit: stopped");
    close(menu, run);
    // (What did not go back is said instead.)
    if !compare::has_card(menu) {
        compare::show_card(menu, t("culprit.stopped").to_owned(), stop.says(), None);
    }
}

/// "Leave it so": the menu opens at the option found, applied as the player would have, so that it can be undone there.
fn keep(menu: &mut Menu, mut run: Run) {
    let picks: Vec<(Row, u16)> = run.of(run.tried).map(|suspect| (suspect.row, suspect.to)).collect();
    put_back(menu, &mut run);
    menu.open();
    let Some(&(row, to)) = picks.first() else { return };
    menu.page = page_of(row).unwrap_or(menu.page);
    let at = menu.rows().iter().position(|of| *of == row);
    menu.set_cursor(at.unwrap_or(0));
    if draft::keep(menu, &picks) {
        menu.note = Some(match picks.len() {
            1 => say("culprit.kept", &[&label(row), &menu.held.text(row, Some(to))]),
            n => say("menu.note.applied", &[&n]),
        });
    }
    menu.show();
}

// ---- What is shown -------------------------------------------------------------------

/// The name of what the player presses to have the question back.
fn menu_key(device: Device) -> &'static str {
    if device == Device::Pad && super::chord() { t("culprit.chord") } else { crate::settings::own::get("menu_key") }
}

/// "Bloom: Off", with the value it is tried with or the player's.
fn with_value(menu: &Menu, suspect: &Suspect) -> String {
    format!("{}: {}", label(suspect.row), menu.held.text(suspect.row, Some(suspect.to)))
}

fn view(menu: &Menu, run: &Run) -> Card {
    let found: Vec<&Suspect> = run.of(run.tried).collect();
    let (title, about) = match run.stage {
        Stage::Settle { .. } => (t("culprit.wait").to_owned(), t("culprit.wait.about").to_owned()),
        Stage::Ask => (t("culprit.ask").to_owned(), t("culprit.ask.about").to_owned()),
        Stage::Look => (t("culprit.looking").to_owned(), say("culprit.looking.about", &[&menu_key(run.device)])),
        Stage::End(Verdict::One(_)) => {
            let [suspect] = found[..] else { return Card::default() };
            let text = |v: Option<u16>| menu.held.text(suspect.row, v);
            let about = say("culprit.one.about", &[&text(Some(suspect.to)), &text(menu.held.value(suspect.row))]);
            (say("culprit.one", &[&label(suspect.row)]), about)
        }
        Stage::End(Verdict::Both(..)) => {
            let with: Vec<String> = found.iter().map(|suspect| with_value(menu, suspect)).collect();
            (t("culprit.both").to_owned(), say("culprit.both.about", &[&with.join(", ")]))
        }
        Stage::End(Verdict::Nothing) => {
            let mut about = say("culprit.none.about", &[&run.plan.suspects.len()]);
            for (key, names) in [("culprit.none.restart", &run.plan.restart), ("culprit.none.custom", &run.plan.custom)] {
                if !names.is_empty() {
                    about = format!("{about} {}", say(key, &[&some_of(names)]));
                }
            }
            (t("culprit.none").to_owned(), format!("{about} {}", t("culprit.none.report")))
        }
        Stage::End(Verdict::Unsure) => (t("culprit.unsure").to_owned(), t("culprit.unsure.about").to_owned()),
    };
    let pad = run.device == Device::Pad;
    let over = matches!(run.stage, Stage::End(_));
    let stop = (if pad { "B" } else { "Esc" }, t(if over && run.tried == 0 { "menu.hint.close" } else { "culprit.hint.stop" }));
    let hints = match run.stage {
        Stage::Look => Vec::new(),
        Stage::Settle { .. } => vec![stop],
        _ => vec![("\u{2190} \u{2192}", t("menu.hint.choose")), (if pad { "A" } else { "Enter" }, t("menu.hint.set")), stop],
    };
    Card {
        heading: t("culprit.heading"),
        count: if over { String::new() } else { say("culprit.count", &[&(run.said.len() + 1)]) },
        title,
        about,
        buttons: run.buttons().iter().map(|key| t(key)).collect(),
        at: run.at,
        hints,
    }
}

/// The first names of `all`, and how many more there are.
fn some_of(all: &[&'static str]) -> String {
    const MOST: usize = 4;
    let first = all.iter().take(MOST).copied().collect::<Vec<_>>().join(", ");
    if all.len() > MOST { format!("{first}, {}", say("compare.more", &[&(all.len() - MOST)])) } else { first }
}

fn scene(menu: &Menu, run: &mut Run) -> Scene {
    let (scene, areas) = card::draw(&view(menu, run));
    run.areas = areas;
    scene
}

fn show(menu: &Menu, run: &mut Run) {
    panel::show_menu(scene(menu, run));
}

/// The row's own words, and on the card beside them what would be tried.
pub(super) fn help(menu: &Menu) -> Help {
    let plan = plan(menu);
    let tried = plan.suspects.iter().map(|s| (label(s.row).to_owned(), format!("\u{203A} {}", menu.held.text(s.row, Some(s.to))), theme::ACCENT));
    let restart = plan.restart.iter().map(|&name| (name.to_owned(), t("compare.left.restart").to_owned(), theme::WARN));
    let custom = plan.custom.iter().map(|&name| (name.to_owned(), t("compare.left.untried").to_owned(), theme::WARN));
    let facts: Vec<Fact> = tried.chain(restart).chain(custom).take(compare::LINES).collect();
    let row = Row::Press(rows::Press::Culprit);
    Help {
        name: label(row).to_owned(),
        about: super::words::about(row),
        card: !facts.is_empty(),
        facts,
        status: plan.restart.is_empty().then(|| (t("culprit.tries").to_owned(), theme::TEXT)).or_else(|| Some((t("culprit.tries.restart").to_owned(), theme::TEXT))),
        ..Help::default()
    }
}

#[cfg(test)]
pub(super) mod tests;
