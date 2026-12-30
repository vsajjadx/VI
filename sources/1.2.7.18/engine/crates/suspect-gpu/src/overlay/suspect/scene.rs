//! Free-positioned panels in proportional type: the F10 settings menu
//! and the F9 performance monitor. A [`Scene`] is laid out in logical units
//! (pixels at 1080p / 100%) and rasterized on the processor at the scale the
//! output asks for; the result is blended over the frame.
//!
//! The look's own shapes are methods of [`Scene`] that put the plain items together: the glass ([`Scene::plate`],
//! [`Scene::card`], [`Scene::sheet`]), what is chosen ([`Scene::chosen`], [`Scene::pill`]), the controls
//! ([`Scene::switch`], [`Scene::slider`], [`Scene::bar`], [`Scene::button`], [`Scene::focus`]), the hairlines
//! ([`Scene::separator`], [`Scene::divider`]), the brand's S ([`Scene::signature`]) and the small signs
//! ([`Scene::icon`]). Nothing of it is slanted.

use super::font;
use super::theme;

pub use super::theme::Rgb;

/// A rectangle in logical units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
    Area { x, y, w, h }
}

/// The corners of a panel of glass.
pub const RADIUS: f32 = 16.0;
/// A [`Scene::switch`]'s width and height.
pub const SWITCH: (f32, f32) = (40.0, 22.0);

/// How a shape is filled: from one colour to the other, across it or down it, each covering what is under it by its
/// share (1: all of it). The second is reached `reach` of the way (1: at the far side) and stays from there on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    pub colours: [Rgb; 2],
    pub cover: [f32; 2],
    pub down: bool,
    pub reach: f32,
}

impl Fill {
    pub const fn solid(colour: Rgb) -> Fill {
        Fill::veil(colour, 1.0)
    }

    pub const fn veil(colour: Rgb, cover: f32) -> Fill {
        Fill { colours: [colour; 2], cover: [cover; 2], down: false, reach: 1.0 }
    }

    /// One colour, fading from one share to the other, left to right.
    pub const fn across(colour: Rgb, from: f32, to: f32) -> Fill {
        Fill { colours: [colour; 2], cover: [from, to], down: false, reach: 1.0 }
    }

    /// The same, top to bottom.
    pub const fn falling(colour: Rgb, from: f32, to: f32) -> Fill {
        Fill { colours: [colour; 2], cover: [from, to], down: true, reach: 1.0 }
    }

    /// From `top` to `bottom`, which is reached `reach` of the way down: the glass's ground, the main button's silver.
    pub const fn from_top(top: Rgb, bottom: Rgb, reach: f32) -> Fill {
        Fill { colours: [top, bottom], cover: [1.0; 2], down: true, reach }
    }

    /// From `left` to `right`, all the way across.
    pub const fn from_left(left: Rgb, right: Rgb) -> Fill {
        Fill { colours: [left, right], cover: [1.0; 2], down: false, reach: 1.0 }
    }

    /// One colour and one share all over.
    fn plain(&self) -> bool {
        self.colours[0] == self.colours[1] && self.cover[0] == self.cover[1]
    }

    /// How far to the second colour it is `t` of the way across or down.
    fn way(&self, t: f32) -> f32 {
        (t / self.reach.max(1e-3)).clamp(0.0, 1.0)
    }

    /// Whether the game shows through it in a translucent panel ([`theme::is_ground`]).
    fn ground(&self) -> bool {
        self.colours.iter().all(|c| theme::is_ground(*c))
    }
}

/// The look has two weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Semibold,
    /// A glyph of Windows' own icon font.
    Icon,
}

/// A small sign drawn with lines ([`Scene::icon`]), as the launcher's: none of them needs a font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Down,
    Up,
    /// Back.
    Left,
    Right,
    Check,
    Close,
    /// An arrow to the right.
    Go,
    Plus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One piece of a [`Item::Flow`], laid left to right by its measured width.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text { text: String, size: f32, weight: Weight, colour: Rgb, spacing: f32 },
    /// Text cut with "..." past `max`.
    Cut { text: String, size: f32, weight: Weight, colour: Rgb, max: f32 },
    /// Small words on the line that a figure `beside` units high stands on.
    Unit { text: String, size: f32, colour: Rgb, beside: f32 },
    /// A key or button as a keycap.
    Key { text: String, size: f32 },
    /// A small dot of a colour, ahead of the words it marks.
    Mark(Rgb),
    Gap(f32),
}

/// One of the pieces of an [`Item::Stack`].
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// Words wrapped to the stack's width, at most `lines` lines, the last one cut.
    Words { text: String, size: f32, weight: Weight, colour: Rgb, lines: usize },
    /// Groups of parts side by side, `gap` between them; one that does not fit goes to the next line.
    Runs { runs: Vec<Vec<Part>>, gap: f32 },
    /// Room before the next one.
    Space(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Rect { area: Area, radius: f32, fill: Fill },
    /// A line `width` wide just inside the rounded rectangle `area`; a width of 0 is one pixel of the screen at any
    /// scale. `lit`: the glass's light, a pixel of [`theme::BORDER_HI`] under its upper side, fading
    /// towards its corners.
    Border { area: Area, radius: f32, width: f32, fill: Fill, lit: bool },
    /// The inside of the closed line through `points`.
    Shape { points: Vec<[f32; 2]>, fill: Fill },
    /// Light of `colour` around a point, `cover` of it in the middle and none `radius` away.
    Glow { x: f32, y: f32, radius: f32, colour: Rgb, cover: f32 },
    /// A line of text whose anchor is `(x, y)`: `y` is the line's middle and
    /// `x` its start, middle or end by `align`. Cut with "..." past `max`
    /// (0: never).
    Text { x: f32, y: f32, text: String, size: f32, weight: Weight, colour: Rgb, align: Align, max: f32 },
    /// Text wrapped to `width`, at most `lines` lines, `pitch` apart; `y` is
    /// the first line's middle.
    Paragraph { x: f32, y: f32, width: f32, pitch: f32, lines: usize, text: String, size: f32, colour: Rgb },
    /// Pieces one under another in `area`, each as many lines (`pitch` apart) as its words turn out to need; what
    /// passes the area's end is left out.
    Stack { area: Area, pitch: f32, blocks: Vec<Block> },
    /// Parts in a row, centred on `y`; `align` says what `x` is.
    Flow { x: f32, y: f32, align: Align, gap: f32, parts: Vec<Part> },
    /// A line through `points`, `width` units wide (the monitor's graphs).
    Line { points: Vec<[f32; 2]>, width: f32, colour: Rgb },
    /// The SUSPECT mark in `colour`, as large as fits into `area` and in its middle.
    Logo { area: Area, colour: Rgb },
}

/// A panel of items, `width` x `height` logical units.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
    /// The panel's own outline: outside it the game is seen. Empty: the whole rectangle.
    pub outline: Vec<[f32; 2]>,
    /// A second part of the panel beside the first.
    pub aside: Vec<[f32; 2]>,
    /// Rounded parts of the panel, each with its corners' radius ([`Scene::plate`]): the game is seen outside them
    /// and the outline.
    pub plates: Vec<(Area, f32)>,
    /// How opaque the grounds are, in place of what the drawing is asked: from one place across the panel to another.
    pub veil: Option<Veil>,
    /// The game is softened behind what is not opaque (the menu alone).
    pub glass: bool,
    /// A small panel at its own size (the menu alone): the shares of the output's free room at its left and over it, 0.5
    /// the middle. `None`: at the output's left side, as large as fits.
    pub at: Option<[f32; 2]>,
}

/// The grounds' cover, 0 to 1: `opacity[0]` up to `x[0]` and `opacity[1]` from `x[1]` on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Veil {
    pub x: [f32; 2],
    pub opacity: [f32; 2],
}

impl Scene {
    pub fn new(width: f32, height: f32) -> Scene {
        Scene { width, height, items: Vec::new(), outline: Vec::new(), aside: Vec::new(), plates: Vec::new(), veil: None, glass: false, at: None }
    }

    pub fn rect(&mut self, area: Area, radius: f32, colour: Rgb) {
        self.fill(area, radius, Fill::solid(colour));
    }

    /// A rounded rectangle of any [`Fill`]: a veil, or one colour going over to another.
    pub fn fill(&mut self, area: Area, radius: f32, fill: Fill) {
        self.items.push(Item::Rect { area, radius, fill });
    }

    pub fn border(&mut self, area: Area, radius: f32, width: f32, colour: Rgb) {
        self.items.push(Item::Border { area, radius, width, fill: Fill::solid(colour), lit: false });
    }

    /// A line one pixel of the screen wide, at any scale, just inside the rounded rectangle `area`.
    pub fn rim(&mut self, area: Area, radius: f32, fill: Fill) {
        self.items.push(Item::Border { area, radius, width: 0.0, fill, lit: false });
    }

    /// A card of glass: its ground from the lighter top, the ice-blue edge and the light on its upper side.
    pub fn card(&mut self, a: Area, radius: f32) {
        self.fill(a, radius, Fill::from_top(theme::GROUND_TOP, theme::GROUND, theme::GROUND_REACH));
        self.items.push(Item::Border { area: a, radius, width: 0.0, fill: Fill::veil(theme::BORDER, theme::BORDER_COVER), lit: true });
    }

    /// A [`Self::card`] that is the panel itself, or a part of it: the game is seen outside it ([`Self::plates`]).
    pub fn plate(&mut self, a: Area, radius: f32) {
        self.plates.push((a, radius));
        self.card(a, radius);
    }

    /// A [`Self::plate`] that lets nothing of the game through: a question over a panel. Within another plate nothing is
    /// cut around it, and its edge is drawn as a card's.
    pub fn sheet(&mut self, a: Area, radius: f32) {
        let within = |p: &Area| a.x >= p.x && a.y >= p.y && a.x + a.w <= p.x + p.w && a.y + a.h <= p.y + p.h;
        if !self.plates.iter().any(|(p, _)| within(p)) {
            self.plates.push((a, radius));
        }
        self.rect(a, radius, theme::SHEET);
        self.card(a, radius);
    }

    /// A straight hairline, one pixel of the screen thick at any scale: `long` to the right of `(x, y)`.
    pub fn separator(&mut self, x: f32, y: f32, long: f32) {
        self.rect(area(x, y, long, 0.0), 0.0, theme::LINE);
    }

    /// The same, down from `(x, y)`.
    pub fn divider(&mut self, x: f32, y: f32, long: f32) {
        self.rect(area(x, y, 0.0, long), 0.0, theme::LINE);
    }

    /// The chosen row: lifted off the ground, the accent's marker at its left.
    pub fn chosen(&mut self, a: Area) {
        let high = 20.0f32.min(a.h / 2.0);
        self.rect(a, 8.0, theme::LIFT);
        self.rect(area(a.x, a.y + (a.h - high) / 2.0, 3.0, high), 1.5, theme::ACCENT);
    }

    /// The chosen tab or category: a pill of a little white, with a finer edge of more of it.
    pub fn pill(&mut self, a: Area) {
        self.fill(a, a.h / 2.0, Fill::veil(theme::PILL, theme::PILL_COVER));
        self.rim(a, a.h / 2.0, Fill::veil(theme::PILL_RIM, theme::PILL_RIM_COVER));
    }

    /// A button's pill: the main one in silver, for words in [`theme::INK`]; any other an outline, for white ones.
    pub fn button(&mut self, a: Area, main: bool) {
        match main {
            true => self.fill(a, a.h / 2.0, Fill::from_top(theme::SILVER_TOP, theme::SILVER_BOT, 1.0)),
            false => self.rim(a, a.h / 2.0, Fill::solid(theme::RIM)),
        }
    }

    /// Where the keys and the pad are: a line of the accent two units wide, two units out of `a`.
    pub fn focus(&mut self, a: Area, radius: f32) {
        self.border(area(a.x - 4.0, a.y - 4.0, a.w + 8.0, a.h + 8.0), radius + 4.0, 2.0, theme::ACCENT);
    }

    /// A switch ([`SWITCH`]), its left side at `x` and its middle at `y`.
    pub fn switch(&mut self, x: f32, y: f32, on: bool) {
        let (w, h) = SWITCH;
        self.rect(area(x, y - h / 2.0, w, h), h / 2.0, if on { theme::ACCENT } else { theme::TRACK });
        self.knob(if on { x + w - h / 2.0 } else { x + h / 2.0 }, y, h - 6.0, on);
    }

    /// A round knob `across` wide, its middle at `(x, y)`; `ringed`: with the dark line around it that stands for a
    /// shadow, where what is under it is light.
    pub fn knob(&mut self, x: f32, y: f32, across: f32, ringed: bool) {
        let half = across / 2.0;
        if ringed {
            self.rect(area(x - half - 1.0, y - half - 1.0, across + 2.0, across + 2.0), half + 1.0, theme::KNOB_RING);
        }
        self.rect(area(x - half, y - half, across, across), half, theme::KNOB);
    }

    /// A bar with round ends: its track, and the `share` of it (0 to 1) that is reached, in `colour`.
    pub fn bar(&mut self, a: Area, share: f32, colour: Rgb) {
        self.rect(a, a.h / 2.0, theme::TRACK);
        let reached = a.w * share.clamp(0.0, 1.0);
        if reached > 0.0 {
            self.rect(area(a.x, a.y, reached.max(a.h.min(a.w)), a.h), a.h / 2.0, colour);
        }
    }

    /// A slider `wide` from `x` on, its middle at `y`: the track, the part reached and the knob at its end.
    pub fn slider(&mut self, x: f32, y: f32, wide: f32, share: f32) {
        let share = share.clamp(0.0, 1.0);
        self.bar(area(x, y - 2.0, wide, 4.0), share, theme::ACCENT);
        self.knob(x + 7.0 + (wide - 14.0) * share, y, 14.0, true);
    }

    /// The brand's S, as large as fits into `a` and in its middle, in cold white: 20 by 22 units in a header, never
    /// under 14 high.
    pub fn signature(&mut self, a: Area) {
        self.items.push(Item::Logo { area: a, colour: theme::MARK });
    }

    /// `icon` in a square of `size` whose middle is `(x, y)`, its lines a twelfth of it wide.
    pub fn icon(&mut self, x: f32, y: f32, size: f32, icon: Icon, colour: Rgb) {
        // The launcher's drawings, in their square of 24.
        let strokes: &[&[[f32; 2]]] = match icon {
            Icon::Down => &[&[[6.0, 9.0], [12.0, 15.0], [18.0, 9.0]]],
            Icon::Up => &[&[[6.0, 15.0], [12.0, 9.0], [18.0, 15.0]]],
            Icon::Left => &[&[[14.5, 5.0], [7.5, 12.0], [14.5, 19.0]]],
            Icon::Right => &[&[[9.5, 5.0], [16.5, 12.0], [9.5, 19.0]]],
            Icon::Check => &[&[[4.0, 13.0], [9.0, 18.0], [20.0, 6.0]]],
            Icon::Close => &[&[[5.0, 5.0], [19.0, 19.0]], &[[19.0, 5.0], [5.0, 19.0]]],
            Icon::Go => &[&[[3.0, 12.0], [20.0, 12.0]], &[[13.0, 5.0], [20.0, 12.0], [13.0, 19.0]]],
            Icon::Plus => &[&[[4.0, 12.0], [20.0, 12.0]], &[[12.0, 4.0], [12.0, 20.0]]],
        };
        let unit = size / 24.0;
        for stroke in strokes {
            let points = stroke.iter().map(|p| [x + (p[0] - 12.0) * unit, y + (p[1] - 12.0) * unit]).collect();
            self.line(points, 2.0 * unit, colour);
        }
    }

    pub fn shape(&mut self, points: Vec<[f32; 2]>, fill: Fill) {
        self.items.push(Item::Shape { points, fill });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, weight: Weight, colour: Rgb, align: Align) {
        self.items.push(Item::Text { x, y, text: text.into(), size, weight, colour, align, max: 0.0 });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_max(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, weight: Weight, colour: Rgb, max: f32) {
        self.items.push(Item::Text { x, y, text: text.into(), size, weight, colour, align: Align::Left, max });
    }

    /// `text` in the regular weight, wrapped ([`Item::Paragraph`]).
    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(&mut self, x: f32, y: f32, width: f32, pitch: f32, lines: usize, text: impl Into<String>, size: f32, colour: Rgb) {
        self.items.push(Item::Paragraph { x, y, width, pitch, lines, text: text.into(), size, colour });
    }

    pub fn stack(&mut self, area: Area, pitch: f32, blocks: Vec<Block>) {
        self.items.push(Item::Stack { area, pitch, blocks });
    }

    pub fn flow(&mut self, x: f32, y: f32, align: Align, gap: f32, parts: Vec<Part>) {
        self.items.push(Item::Flow { x, y, align, gap, parts });
    }

    pub fn line(&mut self, points: Vec<[f32; 2]>, width: f32, colour: Rgb) {
        self.items.push(Item::Line { points, width, colour });
    }

    /// Its size in pixels, drawn at `s` pixels to a unit.
    pub(super) fn pixels(&self, s: f32) -> (u32, u32) {
        (((self.width * s).round() as u32).max(1), ((self.height * s).round() as u32).max(1))
    }

    /// Every text the scene shows, joined by newlines (tests read it).
    pub fn texts(&self) -> String {
        fn words(parts: &[Part]) -> impl Iterator<Item = String> + '_ {
            parts.iter().filter_map(|p| match p {
                Part::Text { text, .. } | Part::Cut { text, .. } | Part::Unit { text, .. } | Part::Key { text, .. } => Some(text.clone()),
                Part::Mark(_) | Part::Gap(_) => None,
            })
        }
        let mut out = Vec::new();
        for item in &self.items {
            match item {
                Item::Text { text, .. } | Item::Paragraph { text, .. } => out.push(text.clone()),
                Item::Flow { parts, .. } => out.extend(words(parts)),
                Item::Stack { blocks, .. } => {
                    for block in blocks {
                        match block {
                            Block::Words { text, .. } => out.push(text.clone()),
                            Block::Runs { runs, .. } => out.extend(runs.iter().flat_map(|run| words(run))),
                            Block::Space(_) => {}
                        }
                    }
                }
                Item::Rect { .. }
                | Item::Border { .. }
                | Item::Shape { .. }
                | Item::Glow { .. }
                | Item::Line { .. }
                | Item::Logo { .. } => {}
            }
        }
        out.join("\n")
    }
}

/// How far across a [`Part::Mark`] is, logical units.
const MARK: f32 = 8.0;
/// Between the parts of a run ([`Block::Runs`]).
const RUN_GAP: f32 = 6.0;

/// The scale at which a scene at the side of a `width` x `height` output
/// goes from its top to its bottom, or as much smaller as its width asks. One
/// with a place of its own ([`Scene::at`]) is as large as it says at 1080p.
pub fn side_scale(scene: &Scene, width: u32, height: u32) -> f32 {
    let tall = if scene.at.is_some() { scene.height.max(1080.0) } else { scene.height };
    static MENU_SIZE: std::sync::LazyLock<f32> = std::sync::LazyLock::new(||
        std::env::var("VI_MENU_SCALE").ok().and_then(|v| v.trim_end_matches('%').parse::<u32>().ok())
            .unwrap_or(100).clamp(70,100) as f32 / 100.0);
    (height as f32 / tall).min(width as f32 * 0.98 / scene.width) * *MENU_SIZE
}

/// A scene drawn, rows top to bottom.
pub(super) struct Picture {
    pub(super) width: u32,
    pub(super) height: u32,
    pixels: Vec<Rgb>,
    /// How opaque each pixel is; `None`: all are.
    alpha: Option<Vec<u8>>,
}

impl Picture {
    /// Its pixels as the overlay blends them: each colour as it is, not times
    /// its alpha, and how much of it covers the frame.
    pub(super) fn straight(self) -> Vec<[u8; 4]> {
        match self.alpha {
            Some(alpha) => self.pixels.into_iter().zip(alpha).map(|([r, g, b], a)| [r, g, b, a]).collect(),
            None => self.pixels.into_iter().map(|[r, g, b]| [r, g, b, 255]).collect(),
        }
    }
}

/// Under this opacity (percent) a panel's grounds alone do not keep its words apart from a light picture.
const CLEAR: u32 = 85;

struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<Rgb>,
    /// How opaque each pixel is; `None`: all are.
    alpha: Option<Vec<u8>>,
    /// How far the dark around each word goes, pixels; 0: there is none ([`CLEAR`]).
    halo: u32,
}

/// A rectangle in pixels: left, top, right, bottom.
type Bounds = (f32, f32, f32, f32);

/// The signed distance of `(px, py)` from a rounded rectangle (negative inside).
fn distance(px: f32, py: f32, (x0, y0, x1, y1): Bounds, radius: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let r = radius.min(hx).min(hy);
    let (qx, qy) = ((px - cx).abs() - (hx - r), (py - cy).abs() - (hy - r));
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// The rectangle around `points`: left, top, right, bottom; `None` for a line without an inside.
fn bounds_of(points: &[[f32; 2]]) -> Option<(f32, f32, f32, f32)> {
    let first = points.first()?;
    let b = points.iter().fold((first[0], first[1], first[0], first[1]), |b, p| (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1])));
    (b.2 > b.0 && b.3 > b.1).then_some(b)
}

/// How much of each pixel of row `y`, from column `left` on, is inside the closed line through `points`: measured on
/// four lines of the row, exactly along each.
fn covered(points: &[[f32; 2]], y: u32, left: u32, row: &mut [f32]) {
    const LINES: usize = 4;
    row.fill(0.0);
    let mut at: Vec<f32> = Vec::with_capacity(8);
    for k in 0..LINES {
        let line = y as f32 + (k as f32 + 0.5) / LINES as f32;
        at.clear();
        for (i, &[x0, y0]) in points.iter().enumerate() {
            let [x1, y1] = points[(i + 1) % points.len()];
            if (y0 <= line) != (y1 <= line) {
                at.push(x0 + (line - y0) / (y1 - y0) * (x1 - x0) - left as f32);
            }
        }
        at.sort_unstable_by(f32::total_cmp);
        for pair in at.chunks_exact(2) {
            let (from, to) = (pair[0].clamp(0.0, row.len() as f32), pair[1].clamp(0.0, row.len() as f32));
            let mut x = from;
            while x < to {
                let pixel = x as usize;
                let end = to.min((pixel + 1) as f32);
                if let Some(cover) = row.get_mut(pixel) {
                    *cover += (end - x) / LINES as f32;
                }
                x = end;
            }
        }
    }
    for cover in row {
        *cover = cover.min(1.0);
    }
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round().clamp(0.0, 255.0) as u8)
}

/// Half a step of the screen's either way, by the pixel's place: what a slope is rounded with.
fn noise(x: u32, y: u32) -> f32 {
    (52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract() - 0.5
}

impl Canvas {
    fn blend(&mut self, x: u32, y: u32, colour: Rgb, cover: f32) {
        if cover <= 0.001 {
            return;
        }
        let at = (y * self.width + x) as usize;
        self.pixels[at] = if cover >= 0.999 { colour } else { lerp(self.pixels[at], colour, cover) };
        if let Some(alpha) = &mut self.alpha
            && !super::theme::is_ground(colour)
        {
            let was = f32::from(alpha[at]);
            alpha[at] = (was + (255.0 - was) * cover).round() as u8;
        }
    }

    /// [`Self::blend`] for a slope: a colour between two steps of the screen's is one or the other by its place, which
    /// the eye takes for the one between them; without it a slow slope over the dark ground shows as bands.
    fn tint(&mut self, x: u32, y: u32, colour: Rgb, cover: f32) {
        if cover <= 0.001 || cover >= 0.999 {
            return self.blend(x, y, colour, cover);
        }
        let noise = noise(x, y);
        let at = (y * self.width + x) as usize;
        let was = self.pixels[at];
        self.blend(x, y, colour, cover);
        self.pixels[at] = std::array::from_fn(|i| {
            let (from, to) = (f32::from(was[i]), f32::from(colour[i]));
            (from + (to - from) * cover + noise).round().clamp(0.0, 255.0) as u8
        });
    }

    /// One pixel of a fill that goes from one colour to another, `t` of the way across or down it: the colour there,
    /// with [`Self::tint`]'s noise, and as much of it as the fill and `cover` say.
    fn grade(&mut self, x: u32, y: u32, fill: &Fill, t: f32, cover: f32) {
        let t = fill.way(t);
        let cover = (cover * (fill.cover[0] + (fill.cover[1] - fill.cover[0]) * t)).min(1.0);
        if cover <= 0.001 {
            return;
        }
        let noise = noise(x, y);
        let at = (y * self.width + x) as usize;
        let was = self.pixels[at];
        self.pixels[at] = std::array::from_fn(|i| {
            let (from, [first, second]) = (f32::from(was[i]), fill.colours.map(|c| f32::from(c[i])));
            (from + (first + (second - first) * t - from) * cover + noise).round().clamp(0.0, 255.0) as u8
        });
        if let Some(alpha) = &mut self.alpha
            && !fill.ground()
        {
            let was = f32::from(alpha[at]);
            alpha[at] = (was + (255.0 - was) * cover).round() as u8;
        }
    }

    /// Fills the inside of the closed line through `points` (pixels).
    fn polygon(&mut self, points: &[[f32; 2]], fill: &Fill) {
        let Some(b) = bounds_of(points) else { return };
        let (rows, cols) = (self.span(b.1, b.3, self.height), self.span(b.0, b.2, self.width));
        let mut row = vec![0.0f32; cols.len()];
        for y in rows {
            covered(points, y, cols.start, &mut row);
            for (i, &cover) in row.iter().enumerate().filter(|(_, c)| **c > 0.0) {
                let x = cols.start + i as u32;
                let t = if fill.down { (y as f32 + 0.5 - b.1) / (b.3 - b.1) } else { (x as f32 + 0.5 - b.0) / (b.2 - b.0) }.clamp(0.0, 1.0);
                if fill.colours[0] != fill.colours[1] {
                    self.grade(x, y, fill, t, cover);
                    continue;
                }
                let share = fill.cover[0] + (fill.cover[1] - fill.cover[0]) * t;
                let colour = lerp(fill.colours[0], fill.colours[1], t);
                if fill.cover[0] == fill.cover[1] { self.blend(x, y, colour, cover * share) } else { self.tint(x, y, colour, cover * share) }
            }
        }
    }

    fn glow(&mut self, [cx, cy]: [f32; 2], radius: f32, colour: Rgb, cover: f32) {
        for y in self.span(cy - radius, cy + radius, self.height) {
            for x in self.span(cx - radius, cx + radius, self.width) {
                let away = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / radius;
                let near = (1.0 - away).max(0.0);
                self.tint(x, y, colour, cover * near * near * (3.0 - 2.0 * near));
            }
        }
    }

    /// Lets the game be seen outside the closed lines through `first` and `second` and the rounded rectangles
    /// `plates`, each with its radius (pixels).
    fn cut(&mut self, first: &[[f32; 2]], second: &[[f32; 2]], plates: &[(Bounds, f32)]) {
        let (width, height) = (self.width, self.height);
        let Some(alpha) = &mut self.alpha else { return };
        let (mut row, mut beside) = (vec![0.0f32; width as usize], vec![0.0f32; width as usize]);
        for y in 0..height {
            covered(first, y, 0, &mut row);
            covered(second, y, 0, &mut beside);
            let middle = y as f32 + 0.5;
            for &(b, radius) in plates.iter().filter(|(b, _)| middle > b.1 - 1.0 && middle < b.3 + 1.0) {
                let cols = ((b.0 - 1.0).max(0.0) as usize)..((b.2 + 1.0).max(0.0).ceil() as usize).min(width as usize);
                // Well inside the plate all is covered, and that is most of it: only its sides are measured.
                let inset = radius.max(0.5) + 1.0;
                let level = middle > b.1 + inset && middle < b.3 - inset;
                for (x, cover) in row.iter_mut().enumerate().take(cols.end).skip(cols.start) {
                    let at = x as f32 + 0.5;
                    let inner = level && at > b.0 + inset && at < b.2 - inset;
                    *cover = if inner { 1.0 } else { cover.max((0.5 - distance(at, middle, b, radius)).clamp(0.0, 1.0)) };
                }
            }
            for ((a, cover), more) in alpha[(y * width) as usize..].iter_mut().zip(&row).zip(&beside) {
                *a = (f32::from(*a) * (cover + more).min(1.0)).round() as u8;
            }
        }
    }

    /// A line of `w` pixels through `points` (pixels): each pixel covered
    /// once, by the nearest stretch, so that the joints are not brighter.
    fn polyline(&mut self, points: &[[f32; 2]], w: f32, colour: Rgb) {
        let half = w / 2.0;
        let bound = |i: usize, f: fn(f32, f32) -> f32, from: f32| points.iter().map(|p| p[i]).fold(from, f);
        let cols = self.span(bound(0, f32::min, f32::MAX) - half - 1.0, bound(0, f32::max, 0.0) + half + 1.0, self.width);
        let rows = self.span(bound(1, f32::min, f32::MAX) - half - 1.0, bound(1, f32::max, 0.0) + half + 1.0, self.height);
        if cols.is_empty() || rows.is_empty() {
            return;
        }
        let wide = cols.len();
        let mut cover = vec![0.0f32; wide * rows.len()];
        for pair in points.windows(2) {
            let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let len = (dx * dx + dy * dy).max(1e-6);
            let near = |a: f32, b: f32, r: &std::ops::Range<u32>| {
                let lo = (a.min(b) - half - 1.0).floor().max(r.start as f32) as u32;
                let hi = ((a.max(b) + half + 1.0).ceil().max(0.0) as u32).min(r.end);
                lo..hi
            };
            for y in near(y0, y1, &rows) {
                for x in near(x0, x1, &cols) {
                    let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                    let t = ((px * dx + py * dy) / len).clamp(0.0, 1.0);
                    let away = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
                    let at = (y - rows.start) as usize * wide + (x - cols.start) as usize;
                    cover[at] = cover[at].max((half + 0.5 - away).clamp(0.0, 1.0));
                }
            }
        }
        for (i, c) in cover.into_iter().enumerate() {
            self.blend(cols.start + (i % wide) as u32, rows.start + (i / wide) as u32, colour, c);
        }
    }

    fn span(&self, lo: f32, hi: f32, extent: u32) -> std::ops::Range<u32> {
        (lo.floor().max(0.0) as u32)..(hi.ceil().max(0.0) as u32).min(extent)
    }

    /// Fills the rounded rectangle `b` with `cover(distance)` of `fill`. `deep`: how far inside `b` the cover is the
    /// same from there on. What is deeper is not measured: most of a large rectangle, and a refresh of the monitor.
    fn shade(&mut self, b: Bounds, radius: f32, fill: &Fill, deep: f32, cover: impl Fn(f32) -> f32) {
        let rows = self.span(b.1 - 1.0, b.3 + 1.0, self.height);
        let cols = self.span(b.0 - 1.0, b.2 + 1.0, self.width);
        let plain = fill.plain();
        let inset = radius.max(deep) + 1.0;
        let flat = cover(-inset);
        for y in rows {
            let level = y as f32 + 0.5 > b.1 + inset && y as f32 + 0.5 < b.3 - inset;
            for x in cols.clone() {
                let inner = level && x as f32 + 0.5 > b.0 + inset && x as f32 + 0.5 < b.2 - inset;
                let cover = if inner { flat } else { cover(distance(x as f32 + 0.5, y as f32 + 0.5, b, radius)) };
                if plain {
                    self.blend(x, y, fill.colours[0], cover * fill.cover[0]);
                } else {
                    let t = if fill.down { (y as f32 + 0.5 - b.1) / (b.3 - b.1) } else { (x as f32 + 0.5 - b.0) / (b.2 - b.0) };
                    self.grade(x, y, fill, t, cover);
                }
            }
        }
    }

    /// `whole`: up to the rectangle's very side and not fading into what is beside it. For what lies on the panel's
    /// own edge, which the cut softens: faded twice, the glass's line would be darker there.
    fn fill(&mut self, b: Bounds, radius: f32, fill: &Fill, whole: bool) {
        let out = if whole { 1.5 } else { 0.5 };
        self.shade(b, radius, fill, 0.5, |d| (out - d).clamp(0.0, 1.0));
    }

    /// A line `w` pixels wide just inside the rounded rectangle `b`.
    fn outline(&mut self, b: Bounds, radius: f32, w: f32, fill: &Fill, whole: bool) {
        let out = if whole { 1.5 } else { 0.5 };
        self.shade(b, radius, fill, w + 0.5, |d| (out - d).clamp(0.0, 1.0) * (d + w + 0.5).clamp(0.0, 1.0));
    }

    /// The words' shape grown by the halo on every side, in the ink: what keeps them apart from a light picture.
    fn halo(&mut self, left: i32, top: i32, mask: &font::Mask) {
        const COVER: f32 = 0.85;
        let (r, wide, high) = (self.halo as usize, mask.width as usize, mask.height as usize);
        let across = wide + 2 * r;
        // The largest within reach, along the rows and then down the columns.
        let most = |of: usize, len: usize, at: &dyn Fn(usize) -> u8| (of.saturating_sub(2 * r)..(of + 1).min(len)).map(at).max().unwrap_or(0);
        let rows: Vec<u8> = (0..high * across).map(|i| most(i % across, wide, &|x| mask.alpha[i / across * wide + x])).collect();
        for y in 0..high + 2 * r {
            for x in 0..across {
                let (px, py) = (left + x as i32 - r as i32, top + y as i32 - r as i32);
                if px >= 0 && py >= 0 && px < self.width as i32 && py < self.height as i32 {
                    let cover = f32::from(most(y, high, &|row| rows[row * across + x])) / 255.0;
                    self.blend(px as u32, py as u32, theme::INK, cover * COVER);
                }
            }
        }
    }

    fn mask(&mut self, left: i32, top: i32, mask: &font::Mask, colour: Rgb) {
        let mut colour = colour;
        if self.halo > 0 {
            self.halo(left, top, mask);
            colour = if colour == theme::DIM { theme::TEXT } else { colour };
        }
        for my in 0..mask.height {
            let y = top + my as i32;
            if y < 0 || y >= self.height as i32 {
                continue;
            }
            for mx in 0..mask.width {
                let x = left + mx as i32;
                if x >= 0 && x < self.width as i32 {
                    let cover = f32::from(mask.alpha[(my * mask.width + mx) as usize]) / 255.0;
                    self.blend(x as u32, y as u32, colour, cover);
                }
            }
        }
    }
}

/// A line's mask at `size` logical units times `s`.
fn line(text: &str, size: f32, weight: Weight, spacing: f32, s: f32) -> Option<font::Mask> {
    if text.is_empty() {
        return None;
    }
    let px = (size * s).round().max(8.0) as u32;
    font::rasterize_line(text, px, weight, (spacing * s).round() as i32)
}

fn width_of(text: &str, size: f32, weight: Weight, spacing: f32, s: f32) -> f32 {
    line(text, size, weight, spacing, s).map_or_else(
        // Without a system font nothing is drawn; keep the layout sane.
        || text.chars().count() as f32 * size * s * 0.52,
        |m| m.width as f32,
    )
}

/// `text` cut to `max` pixels, with "..." where cut.
fn cut(text: &str, size: f32, weight: Weight, max: f32, s: f32) -> String {
    if max <= 0.0 || width_of(text, size, weight, 0.0, s) <= max {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while out.pop().is_some() {
        let candidate = format!("{}...", out.trim_end());
        if width_of(&candidate, size, weight, 0.0, s) <= max {
            return candidate;
        }
    }
    String::new()
}

/// `text` wrapped to `max` pixels, at most `lines` lines (the last cut).
fn wrap(text: &str, size: f32, weight: Weight, max: f32, lines: usize, s: f32) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    if lines == 0 {
        return out;
    }
    let mut current = String::new();
    for (i, word) in words.iter().enumerate() {
        let candidate = if current.is_empty() { (*word).to_owned() } else { format!("{current} {word}") };
        if current.is_empty() || width_of(&candidate, size, weight, 0.0, s) <= max {
            current = candidate;
            continue;
        }
        if out.len() + 1 == lines {
            current = cut(&format!("{current} {}", words[i..].join(" ")), size, weight, max, s);
            break;
        }
        out.push(std::mem::replace(&mut current, (*word).to_owned()));
    }
    if !current.is_empty() && out.len() < lines {
        out.push(current);
    }
    // One word longer than a line (a code, a path) is cut too, and does not go past the panel's side.
    out.into_iter().map(|line| cut(&line, size, weight, max, s)).collect()
}

/// The words of `scene` that have no room where they go, drawn at `s` pixels to a unit, and are cut there ("..."):
/// for the tests that a panel has room for what it says.
pub fn cut_words(scene: &Scene, s: f32) -> Vec<String> {
    fn part(out: &mut Vec<String>, parts: &[Part], s: f32) {
        for part in parts {
            if let Part::Cut { text, size, weight, max, .. } = part
                && cut(text, *size, *weight, max * s, s) != *text
            {
                out.push(text.clone());
            }
        }
    }
    /// How many lines `text` takes, and whether all of it is in them.
    fn wrapped(out: &mut Vec<String>, text: &str, size: f32, weight: Weight, width: f32, lines: usize, s: f32) -> usize {
        let shown = wrap(text, size, weight, width * s, lines, s);
        if shown.join(" ") != text.split_whitespace().collect::<Vec<_>>().join(" ") {
            out.push(text.to_owned());
        }
        shown.len()
    }
    let mut out = Vec::new();
    for item in &scene.items {
        match item {
            Item::Text { text, size, weight, max, .. } if cut(text, *size, *weight, max * s, s) != *text => out.push(text.clone()),
            Item::Flow { parts, .. } => part(&mut out, parts, s),
            Item::Paragraph { width, lines, text, size, .. } => {
                wrapped(&mut out, text, *size, Weight::Regular, *width, *lines, s);
            }
            // As `draw_stack` lays it out: what passes the area's end is left out, and that is words cut too.
            Item::Stack { area: a, pitch, blocks } => {
                let mut at = 0.0f32;
                let room = |at: f32| ((a.h - at) / pitch + 0.01).max(0.0) as usize;
                for block in blocks {
                    match block {
                        Block::Space(more) => at += more,
                        Block::Words { text, size, weight, lines, .. } => {
                            at += pitch * wrapped(&mut out, text, *size, *weight, a.w, (*lines).min(room(at)), s) as f32;
                        }
                        Block::Runs { runs, gap } => {
                            let mut x = 0.0f32;
                            for run in runs {
                                let wide = row_width(&widths_of(run, s), RUN_GAP * s);
                                if x > 0.0 && x + wide > a.w * s {
                                    (x, at) = (0.0, at + pitch);
                                }
                                if room(at) == 0 || wide > a.w * s {
                                    let said = |p: &Part| match p {
                                        Part::Text { text, .. } | Part::Cut { text, .. } | Part::Unit { text, .. } | Part::Key { text, .. } => Some(text.clone()),
                                        Part::Mark(_) | Part::Gap(_) => None,
                                    };
                                    out.push(run.iter().filter_map(said).collect::<Vec<_>>().join(" "));
                                }
                                part(&mut out, run, s);
                                x += wide + gap * s;
                            }
                            if !runs.is_empty() {
                                at += pitch;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn anchor(x: f32, width: f32, align: Align) -> f32 {
    match align {
        Align::Left => x,
        Align::Center => x - width / 2.0,
        Align::Right => x - width,
    }
}

/// How much wider a keycap is than its words, on each side, in pixels.
fn key_pad(size: f32, s: f32) -> f32 {
    (size * 0.55 * s).round()
}

/// The width of each of `parts`, in pixels.
fn widths_of(parts: &[Part], s: f32) -> Vec<f32> {
    let width = |p: &Part| match p {
        Part::Text { text, size, weight, spacing, .. } => width_of(text, *size, *weight, *spacing, s),
        Part::Cut { text, size, weight, max, .. } => width_of(&cut(text, *size, *weight, max * s, s), *size, *weight, 0.0, s),
        Part::Unit { text, size, .. } => width_of(text, *size, Weight::Semibold, 0.0, s),
        Part::Key { text, size } => width_of(text, *size, Weight::Semibold, 0.0, s) + 2.0 * key_pad(*size, s),
        Part::Mark(_) => (MARK * s).round().max(3.0),
        Part::Gap(g) => g * s,
    };
    parts.iter().map(width).collect()
}

/// Draws `parts` from `at` on, their middle at `y` and `gap` between them, all in pixels.
fn draw_parts(canvas: &mut Canvas, parts: &[Part], widths: &[f32], mut at: f32, y: f32, gap: f32, s: f32) {
    let words = |canvas: &mut Canvas, x: f32, y: f32, text: &str, size: f32, weight: Weight, spacing: f32, colour: Rgb| {
        if let Some(m) = line(text, size, weight, spacing, s) {
            canvas.mask(x.round() as i32, (y - m.height as f32 / 2.0).round() as i32, &m, colour);
        }
    };
    for (part, w) in parts.iter().zip(widths) {
        match part {
            Part::Text { text, size, weight, colour, spacing } => words(canvas, at, y, text, *size, *weight, *spacing, *colour),
            Part::Cut { text, size, weight, colour, max } => words(canvas, at, y, &cut(text, *size, *weight, max * s, s), *size, *weight, 0.0, *colour),
            // The figures of both stand on one line: they are about 0.7 of their size high.
            Part::Unit { text, size, colour, beside } => words(canvas, at, y + (beside - size) * 0.35 * s, text, *size, Weight::Semibold, 0.0, *colour),
            Part::Key { text, size } => {
                let half = (size * 0.85 * s).round();
                canvas.fill((at.round(), (y - half).round(), (at + w).round(), (y + half).round()), 6.0 * s, &Fill::solid(theme::TRACK), false);
                words(canvas, at + key_pad(*size, s), y, text, *size, Weight::Semibold, 0.0, theme::TEXT);
            }
            Part::Mark(colour) => {
                let (x, top) = (at.round(), (y - w / 2.0).round() + 1.0);
                canvas.fill((x, top, x + w, top + w), w / 2.0, &Fill::solid(*colour), false);
            }
            Part::Gap(_) => {}
        }
        at += w + gap;
    }
}

/// The width of a row of parts with `gap` pixels between them.
fn row_width(widths: &[f32], gap: f32) -> f32 {
    widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32
}

fn draw_stack(canvas: &mut Canvas, a: Area, pitch: f32, blocks: &[Block], s: f32) {
    let mut at = 0.0f32;
    let room = |at: f32| ((a.h - at) / pitch + 0.01).max(0.0) as usize;
    let middle = |at: f32| (a.y + at + pitch / 2.0) * s;
    for block in blocks {
        match block {
            Block::Space(more) => at += more,
            Block::Words { text, size, weight, colour, lines } => {
                for l in wrap(text, *size, *weight, a.w * s, (*lines).min(room(at)), s) {
                    if let Some(m) = line(&l, *size, *weight, 0.0, s) {
                        canvas.mask((a.x * s).round() as i32, (middle(at) - m.height as f32 / 2.0).round() as i32, &m, *colour);
                    }
                    at += pitch;
                }
            }
            Block::Runs { runs, gap } => {
                let mut x = 0.0f32;
                for run in runs {
                    let widths = widths_of(run, s);
                    let wide = row_width(&widths, RUN_GAP * s);
                    if x > 0.0 && x + wide > a.w * s {
                        (x, at) = (0.0, at + pitch);
                    }
                    if room(at) == 0 {
                        return;
                    }
                    draw_parts(canvas, run, &widths, a.x * s + x, middle(at), RUN_GAP * s, s);
                    x += wide + gap * s;
                }
                if !runs.is_empty() {
                    at += pitch;
                }
            }
        }
    }
}

/// Draws `scene` at `s` pixels to a unit; with `opacity` (percent) its
/// grounds let that much less than all of the game through.
pub(super) fn raster(scene: &Scene, s: f32, opacity: Option<u32>) -> Picture {
    let (width, height) = scene.pixels(s);
    raster_on(scene, s, opacity, (width, height), vec![super::theme::GROUND; (width * height) as usize])
}

/// Draws `scene` at `s` pixels to a unit over `under`, a picture of `size`, in place of the panels' ground.
pub(super) fn over(scene: &Scene, s: f32, size: (u32, u32), under: Vec<Rgb>) -> Vec<Rgb> {
    debug_assert_eq!(under.len(), (size.0 * size.1) as usize);
    raster_on(scene, s, None, size, under).pixels
}

fn raster_on(scene: &Scene, s: f32, opacity: Option<u32>, (width, height): (u32, u32), under: Vec<Rgb>) -> Picture {
    let all = (width * height) as usize;
    // Not the whole rectangle: the game is seen beside the panel's own shape.
    let shaped = !scene.outline.is_empty() || !scene.plates.is_empty();
    let alpha = match (scene.veil, opacity) {
        (Some(Veil { x: [start, end], opacity: [from, to] }), _) => {
            let share = |x: u32| from + (to - from) * (((x as f32 + 0.5) / s - start) / (end - start).max(1e-3)).clamp(0.0, 1.0);
            let row: Vec<u8> = (0..width).map(|x| (share(x).clamp(0.0, 1.0) * 255.0).round() as u8).collect();
            Some(row.repeat(height as usize))
        }
        (None, Some(pct)) => Some(vec![(pct.min(100) * 255 / 100) as u8; all]),
        (None, None) => shaped.then(|| vec![255; all]),
    };
    let halo = if opacity.is_some_and(|pct| pct < CLEAR) { s.round().max(1.0) as u32 } else { 0 };
    let mut canvas = Canvas { width, height, pixels: under, alpha, halo };
    let scaled = |points: &[[f32; 2]]| points.iter().map(|p| [p[0] * s, p[1] * s]).collect::<Vec<_>>();
    // Edges on whole pixels, so hairlines and bars stay sharp at any scale.
    let bounds = |a: Area| {
        let (x, y) = ((a.x * s).round(), (a.y * s).round());
        (x, y, ((a.x + a.w) * s).round().max(x + 1.0), ((a.y + a.h) * s).round().max(y + 1.0))
    };
    // What lies on a plate's own edge.
    let on_plate = |a: &Area, radius: &f32| scene.plates.contains(&(*a, *radius));
    for item in &scene.items {
        match item {
            Item::Rect { area, radius, fill } => canvas.fill(bounds(*area), radius * s, fill, on_plate(area, radius)),
            Item::Border { area, radius, width, fill, lit } => {
                let (b, w) = (bounds(*area), (width * s).round().max(1.0));
                canvas.outline(b, radius * s, w, fill, on_plate(area, radius));
                let corner = (radius * s).min((b.2 - b.0) / 2.0).min((b.3 - b.1) / 2.0).round();
                if *lit && b.2 - b.0 > 2.0 * corner {
                    let (from, to) = (b.0 + corner, b.2 - corner);
                    let fade = ((to - from) / 3.0).min(64.0 * s).round();
                    let light = |x0: f32, x1: f32, first: f32, last: f32| ((x0, b.1 + w, x1, b.1 + w + 1.0), Fill::across(theme::BORDER_HI, first * theme::BORDER_HI_COVER, last * theme::BORDER_HI_COVER));
                    for (b, fill) in [light(from, from + fade, 0.0, 1.0), light(from + fade, to - fade, 1.0, 1.0), light(to - fade, to, 1.0, 0.0)] {
                        canvas.fill(b, 0.0, &fill, false);
                    }
                }
            }
            Item::Line { points, width, colour } => {
                let points: Vec<[f32; 2]> = points.iter().map(|p| [p[0] * s, p[1] * s]).collect();
                canvas.polyline(&points, (width * s).max(1.0), *colour);
            }
            Item::Shape { points, fill } => canvas.polygon(&scaled(points), fill),
            Item::Glow { x, y, radius, colour, cover } => canvas.glow([x * s, y * s], (radius * s).max(1.0), *colour, *cover),
            Item::Logo { area, colour } => {
                use suspect_ingame_ui::logo::{HIGH, OUTLINES, WIDE};
                let size = (area.w / WIDE).min(area.h / HIGH) * s;
                let (x, y) = ((area.x + area.w / 2.0) * s - WIDE * size / 2.0, (area.y + area.h / 2.0) * s - HIGH * size / 2.0);
                for outline in OUTLINES {
                    let points: Vec<[f32; 2]> = outline.iter().map(|&(px, py)| [x + px * size, y + py * size]).collect();
                    canvas.polygon(&points, &Fill::solid(*colour));
                }
            }
            Item::Text { x, y, text, size, weight, colour, align, max } => {
                let text = cut(text, *size, *weight, max * s, s);
                if let Some(m) = line(&text, *size, *weight, 0.0, s) {
                    let left = anchor(x * s, m.width as f32, *align);
                    canvas.mask(left.round() as i32, (y * s - m.height as f32 / 2.0).round() as i32, &m, *colour);
                }
            }
            Item::Paragraph { x, y, width, pitch, lines, text, size, colour } => {
                for (i, l) in wrap(text, *size, Weight::Regular, width * s, *lines, s).iter().enumerate() {
                    if let Some(m) = line(l, *size, Weight::Regular, 0.0, s) {
                        let middle = (y + pitch * i as f32) * s;
                        canvas.mask((x * s).round() as i32, (middle - m.height as f32 / 2.0).round() as i32, &m, *colour);
                    }
                }
            }
            Item::Stack { area, pitch, blocks } => draw_stack(&mut canvas, *area, *pitch, blocks, s),
            Item::Flow { x, y, align, gap, parts } => {
                let widths = widths_of(parts, s);
                let at = anchor(x * s, row_width(&widths, gap * s), *align);
                draw_parts(&mut canvas, parts, &widths, at, y * s, gap * s, s);
            }
        }
    }
    if shaped {
        let plates: Vec<(Bounds, f32)> = scene.plates.iter().map(|&(a, radius)| (bounds(a), radius * s)).collect();
        canvas.cut(&scaled(&scene.outline), &scaled(&scene.aside), &plates);
    }
    Picture { width, height, pixels: canvas.pixels, alpha: canvas.alpha }
}

/// `scene` drawn at `s` pixels to a unit over a plain ground for the game, as a PNG: the tests' snapshots.
pub fn snapshot(scene: &Scene, s: f32) -> Vec<u8> {
    let mut picture = raster(scene, s, None);
    if let Some(alpha) = picture.alpha.take() {
        for (pixel, a) in picture.pixels.iter_mut().zip(alpha) {
            *pixel = lerp([58, 66, 74], *pixel, f32::from(a) / 255.0);
        }
    }
    png(&picture)
}

/// A PNG of `picture` (stored, not compressed).
fn png(picture: &Picture) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in bytes {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    let mut raw = Vec::new();
    for row in picture.pixels.chunks(picture.width as usize) {
        raw.push(0);
        raw.extend(row.iter().flatten());
    }
    let mut z = vec![0x78, 0x01];
    let blocks = raw.chunks(65535).count();
    for (i, block) in raw.chunks(65535).enumerate() {
        z.push(u8::from(i + 1 == blocks));
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut header = picture.width.to_be_bytes().to_vec();
    header.extend(picture.height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_scale_with_the_output_and_always_fit() {
        let scene = Scene::new(950.0, 1080.0);
        assert_eq!(side_scale(&scene, 1920, 1080), 1.0);
        assert_eq!(side_scale(&scene, 3840, 2160), 2.0);
        assert_eq!(side_scale(&scene, 3440, 1440), 1440.0 / 1080.0, "from top to bottom on a wide output too");
        for (w, h) in [(1280, 720), (1280, 800), (640, 360), (3440, 1440), (800, 1280)] {
            let s = side_scale(&scene, w, h);
            assert!(scene.width * s <= w as f32 && scene.height * s <= h as f32, "{w}x{h}: {s}");
        }
    }

    #[test]
    fn the_signature_is_the_marks_colour_inside_its_own_area_and_nothing_else_changes() {
        let blank = raster(&Scene::new(100.0, 100.0), 1.0, None);
        let mut scene = Scene::new(100.0, 100.0);
        scene.signature(area(20.0, 20.0, 40.0, 40.0));
        let drawn = raster(&scene, 1.0, None);
        let mut full = 0;
        for y in 0..100u32 {
            for x in 0..100u32 {
                let at = (y * 100 + x) as usize;
                if drawn.pixels[at] != blank.pixels[at] {
                    full += usize::from(drawn.pixels[at] == theme::MARK);
                    // As large as fits, in the middle of the 40 by 40.
                    use suspect_ingame_ui::logo::{HIGH, WIDE};
                    let (w, h) = (40.0 * (WIDE / HIGH).min(1.0), 40.0 * (HIGH / WIDE).min(1.0));
                    let inside = |v: u32, size: f32| (v as f32 + 1.0 >= 40.0 - size / 2.0) && (v as f32 <= 40.0 + size / 2.0);
                    assert!(inside(x, w) && inside(y, h), "{x},{y}");
                }
            }
        }
        assert!(full > 300, "{full}");
        // Too small to read, or partly off the scene: no panic.
        let mut scene = Scene::new(100.0, 100.0);
        scene.signature(area(10.0, 10.0, 2.0, 2.0));
        scene.signature(area(90.0, 90.0, 40.0, 40.0));
        scene.signature(area(-30.0, -30.0, 40.0, 40.0));
        let _ = raster(&scene, 1.0, None);
    }

    #[test]
    fn a_fill_fades_from_one_side_to_the_other() {
        let mut scene = Scene::new(100.0, 10.0);
        scene.shape(vec![[0.0, 0.0], [100.0, 0.0], [100.0, 10.0], [0.0, 10.0]], Fill::across([255, 255, 255], 1.0, 0.0));
        let p = raster(&scene, 1.0, None);
        let at = |x: usize| p.pixels[5 * 100 + x][0];
        assert!(at(1) > 245 && at(98) < 20 && at(25) > at(50) && at(50) > at(75), "{} {} {}", at(1), at(50), at(98));
    }

    /// A slow slope over the ground goes up without steps wider than the eye sees: neighbours differ by the noise, and
    /// the mean of a stretch by less than one step of the screen's.
    #[test]
    fn a_glow_has_no_bands() {
        let mut scene = Scene::new(400.0, 40.0);
        scene.items.push(Item::Glow { x: 0.0, y: 20.0, radius: 400.0, colour: [255, 255, 255], cover: 0.1 });
        let p = raster(&scene, 1.0, None);
        let mean = |x: usize| (0..40).flat_map(|y| (x..x + 8).map(move |x| (x, y))).map(|(x, y)| f32::from(p.pixels[y * 400 + x][0])).sum::<f32>() / 320.0;
        let means: Vec<f32> = (0..49).map(|i| mean(i * 8)).collect();
        assert!(means.windows(2).all(|m| m[1] <= m[0] + 0.1 && m[0] - m[1] < 1.0), "{means:?}");
        assert!(means[0] - means[48] > 20.0);
    }

    /// Outside a panel's outline the game is seen, inside it its grounds are as opaque as its veil says.
    #[test]
    fn an_outline_cuts_the_panel_and_its_veil_goes_from_side_to_side() {
        let mut scene = Scene::new(100.0, 20.0);
        scene.outline = vec![[0.0, 0.0], [80.0, 0.0], [60.0, 20.0], [0.0, 20.0]];
        scene.aside = vec![[90.0, 5.0], [98.0, 5.0], [98.0, 15.0], [90.0, 15.0]];
        scene.veil = Some(Veil { x: [0.0, 100.0], opacity: [0.9, 0.5] });
        scene.rect(area(5.0, 5.0, 10.0, 10.0), 0.0, theme::ACCENT);
        let p = raster(&scene, 1.0, Some(80));
        let alpha = p.alpha.as_ref().unwrap();
        let at = |x: usize, y: usize| alpha[y * 100 + x];
        assert_eq!((at(85, 10), at(79, 19), at(10, 10)), (0, 0, 255));
        assert!((127..=135).contains(&at(94, 10)) && at(94, 2) == 0, "the part beside it");
        assert!((228..=230).contains(&at(0, 0)) && at(50, 10) < at(20, 10), "{} {} {}", at(0, 0), at(20, 10), at(50, 10));
        assert!(at(77, 0) > 0 && at(77, 18) == 0, "cut along the line");
        assert_eq!(p.straight()[85 + 100 * 10][3], 0);
    }

    /// What comes after a text goes under its last line however many it takes, and nothing passes the stack's end.
    #[test]
    #[cfg(windows)]
    fn a_stack_places_each_piece_under_the_real_end_of_the_one_before() {
        let words = |text: &str, colour| Block::Words { text: text.into(), size: 14.0, weight: Weight::Regular, colour, lines: 9 };
        let rows_of = |blocks: Vec<Block>, colour: Rgb| {
            let mut scene = Scene::new(200.0, 200.0);
            scene.stack(area(10.0, 10.0, 180.0, 100.0), 20.0, blocks);
            let p = raster(&scene, 1.0, None);
            let rows: Vec<u32> = (0..200).filter(|y| (0..200).any(|x| p.pixels[(y * 200 + x) as usize] == colour)).collect();
            (rows.first().copied().unwrap_or(0), rows.last().copied().unwrap_or(0))
        };
        let (red, blue) = ([255, 0, 0], [0, 0, 255]);
        let short = rows_of(vec![words("HHH", red), words("HHH", blue)], blue);
        let long = rows_of(vec![words(&"HHHHHHHH ".repeat(6), red), words("HHH", blue)], blue);
        assert!((30..50).contains(&short.0) && long.0 >= short.0 + 40, "{short:?} {long:?}");
        let full = rows_of(vec![words(&"HHHHHHHH ".repeat(60), red)], red);
        assert!(full.1 < 110, "{full:?}");
        let run = |colour| vec![Part::Text { text: "HHHHHH".into(), size: 14.0, weight: Weight::Regular, colour, spacing: 0.0 }];
        let wrapped = rows_of(vec![Block::Runs { runs: vec![run(red), run(red), run(red), run(blue)], gap: 10.0 }], blue);
        assert!((30..50).contains(&wrapped.0), "the fourth goes to the second line: {wrapped:?}");
        assert_eq!(rows_of(vec![Block::Space(95.0), words("HHH", blue)], blue), (0, 0), "no room");
    }

    #[test]
    fn rounded_rects_cut_their_corners_and_borders_stay_hollow() {
        let mut scene = Scene::new(40.0, 40.0);
        scene.rect(area(10.0, 10.0, 20.0, 20.0), 8.0, [255, 0, 0]);
        let p = raster(&scene, 1.0, None);
        let at = |p: &Picture, x: u32, y: u32| p.pixels[(y * p.width + x) as usize];
        assert_eq!(at(&p, 20, 20), [255, 0, 0]);
        assert_eq!(at(&p, 10, 10), super::super::theme::GROUND);
        let mut scene = Scene::new(40.0, 40.0);
        scene.border(area(10.0, 10.0, 20.0, 20.0), 0.0, 1.0, [255, 0, 0]);
        let p = raster(&scene, 1.0, None);
        assert_eq!(at(&p, 20, 10), [255, 0, 0]);
        assert_eq!(at(&p, 20, 20), super::super::theme::GROUND);
    }

    /// A hairline covers whole pixels at every scale: never a blurred one.
    #[test]
    fn hairlines_stay_sharp_at_any_scale() {
        for s in [0.5, 0.5625, 0.72, 0.75, 0.9375, 1.0, 1.333, 2.0] {
            let mut scene = Scene::new(40.0, 40.0);
            scene.rect(area(0.0, 13.0, 40.0, 1.0), 0.0, [255, 0, 0]);
            let p = raster(&scene, s, None);
            let reds: Vec<u8> = (0..p.height).map(|y| p.pixels[(y * p.width + 5) as usize][0]).filter(|&r| r > 20).collect();
            assert!(!reds.is_empty() && reds.iter().all(|&r| r == 255), "{s}: {reds:?}");
        }
    }

    /// The figures of every weight have one width, so a changing number does
    /// not push what is beside it.
    #[test]
    #[cfg(windows)]
    fn digits_have_one_width() {
        for weight in [Weight::Regular, Weight::Semibold] {
            for px in [11.0, 14.0, 20.0, 50.0] {
                let widths: Vec<f32> = ('0'..='9').map(|d| width_of(&d.to_string().repeat(8), px, weight, 0.0, 1.0)).collect();
                assert!(widths.iter().all(|w| *w == widths[0]), "{weight:?} {px}: {widths:?}");
            }
        }
    }

    #[test]
    fn a_translucent_panel_keeps_its_text_opaque() {
        let mut scene = Scene::new(40.0, 40.0);
        scene.rect(area(0.0, 0.0, 40.0, 40.0), 0.0, super::super::theme::GROUND);
        scene.rect(area(10.0, 10.0, 10.0, 10.0), 0.0, theme::ACCENT);
        let alpha = raster(&scene, 1.0, Some(80)).alpha.unwrap();
        assert_eq!((alpha[0], alpha[15 * 40 + 15]), (204, 255));
        assert!(raster(&scene, 1.0, None).alpha.is_none());
    }

    /// Where much of the game shows through, the words have the ink around them and the third text is the second one;
    /// from the usual opacity on nothing of that is drawn.
    #[test]
    #[cfg(windows)]
    fn a_very_clear_panel_keeps_its_words_apart_from_the_game() {
        let mut scene = Scene::new(80.0, 40.0);
        scene.text(40.0, 20.0, "FPS", 16.0, Weight::Semibold, theme::DIM, Align::Center);
        let drawn = |opacity| {
            let p = raster(&scene, 1.0, Some(opacity));
            let near = |c: Rgb, by: u8| p.pixels.iter().filter(|p| (0..3).all(|i| p[i].abs_diff(c[i]) <= by)).count();
            (near(theme::INK, 6), near(theme::DIM, 0), near(theme::TEXT, 0))
        };
        let (clear, usual) = (drawn(CLEAR - 1), drawn(CLEAR));
        assert!(clear.0 > 40 && clear.1 == 0 && clear.2 > 5, "{clear:?}");
        assert!(usual.0 == 0 && usual.1 > 5 && usual.2 == 0, "{usual:?}");
    }

    #[test]
    fn the_overlay_gets_the_colours_as_they_are_and_their_cover_beside_them() {
        let mut scene = Scene::new(40.0, 40.0);
        scene.rect(area(10.0, 10.0, 10.0, 10.0), 0.0, theme::ACCENT);
        let [r, g, b] = theme::ACCENT;
        let [x, y, z] = super::super::theme::GROUND;
        let pixels = raster(&scene, 1.0, Some(80)).straight();
        assert_eq!((pixels[0], pixels[15 * 40 + 15]), ([x, y, z, 204], [r, g, b, 255]), "not times their alpha");
        assert_eq!(raster(&scene, 1.0, None).straight()[0], [x, y, z, 255]);
    }

    #[test]
    fn a_line_goes_through_its_points_and_nowhere_else() {
        let mut scene = Scene::new(40.0, 40.0);
        scene.line(vec![[5.0, 20.5], [20.0, 20.5], [35.0, 20.5]], 1.0, [255, 0, 0]);
        scene.line(vec![[-50.0, 5.0], [90.0, 5.0]], 1.0, [0, 255, 0]);
        scene.line(Vec::new(), 1.0, [0, 0, 255]);
        let p = raster(&scene, 1.0, None);
        let at = |x: u32, y: u32| p.pixels[(y * p.width + x) as usize];
        assert_eq!((at(20, 20), at(10, 20)), ([255, 0, 0], [255, 0, 0]), "a joint is as bright as the rest");
        assert_eq!(at(20, 24), super::super::theme::GROUND);
        assert_eq!(at(2, 20), super::super::theme::GROUND);
    }

    /// The glass's ground goes from its lighter top to the ground's own colour, has it from two fifths of the way
    /// down, and takes no step on the way that the eye could follow. The game shows through it as through any ground.
    #[test]
    fn a_fill_goes_down_from_one_colour_to_the_other_and_stays() {
        use theme::{GROUND, GROUND_REACH, GROUND_TOP};
        let mut scene = Scene::new(160.0, 400.0);
        scene.fill(area(0.0, 0.0, 160.0, 400.0), 0.0, Fill::from_top(GROUND_TOP, GROUND, GROUND_REACH));
        let p = raster(&scene, 1.0, Some(94));
        let mean = |y: usize| -> [f32; 3] { std::array::from_fn(|i| (0..160).map(|x| f32::from(p.pixels[y * 160 + x][i])).sum::<f32>() / 160.0) };
        let near = |a: [f32; 3], b: Rgb| (0..3).all(|i| (a[i] - f32::from(b[i])).abs() <= 0.5);
        assert!(near(mean(0), GROUND_TOP) && near(mean(160), GROUND), "{:?} {:?}", mean(0), mean(160));
        assert!(p.pixels[300 * 160..].iter().all(|pixel| *pixel == GROUND), "past its reach, the colour itself");
        let blues: Vec<f32> = (0..160).map(|y| mean(y)[2]).collect();
        assert!(blues.windows(2).all(|b| b[1] <= b[0] + 0.25 && b[0] - b[1] < 0.5), "no bands: {blues:?}");
        assert!(p.alpha.unwrap().iter().all(|a| *a == 239));
        // From side to side, and over what is not a ground: opaque.
        let mut scene = Scene::new(100.0, 10.0);
        scene.fill(area(0.0, 0.0, 100.0, 10.0), 0.0, Fill::from_left([255, 255, 255], theme::ACCENT));
        let p = raster(&scene, 1.0, Some(94));
        assert!(p.pixels[500][0] > 250 && p.pixels[599][0] < 158 && p.alpha.unwrap()[550] == 255);
    }

    /// A rim is one pixel of the screen wide at any scale, and the glass has its light just under its upper side.
    #[test]
    fn a_rim_is_one_pixel_at_any_scale_and_the_glass_has_its_light() {
        for s in [0.75, 1.0, 1.5, 2.0] {
            let mut scene = Scene::new(100.0, 100.0);
            scene.rim(area(10.0, 10.0, 80.0, 80.0), 16.0, Fill::solid([255, 0, 0]));
            let p = raster(&scene, s, None);
            let column = (50.0 * s) as u32;
            let reds: Vec<u8> = (0..p.height / 2).map(|y| p.pixels[(y * p.width + column) as usize][0]).filter(|r| *r > 40).collect();
            assert_eq!(reds, [255], "{s}");
        }
        let mut scene = Scene::new(100.0, 100.0);
        scene.card(area(10.0, 10.0, 80.0, 80.0), 16.0);
        let p = raster(&scene, 1.0, None);
        let red = |x: u32, y: u32| i32::from(p.pixels[(y * 100 + x) as usize][0]);
        let (top, edge, light) = (i32::from(theme::GROUND_TOP[0]), 98, 72);
        assert!((red(50, 10) - edge).abs() <= 3 && (red(50, 11) - light).abs() <= 3 && (red(50, 12) - top).abs() <= 2, "{} {} {}", red(50, 10), red(50, 11), red(50, 12));
        assert!(red(27, 11) < red(33, 11) && red(33, 11) < red(50, 11) && red(8, 11) == i32::from(theme::GROUND[0]), "fading towards its corners");
        assert!((red(50, 89) - 96).abs() <= 3 && red(50, 88) == i32::from(theme::GROUND[0]), "no light at its lower side");
    }

    /// A plate is the panel: the game is seen outside its round corners, and the line on its edge keeps its colour
    /// up to the cut. A sheet lets nothing through.
    #[test]
    fn a_plate_cuts_the_panel_round_and_its_edge_stays_whole() {
        let mut scene = Scene::new(100.0, 60.0);
        scene.plate(area(0.0, 0.0, 100.0, 60.0), RADIUS);
        let p = raster(&scene, 1.0, Some(94));
        let alpha = p.alpha.as_ref().unwrap();
        let a = |x: usize, y: usize| alpha[y * 100 + x];
        assert_eq!((a(0, 0), a(1, 1), a(99, 59), a(99, 0), a(0, 59)), (0, 0, 0, 0, 0), "outside the corners");
        assert_eq!((a(50, 30), a(50, 0)), (239, 249), "the ground as translucent as asked, the line less by its cover");
        let fading: Vec<usize> = (0..6000).filter(|&i| (1..200).contains(&alpha[i])).collect();
        assert!(fading.len() > 20 && fading.iter().all(|&i| p.pixels[i][2] > 150), "the edge's own colour where it fades");
        assert!(raster(&scene, 1.0, None).alpha.is_some(), "cut without being asked to be translucent");

        let mut scene = Scene::new(100.0, 60.0);
        scene.sheet(area(0.0, 0.0, 100.0, 60.0), RADIUS);
        let alpha = raster(&scene, 1.0, Some(94)).alpha.unwrap();
        assert_eq!((alpha[0], alpha[50], alpha[30 * 100 + 50]), (0, 255, 255));
        // Over a panel its edge is one pixel wide, as the panel's own is, and nothing is cut around it.
        let mut scene = Scene::new(100.0, 60.0);
        scene.plate(area(0.0, 0.0, 100.0, 60.0), RADIUS);
        scene.sheet(area(20.0, 20.0, 60.0, 30.0), 8.0);
        assert_eq!(scene.plates.len(), 1);
        let p = raster(&scene, 1.0, None);
        let column: Vec<Rgb> = (17..23).map(|y| p.pixels[y * 100 + 50]).collect();
        assert_eq!(column.iter().filter(|c| c[2] > 140).count(), 1, "{column:?}");
        // Two plates side by side are one panel with a gap.
        let mut scene = Scene::new(100.0, 60.0);
        scene.plate(area(0.0, 0.0, 40.0, 60.0), 8.0);
        scene.plate(area(60.0, 0.0, 40.0, 60.0), 8.0);
        let alpha = raster(&scene, 1.0, Some(94)).alpha.unwrap();
        assert_eq!((alpha[30 * 100 + 20], alpha[30 * 100 + 50], alpha[30 * 100 + 80]), (239, 0, 239));
    }

    #[test]
    fn the_controls_are_drawn_as_the_look_has_them() {
        use theme::{ACCENT, GROUND, KNOB, KNOB_RING, LIFT, RIM, SILVER_BOT, SILVER_TOP, TRACK};
        let mut scene = Scene::new(200.0, 140.0);
        scene.switch(10.0, 20.0, false);
        scene.switch(60.0, 20.0, true);
        scene.slider(10.0, 50.0, 100.0, 0.5);
        scene.bar(area(10.0, 70.0, 100.0, 6.0), 0.25, ACCENT);
        scene.chosen(area(10.0, 90.0, 100.0, 44.0));
        scene.pill(area(120.0, 4.0, 60.0, 32.0));
        scene.button(area(120.0, 44.0, 60.0, 36.0), true);
        scene.button(area(120.0, 90.0, 60.0, 36.0), false);
        let p = raster(&scene, 1.0, Some(94));
        let at = |x: u32, y: u32| p.pixels[(y * 200 + x) as usize];
        let alpha = |x: u32, y: u32| p.alpha.as_ref().unwrap()[(y * 200 + x) as usize];
        // Off: the track with the knob at its left. On: the accent, the knob at its right with its ring.
        assert_eq!([at(21, 20), at(42, 20), at(10, 9)], [KNOB, TRACK, GROUND]);
        assert_eq!([at(68, 20), at(89, 20)], [ACCENT, KNOB]);
        assert!((0..3).all(|i| at(80, 20)[i].abs_diff(KNOB_RING[i]) <= 4), "{:?}", at(80, 20));
        assert_eq!([alpha(42, 20), alpha(21, 20), alpha(68, 20)], [239, 255, 255], "a ground, and what is read");
        // Half way: the part reached, the knob over its end, the rest of the track, four units of it.
        assert_eq!([at(30, 50), at(60, 50), at(100, 50), at(30, 47), at(30, 52)], [ACCENT, KNOB, TRACK, GROUND, GROUND]);
        assert_eq!([at(20, 72), at(60, 72)], [ACCENT, TRACK]);
        assert_eq!([at(60, 112), at(11, 112), at(11, 95)], [LIFT, ACCENT, LIFT], "the chosen row and its marker");
        // The pill: a little white over the ground, more of it on its edge.
        let veiled = |cover: f32| lerp(GROUND, theme::PILL, cover);
        assert_eq!(at(150, 20), veiled(theme::PILL_COVER));
        assert!(at(150, 4)[0] > veiled(theme::PILL_RIM_COVER)[0] && at(150, 5) == at(150, 20));
        // The main button from white to silver; the other one hollow.
        assert!(at(150, 44)[0] >= SILVER_TOP[0] - 2 && at(150, 79)[0] <= SILVER_BOT[0] + 1 && alpha(150, 60) == 255);
        assert_eq!([at(150, 90), at(150, 108)], [RIM, GROUND]);
        // The focus: two units of the accent, two out of what it is on.
        let mut scene = Scene::new(60.0, 60.0);
        scene.focus(area(20.0, 20.0, 20.0, 20.0), 0.0);
        let p = raster(&scene, 1.0, None);
        let row: Vec<bool> = (10..30).map(|x| p.pixels[30 * 60 + x] == ACCENT).collect();
        assert_eq!(row.iter().position(|on| *on), Some(6));
        assert_eq!(row.iter().filter(|on| **on).count(), 2);
    }

    #[test]
    fn separators_are_one_pixel_of_the_line_at_any_scale() {
        for s in [0.75, 1.0, 1.5, 2.0] {
            let mut scene = Scene::new(40.0, 40.0);
            scene.separator(5.0, 20.0, 30.0);
            scene.divider(20.0, 5.0, 10.0);
            let p = raster(&scene, s, None);
            let line = |x: u32, y: u32| p.pixels[(y * p.width + x) as usize] == theme::LINE;
            let at = (8.0 * s) as u32;
            let (across, down) = ((0..p.height).filter(|&y| line(at, y)).count(), (0..p.width).filter(|&x| line(x, at)).count());
            assert_eq!((across, down), (1, 1), "{s}");
        }
    }

    #[test]
    fn icons_are_drawn_inside_their_square() {
        for icon in [Icon::Down, Icon::Up, Icon::Left, Icon::Right, Icon::Check, Icon::Close, Icon::Go, Icon::Plus] {
            let mut scene = Scene::new(60.0, 60.0);
            scene.icon(30.0, 30.0, 24.0, icon, [255, 0, 0]);
            let p = raster(&scene, 1.0, None);
            let inked: Vec<(u32, u32)> = (0..3600u32).filter(|&i| p.pixels[i as usize][0] > 100).map(|i| (i % 60, i / 60)).collect();
            assert!(inked.len() > 20 && inked.iter().all(|&(x, y)| (18..42).contains(&x) && (18..42).contains(&y)), "{icon:?}: {}", inked.len());
        }
    }

    /// The look's pieces together, for the eye: written where `SUSPECT_UI_SNAPSHOT` says.
    #[test]
    fn a_sample_of_the_look_is_written_where_asked() {
        use theme::{ACCENT, DIM, INK, TEXT, WHITE};
        let Ok(dir) = std::env::var("SUSPECT_UI_SNAPSHOT") else { return };
        let mut s = Scene::new(760.0, 600.0);
        s.plate(area(20.0, 20.0, 720.0, 560.0), RADIUS);
        s.signature(area(44.0, 41.0, 20.0, 22.0));
        s.flow(74.0, 52.0, Align::Left, 10.0, vec![
            Part::Text { text: "VI DX12".into(), size: 12.0, weight: Weight::Semibold, colour: TEXT, spacing: 2.0 },
            Part::Text { text: "3.0.0".into(), size: 12.0, weight: Weight::Regular, colour: DIM, spacing: 0.0 },
        ]);
        s.icon(712.0, 52.0, 16.0, Icon::Close, TEXT);
        s.separator(20.0, 84.0, 720.0);
        s.pill(area(40.0, 100.0, 104.0, 32.0));
        s.text(92.0, 116.0, "Graphics", 14.0, Weight::Semibold, WHITE, Align::Center);
        s.text(196.0, 116.0, "Display", 14.0, Weight::Regular, TEXT, Align::Center);
        s.text(290.0, 116.0, "Performance", 14.0, Weight::Regular, TEXT, Align::Center);
        s.text(44.0, 168.0, "Graphics", 26.0, Weight::Semibold, WHITE, Align::Left);
        for (i, (label, on)) in [("Ray reconstruction", true), ("Frame generation", false), ("Sharpening", true), ("Field of view", true)].into_iter().enumerate() {
            let y = 222.0 + 44.0 * i as f32;
            if i == 2 {
                s.chosen(area(32.0, y - 22.0, 696.0, 44.0));
            } else {
                s.separator(44.0, y + 22.0, 672.0);
            }
            s.text(52.0, y, label, 18.0, Weight::Regular, WHITE, Align::Left);
            match i {
                2 => {
                    s.slider(480.0, y, 160.0, 0.35);
                    s.text(712.0, y, "0.35", 18.0, Weight::Semibold, ACCENT, Align::Right);
                }
                3 => {
                    s.icon(590.0, y, 16.0, Icon::Left, DIM);
                    s.text(650.0, y, "92", 18.0, Weight::Semibold, WHITE, Align::Center);
                    s.icon(710.0, y, 16.0, Icon::Right, DIM);
                }
                _ => s.switch(712.0 - SWITCH.0, y, on),
            }
        }
        s.text(52.0, 410.0, "Sharper edges in motion. Costs about 2 % on this card.", 14.0, Weight::Regular, DIM, Align::Left);
        s.bar(area(52.0, 440.0, 300.0, 6.0), 0.62, ACCENT);
        s.flow(700.0, 443.0, Align::Right, 6.0, vec![
            Part::Text { text: "144".into(), size: 32.0, weight: Weight::Semibold, colour: WHITE, spacing: 0.0 },
            Part::Unit { text: "FPS".into(), size: 12.0, colour: TEXT, beside: 32.0 },
        ]);
        s.separator(20.0, 500.0, 720.0);
        s.button(area(44.0, 522.0, 132.0, 36.0), true);
        s.text(110.0, 540.0, "Apply", 16.0, Weight::Semibold, INK, Align::Center);
        s.button(area(188.0, 522.0, 132.0, 36.0), false);
        s.focus(area(188.0, 522.0, 132.0, 36.0), 18.0);
        s.text(254.0, 540.0, "Discard", 16.0, Weight::Semibold, WHITE, Align::Center);
        s.flow(712.0, 540.0, Align::Right, 8.0, vec![
            Part::Key { text: "F1".into(), size: 12.0 },
            Part::Text { text: "Close".into(), size: 14.0, weight: Weight::Regular, colour: DIM, spacing: 0.0 },
        ]);
        for scale in [1.0, 2.0] {
            std::fs::write(std::path::Path::new(&dir).join(format!("look-sample-{scale}x.png")), snapshot(&s, scale)).unwrap();
        }
    }

    /// The type at the sizes the look sets it in, in both weights, with figures: written beside the sample.
    #[test]
    fn a_specimen_of_the_type_is_written_where_asked() {
        let Ok(dir) = std::env::var("SUSPECT_UI_SNAPSHOT") else { return };
        let mut s = Scene::new(1100.0, 470.0);
        let mut y = 24.0;
        for size in [12.0, 14.0, 16.0, 18.0, 20.0, 26.0, 32.0] {
            s.text(16.0, y, format!("{size}"), 12.0, Weight::Regular, theme::DIM, Align::Left);
            for (weight, x) in [(Weight::Regular, 60.0), (Weight::Semibold, 590.0)] {
                s.text(x, y, "Ajustes gráficos: Wave, Tyre 0123456789", size, weight, theme::WHITE, Align::Left);
            }
            y += size * 1.6 + 14.0;
        }
        s.text(60.0, y, "VI DX12", 12.0, Weight::Semibold, theme::TEXT, Align::Left);
        s.flow(590.0, y, Align::Left, 0.0, vec![Part::Text { text: "VI DX12".into(), size: 12.0, weight: Weight::Semibold, colour: theme::TEXT, spacing: 2.0 }]);
        for (i, figures) in ["111.1", "888.8", "104.7"].into_iter().enumerate() {
            s.text(1000.0, y + 30.0 + 34.0 * i as f32, figures, 32.0, Weight::Semibold, theme::WHITE, Align::Right);
            s.text(60.0 + 180.0 * i as f32, y + 40.0, format!("{figures} ms"), 18.0, Weight::Semibold, theme::WHITE, Align::Left);
        }
        std::fs::write(std::path::Path::new(&dir).join("type-specimen.png"), snapshot(&s, 1.0)).unwrap();
    }
}
