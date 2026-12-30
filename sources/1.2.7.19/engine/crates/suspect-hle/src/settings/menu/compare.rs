//! Before and after: one picture of the same spot with the settings in force and with the ones prepared here, and the
//! key that goes from the ones to the others while playing.
//!
//! Nothing of it is saved: the prepared values are put in force as one tries a value before keeping it, and the
//! player's come back whatever happens, before anything else reads the settings. A pair lives as long as the game, and
//! a game closed with the other side in force starts with the player's, for the file never had anything else.
//!
//! [`Run`] is stepped at each poll of the input and never waits: the frames are read back, put together and written by
//! threads of their own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use suspect_gpu::branding::{EDITION, VERSION};
use suspect_gpu::capture::photo;
use suspect_gpu::overlay::suspect::compare::{self as picture, Shot};
use suspect_gpu::overlay::suspect::{self as panel, theme};
use suspect_gpu::{dlss, metrics, sensors};
use suspect_ingame_ui::{GamePauseState, OverlayHost, SettingId, When};
use suspect_settings_core::own::find;

use super::held::Held;
use super::rows::Row;
use super::view::{Control, Fact, Help, RowView};
use super::words::{label, say, t};
use super::{BACK, Device, Menu, TOGGLE, bench, draft, reasons, saved, stable};
use crate::settings::{OverlaySettings, monitor, own, own_fields};
use crate::{autotune, benchmark, modules};

/// How many whole seconds each side is measured.
const SECONDS: usize = 2;
/// What a side is given to settle, once the title has it: this long and this many frames; more after a frame reset,
/// for the title still builds its targets, and more for textures, which are read again.
pub(super) const SETTLE: Duration = Duration::from_millis(1500);
pub(super) const FRAMES: u64 = 90;
pub(super) const AFTER_RESET: Duration = Duration::from_secs(3);
pub(super) const TEXTURES: Duration = Duration::from_secs(5);
/// A frame reset is waited for no longer than this, and in the search for a culprit pipelines still being made neither.
pub(super) const MOST: Duration = Duration::from_secs(8);
/// All of it. Whatever is not done by then is given up.
const LONGEST: Duration = Duration::from_secs(20);
/// The least between two presses of the key, and where an option of the pair resets the picture.
const APART: Duration = Duration::from_millis(500);
const APART_RESET: Duration = Duration::from_millis(1500);
/// How long the small card stays once it has said the frame rate, and how long it waits for that.
const CARD: Duration = Duration::from_secs(2);
const UNCOUNTED: Duration = Duration::from_secs(5);
/// The lines of the page's card.
pub(super) const LINES: usize = 26;

/// The key was pressed since the last poll.
static PRESSED: AtomicBool = AtomicBool::new(false);

/// The key as each poll of the keyboard has it.
pub(crate) fn key(down: bool) {
    static DOWN: AtomicBool = AtomicBool::new(false);
    if !DOWN.swap(down, Ordering::Relaxed) && down {
        PRESSED.store(true, Ordering::Relaxed);
    }
}

// ---- The running title ---------------------------------------------------------------

/// What draws the frame: the upscaler, and the sizes it goes from and to.
pub(super) type Upscaling = (u32, Option<[u32; 4]>);

/// One second of the run.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Second {
    fps: f64,
    /// The card's time for a frame.
    card: Option<f64>,
    /// The world was drawn.
    drawn: bool,
    /// Pipelines were being made, whose stutter is not of the settings.
    making: bool,
}

pub(super) type Save = Box<dyn FnOnce(&[u8]) -> Option<String> + Send>;

/// What this and the search for a culprit need of the running title; a test stands in for it.
pub(super) trait Game: Send {
    fn now(&self) -> Instant;
    fn frames(&self) -> u64;
    /// The whole seconds counted after `since`.
    fn seconds(&self, since: Instant) -> Vec<Second>;
    /// Whether the world is drawn now.
    fn drawing(&self) -> bool;
    /// Pipelines are being made.
    fn making(&self) -> bool;
    fn state(&self) -> GamePauseState;
    fn focused(&self) -> bool;
    /// A change waits for the title's next frame reset.
    fn resetting(&self) -> bool;
    fn upscaling(&self) -> Upscaling;
    /// The next frame as it is shown, without the engine's panels; nothing where it could not be read back.
    fn photo(&self) -> Receiver<Option<Shot>>;
    /// What writes the picture and gives back its name.
    fn save(&self) -> Save;
    fn current(&self, id: SettingId) -> Option<u16>;
    /// Puts `v` in force and saves nothing; `None` where the engine refuses it.
    fn put(&self, id: SettingId, v: u16) -> Option<When>;
    /// The same for an option of `[suspect]`, by its word; its own again with `None`.
    fn try_own(&self, key: &'static str, word: Option<&'static str>) -> bool;
    /// The card's load is asked for, or no more.
    fn watch(&self, on: bool);
}

struct Title;

impl Game for Title {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn frames(&self) -> u64 {
        metrics::frames()
    }

    fn seconds(&self, since: Instant) -> Vec<Second> {
        // Where nothing times the card's own work the driver's count of its load stands in.
        let now = metrics::last_second().and_then(|second| second.card_ms());
        let began = |at: Instant| at.checked_sub(Duration::from_secs(1));
        // How many were being made is known of each second's end: of its begin the one before tells.
        let mut making = false;
        let mut seconds = Vec::new();
        for m in metrics::moments() {
            let at_its_begin = std::mem::replace(&mut making, m.making > 0);
            if began(m.at).is_some_and(|began| began >= since) {
                let card = m.second.card_ms().or(now);
                seconds.push(Second { fps: m.second.fps, card, drawn: is_drawn(&m.second), making: making || at_its_begin });
            }
        }
        seconds
    }

    fn drawing(&self) -> bool {
        metrics::last_second().is_some_and(|second| is_drawn(&second))
    }

    fn making(&self) -> bool {
        metrics::moments().last().is_some_and(|m| m.making > 0)
    }

    fn state(&self) -> GamePauseState {
        crate::mousehook::pause_state()
    }

    fn focused(&self) -> bool {
        suspect_gpu::frame::window_focused()
    }

    fn resetting(&self) -> bool {
        dlss::reset_awaited()
    }

    fn upscaling(&self) -> Upscaling {
        let upscaler = dlss::effective_upscaler();
        // Only an upscaler of ours tells its sizes: without one those of the last are left.
        (upscaler, dlss::dispatched_sizes().filter(|_| upscaler != dlss::OWN))
    }

    fn photo(&self) -> Receiver<Option<Shot>> {
        let (send, receive) = mpsc::channel();
        let asked = std::thread::Builder::new().name("suspect-compare".into()).spawn(move || {
            let shot = photo::capture_rgb().inspect_err(|e| tracing::warn!(%e, "compare: no frame"));
            let _ = send.send(shot.ok().map(|(_, shot)| shot));
        });
        if let Err(e) = asked {
            tracing::warn!(%e, "compare: no frame");
        }
        receive
    }

    fn save(&self) -> Save {
        Box::new(|png| modules::photo::save_comparison(png).inspect_err(|e| tracing::warn!(%e, "compare: not saved")).ok())
    }

    fn current(&self, id: SettingId) -> Option<u16> {
        OverlaySettings.current(id)
    }

    fn put(&self, id: SettingId, v: u16) -> Option<When> {
        OverlaySettings.apply_live_setting(id, v, OverlaySettings.timing(id)).ok()
    }

    fn try_own(&self, key: &'static str, word: Option<&'static str>) -> bool {
        try_own(key, word)
    }

    fn watch(&self, on: bool) {
        sensors::want(metrics::COMPARE, on);
    }
}

fn is_drawn(second: &metrics::Second) -> bool {
    second.draws >= metrics::MENU_DRAWS as f64
}

// ---- The two sides -------------------------------------------------------------------

/// One option of the pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub(super) id: SettingId,
    /// What it goes back to: no choice, where nobody made one ([`Held::before`]).
    back: u16,
    /// The value it has, which is what the picture says.
    shown: u16,
    /// The one tried.
    pub(super) to: u16,
}

/// The options that are seen in a picture and that the engine puts in force without writing them down. The others
/// change the file at once, or something else than the picture.
pub(super) fn is_seen(id: SettingId) -> bool {
    use SettingId as S;
    match id {
        S::Upscaler | S::UpscaleQuality | S::DlssPreset | S::RayReconstruction | S::RrMode | S::RrPreset | S::ScalingMode | S::Taa => true,
        S::Sharpening | S::SharpenMode | S::TextureDetail | S::TextureBias | S::RainFix => true,
        S::DlssNrIntensity | S::DlssNrStructure | S::DlssNrTone | S::DlssNrSkin => true,
        S::MotionBlur | S::MotionBlurScale | S::MotionBlurLimit | S::DepthOfField | S::Vignette => true,
        S::Gamma | S::Exposure | S::HdrPeak | S::HdrPaperWhite | S::HdrBrightness | S::HdrTonemap => true,
        _ => id.game_key().is_some_and(|key| key.starts_with("hdr_")),
    }
}

/// Whether the title takes `id` at the frame reset that [`Game::resetting`] tells of.
pub(super) fn is_of_the_upscaler(id: SettingId) -> bool {
    use SettingId as S;
    matches!(id, S::Upscaler | S::UpscaleQuality | S::RayReconstruction | S::RrMode | S::DlssPreset)
}

/// Why `row` is not compared; `None` where it is.
fn left_out(menu: &Menu, row: Row, v: u16) -> Option<&'static str> {
    use SettingId as S;
    let id = match row {
        Row::Engine(S::FrameGen | S::StreamlineFg | S::FgCamera | S::MfgUnlocker | S::FrameWarpWithFg) => return Some("compare.left.generation"),
        _ if menu.held.timing(row, v) == When::Start => return Some("compare.left.restart"),
        // The row shows what a preset wrote for the next start and the title runs with another value: neither of the
        // two is what one would go back to.
        _ if menu.held.pending(row) => return Some("compare.left.restart"),
        Row::Engine(id) if is_seen(id) => id,
        Row::Engine(_) => return Some("compare.left.not_seen"),
        // Suspect's own are saved as they change.
        _ => return Some("compare.left.untried"),
    };
    let row = Row::Engine(id);
    if menu.held.value(row).is_none() || menu.held.before(row).is_none() {
        return Some("compare.left.untried");
    }
    let prepared = reasons::as_prepared(menu);
    let idle = reasons::why_not(menu, row, &prepared, reasons::truth(menu).as_ref()).is_some_and(|why| why.marked);
    idle.then_some("compare.left.no_effect")
}

/// What is prepared: the options that are compared, in the order they are put in force, and the names of the others
/// with why not.
fn sides(menu: &Menu) -> (Vec<Change>, Vec<(&'static str, &'static str)>) {
    let mut prepared = menu.draft.clone();
    prepared.sort_by_key(|&(row, _)| draft::turn(row));
    let (mut changes, mut left) = (Vec::new(), Vec::new());
    for (row, to) in prepared {
        match (left_out(menu, row, to), row) {
            (Some(why), _) => left.push((label(row), t(why))),
            (None, Row::Engine(id)) => changes.extend(change_of(&menu.held, id, to)),
            _ => {}
        }
    }
    for (section, key, _) in menu.beside.iter().filter(|loose| saved::counts(loose)) {
        left.push((saved::row_of(section, key).map_or_else(|| stable::name(key), label), t("compare.left.untried")));
    }
    (changes, left)
}

pub(super) fn change_of(held: &Held, id: SettingId, to: u16) -> Option<Change> {
    let row = Row::Engine(id);
    Some(Change { id, back: held.before(row)?, shown: held.value(row)?, to })
}

/// The player's own values back in force: the ones a change goes back to, and where what that gives is not what they
/// had, what they had. Every one is tried, whatever becomes of the others; those that did not go back are given.
pub(super) fn bring_back(game: &dyn Game, changes: &[Change]) -> Vec<SettingId> {
    for change in changes {
        let _ = game.put(change.id, change.back);
    }
    for change in changes.iter().filter(|change| game.current(change.id) != Some(change.shown)) {
        let _ = game.put(change.id, change.shown);
    }
    let lost: Vec<SettingId> = changes.iter().filter(|change| game.current(change.id) != Some(change.shown)).map(|change| change.id).collect();
    if !lost.is_empty() {
        tracing::warn!(?lost, "menu: not back at the player's values");
    }
    lost
}

// ---- A run ---------------------------------------------------------------------------

/// Why it ended without a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Cancelled,
    /// The title paused, loaded, went on or stopped drawing.
    Moved,
    Focus,
    Refused(SettingId),
    NotTaken(SettingId),
    /// Pipelines were being made all along.
    Shaders,
    Failed,
}

impl Stop {
    fn says(self) -> String {
        let name = |id: SettingId| label(Row::Engine(id));
        match self {
            Stop::Cancelled => t("compare.cancelled").to_owned(),
            Stop::Moved => t("compare.moved").to_owned(),
            Stop::Focus => t("compare.focus").to_owned(),
            Stop::Refused(id) => say("compare.refused", &[&name(id)]),
            Stop::NotTaken(id) => say("compare.not_taken", &[&name(id)]),
            Stop::Shaders => t("compare.shaders").to_owned(),
            Stop::Failed => t("compare.failed").to_owned(),
        }
    }
}

/// One side, measured and photographed.
#[derive(Debug)]
struct Taken {
    fps: f64,
    card: Option<f64>,
    shot: Shot,
}

impl Taken {
    fn of(seconds: &[Second], shot: Shot) -> Taken {
        let mean = |all: &[f64]| (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64);
        let fps: Vec<f64> = seconds.iter().map(|second| second.fps).collect();
        let card: Vec<f64> = seconds.iter().filter_map(|second| second.card).collect();
        Taken { fps: mean(&fps).unwrap_or_default(), card: mean(&card), shot }
    }
}

enum Stage {
    /// Counts whole seconds from `since` on, then waits for the frame.
    Measure { since: Instant, seconds: Vec<Second>, shot: Option<Receiver<Option<Shot>>> },
    /// The prepared values were put in force at `put`; since when the title has them, and the frames until then.
    Settle { put: Instant, taken: Option<(Instant, u64)> },
}

impl Stage {
    fn measure(since: Instant) -> Stage {
        Stage::Measure { since, seconds: Vec::new(), shot: None }
    }
}

struct Run {
    changes: Vec<Change>,
    began: Instant,
    state: GamePauseState,
    /// What upscaled the frame with the player's settings.
    before: Upscaling,
    stage: Stage,
    taken: Vec<Taken>,
    /// The prepared values were put in force, or some of them.
    tried: bool,
    resets: bool,
}

impl Run {
    fn new(game: &dyn Game, changes: Vec<Change>) -> Run {
        let began = game.now();
        Run { changes, began, state: game.state(), before: game.upscaling(), stage: Stage::measure(began), taken: Vec::new(), tried: false, resets: false }
    }

    /// The option of the pair that has to change what upscales the frame, or the sizes.
    fn resizes(&self) -> Option<SettingId> {
        let asks = [SettingId::Upscaler, SettingId::UpscaleQuality, SettingId::RayReconstruction];
        self.changes.iter().map(|change| change.id).find(|id| asks.contains(id))
    }

    fn rest(&self) -> Duration {
        let textures = self.changes.iter().any(|change| matches!(change.id, SettingId::TextureDetail | SettingId::TextureBias));
        let of = |is: bool, rest: Duration| if is { rest } else { SETTLE };
        of(textures, TEXTURES).max(of(self.resets, AFTER_RESET))
    }

    /// Goes on as far as it can without waiting: both sides once they are there.
    fn step(&mut self, game: &dyn Game) -> Result<bool, Stop> {
        let now = game.now();
        let settling = matches!(self.stage, Stage::Settle { .. });
        let state = game.state();
        // (The title may say that it loads while it builds the frame's targets again.)
        if state != self.state && !(settling && state == GamePauseState::Loading) {
            return Err(Stop::Moved);
        }
        if !game.focused() {
            return Err(Stop::Focus);
        }
        if now.saturating_duration_since(self.began) > LONGEST {
            return Err(self.late(game));
        }
        let resizes = self.resizes();
        let rest = self.rest();
        match &mut self.stage {
            Stage::Measure { since, seconds, shot } => {
                let Some(waiting) = shot else {
                    let whole = game.seconds(*since);
                    if whole.iter().any(|second| !second.drawn) {
                        return Err(Stop::Moved);
                    }
                    *seconds = whole.into_iter().filter(|second| !second.making).collect();
                    if seconds.len() >= SECONDS {
                        *shot = Some(game.photo());
                    }
                    return Ok(false);
                };
                let frame = match waiting.try_recv() {
                    Err(TryRecvError::Empty) => return Ok(false),
                    Ok(Some(frame)) => frame,
                    Ok(None) | Err(TryRecvError::Disconnected) => return Err(Stop::Failed),
                };
                self.taken.push(Taken::of(seconds, frame));
                if self.taken.len() < 2 {
                    self.try_the_prepared(game, now)?;
                    return Ok(false);
                }
                Ok(true)
            }
            Stage::Settle { put, taken } => {
                let Some((at, frames)) = *taken else {
                    let same = resizes.filter(|_| game.upscaling() == self.before);
                    if !game.resetting() && same.is_none() {
                        *taken = Some((now, game.frames()));
                    } else if now.saturating_duration_since(*put) > MOST {
                        return Err(self.late(game));
                    }
                    return Ok(false);
                };
                let settled = now.saturating_duration_since(at) >= rest && !game.making();
                if settled && state == self.state && game.frames().saturating_sub(frames) >= FRAMES {
                    self.stage = Stage::measure(now);
                }
                Ok(false)
            }
        }
    }

    fn try_the_prepared(&mut self, game: &dyn Game, now: Instant) -> Result<(), Stop> {
        self.tried = true;
        for change in &self.changes {
            match game.put(change.id, change.to) {
                Some(When::Now) => {}
                Some(When::Reset) => self.resets = true,
                Some(When::Start) | None => return Err(Stop::Refused(change.id)),
            }
        }
        self.stage = Stage::Settle { put: now, taken: None };
        Ok(())
    }

    /// What to say when the time is over.
    fn late(&self, game: &dyn Game) -> Stop {
        let waits = || self.resizes().or_else(|| self.changes.iter().map(|change| change.id).find(|&id| is_of_the_upscaler(id)));
        let making = |since: Instant| game.making() || game.seconds(since).iter().any(|second| second.making);
        match self.stage {
            Stage::Settle { taken: None, .. } => waits().map_or(Stop::Failed, Stop::NotTaken),
            Stage::Settle { taken: Some((since, _)), .. } | Stage::Measure { since, shot: None, .. } if making(since) => Stop::Shaders,
            _ => Stop::Failed,
        }
    }

    fn says(&self, device: Device) -> String {
        let key = if device == Device::Pad { "B" } else { "Esc" };
        say(if self.tried { "compare.step_after" } else { "compare.step_before" }, &[&key])
    }
}

// ---- What the menu keeps -------------------------------------------------------------

struct Pair {
    changes: Vec<Change>,
    resets: bool,
}

/// The small card while playing.
struct Card {
    title: String,
    line: String,
    /// The first second it can say the rate of begins then.
    since: Instant,
    until: Instant,
    counted: bool,
    /// As it was last shown.
    shown: Option<panel::Shown>,
}

pub(super) struct Desk {
    pub(super) game: Box<dyn Game>,
    run: Option<Run>,
    /// The picture being put together, as its name once it is written.
    saving: Option<Receiver<Option<String>>>,
    /// The last two sides compared.
    pair: Option<Pair>,
    /// The other side is in force while playing: the way back.
    away: Option<Vec<Change>>,
    swapped: Option<Instant>,
    card: Option<Card>,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk { game: Box::new(Title), run: None, saving: None, pair: None, away: None, swapped: None, card: None }
    }
}

/// The benchmark or the automatic adjustment runs, whose cards and figures are their own.
fn is_measuring() -> bool {
    benchmark::running() || autotune::running()
}

pub(super) fn is_running(menu: &Menu) -> bool {
    menu.compare.run.is_some()
}

/// Something else than the player's own settings is in force.
pub(super) fn is_trying(menu: &Menu) -> bool {
    menu.compare.away.is_some() || menu.compare.run.as_ref().is_some_and(|run| run.tried)
}

/// At each poll of the input. `true` while a comparison runs: the menu takes nothing else then.
pub(super) fn tick(menu: &mut Menu, pressed: u32) -> bool {
    let asked = PRESSED.swap(false, Ordering::Relaxed);
    take_saved(menu);
    tend_card(menu);
    if is_running(menu) {
        go_on(menu, pressed & (BACK | TOGGLE) != 0);
        return true;
    }
    if asked && !menu.open {
        swap(menu);
    } else if asked && menu.dialog.is_none() && menu.rebind.is_none() && !bench::is_typing(menu) {
        ask(menu);
        menu.show();
    }
    false
}

/// Compares what is prepared, or says why not.
pub(super) fn ask(menu: &mut Menu) {
    menu.leave_row();
    menu.note = Some(match begin(menu) {
        Ok(run) => {
            menu.compare.game.watch(true);
            let says = run.says(menu.device);
            menu.compare.run = Some(run);
            says
        }
        Err(why) => why,
    });
}

/// Something else measures, or the last picture is still being written.
pub(super) fn is_busy(menu: &Menu) -> bool {
    is_measuring() || menu.compare.saving.is_some()
}

fn try_own(key: &str, word: Option<&str>) -> bool {
    // The draw distance has a way of its own to be tried, the automatic adjustment's.
    if let Some(def) = find(key).filter(|_| key == "draw_scale") {
        own_fields::try_draw_scale(word.and_then(|word| def.number(word)));
        return true;
    }
    own::try_word(key, word)
}

/// The world is there to be looked at.
pub(super) fn is_playing(game: &dyn Game) -> bool {
    !matches!(game.state(), GamePauseState::Loading | GamePauseState::Frontend) && game.drawing()
}

fn begin(menu: &Menu) -> Result<Run, String> {
    let (changes, left) = sides(menu);
    let game = &*menu.compare.game;
    if is_busy(menu) {
        return Err(t("compare.busy").to_owned());
    }
    if changes.is_empty() {
        return Err(match left.as_slice() {
            [] => t("compare.nothing").to_owned(),
            [(name, why), rest @ ..] => {
                let more = if rest.is_empty() { String::new() } else { format!(", {}", say("compare.more", &[&rest.len()])) };
                say("compare.only_left_out", &[&format!("{name} ({}){more}", why.to_lowercase())])
            }
        });
    }
    if !is_playing(game) {
        return Err(t("compare.not_playing").to_owned());
    }
    Ok(Run::new(game, changes))
}

fn go_on(menu: &mut Menu, cancel: bool) {
    let Some(mut run) = menu.compare.run.take() else { return };
    let tried = run.tried;
    let end = match if cancel { Err(Stop::Cancelled) } else { run.step(&*menu.compare.game) } {
        Ok(false) => {
            let changed = run.tried != tried;
            if changed {
                menu.note = Some(run.says(menu.device));
            }
            menu.compare.run = Some(run);
            if changed || menu.drawn.is_none_or(|at| at.elapsed() >= super::REFRESH) {
                menu.show_if_open();
            }
            return;
        }
        Ok(true) => Ok(()),
        Err(stop) => Err(stop),
    };
    menu.compare.game.watch(false);
    let lost = if run.tried { back_at_home(menu, &run.changes) } else { None };
    menu.note = Some(match end {
        Ok(()) => {
            tracing::info!(options = run.changes.len(), "compare: both sides taken");
            put_together(menu, run)
        }
        Err(stop) => {
            tracing::info!(?stop, "compare: no picture");
            stop.says()
        }
    });
    if lost.is_some() {
        menu.note = lost;
    }
    menu.show_if_open();
}

/// The player's own values, and everything that follows them: what the menu holds and how long the settings have held.
/// A line for the player where one did not go back.
fn back_at_home(menu: &mut Menu, changes: &[Change]) -> Option<String> {
    let lost = bring_back(&*menu.compare.game, changes);
    menu.held.read();
    menu.watch.restart();
    lost.first().map(|&id| say("compare.not_back", &[&label(Row::Engine(id))]))
}

/// The same before the menu opens, or anything else that reads the settings.
pub(super) fn go_home(menu: &mut Menu) {
    menu.compare.card = None;
    if let Some(changes) = menu.compare.away.take() {
        menu.note = back_at_home(menu, &changes);
    }
}

// ---- The picture ---------------------------------------------------------------------

fn words(menu: &Menu, run: &Run) -> picture::Words {
    let name = |id: SettingId, v: u16| menu.held.text(Row::Engine(id), Some(v));
    let side = |i: usize, key: &'static str| {
        let taken = &run.taken[i];
        let card = taken.card.map(|ms| say("compare.card_time", &[&format_args!("{ms:.1}")])).unwrap_or_default();
        picture::Side { name: t(key).to_owned(), fps: format!("{:.0}", taken.fps), card }
    };
    let change = |c: &Change| picture::Change { name: label(Row::Engine(c.id)).to_owned(), before: name(c.id, c.shown), after: name(c.id, c.to) };
    let zoomed = picture::zoom_of(run.taken[0].shot.width) > 1;
    picture::Words {
        sides: [side(0, "compare.side_before"), side(1, "compare.side_after")],
        changed: t("compare.changed").to_owned(),
        changes: run.changes.iter().map(change).collect(),
        more: say("compare.more", &[&run.changes.len().saturating_sub(picture::MOST)]),
        place: t(if zoomed { "compare.place" } else { "compare.place_real" }).to_owned(),
        foot: t("compare.figures").to_owned(),
        edition: format!("{} {VERSION}", EDITION.to_uppercase()),
    }
}

/// Has the picture made and written by a thread of its own; what is said meanwhile.
fn put_together(menu: &mut Menu, mut run: Run) -> String {
    let words = words(menu, &run);
    let save = menu.compare.game.save();
    let (Some(after), Some(before)) = (run.taken.pop(), run.taken.pop()) else { return Stop::Failed.says() };
    menu.compare.pair = Some(Pair { changes: run.changes, resets: run.resets });
    let (send, receive) = mpsc::channel();
    let made = std::thread::Builder::new().name("suspect-compare".into()).spawn(move || {
        let name = picture::compose(&before.shot, &after.shot, &words).and_then(|shot| save(&photo::png(&shot)));
        let _ = send.send(name);
    });
    if let Err(e) = made {
        tracing::warn!(%e, "compare: no picture");
    }
    menu.compare.saving = Some(receive);
    t("compare.saving").to_owned()
}

/// The picture is written, or could not be.
fn take_saved(menu: &mut Menu) {
    let Some(saving) = &menu.compare.saving else { return };
    let name = match saving.try_recv() {
        Err(TryRecvError::Empty) => return,
        Ok(name) => name,
        Err(TryRecvError::Disconnected) => None,
    };
    menu.compare.saving = None;
    if menu.open {
        menu.note = Some(match (&name, key_name()) {
            (Some(name), Some(key)) => say("compare.saved", &[name, &key]),
            (Some(name), None) => say("compare.saved_no_key", &[name]),
            (None, _) => t("compare.not_saved").to_owned(),
        });
        menu.show();
    } else {
        let (title, line) = match name {
            Some(name) => (t("compare.row"), name),
            None => (t("compare.not_saved"), String::new()),
        };
        show_card(menu, title.to_owned(), line, None);
    }
}

/// The key's name, while it is not another's.
fn key_name() -> Option<&'static str> {
    (monitor::compare_key() != 0).then(|| own::get("compare_key"))
}

// ---- The key while playing -----------------------------------------------------------

/// A press of the key since the last poll is nobody's: something else than the two sides is being tried.
pub(super) fn forget_the_key() {
    PRESSED.store(false, Ordering::Relaxed);
}

/// "Upscaler mode Quality +2".
fn named(menu: &Menu, changes: &[Change]) -> String {
    let Some(first) = changes.first() else { return String::new() };
    let row = Row::Engine(first.id);
    let mut name = format!("{} {}", label(row), menu.held.text(row, Some(first.to)));
    if changes.len() > 1 {
        name = format!("{name} {}", say("compare.more", &[&(changes.len() - 1)]));
    }
    name
}

/// From the player's settings to the other side of the last pair, or back.
fn swap(menu: &mut Menu) {
    let game = &*menu.compare.game;
    let now = game.now();
    if is_measuring() || matches!(game.state(), GamePauseState::Loading | GamePauseState::Frontend) || game.resetting() {
        return;
    }
    let Some(pair) = &menu.compare.pair else {
        return show_card(menu, t("compare.swap_none").to_owned(), say("compare.swap_none.about", &[&own::get("menu_key")]), None);
    };
    let (apart, settle) = if pair.resets { (APART_RESET, Duration::from_secs(2)) } else { (APART, Duration::from_millis(300)) };
    if menu.compare.swapped.is_some_and(|at| now.saturating_duration_since(at) < apart) {
        return;
    }
    menu.compare.swapped = Some(now);
    if menu.compare.away.is_none() {
        menu.held.read();
    }
    // What a preset wrote since, for the next start, is left out here too ([`left_out`]).
    let (pair, waiting): (Vec<Change>, Vec<Change>) = pair.changes.iter().copied().partition(|c| !menu.held.pending(Row::Engine(c.id)));
    // Where the player kept the prepared ones since, B is home. (As the menu holds them: of some options the engine
    // only tells what was saved, whatever is tried.)
    let kept = pair.iter().all(|c| menu.held.value(Row::Engine(c.id)) == Some(c.to));
    let (home, other) = if kept { ("B", "A") } else { ("A", "B") };
    let (title, line) = if let Some(own) = menu.compare.away.take() {
        let lost = back_at_home(menu, &own);
        (say("compare.home", &[&home]), lost.unwrap_or_else(|| t("compare.home.about").to_owned()))
    } else {
        let there: Vec<Change> = pair.iter().filter_map(|c| change_of(&menu.held, c.id, if kept { c.shown } else { c.to })).collect();
        // (A code may have given them a number since that none of the menu's choices is: it could not put it back.)
        let left = [(pair.is_empty(), waiting.first(), "compare.left.restart"), (there.is_empty(), pair.first(), "compare.left.untried")];
        if let Some((first, why)) = left.into_iter().find_map(|(all, first, why)| Some((first.filter(|_| all)?, why))) {
            let why = format!("{} ({})", label(Row::Engine(first.id)), t(why).to_lowercase());
            return show_card(menu, t("compare.swap_none").to_owned(), why, None);
        }
        go_away(menu, other, there)
    };
    tracing::info!(away = menu.compare.away.is_some(), "compare: swapped");
    show_card(menu, title, line, Some(now + settle));
}

/// Puts the other side in force and says so; the player's stays where one of it is refused.
fn go_away(menu: &mut Menu, side: &str, there: Vec<Change>) -> (String, String) {
    let game = &*menu.compare.game;
    let refused = there.iter().find(|c| !matches!(game.put(c.id, c.to), Some(When::Now | When::Reset)));
    if let Some(refused) = refused {
        let lost = back_at_home(menu, &there);
        return (Stop::Refused(refused.id).says(), lost.unwrap_or_default());
    }
    let title = format!("{side}: {}", named(menu, &there));
    menu.watch.restart();
    menu.compare.away = Some(there);
    (title, say("compare.away", &[&key_name().unwrap_or_default()]))
}

/// The card over the game, not over a menu; it says the frame rate too where the seconds after `since` count.
pub(super) fn show_card(menu: &mut Menu, title: String, line: String, since: Option<Instant>) {
    if menu.open || is_measuring() {
        return;
    }
    let now = menu.compare.game.now();
    let shown = benchmark::card(&shortened(&title), &line, theme::ACCENT);
    menu.compare.card = Some(Card { title, line, since: since.unwrap_or(now), until: now + CARD, counted: since.is_none(), shown });
}

pub(super) fn has_card(menu: &Menu) -> bool {
    menu.compare.card.is_some()
}

/// `text` as long as the card has room for.
fn shortened(text: &str) -> String {
    const MOST: usize = 40;
    if text.chars().count() <= MOST { text.to_owned() } else { format!("{}\u{2026}", text.chars().take(MOST - 1).collect::<String>().trim_end()) }
}

/// The card says the frame rate as soon as there is one, and goes.
fn tend_card(menu: &mut Menu) {
    let desk = &mut menu.compare;
    let Some(card) = &mut desk.card else { return };
    let now = desk.game.now();
    let over = is_measuring();
    if !card.counted
        && !over
        && let Some(second) = desk.game.seconds(card.since).first()
    {
        (card.counted, card.until) = (true, now + CARD);
        let line = format!("{}  \u{00B7}  {}", say("compare.swap_fps", &[&format_args!("{:.0}", second.fps)]), card.line);
        card.shown = benchmark::card(&shortened(&card.title), &line, theme::ACCENT);
    }
    if over || (now >= card.until && (card.counted || now >= card.since + UNCOUNTED)) {
        benchmark::leave(desk.card.take().and_then(|card| card.shown));
    }
}

// ---- What is shown -------------------------------------------------------------------

pub(super) fn row_view() -> RowView {
    RowView { label: t("compare.row").to_owned(), value: t("compare.button").to_owned(), control: Control::Button, ..RowView::default() }
}

pub(super) fn help(menu: &Menu) -> Help {
    let (changes, left) = sides(menu);
    let mut facts: Vec<Fact> = Vec::new();
    for c in &changes {
        let text = |v: u16| menu.held.text(Row::Engine(c.id), Some(v));
        facts.push((label(Row::Engine(c.id)).to_owned(), text(c.shown), theme::TEXT));
        facts.push((String::new(), format!("\u{203A} {}", text(c.to)), theme::ACCENT));
    }
    facts.extend(left.iter().map(|&(name, why)| (name.to_owned(), why.to_owned(), theme::WARN)));
    facts.truncate(LINES);
    let nothing = changes.is_empty().then(|| (t("compare.nothing").to_owned(), theme::DIM));
    Help {
        name: t("compare.row").to_owned(),
        about: t("compare.about").to_owned(),
        card: !facts.is_empty(),
        facts,
        effect: nothing,
        status: key_name().filter(|_| !changes.is_empty()).map(|key| (say("compare.key", &[&key]), theme::TEXT)),
        ..Help::default()
    }
}

#[cfg(test)]
pub(super) mod tests;
