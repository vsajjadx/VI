//! Suspect's own panels: the F10 menu down the left side of the picture
//! (or a small card in its place) and the F9 monitor in a corner of it (or the
//! middle of its top).
//!
//! Who owns a panel lays it out as a [`Scene`], on any thread, and gives it
//! here. A thread of this module draws it at the size the presents ask for and
//! hands the pixels to the engine's overlay as a [`Painter`], which blends them
//! over the frame by their alpha: display values in SDR, at the paper white in
//! HDR10 and scRGB (`super::blend`). A present copies a new picture into an
//! upload buffer once and records the draw; it never draws a scene itself.
//!
//! [`WORK`] is held for a few words at a time and nothing of the settings or of
//! [`super::ingame`] is called under it, so any thread may call in here with
//! its own locks held.

pub mod compare;
mod font;
pub mod perf;
pub mod scene;
pub mod theme;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

pub use scene::Scene;

use super::{Content, Painter, Place};

// ---- What the owners call ---------------------------------------------------

/// Shows `scene` as the menu, in place of the one shown: from the first present
/// after it is drawn.
pub fn show_menu(scene: Scene) -> Shown {
    Shown(show(Kind::Menu, scene))
}

/// A scene that was shown as the menu, for who takes away its own later and no other's ([`hide_shown`]).
pub struct Shown(Arc<Scene>);

/// Takes `shown` away from the next present on; `false` where it is not what is shown any more, which stays as it is.
pub fn hide_shown(shown: &Shown) -> bool {
    hide_if(Kind::Menu, |scene| scene.is_some_and(|scene| Arc::ptr_eq(scene, &shown.0)))
}

/// Takes the menu away from the next present on.
pub fn hide_menu() {
    hide(Kind::Menu);
}

/// Shows `scene` as the performance monitor, in place of the one shown.
pub fn show_monitor(scene: Scene) {
    show(Kind::Monitor, scene);
}

/// Takes the monitor away from the next present on.
pub fn hide_monitor() {
    hide(Kind::Monitor);
}

static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// Says whether the menu has the keyboard, the mouse and the pads: while it
/// does, `super::ingame::is_open` is true for everyone who asks and the title
/// gets no input. Not tied to [`show_menu`]: the menu may keep the input for
/// the moment a closing key is still held.
pub fn set_menu_open(open: bool) {
    MENU_OPEN.store(open, Ordering::Release);
}

/// What [`set_menu_open`] said last.
pub fn menu_open() -> bool {
    MENU_OPEN.load(Ordering::Acquire)
}

/// Where the cursor is on the menu, in its scene's units: `x` and `y` are its
/// place in the window's client area, each from 0 to 1. Beside the menu the
/// point is outside the scene. `None` while there is no menu, or before the
/// first present after it opened.
pub fn scene_point(x: f32, y: f32) -> Option<[f32; 2]> {
    let work = work();
    let panel = &work.panels[Kind::Menu as usize];
    point_on(panel.scene.as_deref()?, panel.target?, [x, y])
}

/// The monitor's places: 0 top left, 1 top right, 2 bottom left, 3 bottom
/// right, and the middle of the top.
pub const TOP_CENTRE: u32 = 4;

static CORNER: AtomicU32 = AtomicU32::new(0);
/// Of the monitor's ground, percent: a little of the game shows through it.
static OPACITY: AtomicU32 = AtomicU32::new(85);
/// The monitor's size against the desktop's text, percent.
static PERCENT: AtomicU32 = AtomicU32::new(100);

/// Puts the monitor at `corner`; a number past the places is the top centre.
pub fn ask_monitor_corner(corner: u32) {
    CORNER.store(corner.min(TOP_CENTRE), Ordering::Relaxed);
}

/// How opaque the monitor's ground is, percent; its text always is.
pub fn ask_monitor_opacity(percent: u32) {
    OPACITY.store(percent.clamp(40, 100), Ordering::Relaxed);
    draw_again(Kind::Monitor);
}

/// The monitor's size, 75 to 200 percent. A large one shrinks to fit the output.
pub fn ask_monitor_scale(percent: u32) {
    PERCENT.store(percent.clamp(75, 200), Ordering::Relaxed);
    draw_again(Kind::Monitor);
}

static MONITOR_KEY: OnceLock<fn()> = OnceLock::new();

/// Runs `pressed` at each press of the monitor's key, on the thread that saw
/// it: the one that polls the input or, while the title does not poll, the one
/// that presents.
pub fn on_monitor_key(pressed: fn()) {
    let _ = MONITOR_KEY.set(pressed);
}

pub(super) fn monitor_key() {
    if let Some(pressed) = MONITOR_KEY.get() {
        pressed();
    }
}

// ---- The panels -------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Menu = 0,
    Monitor = 1,
}

impl Kind {
    fn place(self) -> Place {
        match self {
            Kind::Menu => Place::Middle,
            Kind::Monitor => Place::Corner,
        }
    }
}

/// What a panel is drawn for: a picture drawn for another is not shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Target {
    output: (u32, u32),
    /// How much narrower and lower than itself a panel is drawn
    /// ([`super::squeeze_of`]).
    squeeze: (u32, u32),
}

impl Target {
    fn now(width: u32, height: u32) -> Target {
        Target { output: (width, height), squeeze: super::squeeze_of(width, height) }
    }

    fn factors(self) -> (f32, f32) {
        (self.squeeze.0 as f32 / 4096.0, self.squeeze.1 as f32 / 4096.0)
    }
}

struct Panel {
    /// `None` while the panel is hidden.
    scene: Option<Arc<Scene>>,
    /// What the last present that asked draws on; kept while hidden, so that
    /// the next opening is drawn without waiting for one.
    target: Option<Target>,
    /// To be drawn (again).
    stale: bool,
    /// The last picture found without its pixels ([`ask`]).
    spent: u64,
}

struct Work {
    panels: [Panel; 2],
}

static WORK: Mutex<Work> =
    Mutex::new(Work { panels: [const { Panel { scene: None, target: None, stale: false, spent: 0 } }; 2] });
static WAKE: Condvar = Condvar::new();

fn work() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

fn show(kind: Kind, scene: Scene) -> Arc<Scene> {
    let scene = Arc::new(scene);
    let threaded = start();
    let mut work = work();
    let panel = &mut work.panels[kind as usize];
    let opened = panel.scene.replace(scene.clone()).is_none();
    (panel.stale, panel.spent) = (true, if opened { 0 } else { panel.spent });
    if !threaded {
        // The presents draw it then: slow, but a menu that has the input must show.
        let scene = scene.clone();
        let drawn = move |w, h| draw(kind, &scene, Target::now(w, h)).inspect(|_| Look::of(&scene).note(kind));
        super::put_content(kind.place(), Content::Painted(Arc::new(drawn)));
    } else if opened {
        super::put_content(kind.place(), Content::Painted(waiting(kind)));
    }
    drop(work);
    WAKE.notify_one();
    scene
}

fn hide(kind: Kind) {
    hide_if(kind, |_| true);
}

/// Hides `kind` where `is` says so of the scene it shows, looked at and taken away in one.
fn hide_if(kind: Kind, is: impl Fn(Option<&Arc<Scene>>) -> bool) -> bool {
    {
        let mut work = work();
        let panel = &mut work.panels[kind as usize];
        if !is(panel.scene.as_ref()) {
            return false;
        }
        (panel.scene, panel.stale) = (None, false);
        super::take_away(kind.place());
    }
    super::forget(kind.place());
    true
}

fn draw_again(kind: Kind) {
    work().panels[kind as usize].stale = true;
    WAKE.notify_one();
}

/// A present wants `kind` for `target` and has no pixels for it: `spent` is the
/// picture it has already taken them from (0: none was drawn). Asked at every
/// present until the panel is drawn, which begins it once.
fn ask(kind: Kind, target: Target, spent: u64) {
    let mut work = work();
    let panel = &mut work.panels[kind as usize];
    if panel.target == Some(target) && panel.spent == spent {
        return;
    }
    (panel.target, panel.spent, panel.stale) = (Some(target), spent, true);
    drop(work);
    WAKE.notify_one();
}

/// Shows nothing and says what the presents draw on.
fn waiting(kind: Kind) -> Painter {
    Arc::new(move |width, height| {
        ask(kind, Target::now(width, height), 0);
        None
    })
}

/// Gives `drawing`, made for `target`, to the present that asks for it. The
/// pixels are given once and not kept: a present that comes back for them (its
/// upload failed, or the swap chain changed) has them drawn again.
fn ready(kind: Kind, target: Target, number: u64, drawing: Drawing, look: Look) -> Painter {
    let drawing = Mutex::new(Some(drawing));
    Arc::new(move |width, height| {
        let now = Target::now(width, height);
        let taken =
            if now == target { drawing.lock().unwrap_or_else(|e| e.into_inner()).take() } else { None };
        match taken {
            Some(_) => look.note(kind),
            None => ask(kind, now, number),
        }
        taken
    })
}

// ---- The thread -------------------------------------------------------------

fn start() -> bool {
    static THREAD: OnceLock<bool> = OnceLock::new();
    *THREAD.get_or_init(|| match std::thread::Builder::new().name("suspect-panels".into()).spawn(run) {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "overlay: no thread to draw the menu and the monitor, the presents draw them");
            false
        }
    })
}

/// The panel to draw next, the menu before the monitor.
fn next(work: &mut Work) -> Option<(Kind, Arc<Scene>, Target)> {
    [Kind::Menu, Kind::Monitor].into_iter().find_map(|kind| {
        let panel = &mut work.panels[kind as usize];
        let (scene, target) = (panel.scene.as_ref()?, panel.target?);
        std::mem::take(&mut panel.stale).then(|| (kind, scene.clone(), target))
    })
}

fn run() {
    let mut number = 0;
    loop {
        let (kind, scene, target) = {
            let mut work = work();
            loop {
                match next(&mut work) {
                    Some(next) => break next,
                    None => work = WAKE.wait(work).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        super::warm_blend();
        let drawing = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(kind, &scene, target)));
        let drawing = drawing.unwrap_or_else(|_| {
            tracing::warn!(?kind, "overlay: drawing a panel panicked");
            None
        });
        number += 1;
        let drawn = drawing.is_some();
        {
            let mut work = work();
            let panel = &mut work.panels[kind as usize];
            if panel.scene.is_none() || panel.target != Some(target) {
                continue;
            }
            // A newer scene is drawn next; until then this one shows.
            let painter = match drawing {
                Some(drawing) => ready(kind, target, number, drawing, Look::of(&scene)),
                None => {
                    panel.spent = 0;
                    waiting(kind)
                }
            };
            super::put_content(kind.place(), Content::Painted(painter));
        }
        if !drawn {
            super::forget(kind.place());
        }
    }
}

// ---- The drawing ------------------------------------------------------------

/// A panel's width, height and pixels, as [`Painter`] gives them.
type Drawing = (u32, u32, Vec<[u8; 4]>);

/// How opaque the menu's grounds are, percent, where its scene does not say ([`Scene::veil`]). An scRGB output is blended
/// in linear light, where what comes through weighs more: at 98 the third text keeps 4.5:1 over a white of the paper.
const MENU_OPACITY: u32 = 98;

/// The game is softened behind the menu shown ([`Scene::glass`]).
static GLASS: AtomicBool = AtomicBool::new(false);
/// Whether a menu that asks for it gets that ([`ask_menu_blur`]).
static BLUR: AtomicBool = AtomicBool::new(false);

/// Lets the menu have the game softened behind it where its scene asks for it ([`Scene::glass`]), or not. As the engine
/// starts it does not: the menu is plain translucent glass and no present blurs anything for it.
pub fn ask_menu_blur(on: bool) {
    BLUR.store(on, Ordering::Relaxed);
    draw_again(Kind::Menu);
}
/// Where the menu shown is ([`Scene::at`]), as the bits of its two shares.
static AT: AtomicU64 = AtomicU64::new(AT_THE_SIDE);
/// (Not a number, twice.)
const AT_THE_SIDE: u64 = u64::MAX;

/// What the presents need of a menu's scene beside its pixels. It is noted as they take those: until then the picture
/// before stays as it was.
#[derive(Clone, Copy)]
struct Look {
    glass: bool,
    at: Option<[f32; 2]>,
}

impl Look {
    fn of(scene: &Scene) -> Look {
        Look { glass: scene.glass && BLUR.load(Ordering::Relaxed), at: scene.at }
    }

    fn note(self, kind: Kind) {
        if kind == Kind::Menu {
            GLASS.store(self.glass, Ordering::Relaxed);
            let bits = |[x, y]: [f32; 2]| u64::from(x.to_bits()) << 32 | u64::from(y.to_bits());
            AT.store(self.at.map_or(AT_THE_SIDE, bits), Ordering::Relaxed);
        }
    }
}

pub(super) fn menu_on_glass() -> bool {
    GLASS.load(Ordering::Relaxed)
}

/// Where the menu's picture of `size` goes on `output`.
pub(super) fn menu_at(size: (u32, u32), output: (u32, u32)) -> (u32, u32) {
    let bits = AT.load(Ordering::Relaxed);
    let at = (bits != AT_THE_SIDE).then(|| [f32::from_bits((bits >> 32) as u32), f32::from_bits(bits as u32)]);
    origin(at, size, output)
}

/// Where a menu's picture of `size` goes on `output`: against its left side, or at a place of its own.
fn origin(at: Option<[f32; 2]>, size: (u32, u32), output: (u32, u32)) -> (u32, u32) {
    let room = (output.0.saturating_sub(size.0), output.1.saturating_sub(size.1));
    match at {
        None => (0, room.1 / 2),
        Some([x, y]) => {
            let of = |room: u32, share: f32| (room as f32 * share.clamp(0.0, 1.0)).round() as u32;
            (of(room.0, x), of(room.1, y))
        }
    }
}

/// `scene` as it goes over `target`'s picture; `None` where it does not fit.
fn draw(kind: Kind, scene: &Scene, target: Target) -> Option<Drawing> {
    let (width, height) = target.output;
    let (scale, opacity) = match kind {
        Kind::Menu => (scene::side_scale(scene, width, height), MENU_OPACITY),
        Kind::Monitor => {
            let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, height));
            let percent = PERCENT.load(Ordering::Relaxed);
            (monitor_scale(scene, target.output, percent, dpi, client_height)?, OPACITY.load(Ordering::Relaxed))
        }
    };
    if scale <= 0.0 {
        return None;
    }
    let (fx, fy) = target.factors();
    if kind == Kind::Monitor {
        let inset = |f: f32| (MONITOR_INSET as f32 * scale * f).round() as u64;
        INSET.store(inset(fx) << 32 | inset(fy), Ordering::Relaxed);
    }
    let picture = scene::raster(scene, scale, (opacity < 100).then_some(opacity));
    let (width, height) = (picture.width, picture.height);
    let picture = super::Picture { width, height, pixels: Vec::new(), rgba: Some(picture.straight()) };
    let picture = super::squeeze(picture, fx, fy);
    Some((picture.width, picture.height, picture.rgba?))
}

/// The size a `width` x `height` picture has once drawn narrower and lower by
/// `target`'s factors, as [`super::squeeze`] makes it.
fn squeezed((width, height): (u32, u32), target: Target) -> (u32, u32) {
    let (fx, fy) = target.factors();
    let by = |v: u32, f: f32| ((v as f32 * f).round() as u32).clamp(1, v.max(1));
    (by(width, fx), by(height, fy))
}

fn point_on(scene: &Scene, target: Target, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let (width, height) = target.output;
    let scale = scene::side_scale(scene, width, height);
    if scale <= 0.0 {
        return None;
    }
    // The window stretches the whole buffer over its client area, so the
    // cursor's share of the one is its share of the other.
    let (w, h) = squeezed(scene.pixels(scale), target);
    let origin = origin(scene.at, (w, h), (width, height));
    Some([
        (x * width as f32 - origin.0 as f32) / w as f32 * scene.width,
        (y * height as f32 - origin.1 as f32) / h as f32 * scene.height,
    ])
}

/// Between the monitor and the output's edges, in its scene's units.
const MONITOR_INSET: u32 = 16;

/// The scale the monitor is drawn at: the desktop's text size (its DPI over
/// 96) times how much the picture is stretched into the window. At 100 % it is
/// kept in eighths; sixteenths give exact steps of 75 % and 125 % at 96 DPI.
fn asked_scale(dpi: u32, client_height: u32, back_height: u32, percent: u32) -> f32 {
    const AT_96_DPI: f32 = 0.75;
    let stretch = if client_height > 0 { back_height as f32 / client_height as f32 } else { 1.0 };
    let asked = percent as f32 / 100.0;
    let steps = if percent == 100 { 8.0 } else { 16.0 };
    ((dpi as f32 / 96.0 * AT_96_DPI * stretch * asked * steps).round() / steps).clamp(0.5, 4.0)
}

/// [`asked_scale`], or the largest smaller one, in sixteenths, at which
/// `scene` fits.
fn monitor_scale(scene: &Scene, (width, height): (u32, u32), percent: u32, dpi: u32, client_height: u32) -> Option<f32> {
    let px = |v: u32, s: f32| (v as f32 * s).round() as u32;
    let (w, h) = (scene.width.ceil() as u32, scene.height.ceil() as u32);
    let fits = |s: f32| px(w + 2 * MONITOR_INSET, s) <= width && px(h + 2 * MONITOR_INSET, s) <= height;
    let mut scale = asked_scale(dpi, client_height, height, percent);
    if fits(scale) {
        return Some(scale);
    }
    while scale > 0.5 {
        scale -= 1.0 / 16.0;
        if fits(scale) {
            return Some(scale);
        }
    }
    None
}

// ---- Where the monitor goes -------------------------------------------------

/// The monitor's insets as it was last drawn: across, then down.
static INSET: AtomicU64 = AtomicU64::new(0);
/// How far down the panel across the top reaches.
static TOP_BELOW: AtomicU32 = AtomicU32::new(0);

/// The panel at the top (the pipelines' progress) ends `below` pixels down.
pub(super) fn note_top(below: u32) {
    TOP_BELOW.store(below, Ordering::Relaxed);
}

/// Where the monitor's picture of `size` goes on `output`.
pub(super) fn monitor_at(size: (u32, u32), output: (u32, u32)) -> (u32, u32) {
    if perf::mode() == perf::Mode::Compact {
        return (output.0.saturating_sub(size.0) / 2, 0);
    }
    let inset = INSET.load(Ordering::Relaxed);
    let top = super::SLOTS[Place::Top as usize].shown.load(Ordering::Acquire);
    let below = if top { TOP_BELOW.load(Ordering::Relaxed) } else { 0 };
    place(CORNER.load(Ordering::Relaxed), size, output, ((inset >> 32) as u32, inset as u32), below)
}

/// The top centre goes `below` pixels further down, or up at the top where it
/// would not fit there.
fn place(corner: u32, (w, h): (u32, u32), (width, height): (u32, u32), inset: (u32, u32), below: u32) -> (u32, u32) {
    if corner == TOP_CENTRE {
        let under = inset.1 + below;
        return (width.saturating_sub(w) / 2, if under + h + inset.1 <= height { under } else { inset.1 });
    }
    let x = if corner & 1 == 0 { inset.0 } else { width.saturating_sub(w + inset.0) };
    let y = if corner & 2 == 0 { inset.1 } else { height.saturating_sub(h + inset.1) };
    (x, y)
}

#[cfg(test)]
mod tests;
