//! How the monitor looks: the drawing of a [`Readout`] in its three sizes.
//! Every figure has a place of its own that does not depend on the others or
//! on its length, so nothing moves as the figures change.
//!
//! Each size is one plate of the look's dark glass ([`glass`]), with its thin
//! ice-blue edge and its round corners: the brand's S and the engine's
//! name, the figures in white with what they are in the second text's colour,
//! hairlines between the groups, the accent for the graph and for what a bar
//! has reached, and the two muted status colours for what warns. Nothing is
//! slanted.

use super::super::font;
use super::super::scene::{Align, Block, Fill, Item, Part, RADIUS, Rgb, Scene, Weight, area};
use super::super::theme;
use super::alerts::Kind;
use super::readout::{Driver, GRAPH, HISTORY, Inside, Presented, Readout};
use super::{Mode, SHOW_CPU, SHOW_GPU, SHOW_GRAPH, SHOW_MEMORY, SHOW_MODES, SHOW_SENSORS, tr};
use crate::branding::{EDITION, PRODUCT_NAME, VERSION};
use crate::metrics::{BUDGET_60_MS, Limit, is_stutter};

/// From a sheet's sides to what it holds.
const PAD: f32 = 24.0;
const ADVANCED: f32 = 468.0;
/// The developer's view has two columns, this wide and this far apart, a
/// hairline between them: in one all it says is higher than a 1080p screen.
/// The second has the longest words.
const COLUMNS: [f32; 2] = [436.0, 468.0];
const APART: f32 = 48.0;
/// The band at the top of a sheet with the brand, down to its hairline.
const HEAD: f32 = 46.0;

// The type: a name in capitals, small print, what a figure is, a row, a figure
// under its name, the rate.
const CAPS: f32 = 13.0;
const PRINT: f32 = 14.0;
const SMALL: f32 = 15.0;
const ROW: f32 = 16.0;
const FIGURE: f32 = 24.0;
const RATE: f32 = 52.0;

/// How thick a bar is.
const BAR: f32 = 6.0;

fn gb(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

/// A size: GB with a decimal from 1 GB on, else MB.
fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
}

fn no_data() -> &'static str {
    tr("perf.no_data", "no data")
}

fn said(key: &str, figures: &[&dyn std::fmt::Display]) -> String {
    suspect_core::i18n::own::format(key, figures)
}

/// The monitor's usual scale, and the smallest it is drawn at.
const USUAL: f32 = 0.75;
const LEAST: f32 = 0.5;

/// How wide `text` comes out at `scale`, in units.
fn wide_at(text: &str, size: f32, weight: Weight, scale: f32) -> f32 {
    let px = (size * scale).round().max(8.0) as u32;
    // Without a system font nothing is drawn: about as wide, then.
    font::rasterize_line(text, px, weight, 0).map_or(text.chars().count() as f32 * size * 0.55, |line| line.width as f32 / scale)
}

/// How wide `text` comes out at the monitor's usual scale, in units.
fn wide(text: &str, size: f32, weight: Weight) -> f32 {
    wide_at(text, size, weight, USUAL)
}

/// The same at the scale it is widest at for its size: small type gets no
/// smaller at the smallest scale, where everything else does, and up to ten
/// pixels its spaces are wider.
fn widest(text: &str, size: f32, weight: Weight) -> f32 {
    let usual = wide(text, size, weight);
    if size * LEAST > 10.0 { usual } else { usual.max(wide_at(text, size, weight, LEAST)) }
}

/// The lines `text` takes over `width` units at any scale, at most `most`.
fn lines(text: &str, size: f32, weight: Weight, width: f32, most: usize) -> usize {
    let (mut count, mut line) = (1, String::new());
    for word in text.split_whitespace() {
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        line = if line.is_empty() || widest(&longer, size, weight) <= width {
            longer
        } else {
            count += 1;
            word.to_owned()
        };
    }
    count.min(most)
}

/// A figure: its digits are as wide as one another.
fn number(text: impl Into<String>, size: f32, colour: Rgb) -> Part {
    Part::Text { text: text.into(), size, weight: Weight::Semibold, colour, spacing: 0.0 }
}

/// Small words beside a figure `beside` units high, on the line it stands on.
fn small(text: impl Into<String>, size: f32, colour: Rgb, beside: f32) -> Part {
    Part::Unit { text: text.into(), size, colour, beside }
}

/// A word in small capitals set apart: a group's name, the engine's.
fn caps(text: impl Into<String>, colour: Rgb) -> Part {
    Part::Text { text: text.into(), size: CAPS, weight: Weight::Semibold, colour, spacing: 2.0 }
}

/// The drawing's cursor: the scene, the column it is in (its left side and its
/// width) and how far down it is.
struct Pen {
    s: Scene,
    x: f32,
    w: f32,
    y: f32,
}

impl Pen {
    fn right(&self) -> f32 {
        self.x + self.w
    }

    /// A hairline across the column.
    fn rule(&mut self) {
        self.s.separator(self.x, self.y, self.w);
    }

    /// A group's name in small capitals, under the hairline that parts it
    /// from the group before; the first of a column stands right under the
    /// sheet's head. Returns the middle of its line.
    fn heading(&mut self, name: &str, colour: Rgb) -> f32 {
        if self.y > HEAD {
            self.y += 12.0;
            self.rule();
        }
        let y = self.y + 24.0;
        self.s.flow(self.x, y, Align::Left, 5.0, name.split(' ').map(|word| caps(word, colour)).collect());
        self.y = y + 16.0;
        y
    }

    /// A label and its value at the column's two sides. Where both do not fit
    /// the value is cut first, down to two fifths of the column.
    fn row(&mut self, label: &str, value: impl Into<String>, colour: Rgb) {
        let (text, y, room) = (value.into(), self.y + 12.0, self.w - 8.0);
        let max = (room - wide(label, ROW, Weight::Regular)).max(room * 0.4);
        // The space kept between the two is the label's: at some scales it is a little wider.
        let left = room + 8.0 - wide(&text, ROW, Weight::Semibold).min(max);
        self.s.text_max(self.x, y, label, ROW, Weight::Regular, theme::TEXT, left);
        self.s.items.push(Item::Text { x: self.right(), y, text, size: ROW, weight: Weight::Semibold, colour, align: Align::Right, max });
        self.y += 24.0;
    }

    /// Two rows side by side.
    fn pair(&mut self, cells: [Cell; 2]) {
        let (x, w, y) = (self.x, self.w, self.y);
        self.w = (w - 10.0) / 2.0;
        for (label, value, colour) in cells {
            self.y = y;
            self.row(label, value, colour);
            self.x = x + w - self.w;
        }
        (self.x, self.w) = (x, w);
    }

    /// Small print over the column's width, in the lines it takes.
    fn note(&mut self, text: &str, colour: Rgb, most: usize) {
        // The smallest type is ten pixels high with what hangs under its line: no less between two lines.
        const PITCH: f32 = 20.0;
        let lines = lines(text, PRINT, Weight::Regular, self.w, most);
        self.s.paragraph(self.x, self.y + PITCH / 2.0, self.w, PITCH, lines, text, PRINT, colour);
        self.y += PITCH * lines as f32 + 2.0;
    }

    /// A share with its figure over its bar: the track, and what is reached
    /// of it in the accent. In a warning's colour the part past the warning's
    /// `line` has it too. Without a share there is no bar, as an empty one
    /// would say zero; its place stays.
    fn meter(&mut self, label: &str, value: String, colour: Rgb, share: Option<f32>, line: f32) {
        let y = self.y + 22.0;
        self.s.text(self.x, y, label, ROW, Weight::Regular, theme::TEXT, Align::Left);
        self.s.text(self.right(), y, value, ROW, Weight::Semibold, colour, Align::Right);
        if let Some(share) = share {
            let bar = area(self.x, self.y + 37.0, self.w, BAR);
            let warns = colour != theme::WHITE;
            self.s.bar(bar, share, if warns { colour } else { theme::ACCENT });
            if warns {
                // Up to the line it is as it was before it.
                self.s.rect(area(bar.x, bar.y, bar.w * line, BAR), BAR / 2.0, theme::ACCENT);
            }
        }
        self.y += 52.0;
    }
}

/// White, the warning's colour from `from` on.
fn warn_from(value: f32, from: f32) -> Rgb {
    if value >= from { theme::WARN } else { theme::WHITE }
}

/// From this share of the budget on the memory's figure is a warning's.
const BUDGET_LINE: f32 = 0.85;

/// The share of the budget in colour: what the memory manager's lines are.
fn budget_colour(share: f32) -> Rgb {
    match share {
        s if s >= 0.95 => theme::ERROR,
        s if s >= BUDGET_LINE => theme::WARN,
        _ => theme::WHITE,
    }
}

/// Only use the measured present count. An enabled backend can skip
/// generated frames or temporarily have no usable telemetry.
pub(super) fn live(r: &Readout) -> Scene {
    if r.mode != Mode::Compact {
        return draw(r);
    }
    let fps = match r.presented {
        Presented::Off => r.rate.map(|(fps, _)| f64::from(fps)),
        Presented::On(g) => g.shown_fps,
        Presented::Waiting => None,
    };
    let text = match fps.filter(|n| n.is_finite() && *n >= 0.0) {
        Some(n) => format!("{n:.0} FPS"),
        None => "-- FPS".to_owned(),
    };
    let mut scene = Scene::new(116.0, 34.0);
    glass(&mut scene, 5.0);
    scene.text(58.0, 17.0, text, 21.0, Weight::Semibold, theme::WHITE, Align::Center);
    scene
}

/// The diagnostics panel.
pub(super) fn draw(r: &Readout) -> Scene {
    if r.mode < Mode::Advanced {
        return strip(r);
    }
    let all = r.mode == Mode::Developer;
    let [first, second] = COLUMNS;
    let (w, width) = if all { (first, 2.0 * PAD + first + APART + second) } else { (ADVANCED - 2.0 * PAD, ADVANCED) };
    let mut p = Pen { s: Scene::new(width, 0.0), x: PAD, w, y: HEAD };
    brand(&mut p, all);
    head(&mut p, r);
    load(&mut p, r);
    generated(&mut p, r);
    if all {
        minute(&mut p, r);
        card(&mut p, r);
    }
    if !r.alerts.is_empty() {
        p.y += 12.0;
        p.rule();
        p.y += 6.0;
    }
    for &alert in &r.alerts {
        warning(&mut p, alert);
    }
    let low = p.y;
    if all {
        (p.x, p.w, p.y) = (PAD + first + APART, second, HEAD);
        picture(&mut p, r);
        memory(&mut p, r);
        engine(&mut p, r);
    }
    p.y = p.y.max(low);
    sheet(p, all.then_some(PAD + first + APART / 2.0))
}

/// What is drawn on its plate of glass, as high as it came out; `between`:
/// where the hairline between two columns stands.
fn sheet(p: Pen, between: Option<f32>) -> Scene {
    // Whole pixels at the usual scale, so that the lower side is sharp.
    let h = ((p.y + PAD - 4.0) / 4.0).ceil() * 4.0;
    let w = p.s.width;
    let mut s = Scene::new(w, h);
    // The head is a shade darker, as the menu's is: round with the plate above, square below.
    s.rect(area(0.0, 0.0, w, 2.0 * RADIUS), RADIUS, theme::EDGE);
    s.rect(area(0.0, RADIUS, w, HEAD - RADIUS), 0.0, theme::EDGE);
    glass(&mut s, RADIUS);
    if let Some(x) = between {
        s.divider(x, HEAD + 18.0, h - HEAD - 36.0);
    }
    s.items.extend(p.s.items);
    s
}

/// The panel's glass, all of it one plate with corners of `radius`: the edge
/// and the light of [`Scene::card`] over the ground every panel starts from.
/// Not the card's own ground, lighter at its top: that is a pass over every
/// pixel of the panel at each refresh, which costs several times all the rest.
fn glass(s: &mut Scene, radius: f32) {
    let whole = area(0.0, 0.0, s.width, s.height);
    s.plates.push((whole, radius));
    s.items.push(Item::Border { area: whole, radius, width: 0.0, fill: Fill::veil(theme::BORDER, theme::BORDER_COVER), lit: true });
}

/// A hairline from side to side of the plate at `y`, short of its edge.
fn across(s: &mut Scene, y: f32) {
    s.separator(1.5, y, s.width - 3.0);
}

/// The head of a sheet: the brand's S, its name and the engine's, over a
/// hairline from side to side; the developer's view has the version too.
fn brand(p: &mut Pen, versioned: bool) {
    let middle = HEAD / 2.0 + 1.0;
    p.s.signature(area(PAD, middle - 11.0, 20.0, 22.0));
    let mut name = vec![caps(PRODUCT_NAME, theme::WHITE), caps(EDITION.to_uppercase(), theme::TEXT)];
    if versioned {
        name.push(Part::Text { text: VERSION.to_owned(), size: CAPS, weight: Weight::Regular, colour: theme::DIM, spacing: 0.0 });
    }
    p.s.flow(PAD + 30.0, middle, Align::Left, 6.0, name);
    across(&mut p.s, HEAD);
    p.y = HEAD;
}

// ---- Compact ----------------------------------------------------------------

/// The strip's height, that of a warning's line under it, and how wide it is
/// at least with one.
const STRIP: f32 = 52.0;
const LINE: f32 = 28.0;
const LINES_WIDE: f32 = 480.0;
/// Where the strip's figures begin, after the S.
const FIRST: f32 = 50.0;
/// From a group's end to the hairline before the next, and from there to it.
const PARTED: [f32; 2] = [12.0, 13.0];

/// A group of the strip: whether a hairline parts it from the one before, the
/// room of its figures, its name over them and the figures.
type Group = (bool, f32, Vec<Part>, Vec<Part>);

/// One strip with round ends: the S, then each group's figures under its
/// name, a hairline between each two. A warning has a short line under it.
fn strip(r: &Readout) -> Scene {
    const NAMES: f32 = 14.5;
    const VALUES: f32 = 35.5;
    let mut drawn = Scene::new(0.0, 0.0);
    drawn.signature(area(18.0, STRIP / 2.0 - 10.0, 18.5, 20.0));
    let mut x = FIRST;
    for (i, (parted, room, name, value)) in figures(r).into_iter().enumerate() {
        if i > 0 && parted {
            x += PARTED[0];
            drawn.divider(x, 13.0, STRIP - 26.0);
            x += PARTED[1];
        }
        if !name.is_empty() {
            drawn.flow(x, NAMES, Align::Left, 6.0, name);
        }
        // The larger figure stands on the line of the others.
        let high = match value.first() {
            Some(Part::Text { size, .. }) => *size,
            _ => VALUE,
        };
        drawn.flow(x, VALUES - (high - VALUE) * 0.35, Align::Left, 4.0, value);
        x += room;
    }
    // Whole pixels at the usual scale.
    let width = ((x + 22.0) / 4.0).ceil() * 4.0;
    let lines = r.alerts.len() as f32;
    let (width, height) = if r.alerts.is_empty() { (width, STRIP) } else { (width.max(LINES_WIDE), STRIP + 8.0 + LINE * lines) };
    let mut s = Scene::new(width, height);
    glass(&mut s, STRIP / 2.0);
    s.items.extend(drawn.items);
    if !r.alerts.is_empty() {
        across(&mut s, STRIP);
    }
    for (i, alert) in r.alerts.iter().enumerate() {
        let (y, colour) = (STRIP + 3.0 + LINE * (i as f32 + 0.5), alert_colour(*alert));
        s.rect(area(23.0, y - 4.0, 8.0, 8.0), 4.0, colour);
        s.text_max(FIRST, y, alert.text().0, SMALL, Weight::Semibold, colour, width - FIRST - 24.0);
    }
    s
}

/// The size of the strip's figures; the rate's is larger.
const VALUE: f32 = 20.0;

/// The strip's groups of figures: each with the room of the longest it gets
/// at any scale, so that a digit more moves nothing beside it. The title's own
/// rate is the large one, under the engine's name; generated frames come last,
/// under the name of what makes them.
fn figures(r: &Readout) -> Vec<Group> {
    const LARGE: f32 = 24.0;
    let words = |text: &str| small(text, CAPS, theme::DIM, VALUE);
    let value = |text: String, colour: Rgb| number(text, VALUE, colour);
    let name = |text: &str| vec![caps(text, theme::TEXT)];
    // A dash for what is not known: the words for it are as wide as two figures.
    let none = || value("\u{2014}".to_owned(), theme::DIM);
    let engine = vec![caps(EDITION.to_uppercase(), theme::TEXT)];
    let mut groups = match r.rate {
        // From 100 ms on a decimal says nothing.
        Some((fps, ms)) => vec![
            (true, 100.0, engine, vec![number(format!("{fps:.0}"), LARGE, theme::WHITE), small("FPS", CAPS, theme::DIM, LARGE)]),
            (false, 80.0, Vec::new(), vec![value(if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") }, theme::WHITE), words("ms")]),
        ],
        None => vec![(true, 100.0, engine, vec![value(no_data().to_owned(), theme::DIM)]), (false, 80.0, Vec::new(), vec![none(), words("ms")])],
    };
    if r.show & SHOW_GPU != 0 {
        let busy = r.second.and_then(|s| s.busy_pct).map_or_else(none, |pct| value(format!("{pct:.0} %"), theme::WHITE));
        groups.push((true, 66.0, name("GPU"), vec![busy]));
    }
    if r.show & SHOW_CPU != 0 {
        let busy = r.cpu.map_or_else(none, |(_, pc, _)| value(format!("{pc:.0} %"), warn_from(pc, 90.0)));
        groups.push((true, 66.0, name("CPU"), vec![busy]));
    }
    if r.show & SHOW_MEMORY != 0 {
        let vram = match r.vram {
            Some((used, budget)) => {
                let colour = budget_colour(used as f32 / budget.max(1) as f32);
                vec![value(format!("{:.1}", gb(used)), colour), words(&format!("/ {:.1} GB", gb(budget)))]
            }
            None => vec![none()],
        };
        groups.push((true, 124.0, name("VRAM"), vram));
        let ram = if r.ram == 0 { vec![none()] } else { vec![value(format!("{:.1}", gb(r.ram)), theme::WHITE), words("GB")] };
        groups.push((true, 74.0, name("RAM"), ram));
    }
    if r.presented != Presented::Off {
        let [_, _, (shown, frames, colour), (_, times, bright)] = generation(r.presented);
        // The words' length is the language's; in small type they are wider at the smallest scale.
        let shown = shown.to_lowercase();
        let room = 108.0 + widest(&shown, CAPS, Weight::Semibold);
        groups.push((true, room, vec![caps(generator(r), theme::ACCENT)], vec![value(frames, colour), words(&shown), Part::Gap(6.0), value(times, bright)]));
    }
    groups
}

fn alert_colour(alert: Kind) -> Rgb {
    if alert.serious() { theme::ERROR } else { theme::WARN }
}

/// A warning on a sheet: its dot, what it is and what to do.
fn warning(p: &mut Pen, alert: Kind) {
    const PITCH: f32 = 20.0;
    /// From the dot's side to the words.
    const IN: f32 = 20.0;
    let (colour, y) = (alert_colour(alert), p.y + 18.0);
    let (what, to_do) = alert.text();
    p.s.rect(area(p.x + 1.0, y - 4.0, 8.0, 8.0), 4.0, colour);
    let (x, w) = (p.x, p.w);
    (p.x, p.w) = (x + IN, w - IN);
    // Room for the lines both take at any scale; what to do stands right under what it is, however many that took.
    let (what_lines, do_lines) = (lines(&what, ROW, Weight::Semibold, p.w, 2), lines(to_do, PRINT, Weight::Regular, p.w, 2));
    let words = area(p.x, y - PITCH / 2.0, p.w, PITCH * (what_lines + do_lines) as f32);
    p.s.stack(words, PITCH, vec![
        Block::Words { text: what, size: ROW, weight: Weight::Semibold, colour, lines: what_lines },
        Block::Words { text: to_do.into(), size: PRINT, weight: Weight::Regular, colour: theme::TEXT, lines: do_lines },
    ]);
    p.y = words.y + words.h + 2.0;
    (p.x, p.w) = (x, w);
}

// ---- What the figures are ----------------------------------------------------

/// A count a minute, as short as it can be said: "0", "1.3", "12", "999+".
fn per_minute(v: f64) -> String {
    if v == 0.0 {
        "0".to_owned()
    } else if v < 9.95 {
        format!("{v:.1}")
    } else if v < 999.5 {
        format!("{v:.0}")
    } else {
        "999+".to_owned()
    }
}

/// The hitches of 50 and of 100 ms or more a minute of play, and their
/// colours: a dash while there are too few seconds to say.
fn hitches(r: &Readout) -> [(String, Rgb); 2] {
    let stats = r.stats.as_ref();
    [stats.map(|s| s.hitches_50), stats.map(|s| s.hitches_100)].map(|count| {
        match count.and_then(|n| stats?.per_minute(n)) {
            Some(v) => (per_minute(v), if v > 0.0 { theme::WARN } else { theme::WHITE }),
            None => ("-".to_owned(), theme::DIM),
        }
    })
}

/// The time 99% of the frames of play do not pass, and its colour: a
/// warning's past the time of a frame at 30 FPS.
fn p99(r: &Readout) -> (String, Rgb) {
    match r.stats.as_ref() {
        Some(s) => (format!("{:.1} ms", s.p99_ms), warn_from(s.p99_ms as f32, 1000.0 / 30.0 + 0.05)),
        None => ("-".to_owned(), theme::DIM),
    }
}

/// The freezes in play (frames of 500 ms or more between frames of the
/// world) in the last minute's play, and their colour: a warning's from the
/// first.
fn freezes(r: &Readout) -> (String, Rgb) {
    match r.stats.as_ref() {
        Some(s) => (s.freezes.to_string(), if s.freezes > 0 { theme::WARN } else { theme::WHITE }),
        None => ("-".to_owned(), theme::DIM),
    }
}

/// A figure's label, its value and the value's colour.
type Cell = (&'static str, String, Rgb);

/// Frame generation's figures: the title's own frames, the generated ones,
/// all those shown (a second each) and shown over the title's. The
/// generated ones are a dash where the generator does not say how many it
/// shows: never a guess. What is the title's is white, as its rate; what the
/// generator makes of it has the accent.
fn generation(p: Presented) -> [Cell; 4] {
    let labels = [
        tr("perf.fg_real", "Real"),
        tr("perf.fg_generated", "Generated"),
        tr("perf.fg_shown", "On screen"),
        tr("perf.fg_times", "Multiplier"),
    ];
    let colours = [theme::WHITE, theme::ACCENT, theme::ACCENT, theme::TEXT];
    let rate = |v: f64| format!("{v:.0}");
    // `None`: not counted yet; `Some(None)`: not counted by the generator.
    let values: [Option<Option<String>>; 4] = match p {
        Presented::On(g) => [
            Some(Some(rate(g.real_fps))),
            Some(g.generated_fps.map(rate)),
            Some(g.shown_fps.map(rate)),
            Some(g.multiplier.map(|m| format!("\u{00D7}{m:.1}"))),
        ],
        Presented::Off | Presented::Waiting => Default::default(),
    };
    std::array::from_fn(|i| match values[i].clone() {
        Some(Some(v)) => (labels[i], v, colours[i]),
        Some(None) => (labels[i], "\u{2014}".to_owned(), theme::DIM),
        None => (labels[i], "-".to_owned(), theme::DIM),
    })
}

/// What generates the frames, in short.
fn generator(r: &Readout) -> &str {
    r.generator.as_deref().unwrap_or_else(|| tr("perf.fg_generic", "Frame generation"))
}

// ---- Advanced ----------------------------------------------------------------

/// The title's rate, large; the last frames' times; how smooth the last minute
/// of play was.
fn head(p: &mut Pen, r: &Readout) {
    // The middle of the rate's line: its figures are about 0.73 of their size high.
    let y = p.y + 40.0;
    match r.rate {
        Some((fps, ms)) => {
            p.s.flow(p.x - 3.0, y, Align::Left, 8.0, vec![number(format!("{fps:.0}"), RATE, theme::WHITE), small("FPS", ROW, theme::DIM, RATE)]);
            p.s.text(p.right(), y + (RATE - ROW) * 0.35, format!("{ms:.1} ms"), ROW, Weight::Semibold, theme::TEXT, Align::Right);
        }
        None => p.s.text(p.x, y + 4.0, no_data(), 28.0, Weight::Semibold, theme::DIM, Align::Left),
    }
    p.y = y + 34.0;
    if r.show & SHOW_GRAPH != 0 {
        graph(p, &r.graph, r.mode == Mode::Developer);
    }
    p.y += 4.0;
    let stats = r.stats.as_ref();
    let rate = |v: Option<f64>| v.map_or_else(|| "-".to_owned(), |v| format!("{v:.0}"));
    let (p99, p99_colour) = p99(r);
    cells(p, [
        (tr("perf.average", "Average"), rate(stats.map(|s| s.avg_fps)), theme::WHITE),
        (tr("perf.low1", "1% low"), rate(stats.and_then(|s| s.low1_fps)), theme::WHITE),
        ("P99", p99, p99_colour),
        (
            tr("perf.stutters", "Stutters"),
            stats.map_or_else(|| "-".to_owned(), |s| s.stutters.to_string()),
            if stats.is_some_and(|s| s.stutters > 0) { theme::WARN } else { theme::WHITE },
        ),
    ]);
}

/// Four figures side by side, each under its label, a hairline between each
/// two; a unit is smaller.
fn cells(p: &mut Pen, cells: [Cell; 4]) {
    /// From a hairline to the figure after it.
    const AFTER: f32 = 10.0;
    let cell = (p.w + AFTER) / 4.0;
    for (i, (label, value, colour)) in cells.into_iter().enumerate() {
        let x = p.x + cell * i as f32;
        if i > 0 {
            p.s.divider(x - AFTER, p.y + 3.0, 42.0);
        }
        // The last has the room up to the column's side.
        let room = if i == 3 { p.right() - x } else { cell - AFTER - 3.0 };
        p.s.text_max(x, p.y + 10.0, label, PRINT, Weight::Regular, theme::TEXT, room);
        let (figure, of) = value.split_once(' ').unwrap_or((&value, ""));
        let mut parts = vec![number(figure, FIGURE, colour)];
        if !of.is_empty() {
            parts.push(small(of, PRINT, theme::DIM, FIGURE));
        }
        p.s.flow(x - 1.0, p.y + 36.0, Align::Left, 2.0, parts);
    }
    p.y += 54.0;
}

/// The tops the graph goes by, in milliseconds: a few fixed ones, so that it
/// does not breathe with every frame.
const TOPS: [f32; 5] = [40.0, 66.7, 100.0, 200.0, 400.0];

/// The last frames' times as a fine line of the accent over its own faint
/// light, in a well darker than the sheet, with the time of 30 FPS dashed; a
/// stutter has its point. `all`: also 60 FPS and the longest. The names stand
/// under the well, off the curve.
fn graph(p: &mut Pen, times: &[f32], all: bool) {
    const HIGH: f32 = 76.0;
    /// From the well's sides to the curve.
    const IN: f32 = 8.0;
    p.s.rect(area(p.x, p.y, p.w, HIGH), 8.0, theme::EDGE);
    let (left, right) = (p.x + IN, p.right() - IN);
    let longest = times.iter().copied().fold(0.0f32, f32::max);
    let top = TOPS.into_iter().find(|&t| longest <= t).unwrap_or(longest);
    let (ceiling, base) = (p.y + IN, p.y + HIGH - IN);
    let height = |ms: f32| base - (ms / top).min(1.0) * (base - ceiling);
    let step = (right - left) / (GRAPH - 1) as f32;
    let x = |i: usize| right - step * (times.len() - 1 - i) as f32;
    let curve: Vec<[f32; 2]> = times.iter().enumerate().map(|(i, &ms)| [x(i), height(ms)]).collect();
    if curve.len() > 1 {
        // Up to the graph's top and back first: the light fades by the graph's
        // height, not by the longest frame's.
        let mut under = vec![[curve[0][0], base], [curve[0][0], ceiling]];
        under.extend(&curve);
        under.push([right, base]);
        p.s.shape(under, Fill::falling(theme::ACCENT, 0.22, 0.01));
    }
    let under = p.y + HIGH + 14.0;
    let marks = [(1000.0 / 30.0, "30 FPS", 4.0), (BUDGET_60_MS, "60 FPS", 1.5)];
    for (i, (ms, name, dash)) in marks.into_iter().take(if all { 2 } else { 1 }).enumerate() {
        dashes(&mut p.s, left, right, height(ms), dash);
        let x = p.x + 84.0 * i as f32;
        dashes(&mut p.s, x, x + 14.0, under, dash);
        p.s.text(x + 19.0, under, name, PRINT, Weight::Regular, theme::DIM, Align::Left);
    }
    if curve.len() > 1 {
        p.s.line(curve, 1.6, theme::ACCENT);
    }
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(f32::total_cmp);
    let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    for (i, &ms) in times.iter().enumerate().filter(|&(_, &ms)| is_stutter(ms, usual)) {
        p.s.rect(area(x(i) - 2.5, height(ms) - 2.5, 5.0, 5.0), 2.5, theme::WARN);
    }
    if all && longest > 0.0 {
        let text = format!("{} {longest:.1} ms", tr("perf.longest", "Longest"));
        p.s.text(p.right(), under, text, PRINT, Weight::Regular, theme::TEXT, Align::Right);
    }
    p.y = under + 14.0;
}

/// A quiet line of dashes at `y`, a pixel thick.
fn dashes(s: &mut Scene, from: f32, to: f32, y: f32, dash: f32) {
    let mut x = from;
    while x < to {
        s.fill(area(x, y, dash.min(to - x), 0.0), 0.0, Fill::veil(theme::TEXT, 0.45));
        x += dash + 5.0;
    }
}

/// The bars: the card, the processors and the card's memory against its
/// budget. The developer's view says more on each line and has the RAM.
fn load(p: &mut Pen, r: &Readout) {
    let all = r.mode == Mode::Developer;
    if r.show & (SHOW_GPU | SHOW_CPU | SHOW_MEMORY) != 0 {
        p.y += 6.0;
        p.rule();
    }
    let nothing = |p: &mut Pen, label: &str| p.meter(label, no_data().to_owned(), theme::DIM, None, 1.0);
    if r.show & SHOW_GPU != 0 {
        match (r.driver, r.second.and_then(|s| Some((s.busy_pct?, s.card_ms()?)))) {
            // The driver's own times of the last second's frames: how much of
            // the time the card was really rendering and a frame's render time
            // (middle and 95th percentile).
            (Driver::Times(t), _) => {
                let load = t.card_load as f32;
                let mut value = format!("{:.0} %", load * 100.0);
                if all {
                    value += &format!("    {:.1} ms   p95 {:.1}", t.card.p50_ms(), t.card.p95_ms());
                }
                p.meter(if all { tr("perf.gpu_driver", "GPU (driver)") } else { "GPU" }, value, theme::WHITE, Some(load), 1.0);
            }
            // The share of the second it was busy (an estimate,
            // [`crate::metrics::last_second`]).
            (_, Some((pct, ms))) => {
                let value = if all { format!("{pct:.0} %    {ms:.1} ms") } else { format!("{pct:.0} %") };
                p.meter("GPU", value, theme::WHITE, Some(pct as f32 / 100.0), 1.0);
            }
            (_, None) => nothing(p, "GPU"),
        }
    }
    if r.show & SHOW_CPU != 0 {
        match r.cpu {
            Some((own, pc, _)) => {
                let value = if all { said("perf.cpu_detail", &[&format_args!("{own:.0}"), &format_args!("{pc:.0}")]) } else { format!("{pc:.0} %") };
                p.meter("CPU", value, warn_from(pc, 90.0), Some(pc / 100.0), 0.9);
            }
            None => nothing(p, "CPU"),
        }
    }
    if r.show & SHOW_MEMORY == 0 {
        return;
    }
    match r.vram {
        Some((used, budget)) => {
            let share = used as f32 / budget.max(1) as f32;
            let value = said("perf.vram_detail", &[&format_args!("{:.1}", gb(used)), &format_args!("{:.1}", gb(budget)), &format_args!("{:.0}", share * 100.0)]);
            p.meter("VRAM", value, budget_colour(share), Some(share), BUDGET_LINE);
        }
        None => nothing(p, "VRAM"),
    }
    if all {
        match r.ram {
            0 => nothing(p, "RAM"),
            ram => {
                let share = Some(pc_ram()).filter(|&pc| pc != 0).map(|pc| ram as f32 / pc as f32);
                p.meter("RAM", format!("{:.1} GB", gb(ram)), theme::WHITE, share, 1.0);
            }
        }
    }
}

/// The PC's memory, which the RAM's bar is a share of; 0: not known.
fn pc_ram() -> u64 {
    static RAM: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *RAM.get_or_init(|| crate::hardware::now().ram)
}

/// Frame generation's figures under the name of what generates, in the
/// accent: these are not the title's own frames.
fn generated(p: &mut Pen, r: &Readout) {
    if r.presented != Presented::Off {
        p.heading(generator(r), theme::ACCENT);
        cells(p, generation(r.presented));
        p.y -= 8.0;
    }
}

// ---- Developer ----------------------------------------------------------------

/// What the four figures above leave out of the last minute, what they were
/// counted over and what is not in them.
fn minute(p: &mut Pen, r: &Readout) {
    p.heading(&tr("menu.group.rate", "Frame rate").to_uppercase(), theme::TEXT);
    let stats = r.stats.as_ref();
    let low = stats.and_then(|s| s.low01_fps).map_or_else(|| "-".to_owned(), |v| format!("{v:.0}"));
    let (frozen, frozen_colour) = freezes(r);
    p.pair([(tr("perf.low01", "0.1% low"), low, theme::WHITE), (tr("perf.freezes", "Freezes \u{2265}500 ms"), frozen, frozen_colour)]);
    let [h50, h100] = hitches(r).map(|(text, colour)| (if text == "-" { text } else { format!("{text}/min") }, colour));
    p.pair([(tr("perf.hitches_50", "Hitches \u{2265}50 ms"), h50.0, h50.1), (tr("perf.hitches_100", "Hitches \u{2265}100 ms"), h100.0, h100.1)]);
    let window = match stats {
        Some(s) => {
            let counted = match r.minute_s < 55.0 {
                true => said("perf.window_short", &[&format_args!("{:.0}", r.minute_s), &s.frames]),
                false => said("perf.window", &[&s.frames]),
            };
            let left_out = said("perf.left_out_s", &[&format_args!("{:.0}", r.left_out_s)]);
            format!("{counted}  \u{00B7}  {left_out}")
        }
        None if r.minute_s > 0.0 => tr("perf.window_no_play", "Nothing counted yet: loading or in a menu.").to_owned(),
        None => tr("perf.window_none", "Waiting for the game's first frames.").to_owned(),
    };
    p.y += 3.0;
    p.s.text_max(p.x, p.y + 9.0, window, PRINT, Weight::Regular, theme::DIM, p.w);
    p.y += 19.0;
    // What the figures leave out, always said: they are of play alone.
    p.note(tr("perf.play_rule", "Not counted: menus (<20 draws), their 500 ms+ loads, 2 s after."), theme::DIM, 2);
}

/// The card: its sensors beside its name, the stages of a frame as its driver
/// times them or why it does not, and the busiest thread that feeds it.
fn card(p: &mut Pen, r: &Readout) {
    let sensors = r.show & SHOW_SENSORS != 0 && r.nvidia;
    let (gpu, cpu) = (r.show & SHOW_GPU != 0, r.show & SHOW_CPU != 0);
    if !(sensors || gpu || cpu) {
        return;
    }
    let y = p.heading(&tr("perf.sensors", "Card").to_uppercase(), theme::TEXT);
    if sensors {
        readings(p, r, y);
    }
    if gpu {
        stages(p, r);
    }
    if cpu {
        match r.cpu.and_then(|c| c.2) {
            Some(b) => p.row(tr("perf.busiest", "Busiest thread"), format!("{b:.0} %"), warn_from(b, 90.0)),
            None => p.row(tr("perf.busiest", "Busiest thread"), no_data(), theme::DIM),
        }
    }
    // It comes and goes: last, so that nothing moves with it.
    if let Some(held) = r.sensors.filter(|_| sensors).map(|s| s.held).filter(|held| held.heat || held.power) {
        let why = if held.heat { tr("perf.held.heat", "its temperature") } else { tr("perf.held.power", "its power limit") };
        p.row(tr("perf.held", "Clocks held back by"), why, if held.heat { theme::WARN } else { theme::WHITE });
    }
}

/// The card's own sensors, only what its driver gives, each in its place at
/// the right of the line `y`.
fn readings(p: &mut Pen, r: &Readout, y: f32) {
    let read = r.sensors.map(|s| {
        let power = match (s.power_w, s.power_limit_w) {
            (Some(w), Some(most)) => Some(format!("{w:.0} / {most:.0} W")),
            (Some(w), None) => Some(format!("{w:.0} W")),
            _ => None,
        };
        [s.temperature_c.map(|c| format!("{c} \u{00B0}C")), power, s.core_mhz.map(|mhz| format!("{mhz} MHz"))]
    });
    let hot = r.sensors.is_some_and(|s| s.held.heat);
    match read.filter(|read| read.iter().any(Option::is_some)) {
        Some(read) => {
            for (text, from_right) in read.into_iter().zip([212.0, 98.0, 0.0]) {
                if let Some(text) = text {
                    let colour = if hot { theme::WARN } else { theme::WHITE };
                    p.s.text(p.right() - from_right, y, text, ROW, Weight::Semibold, colour, Align::Right);
                }
            }
        }
        None => p.s.text(p.right(), y, no_data(), ROW, Weight::Semibold, theme::DIM, Align::Right),
    }
}

/// The title's simulation, the submission and the present in the driver's
/// times of the last second's frames (Reflex's reports), a dash for what the
/// reports do not have; without them why there are none.
fn stages(p: &mut Pen, r: &Readout) {
    match r.driver {
        // Side by side, each under its name, as the figures of the minute: in one line the longest do not fit.
        Driver::Times(t) => {
            /// From a hairline to the stage after it.
            const AFTER: f32 = 10.0;
            let stages = [(tr("perf.simulation", "Simulation"), t.simulation), (tr("perf.submit", "Submit"), t.submit), (tr("perf.present", "Present"), t.present)];
            let cell = (p.w + AFTER) / 3.0;
            for (i, (name, spread)) in stages.into_iter().enumerate() {
                let x = p.x + cell * i as f32;
                if i > 0 {
                    p.s.divider(x - AFTER, p.y + 5.0, 34.0);
                }
                let (value, colour) = spread.map_or_else(|| ("\u{2014}".to_owned(), theme::DIM), |s| (format!("{:.1} ms", s.p50_ms()), theme::WHITE));
                p.s.text_max(x, p.y + 12.0, name, PRINT, Weight::Regular, theme::TEXT, cell - AFTER - 3.0);
                p.s.text(x, p.y + 31.0, value, ROW, Weight::Semibold, colour, Align::Left);
            }
            p.y += 46.0;
        }
        Driver::Missing(key) => {
            let why = suspect_core::i18n::own::lookup(key).unwrap_or(key);
            p.note(&format!("{} \u{2014}  {why}", tr("perf.driver_times", "Driver times:")), theme::DIM, 3);
        }
        // Not read (a test), not of this card, or gone stale between the two
        // reads: nothing to say.
        Driver::Unasked => {}
    }
}

/// The picture: its sizes, what runs and what was asked for and does not, the
/// title's own options, and what nobody asked for in one note.
fn picture(p: &mut Pen, r: &Readout) {
    let modes = r.show & SHOW_MODES != 0 && !(r.techs.is_empty() && r.modes.is_empty());
    if r.sizes.is_none() && !modes {
        return;
    }
    p.heading(&tr("menu.cat.image", "Image").to_uppercase(), theme::TEXT);
    if let Some([rw, rh, ow, oh]) = r.sizes {
        p.row(tr("perf.render", "Render"), format!("{rw}x{rh}  \u{2192}  {ow}x{oh}"), theme::WHITE);
    }
    if !modes {
        return;
    }
    let off = techs(p, &r.techs);
    for mode in &r.modes {
        let (name, value) = mode.split_once(": ").unwrap_or((mode, ""));
        p.row(name, value, theme::WHITE);
    }
    if !off.is_empty() {
        p.y += 3.0;
        p.note(&said("running.off", &[&off.join(", ")]), theme::DIM, 3);
    }
}

/// What runs: a line for each technology that runs (in the accent; what it
/// has to say in a sentence is under it, in a warning's colour: nothing else
/// warns there) or was asked for and does not (a warning's colour, with why
/// under it in the second text's). Returns those nobody asked for.
fn techs(p: &mut Pen, techs: &[(crate::running::Which, crate::running::State)]) -> Vec<&'static str> {
    use crate::running::State;
    let mut off = Vec::new();
    for (which, state) in techs {
        match state {
            State::On(words) if crate::running::is_a_sentence(words) => {
                p.row(which.name(), tr("menu.choice.on", "On"), theme::ACCENT);
                p.note(words, theme::WARN, 4);
            }
            State::On(words) => p.row(which.name(), words.as_str(), theme::ACCENT),
            State::Held(why) => {
                p.row(which.name(), tr("perf.not_running", "Not running"), theme::WARN);
                p.note(why, theme::TEXT, 4);
            }
            State::Off => off.push(which.name()),
        }
    }
    off
}

/// The card's memory: what holds it, its last two minutes, and what the layer
/// does to stay within the budget.
fn memory(p: &mut Pen, r: &Readout) {
    let Some(i) = r.inside.as_ref().filter(|_| r.show & SHOW_MEMORY != 0) else { return };
    p.heading(&tr("menu.group.memory", "Memory").to_uppercase(), theme::TEXT);
    if let Some((used, budget)) = r.vram {
        if !i.pools.is_empty() {
            pools_bar(p, i, used, budget);
            legend(p, i);
        }
        history(p, &r.history);
    }
    if let Some(target) = i.target {
        p.row(tr("perf.target", "The layer's VRAM target"), size(target), theme::WHITE);
    }
    let zone = if i.zone.1 { i.zone.0.to_owned() } else { said("perf.zone_told", &[&i.zone.0]) };
    p.row(tr("perf.zone", "Memory zone"), zone, theme::WHITE);
    if let Some((used, budget)) = i.streaming {
        p.row(tr("perf.streaming", "Texture streaming"), format!("{} / {}", size(used), size(budget)), theme::WHITE);
    }
    p.row(
        tr("perf.thinned", "Far textures thinned"),
        if i.thinned == 0 { tr("perf.thinned_no", "no").to_owned() } else { said("perf.thinned_level", &[&i.thinned]) },
        if i.thinned == 0 { theme::WHITE } else { theme::WARN },
    );
    if let Some((used, budget)) = r.shared {
        let colour = if used > budget { theme::ERROR } else { theme::WHITE };
        p.row(tr("perf.shared", "PC memory lent to the card"), format!("{} / {}", size(used), size(budget)), colour);
    }
}

/// The bar by pools over its track: a hair apart, so that neighbours never
/// run together. The light stroke is the budget.
fn pools_bar(p: &mut Pen, inside: &Inside, used: u64, budget: u64) {
    const HIGH: f32 = 10.0;
    let (y, scale) = (p.y + 4.0, budget.max(used).max(1) as f32);
    p.s.rect(area(p.x, y, p.w, HIGH), 3.0, theme::TRACK);
    let mut x = p.x;
    for &(_, bytes, c) in &inside.pools {
        let w = (bytes as f32 / scale * p.w).min(p.right() - x);
        if w >= 2.0 {
            p.s.rect(area(x, y, w - 1.5, HIGH), 3.0, c);
            x += w;
        }
    }
    let mark = p.x + (budget as f32 / scale).min(1.0) * p.w - 2.0;
    p.s.rect(area(mark, y - 3.0, 2.0, HIGH + 6.0), 1.0, theme::TEXT);
    p.y = y + HIGH + 8.0;
}

fn legend(p: &mut Pen, inside: &Inside) {
    const PITCH: f32 = 20.0;
    /// A pool's size at its longest, at any scale.
    const SIZE: f32 = 62.0;
    let half = (p.w - 12.0) / 2.0;
    for (i, &(name, bytes, c)) in inside.pools.iter().enumerate() {
        let x = p.x + (i % 2) as f32 * (half + 12.0);
        let row = p.y + 11.0 + PITCH * (i / 2) as f32;
        p.s.rect(area(x, row - 4.0, 8.0, 8.0), 2.0, c);
        p.s.text_max(x + 14.0, row, name, 13.0, Weight::Regular, theme::TEXT, half - 14.0 - SIZE);
        p.s.text(x + half, row, size(bytes), 13.0, Weight::Semibold, theme::TEXT, Align::Right);
    }
    p.y += PITCH * inside.pools.len().div_ceil(2) as f32 + 8.0;
}

/// The memory of the last two minutes, 50 to 100% of the budget, in a well
/// as the graph's; a second with no figure is a gap.
fn history(p: &mut Pen, shares: &[Option<f32>]) {
    const HIGH: f32 = 36.0;
    const IN: f32 = 6.0;
    p.s.rect(area(p.x, p.y, p.w, HIGH), 6.0, theme::EDGE);
    let (left, right) = (p.x + IN, p.right() - IN);
    let base = p.y + HIGH - IN;
    let height = |share: f32| base - ((share - 0.5) / 0.5).clamp(0.0, 1.0) * (HIGH - 2.0 * IN);
    dashes(&mut p.s, left, right, height(0.9), 4.0);
    p.s.text(p.x, p.y + HIGH + 12.0, tr("perf.history", "2 min, line at 90%"), 13.0, Weight::Regular, theme::DIM, Align::Left);
    let step = (right - left) / (HISTORY - 1) as f32;
    let mut piece: Vec<[f32; 2]> = Vec::new();
    for (i, share) in shares.iter().enumerate() {
        match share {
            Some(v) => piece.push([right - step * (shares.len() - 1 - i) as f32, height(*v)]),
            None => {
                if piece.len() > 1 {
                    p.s.line(std::mem::take(&mut piece), 1.6, theme::ACCENT);
                }
                piece.clear();
            }
        }
    }
    if piece.len() > 1 {
        p.s.line(piece, 1.6, theme::ACCENT);
    }
    p.y += HIGH + 24.0;
}

/// What holds the rate back and what the layer does inside.
fn engine(p: &mut Pen, r: &Readout) {
    let Some(i) = &r.inside else { return };
    p.heading(&tr("bench.value.engine", "Engine").to_uppercase(), theme::TEXT);
    if let Some((limit, sure)) = r.limit.filter(|_| r.show & (SHOW_GPU | SHOW_CPU) != 0) {
        let what = match limit {
            Limit::Card => tr("perf.limit.card", "the graphics card"),
            Limit::Thread => tr("perf.limit.thread", "one processor thread"),
            Limit::Capped => tr("perf.limit.capped", "the frame rate limit"),
            Limit::Unclear => tr("perf.limit.unclear", "not clear"),
        };
        let text = match (limit, sure) {
            (Limit::Unclear, _) => what.to_owned(),
            (_, true) => said("perf.limit.probably", &[&what]),
            (_, false) => said("perf.limit.maybe", &[&what]),
        };
        p.row(tr("perf.limit", "Held back by (estimate)"), text, theme::WHITE);
    }
    let of_second = |said: fn(&crate::metrics::Second) -> String| match &r.second {
        Some(s) => (said(s), theme::WHITE),
        None => (no_data().to_owned(), theme::DIM),
    };
    let (prepare, colour) = of_second(|s| format!("{:.1} / {:.1} ms", s.prepare_ms, s.wait_ms));
    p.row(tr("perf.prepare", "Preparing a frame, waiting for the card"), prepare, colour);
    let (copied, colour) = of_second(|s| format!("{:.1} MB / {:.0}", s.copied_mb, s.draws));
    p.row(tr("perf.copied", "Copied, draws a frame"), copied, colour);
    let [ready, making, queued] = i.pipelines;
    p.row(tr("perf.pipelines", "Pipelines ready"), ready.to_string(), theme::WHITE);
    p.row(
        tr("perf.compiling", "Compiling now, queued"),
        format!("{making} / {queued}"),
        if making + queued > 0 { theme::WARN } else { theme::WHITE },
    );
    if let Some((all, waited)) = i.in_play {
        p.row(tr("perf.in_play", "Made in play, waited for"), format!("{all} / {waited}"), if waited > 0 { theme::WARN } else { theme::WHITE });
    }
    for (label, value, colour) in &i.warp {
        p.row(label, value.as_str(), *colour);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::scene::{Area, raster, snapshot};
    use super::super::SHOW_ALL;
    use super::super::readout::tests::simulated;
    use super::*;

    #[test]
    fn vi_compact_uses_one_measured_rate() {
        let mut r = simulated(Mode::Compact);
        assert_eq!(live(&r).texts().trim(), "81 FPS");
        r.presented = Presented::Off;
        assert_eq!(live(&r).texts().trim(), "41 FPS");
        r.presented = Presented::Waiting;
        assert_eq!(live(&r).texts().trim(), "-- FPS");
    }

    const MODES: [Mode; 3] = [Mode::Compact, Mode::Advanced, Mode::Developer];
    /// What stands for the game behind a panel, as [`snapshot`] has it.
    const GAME: Rgb = [58, 66, 74];

    fn written(name: &str, scene: &Scene, scale: f32) {
        if let Ok(dir) = std::env::var("SUSPECT_UI_SNAPSHOT") {
            let path = std::path::Path::new(&dir).join(format!("f9-{name}-{}.png", suspect_core::i18n::language()));
            std::fs::write(path, snapshot(scene, scale)).unwrap();
        }
    }

    /// `scene` at its usual scale as the game shows it, its glass letting through what `opacity` percent leaves of a
    /// made-up picture: bright at the left and dark at the right, with bands across both, where it is hardest to read.
    fn written_over_a_game(name: &str, scene: &Scene, opacity: u32) {
        let Ok(dir) = std::env::var("SUSPECT_UI_SNAPSHOT") else { return };
        const AROUND: usize = 16;
        let picture = raster(scene, USUAL, Some(opacity));
        let (w, h) = (picture.width as usize, picture.height as usize);
        let panel = picture.straight();
        let (wide, high) = (w + 2 * AROUND, h + 2 * AROUND);
        let mut rgb = Vec::with_capacity(wide * high * 3);
        for y in 0..high {
            for x in 0..wide {
                let band = if (x + 2 * y) / 23 % 3 == 0 { 0.82 } else { 1.0 };
                let game = if x * 2 < wide { [226.0, 236.0, 246.0] } else { [34.0, 44.0, 38.0] }.map(|c: f32| c * band);
                let over = (x >= AROUND && y >= AROUND && x < AROUND + w && y < AROUND + h).then(|| panel[(y - AROUND) * w + x - AROUND]);
                let [r, g, b, a] = over.unwrap_or([0; 4]);
                let cover = f32::from(a) / 255.0;
                rgb.extend([r, g, b].iter().zip(game).map(|(&c, under)| (under + (f32::from(c) - under) * cover).round() as u8));
            }
        }
        let shot = super::super::super::compare::Shot { width: wide as u32, height: high as u32, rgb };
        let path = std::path::Path::new(&dir).join(format!("f9-{name}-over-a-game-{opacity}-{}.png", suspect_core::i18n::language()));
        std::fs::write(path, crate::capture::photo::png(&shot)).unwrap();
    }

    /// `item` moved `dx`, `dy` logical units.
    fn moved(item: &Item, dx: f32, dy: f32) -> Item {
        let shift = |a: Area| area(a.x + dx, a.y + dy, a.w, a.h);
        let mut item = item.clone();
        match &mut item {
            Item::Rect { area, .. } | Item::Border { area, .. } | Item::Logo { area, .. } | Item::Stack { area, .. } => *area = shift(*area),
            Item::Text { x, y, .. } | Item::Paragraph { x, y, .. } | Item::Flow { x, y, .. } | Item::Glow { x, y, .. } => (*x, *y) = (*x + dx, *y + dy),
            Item::Line { points, .. } | Item::Shape { points, .. } => points.iter_mut().for_each(|p| *p = [p[0] + dx, p[1] + dy]),
        }
        item
    }

    /// The whole output of `width` x `height` pixels with `panel` in its
    /// corner, at the scale the engine draws it at there (96 DPI, F9 at
    /// 100 %, shrunk where it would not fit), over a plain ground for the
    /// game; `None` where it fits at no scale.
    fn on_screen(panel: &Scene, width: u32, height: u32) -> Option<(Scene, f32)> {
        use crate::overlay::suspect::{MONITOR_INSET, monitor_scale};
        let s = monitor_scale(panel, (width, height), 100, 96, height)?;
        let inset = MONITOR_INSET as f32;
        let mut out = Scene::new(width as f32 / s, height as f32 / s);
        out.rect(area(0.0, 0.0, out.width, out.height), 0.0, GAME);
        // The ground a panel starts from, round as its plate over the game.
        for &(plate, radius) in &panel.plates {
            out.rect(area(plate.x + inset, plate.y + inset, plate.w, plate.h), radius, theme::GROUND);
        }
        out.items.extend(panel.items.iter().map(|item| moved(item, inset, inset)));
        Some((out, s))
    }

    /// [`simulated`] with every figure as long as it gets and all that can be
    /// wrong at once, on a large card.
    fn widest(mode: Mode) -> Readout {
        use crate::running::State;
        let gb = |v: f64| (v * f64::from(1u32 << 30)) as u64;
        let long = |p50: u64| crate::drivertimes::Spread { p50_us: p50, p95_us: p50 + 9000 };
        let mut r = simulated(mode);
        r.rate = Some((240.0, 1400.0));
        r.presented = Presented::On(crate::metrics::Generation {
            seconds: 1.0,
            real_fps: 240.0,
            shown_fps: Some(960.0),
            generated_fps: Some(720.0),
            multiplier: Some(4.0),
        });
        r.generator = Some("XeSS FG 4x".to_owned());
        r.second = Some(crate::metrics::Second {
            fps: 240.0,
            ms: 120.8,
            prepare_ms: 120.8,
            wait_ms: 118.4,
            busy_pct: Some(100.0),
            copied_mb: 1288.0,
            draws: 12_000.0,
        });
        r.cpu = Some((100.0, 100.0, Some(100.0)));
        if let Driver::Times(t) = &mut r.driver {
            (t.card, t.card_load) = (long(120_800), 1.0);
            (t.simulation, t.submit, t.present) = (Some(long(108_800)), Some(long(108_800)), Some(long(108_800)));
        }
        r.limit = Some((Limit::Thread, true));
        // Every frame a hitch of 50 ms, 1100 a minute, with freezes among them.
        let times: Vec<f32> = std::iter::repeat_n(50.0, 1100).chain(std::iter::repeat_n(600.0, 9)).collect();
        r.stats = crate::metrics::Stats::of(&times);
        (r.minute_s, r.left_out_s) = (48.0, 48.0);
        (r.ram, r.vram, r.shared) = (gb(48.8), Some((gb(23.8), gb(22.8))), Some((gb(28.8), gb(63.8))));
        if let Some(s) = &mut r.sensors {
            (s.temperature_c, s.power_w, s.power_limit_w, s.core_mhz) = (Some(100), Some(588.0), Some(600.0), Some(2880));
            s.held.heat = true;
        }
        r.sizes = Some([2560, 1440, 3840, 2160]);
        // As `suspect-hle` says it of a 7.1 output with a spatial format of Windows on, in the longer language.
        r.modes[2] = "Sonido: 12 canales, sonido espacial de Windows (7.1)".to_owned();
        for (i, why) in [(0, "running.why.fg_needs_rtx40"), (1, "running.why.rr_missing"), (3, "running.why.reflex_missing")] {
            if let Some(tech) = r.techs.get_mut(i) {
                tech.1 = State::Held(suspect_core::i18n::own::text(why).to_owned());
            }
        }
        if let Some((_, state)) = r.techs.iter_mut().find(|(which, _)| *which == crate::running::Which::NeuralRendering) {
            *state = State::On(suspect_core::i18n::own::text("running.nr_look_memory").to_owned());
        }
        if let Some(i) = &mut r.inside {
            (i.target, i.streaming, i.thinned) = (Some(gb(18.8)), Some((gb(18.8), gb(18.8))), 3);
            i.zone = (tr("vram.critical", "stability first"), false);
            (i.pipelines, i.in_play) = ([188_821, 88, 8841], Some((8862, 884)));
        }
        r.alerts = vec![Kind::Budget(100), Kind::Heat, Kind::NoUpscaler("DLSS"), Kind::Shaders(8841)];
        r
    }

    /// The panels with made-up figures; with `SUSPECT_UI_SNAPSHOT` (a folder)
    /// also written there, alone and on a whole 720p and 1080p output. They
    /// fit a 1080p screen at the usual size, and are never wider than a 720p
    /// one.
    #[test]
    fn snapshots_of_the_monitor_fit_the_screen() {
        // The language is the whole process's, and the other tests read English: a process of its own.
        if let Ok(language) = std::env::var("SUSPECT_UI_SNAPSHOT_LANGUAGE") {
            if crate::overlay::ingame::tests::run_in_child_of("overlay::suspect::perf::panel::tests", "snapshots_of_the_monitor_fit_the_screen") {
                return;
            }
            suspect_core::i18n::set_language(Some(&language));
        }
        let outputs = |name: &str, scene: &Scene| {
            written(name, scene, 1.0);
            for (width, height, label) in [(1280, 720, "720p"), (1920, 1080, "1080p")] {
                let (whole, s) = on_screen(scene, width, height).unwrap_or_else(|| panic!("{name}: no room at {label}"));
                written(&format!("{name}-{label}"), &whole, s);
            }
        };
        let fits = |name: &str, scene: &Scene| {
            assert!(scene.height * 0.75 + 24.0 <= 1080.0 && scene.width * 0.75 + 24.0 <= 1280.0, "{name}: {} x {}", scene.width, scene.height);
        };
        for mode in MODES {
            for (name, r) in [(format!("{mode:?}"), simulated(mode)), (format!("{mode:?}-widest"), widest(mode))] {
                let (name, scene) = (name.to_lowercase(), draw(&r));
                fits(&name, &scene);
                outputs(&name, &scene);
            }
            let mut plain = simulated(mode);
            (plain.presented, plain.generator, plain.alerts) = (Presented::Off, None, Vec::new());
            outputs(&format!("{mode:?}-no-generation").to_lowercase(), &draw(&plain));
            // As the player has it at first, and at the least the menu lets it be.
            for opacity in [85, 50] {
                written_over_a_game(&format!("{mode:?}").to_lowercase(), &draw(&simulated(mode)), opacity);
            }
        }
        // The widest the minute's figures get: every frame of 100 ms or more
        // with freezes among them; every frame a freeze, and the slowest P99.
        let mut slow = simulated(Mode::Developer);
        for (name, parts) in [
            ("developer-hitches-all-100", &[(100.0, 560), (600.0, 10)][..]),
            ("developer-freezes-widest", &[(510.0, 118), (499.9, 2)][..]),
        ] {
            let times: Vec<f32> = parts.iter().flat_map(|&(ms, n)| std::iter::repeat_n(ms, n)).collect();
            slow.stats = crate::metrics::Stats::of(&times);
            let scene = draw(&slow);
            fits(name, &scene);
            outputs(name, &scene);
        }
        for mode in MODES {
            let name = |what: &str| format!("{mode:?}-{what}").to_lowercase();
            let empty = Readout { mode, show: SHOW_ALL, nvidia: true, ..Readout::default() };
            written(&name("no-data"), &draw(&empty), 1.0);
            written(&name("other-card"), &draw(&other_card(mode)), 1.0);
        }
        let mut no_times = simulated(Mode::Developer);
        no_times.driver = Driver::Missing("monitor.driver_times_need_reflex");
        outputs("developer-no-driver-times", &draw(&no_times));
        // The player chose DLSS and its files are not there.
        let mut missing = simulated(Mode::Developer);
        missing.sizes = None;
        let words = |key| suspect_core::i18n::own::text(key).replace("{0}", "DLSS");
        missing.techs[0].1 = crate::running::State::Held(words("perf.mode_missing"));
        missing.alerts = vec![Kind::NoUpscaler("DLSS")];
        written("developer-no-upscaler", &draw(&missing), 1.0);
    }

    /// What DLSS 5 says while it keeps an earlier look is longer than its row, which would show the first words alone.
    #[test]
    fn what_a_technology_says_in_a_sentence_is_read_whole_under_its_row() {
        use crate::running::{State, Which};
        for key in ["running.nr_look_restart", "running.nr_look_memory"] {
            let says = suspect_core::i18n::own::text(key);
            assert!(says != key && !crate::running::is_a_sentence("DLSS Quality  \u{00B7}  preset K"), "{key}");
            let mut r = simulated(Mode::Developer);
            r.techs = vec![(Which::NeuralRendering, State::On(says.to_owned()))];
            let scene = draw(&r);
            let on = format!("{}\n{}\n{says}", Which::NeuralRendering.name(), tr("menu.choice.on", "On"));
            assert!(scene.texts().contains(&on), "{}", scene.texts());
            let whole = scene.items.iter().any(|item| match item {
                Item::Paragraph { text, lines: given, width, size, .. } if text == says => *given >= lines(says, *size, Weight::Regular, *width, 9),
                _ => false,
            });
            assert!(whole, "{key}: cut");
        }
    }

    /// [`simulated`] on a card of another maker, whose driver gives neither
    /// sensors nor frame reports.
    fn other_card(mode: Mode) -> Readout {
        use crate::running::Which::*;
        let mut r = simulated(mode);
        (r.nvidia, r.sensors, r.driver) = (false, None, Driver::Unasked);
        r.techs.retain(|(which, _)| !matches!(which, RayReconstruction | Reflex | NeuralRendering));
        r
    }

    /// On another maker's card the lines only NVIDIA's have are left out, not
    /// filled with "no data".
    #[test]
    fn another_makers_card_has_no_nvidia_lines() {
        for mode in MODES {
            let text = draw(&other_card(mode)).texts();
            for w in ["GPU", "CPU", "VRAM", "93 %"] {
                assert!(text.contains(w), "{mode:?}: {w}: {text}");
            }
            for w in ["\u{00B0}C", "MHz", " W\n", "Clocks held", "Driver times", "GPU (driver)", "Reflex\n", "Ray Reconstruction", "no data"] {
                assert!(!text.contains(w), "{mode:?}: {w}: {text}");
            }
        }
    }

    /// The card's load is not known where neither the fences nor the driver
    /// give it: said so, never as zero, and without an empty bar.
    #[test]
    fn an_unknown_card_load_is_no_data() {
        for mode in MODES {
            let mut r = other_card(mode);
            let known = bars(&draw(&r));
            r.second = r.second.map(|s| crate::metrics::Second { busy_pct: None, ..s });
            let scene = draw(&r);
            let text = scene.texts();
            // The compact size has no room for the words.
            let none = if matches!(mode, Mode::Compact) { "GPU\n\u{2014}" } else { "GPU\nno data" };
            assert!(text.contains(none) && !text.contains("GPU\n0 %"), "{mode:?}: {text}");
            assert_eq!(known - bars(&scene), if mode == Mode::Compact { 0 } else { 1 }, "{mode:?}");
        }
    }

    /// Whether `item` is the track of a bar.
    fn is_track(item: &Item) -> bool {
        matches!(item, Item::Rect { area, fill, .. } if area.h == BAR && *fill == Fill::solid(theme::TRACK))
    }

    /// The bars of `scene`, by their tracks.
    fn bars(scene: &Scene) -> usize {
        scene.items.iter().filter(|i| is_track(i)).count()
    }

    /// The hairlines that part two groups of the strip.
    fn dividers(scene: &Scene) -> Vec<Area> {
        scene.items.iter().filter_map(|i| if let Item::Rect { area, .. } = i { Some(*area) } else { None }).filter(|a| a.w == 0.0).collect()
    }

    /// What a panel holds, after its glass's edge ([`glass`]).
    fn held(scene: &Scene) -> &[Item] {
        let edge = scene.items.iter().position(|i| matches!(i, Item::Border { .. })).expect("the glass");
        &scene.items[edge + 1..]
    }

    /// One strip whatever it shows. Generated frames are one more group at its
    /// end that moves nothing, and a warning a short line under it.
    #[test]
    fn compact_is_one_strip_and_generated_frames_only_make_it_longer() {
        let mut r = simulated(Mode::Compact);
        let alerts = std::mem::take(&mut r.alerts);
        let longer = draw(&r);
        r.presented = Presented::Off;
        let plain = draw(&r);
        assert_eq!((longer.height, plain.height), (STRIP, STRIP));
        // Each on its own plate, as long as it is.
        assert!(longer.width > plain.width && held(&longer).starts_with(held(&plain)), "{} {}", longer.width, plain.width);
        r.alerts = alerts;
        let warned = draw(&r);
        assert!(warned.height == STRIP + 8.0 + 2.0 * LINE && warned.width == plain.width && held(&warned).starts_with(held(&plain)));
        for alert in &r.alerts {
            let (what, to_do) = alert.text();
            let text = warned.texts();
            assert!(text.contains(&what) && !text.contains(to_do), "what it is, without the help: {text}");
        }
        // With nothing but the rate the lines are longer than the strip: the plate is as wide as they need.
        r.show = 0;
        let short = draw(&r);
        assert_eq!((short.width, &short.plates[..]), (LINES_WIDE, &[(area(0.0, 0.0, LINES_WIDE, short.height), STRIP / 2.0)][..]));
        r.alerts.clear();
        assert!(draw(&r).width < LINES_WIDE, "alone it is as short as its figures");
    }

    /// A hairline stands between each two groups of the strip whatever the
    /// player leaves out; the rate's two figures are one group.
    #[test]
    fn a_hairline_parts_each_two_groups_of_the_strip() {
        for show in 0..=SHOW_ALL {
            let mut r = simulated(Mode::Compact);
            (r.show, r.alerts) = (show, Vec::new());
            let figures = figures(&r);
            let parted = figures.iter().filter(|group| group.0).count();
            let left = 3 + [SHOW_GPU, SHOW_CPU, SHOW_MEMORY, SHOW_MEMORY].iter().filter(|&g| show & g != 0).count();
            assert_eq!((dividers(&draw(&r)).len() + 1, parted, figures.len()), (left - 1, left - 1, left), "{show:06b}");
        }
    }

    /// What makes the panels ours: each is one plate of the look's glass with
    /// its edge and its round corners (the game is seen at the four), and
    /// the brand's S in its own white.
    #[test]
    fn every_panel_is_a_plate_of_glass_with_the_brands_s() {
        for mode in MODES {
            let mut r = simulated(mode);
            r.alerts.clear();
            let scene = draw(&r);
            let whole = area(0.0, 0.0, scene.width, scene.height);
            let radius = if mode == Mode::Compact { STRIP / 2.0 } else { RADIUS };
            assert_eq!(scene.plates, [(whole, radius)], "{mode:?}");
            assert!(scene.outline.is_empty() && scene.aside.is_empty() && scene.veil.is_none(), "{mode:?}");
            // The glass's edge all around it, with the light on its upper side; and nothing that is drawn over the
            // whole panel but that: a refresh would cost several times as much.
            let edges: Vec<_> = scene.items.iter().filter_map(|i| if let Item::Border { area, radius, lit, .. } = i { Some((*area, *radius, *lit)) } else { None }).collect();
            assert_eq!(edges, [(whole, radius, true)], "{mode:?}");
            assert!(!scene.items.iter().any(|i| matches!(i, Item::Rect { area, .. } if *area == whole)), "{mode:?}: a ground of its own");
            let logos: Vec<Rgb> = scene.items.iter().filter_map(|i| if let Item::Logo { colour, .. } = i { Some(*colour) } else { None }).collect();
            assert_eq!(logos, [theme::MARK], "{mode:?}");
            let picture = raster(&scene, 1.0, Some(80));
            let (w, h) = (picture.width as usize, picture.height as usize);
            let pixels = picture.straight();
            let at = |x: usize, y: usize| pixels[y * w + x];
            for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                assert_eq!(at(x, y)[3], 0, "{mode:?}: the corner at {x}, {y}");
            }
            // The glass lets the game through as the player asks; what is written on it does not.
            assert_eq!(at(w / 2, h - 4)[3], 204, "{mode:?}");
            assert!(pixels.iter().any(|p| p[3] == 255), "{mode:?}");
        }
    }

    /// The compact view names the generator over the frames on the screen;
    /// the large figure stays the title's own rate, under the engine's name.
    #[test]
    fn compact_names_the_generator_and_keeps_the_titles_rate_the_large_one() {
        let r = simulated(Mode::Compact);
        let scene = draw(&r);
        let text = scene.texts();
        assert!(text.contains("DX12\n41\nFPS\n24.2\nms") && text.contains("DLSS-G 2x\n81\non screen\n\u{00D7}2.0"), "{text}");
        let large: Vec<&str> = scene
            .items
            .iter()
            .filter_map(|i| if let Item::Flow { parts, .. } = i { Some(parts) } else { None })
            .flatten()
            .filter_map(|p| match p {
                Part::Text { text, size, .. } if *size > VALUE => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(large, ["41"], "no other figure is as large");
        // The title's own rate is white; what the generator shows has the accent.
        assert_eq!((colour_of(&scene, "41"), colour_of(&scene, "81")), (Some(theme::WHITE), Some(theme::ACCENT)));
        // A frame of 100 ms or more has no decimal: it keeps to its place.
        let mut slow = r.clone();
        slow.rate = Some((0.7, 1400.0));
        assert!(draw(&slow).texts().contains("1\nFPS\n1400\nms"));
        slow.rate = Some((10.0, 99.96));
        assert!(draw(&slow).texts().contains("10\nFPS\n100\nms"));
        // Neither the minute's statistics nor the driver's times: they are in the larger sizes.
        for w in ["P99", "Hitches", "Freezes", "driver", "preset K"] {
            assert!(!text.contains(w), "{w}: {text}");
        }
    }

    /// How smooth the minute of play was: P99 with the four figures of every
    /// larger size, the hitches a minute and the freezes in the developer's.
    #[test]
    fn hitches_and_freezes_are_counted_and_never_guessed() {
        let r = simulated(Mode::Developer);
        let stats = r.stats.clone().unwrap();
        let text = draw(&r).texts();
        let p99 = format!("P99\n{:.1}\nms", stats.p99_ms);
        let h50 = format!("Hitches \u{2265}50 ms\n{}/min", per_minute(stats.per_minute(stats.hitches_50).unwrap()));
        assert!(text.contains(&p99) && draw(&simulated(Mode::Advanced)).texts().contains(&p99), "{p99}: {text}");
        assert!(text.contains(&h50), "{h50}: {text}");
        // The freeze of the simulated minute, in the warning's colour.
        assert_eq!(stats.freezes, 1);
        assert!(text.contains("Freezes \u{2265}500 ms\n1"), "{text}");
        assert_eq!(freezes(&r), ("1".to_owned(), theme::WARN));
        // With too few seconds to say, a dash: never a guess. A count of
        // freezes needs no minute: none is none.
        let mut short = simulated(Mode::Developer);
        short.stats = crate::metrics::Stats::of(&[16.0; 300]);
        let text = draw(&short).texts();
        assert!(text.contains("\u{2265}50 ms\n-\n") && text.contains("\u{2265}100 ms\n-\n") && text.contains("P99\n16.0"), "{text}");
        assert_eq!(freezes(&short), ("0".to_owned(), theme::WHITE));
        short.stats = None;
        assert_eq!(freezes(&short), ("-".to_owned(), theme::DIM));
        assert!(draw(&short).texts().contains("P99\n-\n"));
    }

    /// A catalog's text, read from its file (the process's language is one
    /// for every test).
    fn catalog_text(language: &str, key: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../locales/suspect/{language}.json"));
        let all = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let start = format!("\n    \"{key}\": \"");
        let from = all.find(&start).unwrap_or_else(|| panic!("{key} is not in {language}.json"));
        let rest = &all[from + start.len()..];
        rest[..rest.find('"').unwrap()].to_owned()
    }

    /// The freezes and the hitches are said in both languages, and so are the
    /// names of the developer's groups, some of them the menu's own.
    #[test]
    fn freezes_hitches_and_groups_have_their_words_in_english_and_spanish() {
        let cases = [
            ("perf.freezes", "Freezes \u{2265}500 ms", "Congelones \u{2265}500 ms"),
            ("perf.hitches_50", "Hitches \u{2265}50 ms", "Parones \u{2265}50 ms"),
            ("perf.hitches_100", "Hitches \u{2265}100 ms", "Parones \u{2265}100 ms"),
            ("menu.group.rate", "Frame rate", "Fotogramas"),
            ("perf.sensors", "Card", "Tarjeta"),
            ("menu.cat.image", "Image", "Imagen"),
            ("menu.group.memory", "Memory", "Memoria"),
            ("bench.value.engine", "Engine", "Motor"),
        ];
        for (key, english, spanish) in cases {
            assert_eq!((catalog_text("en", key), catalog_text("es", key)), (english.to_owned(), spanish.to_owned()), "{key}");
        }
        for (language, few) in [("en", "20 draws"), ("es", "20 dibujos")] {
            let rule = catalog_text(language, "perf.play_rule");
            assert!(rule.contains("500 ms") && rule.contains(few) && rule.contains("2 s"), "{language}: {rule}");
        }
    }

    #[test]
    fn should_count_a_minute_shortly() {
        assert_eq!([0.0, 0.4, 1.33, 9.96, 12.4, 999.4, 1200.0].map(per_minute), ["0", "0.4", "1.3", "10", "12", "999", "999+"]);
    }

    /// The driver's times where there are, and a dash with why where not
    /// (with the fences' estimate of the card's load in their place).
    #[test]
    fn should_give_the_drivers_times_or_say_why_not() {
        let text = draw(&simulated(Mode::Developer)).texts();
        for w in ["GPU (driver)\n93 %    21.8 ms   p95 24.9", "Simulation\n6.2 ms", "Submit\n9.4 ms", "Present\n0.4 ms"] {
            assert!(text.contains(w), "{w}: {text}");
        }
        for mode in [Mode::Compact, Mode::Advanced] {
            let text = draw(&simulated(mode)).texts();
            assert!(text.contains("GPU\n93 %\n") && !text.contains("driver") && !text.contains("Simulation"), "{mode:?}: the load alone: {text}");
        }
        for key in ["monitor.driver_times_off", "monitor.driver_times_refused", "monitor.driver_times_need_reflex", "monitor.driver_times_waiting"] {
            let mut r = simulated(Mode::Developer);
            r.driver = Driver::Missing(key);
            let text = draw(&r).texts();
            let why = suspect_core::i18n::own::lookup(key).unwrap_or_else(|| panic!("{key} is not in the catalog"));
            assert!(text.contains(&format!("Driver times: \u{2014}  {why}")), "{key}: {text}");
            assert!(text.contains("93 %    22.5 ms") && !text.contains("Simulation"), "the estimate stands in: {text}");
        }
        let mut r = simulated(Mode::Developer);
        r.driver = Driver::Times(crate::drivertimes::DriverTimes { simulation: None, ..Default::default() });
        let text = draw(&r).texts();
        assert!(text.contains("Simulation\n\u{2014}"), "a stage the reports lack is a dash: {text}");
    }

    /// The statistics say they are of play, and what they leave out.
    #[test]
    fn should_say_what_the_statistics_leave_out() {
        let text = draw(&simulated(Mode::Developer)).texts();
        let words = ["P99", "Hitches \u{2265}50 ms", "Hitches \u{2265}100 ms", "/min", "frames  \u{00B7}  6 s left out", "Freezes \u{2265}500 ms\n1"];
        for w in words.into_iter().chain(["500 ms", "20 draws", "2 s after"]) {
            assert!(text.contains(w), "{w}: {text}");
        }
        let mut r = simulated(Mode::Developer);
        (r.stats, r.left_out_s) = (None, r.minute_s);
        assert!(draw(&r).texts().contains("loading or in a menu"));
    }

    /// A figure's length moves nothing: every text but the changed ones stays,
    /// and so do the bars' tracks, the hairlines and the panel's own size.
    #[test]
    fn should_not_move_as_the_figures_change() {
        use super::super::super::scene::Item;
        let places = |r: &Readout| -> Vec<(i32, i32)> {
            let scene = draw(r);
            let mut all: Vec<_> = scene
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Text { x, y, .. } | Item::Flow { x, y, .. } | Item::Paragraph { x, y, .. } => Some((x.round() as i32, y.round() as i32)),
                    // The tracks and the hairlines; what a bar has reached and the pools' pieces are figures themselves.
                    Item::Rect { area, .. } if is_track(i) => Some((area.x.round() as i32, area.y.round() as i32)),
                    Item::Rect { area, radius: 0.0, .. } => Some((area.x.round() as i32, area.y.round() as i32)),
                    _ => None,
                })
                .collect();
            all.push((scene.width.round() as i32, scene.height.round() as i32));
            all.sort_unstable();
            all
        };
        for mode in MODES {
            let mut a = simulated(mode);
            // The bar by pools has a piece for each pool, as long as it is.
            if let Some(i) = &mut a.inside {
                i.pools.clear();
            }
            let mut b = a.clone();
            b.rate = Some((240.0, 4.2));
            b.cpu = Some((100.0, 100.0, Some(100.0)));
            b.vram = Some((1 << 30, 12 << 30));
            assert_eq!(places(&a), places(&b), "{mode:?}");
            let mut w = widest(mode);
            (w.graph, w.techs, w.alerts, w.sensors, w.inside) = (a.graph.clone(), a.techs.clone(), a.alerts.clone(), a.sensors, a.inside.clone());
            assert_eq!(places(&a), places(&w), "{mode:?}: with the longest figures");
        }
    }

    #[test]
    fn should_say_no_data_and_never_zero() {
        for mode in MODES {
            let scene = draw(&Readout { mode, show: SHOW_ALL, ..Readout::default() });
            let text = scene.texts();
            assert!(text.contains("no data"), "{text}");
            // The graph's own marks are no rates.
            let text = text.replace("30 FPS", "").replace("60 FPS", "");
            assert!(!text.contains("0 FPS") && !text.contains("0 \u{00B0}C") && !text.contains("0 %") && !format!("\n{text}\n").contains("\n0\n"), "{text}");
            assert_eq!(bars(&scene), 0, "{mode:?}: an empty bar would say zero");
        }
    }

    /// The title's frames and the generated ones apart, with what they make
    /// together, counted over one second; a dash, never a guess, where the
    /// generator does not say how many it shows.
    #[test]
    fn should_part_the_real_frames_from_the_generated() {
        for mode in [Mode::Advanced, Mode::Developer] {
            let scene = draw(&simulated(mode));
            let text = scene.texts();
            assert!(["DLSS-G\n2x\nReal\n41", "Generated\n40", "On screen\n81", "\u{00D7}2.0"].iter().all(|w| text.contains(w)), "{mode:?}: {text}");
            // The title's own in white, as its rate; what is generated and what that makes in the accent.
            let colours = ["41", "40", "81"].map(|figure| {
                scene.items.iter().rev().find_map(|i| match i {
                    Item::Flow { parts, .. } => match parts.first() {
                        Some(Part::Text { text, size, colour, .. }) if text == figure && *size == FIGURE => Some(*colour),
                        _ => None,
                    },
                    _ => None,
                })
            });
            assert_eq!(colours, [Some(theme::WHITE), Some(theme::ACCENT), Some(theme::ACCENT)], "{mode:?}");
        }
        // The compact view: the title's (its large figure) and those on the
        // screen (the generated are the difference).
        let text = draw(&simulated(Mode::Compact)).texts();
        assert!(["41\nFPS", "81\non screen", "\u{00D7}2.0"].iter().all(|w| text.contains(w)), "{text}");
        let uncounted = Presented::On(crate::metrics::Generation {
            seconds: 1.0,
            real_fps: 60.0,
            shown_fps: None,
            generated_fps: None,
            multiplier: None,
        });
        for (mode, dashes) in [(Mode::Advanced, 3), (Mode::Compact, 2)] {
            let mut r = simulated(mode);
            (r.presented, r.rate) = (uncounted, Some((60.0, 16.7)));
            let text = draw(&r).texts();
            assert!(text.contains("60") && text.matches('\u{2014}').count() == dashes && !text.contains('\u{00D7}'), "{mode:?}: {text}");
        }
        assert!(generation(Presented::Waiting).iter().all(|cell| cell.1 == "-"), "nothing counted yet is no zero");
    }

    /// What runs is said apart from what was asked for and does not run (with
    /// why), and what nobody asked for goes in one line.
    #[test]
    fn should_say_what_runs_and_why_the_rest_does_not() {
        let text = draw(&simulated(Mode::Developer)).texts();
        for w in [
            "DLSS Balanced  \u{00B7}  preset K",
            "Ray Reconstruction\nNot running\nWaiting for the scene",
            "Off: Reflex 2 Frame Warp, Neural Rendering (DLSS 5), HDR10",
            "Ray tracing preset\nFull",
            "Textures\nGame's own",
        ] {
            assert!(text.contains(w), "{w}: {text}");
        }
        for mode in [Mode::Compact, Mode::Advanced] {
            assert!(!draw(&simulated(mode)).texts().contains("preset K"), "{mode:?} has no room for them");
        }
    }

    /// The advanced view is short; all it does not say is in the developer's.
    #[test]
    fn the_developers_view_says_all_the_advanced_one_leaves_out() {
        let (advanced, developer) = (draw(&simulated(Mode::Advanced)).texts(), draw(&simulated(Mode::Developer)).texts());
        // Both are signed: the brand's name and the engine's.
        for w in ["VI\nDX12", "Average", "1% low", "P99", "Stutters", "GPU", "CPU", "VRAM", "30 FPS", "24.2 ms"] {
            assert!(advanced.contains(w) && developer.contains(w), "{w}: {advanced}\n\n{developer}");
        }
        for w in [
            // The version; the graph's, the bars'.
            VERSION, "60 FPS", "Longest 61.0 ms", "game 41 %   PC 55 %", "RAM\n9.2 GB",
            // The minute.
            "FRAME\nRATE", "0.1% low", "Hitches", "Freezes", "Last 60 s, ", "Not counted",
            // The card.
            "CARD", "71 \u{00B0}C", "204 / 220 W", "1890 MHz", "Simulation", "Busiest thread\n88 %",
            "Clocks held back by\nits power limit",
            // The picture.
            "IMAGE", "Render\n1114x626  \u{2192}  1920x1080", "Not running", "Off: ", "Textures",
            // The memory.
            "MEMORY", "streamed textures", "2 min, line at 90%", "The layer's VRAM target\n6.2 GB", "Memory zone\ngiving memory back",
            "Texture streaming\n1.9 GB / 2.4 GB", "Far textures thinned\nlevel 1", "PC memory lent to the card\n409 MB / 7.9 GB",
            // The engine.
            "ENGINE", "Held back by (estimate)\nperhaps the graphics card", "Preparing a frame, waiting for the card\n9.8 / 6.1 ms", "Copied, draws a frame\n12.0 MB / 6120", "Pipelines ready\n4821",
            "Compiling now, queued\n3 / 41", "Made in play, waited for\n62 / 4", "Reflex 2 Frame Warp\non", "Input age\n21.6 ms", "Picture turned by\n1.4\u{00B0}",
        ] {
            assert!(developer.contains(w) && !advanced.contains(w), "{w}: {advanced}\n\n{developer}");
        }
    }

    #[test]
    fn should_leave_out_the_groups_the_player_turned_off() {
        let cases: [(Mode, &[&str]); 3] = [
            (Mode::Compact, &["GPU", "CPU", "VRAM", "RAM\n"]),
            (Mode::Advanced, &["GPU", "CPU", "VRAM", "30 FPS"]),
            (Mode::Developer, &["GPU", "CPU", "VRAM", "RAM\n", "Held back", "CARD", "\u{00B0}C", "MEMORY", "DLSS Balanced", "Textures", "30 FPS", "60 FPS"]),
        ];
        for (mode, words) in cases {
            let mut r = simulated(mode);
            let text = draw(&r).texts();
            assert!(words.iter().all(|w| text.contains(w)), "{mode:?}: {text}");
            r.show = 0;
            r.alerts.clear();
            let text = draw(&r).texts();
            assert!(words.iter().all(|w| !text.contains(w)), "{mode:?}: {text}");
            assert!(text.contains("41\nFPS") && text.contains("24.2"), "the rate always stays: {text}");
        }
        // Each by itself.
        let without = |group: u32| {
            let mut r = simulated(Mode::Developer);
            (r.show, r.alerts) = (SHOW_ALL & !group, Vec::new());
            draw(&r).texts()
        };
        for (group, gone, stays) in [
            (SHOW_GPU, "GPU (driver)", "CPU"),
            (SHOW_CPU, "Busiest thread", "GPU (driver)"),
            (SHOW_MEMORY, "Texture streaming", "71 \u{00B0}C"),
            (SHOW_SENSORS, "71 \u{00B0}C", "Busiest thread"),
            (SHOW_GRAPH, "Longest", "24.2 ms"),
            (SHOW_MODES, "Not running", "Render"),
        ] {
            let text = without(group);
            assert!(!text.contains(gone) && text.contains(stays), "{group}: {text}");
        }
    }

    /// The colour of the text `words` in `scene`.
    fn colour_of(scene: &Scene, words: &str) -> Option<Rgb> {
        scene.items.iter().find_map(|i| match i {
            Item::Text { text, colour, .. } if text == words => Some(*colour),
            Item::Flow { parts, .. } => parts.iter().find_map(|p| match p {
                Part::Text { text, colour, .. } | Part::Unit { text, colour, .. } if text == words => Some(*colour),
                _ => None,
            }),
            _ => None,
        })
    }

    /// What a bar has reached past a warning's line takes its colour together
    /// with the figure: never before it, never after. Up to the line it stays
    /// in the accent.
    #[test]
    fn the_bar_and_the_figure_warn_together() {
        let mut r = other_card(Mode::Advanced);
        (r.alerts, r.presented, r.graph) = (Vec::new(), Presented::Off, Vec::new());
        r.show = SHOW_CPU | SHOW_MEMORY;
        // The pieces of the bars in `colour`, by how wide they are.
        let reached = |scene: &Scene, colour: Rgb| -> Vec<f32> {
            let piece = |i: &Item| match i {
                Item::Rect { area, fill, .. } if area.h == BAR && *fill == Fill::solid(colour) => Some(area.w),
                _ => None,
            };
            scene.items.iter().filter_map(piece).collect()
        };
        let wide = ADVANCED - 2.0 * PAD;
        for tenths in 800..=1000u64 {
            let pct = tenths as f32 / 10.0;
            (r.cpu, r.vram) = (Some((10.0, pct, None)), Some((1 << 30, 4 << 30)));
            let scene = draw(&r);
            let warned = colour_of(&scene, &format!("{pct:.0} %")) == Some(theme::WARN);
            assert_eq!((pct >= 90.0, pct >= 90.0), (warned, !reached(&scene, theme::WARN).is_empty()), "CPU at {pct} %");
            if warned {
                assert!(reached(&scene, theme::ACCENT).contains(&(wide * 0.9)), "CPU at {pct} %: the accent up to the line");
            }
            let used = tenths << 23;
            (r.cpu, r.vram) = (Some((10.0, 50.0, None)), Some((used, 1000 << 23)));
            let scene = draw(&r);
            let value = said("perf.vram_detail", &[&format_args!("{:.1}", gb(used)), &"7.8", &format_args!("{pct:.0}")]);
            let colour = colour_of(&scene, &value).unwrap_or_else(|| panic!("{value}: {}", scene.texts()));
            let expected = if pct >= 95.0 { theme::ERROR } else if pct >= 85.0 { theme::WARN } else { theme::WHITE };
            assert_eq!(colour, expected, "VRAM at {pct} %");
            for warning in [theme::WARN, theme::ERROR] {
                assert_eq!(!reached(&scene, warning).is_empty(), colour == warning, "VRAM at {pct} %");
            }
        }
    }

    /// A text as the raster lays it out at `s` pixels to a unit: its ink's
    /// left, top, right and bottom, and whether it is cut.
    struct Inked {
        words: String,
        ink: [f32; 4],
        cut: bool,
    }

    fn inked(scene: &Scene, s: f32) -> Vec<Inked> {
        let mask = |text: &str, size: f32, weight: Weight, spacing: f32| {
            font::rasterize_line(text, (size * s).round().max(8.0) as u32, weight, (spacing * s).round() as i32).expect("a system font")
        };
        // The ink of `m`, its left side at `left`, its middle at `y`, no wider than `most` (0: as it is).
        let ink = |m: &font::Mask, left: f32, y: f32, most: f32| {
            let top = (y * s - m.height as f32 / 2.0).round();
            let mut b = [f32::MAX, f32::MAX, 0.0f32, 0.0f32];
            for (i, _) in m.alpha.iter().enumerate().filter(|(_, a)| **a > 40) {
                let (x, y) = ((i as u32 % m.width) as f32, (i as u32 / m.width) as f32);
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1.0), b[3].max(y + 1.0)];
            }
            let right = if most > 0.0 { b[2].min(most) } else { b[2] };
            [left.round() + b[0], top + b[1], left.round() + right, top + b[3]]
        };
        let anchor = |x: f32, width: f32, align: Align| match align {
            Align::Left => x * s,
            Align::Center => x * s - width / 2.0,
            Align::Right => x * s - width,
        };
        // Words wrapped from `(x, y)` on, the first line's middle, over `width`.
        let wrapped = |all: &mut Vec<Inked>, [x, y, width, pitch]: [f32; 4], text: &str, size: f32, weight: Weight, lines: usize| {
            let mut wrapped = vec![String::new()];
            for word in text.split_whitespace() {
                let line = wrapped.last_mut().unwrap();
                if line.is_empty() {
                    *line = word.to_owned();
                } else if mask(&format!("{line} {word}"), size, weight, 0.0).width as f32 <= width * s {
                    *line = format!("{line} {word}");
                } else {
                    wrapped.push(word.to_owned());
                }
            }
            let cut = wrapped.len() > lines;
            for (i, line) in wrapped.into_iter().take(lines).enumerate() {
                let m = mask(&line, size, weight, 0.0);
                all.push(Inked { ink: ink(&m, x * s, y + pitch * i as f32, 0.0), words: line, cut });
            }
        };
        let mut all = Vec::new();
        for item in &scene.items {
            match item {
                Item::Text { x, y, text, size, weight, align, max, .. } => {
                    let (m, most) = (mask(text, *size, *weight, 0.0), max * s);
                    let cut = most > 0.0 && m.width as f32 > most;
                    let left = anchor(*x, if cut { most } else { m.width as f32 }, *align);
                    all.push(Inked { words: text.clone(), ink: ink(&m, left, *y, most), cut });
                }
                Item::Paragraph { x, y, width, pitch, lines, text, size, .. } => {
                    wrapped(&mut all, [*x, *y, *width, *pitch], text, *size, Weight::Regular, *lines);
                }
                Item::Stack { area, pitch, blocks } => {
                    let mut y = area.y + pitch / 2.0;
                    for block in blocks {
                        let Block::Words { text, size, weight, lines, .. } = block else { panic!("not on the monitor: {block:?}") };
                        let before = all.len();
                        wrapped(&mut all, [area.x, y, area.w, *pitch], text, *size, *weight, *lines);
                        y += pitch * (all.len() - before) as f32;
                    }
                    assert!(y - pitch / 2.0 <= area.y + area.h + 0.01, "past its room: {blocks:?}");
                }
                Item::Flow { x, y, align, gap, parts } => {
                    assert_eq!(*align, Align::Left, "the only flows of the monitor");
                    let mut at = x * s;
                    for part in parts {
                        let (text, y, m) = match part {
                            Part::Text { text, size, weight, spacing, .. } => (text, *y, mask(text, *size, *weight, *spacing)),
                            Part::Unit { text, size, beside, .. } => (text, y + (beside - size) * 0.35, mask(text, *size, Weight::Semibold, 0.0)),
                            Part::Gap(g) => {
                                at += (g + gap) * s;
                                continue;
                            }
                            other => panic!("not on the monitor: {other:?}"),
                        };
                        all.push(Inked { words: text.clone(), ink: ink(&m, at, y, 0.0), cut: false });
                        at += m.width as f32 + gap * s;
                    }
                }
                _ => {}
            }
        }
        all
    }

    /// In both languages, at every scale and with the longest figures: no text
    /// runs into another or over a hairline of the strip, and none leaves the
    /// panel's plate. At the usual scale and at the smallest none is cut either.
    #[test]
    #[cfg(windows)]
    fn no_text_runs_into_another_in_either_language() {
        // The language is the whole process's.
        if crate::overlay::ingame::tests::run_in_child_of("overlay::suspect::perf::panel::tests", "no_text_runs_into_another_in_either_language") {
            return;
        }
        let mut wrong = Vec::new();
        for language in ["en", "es"] {
            suspect_core::i18n::set_language(Some(language));
            for mode in MODES {
                let mut no_times = widest(mode);
                no_times.driver = Driver::Missing("monitor.driver_times_need_reflex");
                let empty = Readout { mode, show: SHOW_ALL, nvidia: true, ..Readout::default() };
                let waiting = Readout { presented: Presented::Waiting, ..simulated(mode) };
                for (name, r) in [("usual", simulated(mode)), ("widest", widest(mode)), ("no driver times", no_times), ("empty", empty), ("waiting", waiting)] {
                    let scene = draw(&r);
                    for s in [0.5, 0.5625, 0.625, 0.75, 0.875, 1.0, 1.125, 1.25, 1.5, 2.0] {
                        let place = format!("{language} {mode:?} {name} at {s}");
                        let texts = inked(&scene, s);
                        for (i, a) in texts.iter().enumerate() {
                            if a.cut && (s == 0.75 || s == 0.5) {
                                wrong.push(format!("{place}: cut: {:?}", a.words));
                            }
                            let [l, t, r, b] = a.ink;
                            // Inside the plate's round corners, and off its edge.
                            let (plate, radius) = scene.plates[0];
                            let (wide, high, round) = (plate.w * s, plate.h * s, radius * s);
                            let within = |x: f32, y: f32| {
                                let (dx, dy) = ((round - x.min(wide - x)).max(0.0), (round - y.min(high - y)).max(0.0));
                                x >= 2.0 && y >= 2.0 && x <= wide - 2.0 && y <= high - 2.0 && dx.hypot(dy) <= round - 2.0
                            };
                            if ![(l, t), (r, t), (l, b), (r, b)].iter().all(|&(x, y)| within(x, y)) {
                                wrong.push(format!("{place}: outside: {:?} {:?}", a.words, a.ink));
                            }
                            for o in &texts[i + 1..] {
                                if l < o.ink[2] && o.ink[0] < r && t < o.ink[3] && o.ink[1] < b {
                                    wrong.push(format!("{place}: {:?} {:?} over {:?} {:?}", a.words, a.ink, o.words, o.ink));
                                }
                            }
                            for line in dividers(&scene).into_iter().filter(|_| mode == Mode::Compact) {
                                // A pixel of room at each of its sides.
                                let x = (line.x * s).round();
                                if l < x + 2.0 && x - 1.0 < r && t < (line.y + line.h) * s && line.y * s < b {
                                    wrong.push(format!("{place}: {:?} {:?} over the hairline at {x}", a.words, a.ink));
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} places:\n{}", wrong.len(), wrong.join("\n"));
    }
}
