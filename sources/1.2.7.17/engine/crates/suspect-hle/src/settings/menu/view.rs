//! How the menu looks: a panel of dark glass with round corners that floats over the left of the picture. Its header
//! has the brand and the last second's figures; the categories are down its left and the rows beside them; under the
//! rows is what the selected one does, then the actions and the keys. Tables of figures (this PC, a result, two of
//! them compared) go on a card of the same glass beside the panel. Nothing of it is slanted.
//!
//! Everything is in the scene's logical units, the ones the mouse is tested against too.

use suspect_gpu::branding::{EDITION, PRODUCT_NAME, VERSION};
use suspect_gpu::overlay::suspect::scene::{Align, Area, Block, Fill, Icon, Item, Part, RADIUS, Rgb, Scene, Weight, area};
use suspect_gpu::overlay::suspect::theme;

use super::words::{note_colour, t};

/// The scene goes from the picture's top to its bottom. The panel stands `INSET` inside it on every side, so it ends
/// at `END` across and at `BOTTOM` down.
const HEIGHT: f32 = 1080.0;
const WIDTH: f32 = 928.0;
const INSET: f32 = 16.0;
const END: f32 = WIDTH - INSET;
const BOTTOM: f32 = HEIGHT - INSET;

/// The S, the names beside it and the live figures end above this: the line under the header.
const HEADER: f32 = 88.0;
/// Where the wordmark starts: right of the S.
const WORDMARK_X: f32 = 68.0;

/// Where the side bar ends, across.
const SIDE: f32 = 264.0;
const CATEGORY_AT: f32 = 100.0;
const CATEGORY_PITCH: f32 = 40.0;

/// Where the rows' words start and their values end.
const LEFT: f32 = 292.0;
const RIGHT: f32 = 884.0;
/// The field a row takes the mouse on, across: what is lifted of the chosen one.
const ROW: [f32; 2] = [276.0, 896.0];
/// The room for the rows and the headings between them, down.
const ROWS: [f32; 2] = [160.0, 742.0];
const PITCH: f32 = 44.0;
const HEAD: f32 = 34.0;
/// A heading at the top of the list has the page's own words over it, and needs less.
const FIRST_HEAD: f32 = 28.0;

/// The field of the value that is selected, and how much of each end is its arrow.
const FIELD: [f32; 2] = [656.0, 888.0];
const ARROW: f32 = 40.0;
/// Where the field starts instead for a value too long for it.
const LONG_FIELD: f32 = 546.0;
/// What each arrow's sign takes of the field: less than what is clicked for it.
const GLYPH: f32 = 32.0;
/// Where the middle of a level's knob goes, from its least to its most, and its button back to the default.
pub(super) const TRACK: [f32; 2] = [612.0, 740.0];
pub(super) const RESET: [f32; 2] = [562.0, 590.0];
/// A level's knob, across: its track is half of it longer at each end.
const KNOB: f32 = 14.0;
/// Where a switch and something to press start.
const SWITCH: f32 = RIGHT - suspect_gpu::overlay::suspect::scene::SWITCH.0;
const BUTTON: f32 = 716.0;

/// What the selected row does, down.
const HELP: [f32; 2] = [746.0, 928.0];
/// The actions, what just happened and the line over the keys.
const ACTIONS: f32 = 936.0;
const NOTE: f32 = 984.0;
const FOOT: f32 = 1014.0;

/// The card beside the panel: how far from it, how wide and where it starts; and the scene's width with one.
const CARD_GAP: f32 = 12.0;
const CARD: f32 = 362.0;
const CARD_AT: f32 = INSET;
const WITH_CARD: f32 = END + CARD_GAP + CARD + INSET;

/// The sizes of a row's words and of its value, and of the small heavier words under the rows and on the card.
const LABEL: f32 = 16.0;
const VALUE: f32 = 16.0;
const SMALL: f32 = 13.5;

/// The glass of the panel itself.
const fn panel() -> Area {
    area(INSET, INSET, END - INSET, BOTTOM - INSET)
}

/// A tag's words and their colour: only for what stands out of the usual.
pub(super) type Tag = (&'static str, Rgb);

/// How a row's value is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum Control {
    #[default]
    Words,
    /// A switch.
    Switch(bool),
    /// How much of something is reached, 0 to 1: a bar before the words.
    Share(f32),
    /// A level the mouse drags.
    Level(f32),
    /// Something to press.
    Button,
}

#[derive(Default)]
pub(super) struct RowView {
    pub label: String,
    /// The group's name, over the row that starts it and over the first one shown.
    pub group: Option<&'static str>,
    pub value: String,
    pub control: Control,
    pub tag: Option<Tag>,
    /// The value can be stepped with the arrows.
    pub arrows: bool,
    /// The value is being chosen.
    pub editing: bool,
    /// Chosen but not applied.
    pub staged: bool,
    /// The value is fixed, not used now, or nobody chose it.
    pub quiet: bool,
}

/// A name, its value and the value's colour.
pub(super) type Fact = (String, String, Rgb);

/// A line of a comparison: a name, the two values, the change and its colour.
pub(super) type Pair = (String, String, String, String, Rgb);

/// What is said of the selected row.
#[derive(Default)]
pub(super) struct Help {
    pub name: String,
    pub about: String,
    /// The facts, or the pairs, are a table on the card beside the drawer, with the status under them.
    pub card: bool,
    /// Two results side by side, below a line with their names.
    pub pairs: Vec<Pair>,
    pub facts: Vec<Fact>,
    /// When a change applies; what it needs or why it is fixed.
    pub effect: Option<(String, Rgb)>,
    pub status: Option<(String, Rgb)>,
    /// Why the row does nothing as it stands, or cannot on this PC.
    pub reason: Option<(String, Rgb)>,
}

pub(super) struct Action {
    pub text: &'static str,
    pub usable: bool,
    pub main: bool,
}

/// A question over the menu.
pub(super) struct DialogView {
    pub title: String,
    pub about: String,
    pub buttons: Vec<&'static str>,
    pub at: usize,
}

#[derive(Default)]
pub(super) struct View {
    /// The last second as measured: what it is, its value, its colour.
    pub live: Vec<(&'static str, String, Rgb)>,
    /// The frame's way this run: upscaler, output size.
    pub chain: Vec<(String, Rgb)>,
    /// "Restart needed", while a saved choice waits for one.
    pub pending: Option<String>,
    /// The categories: glyph, name, and whether it is the shown one.
    pub categories: Vec<(char, &'static str, bool)>,
    pub title: &'static str,
    pub about_title: &'static str,
    pub rows: Vec<RowView>,
    /// The first row shown, the selected one (`None`: an action is) and how
    /// many there are.
    pub first: usize,
    pub selected: Option<usize>,
    pub total: usize,
    pub help: Help,
    pub actions: Vec<Action>,
    pub action: Option<usize>,
    /// What just happened, under the actions.
    pub note: Option<String>,
    /// Key or button, and what it does.
    pub hints: Vec<(&'static str, &'static str)>,
    pub dialog: Option<DialogView>,
}

/// What of a row was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    Previous,
    Next,
    /// A level's button back to its default.
    Reset,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Hit {
    Close,
    /// The nth category shown.
    Category(usize),
    /// The nth row shown.
    Row(usize, Spot),
    /// The nth action under the rows.
    Action(usize),
    /// The nth button of the question.
    Button(usize),
}

/// What the panel shows, as far as it says where things are: the drawing and the mouse go by the same.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Shown {
    pub categories: usize,
    pub rows: usize,
    /// The question's buttons; with any, nothing else is there to click.
    pub buttons: usize,
    /// The rows with a heading over them, a bit each from the first shown.
    pub heads: u32,
    /// The rows that are a level, a bit each: they have a track in place of arrows.
    pub levels: u32,
    /// The rows whose value is stepped with the arrows, a bit each, and those of them whose value is a long one.
    pub arrows: u32,
    pub long: u32,
    /// How many letters each action has: they share their room by it.
    pub actions: [u8; 4],
}

impl Shown {
    pub(super) fn letters(actions: &[Action]) -> [u8; 4] {
        std::array::from_fn(|i| actions.get(i).map_or(0, |action| u8::try_from(action.text.chars().count()).unwrap_or(u8::MAX).max(1)))
    }
}

pub(super) fn inside(a: Area, [x, y]: [f32; 2]) -> bool {
    x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h
}

const fn close() -> Area {
    area(861.0, 36.0, 32.0, 32.0)
}

fn category(i: usize) -> Area {
    area(INSET, CATEGORY_AT + CATEGORY_PITCH * i as f32, SIDE - INSET, CATEGORY_PITCH)
}

/// Row `slot` of those shown, below its own heading if it has one.
fn row_area(slot: usize, heads: u32) -> Area {
    let head = |i: usize| if heads >> i & 1 == 0 { 0.0 } else if i == 0 { FIRST_HEAD } else { HEAD };
    let y = ROWS[0] + PITCH * slot as f32 + (0..=slot).map(head).sum::<f32>();
    area(ROW[0], y, ROW[1] - ROW[0], PITCH)
}

/// The rows there is room for, so that the one `at` is among them: the first, from `top` on or as near to it as can
/// be, and how many. `starts` says which rows start a group.
pub(super) fn window(starts: &[bool], top: usize, at: usize) -> (usize, usize) {
    let fitting = |first: usize| {
        let mut room = ROWS[1] - ROWS[0] - if starts[..=first].contains(&true) { FIRST_HEAD } else { 0.0 };
        let taken = |i: usize| PITCH + if i > first && starts[i] { HEAD } else { 0.0 };
        (first..starts.len())
            .take_while(|&i| {
                room -= taken(i);
                room >= 0.0
            })
            .count()
    };
    if starts.is_empty() {
        return (0, 0);
    }
    let at = at.min(starts.len() - 1);
    let mut first = top.min(at);
    while first + fitting(first) <= at {
        first += 1;
    }
    // The end of a list that became shorter goes down to the end of the room.
    while first > 0 && first - 1 + fitting(first - 1) == starts.len() {
        first -= 1;
    }
    (first, fitting(first))
}

/// Action `i`, as wide as its words ask among the others.
fn action_area(i: usize, letters: [u8; 4]) -> Area {
    const ROOM: f32 = RIGHT - LEFT;
    /// Between two of them: room for the line around the one the keys are on.
    const GAP: f32 = 10.0;
    /// Around the words, and the width of a letter.
    const PAD: f32 = 36.0;
    const LETTER: f32 = 8.6;
    let n = letters.iter().filter(|n| **n > 0).count().max(1);
    let all: f32 = letters.iter().map(|n| f32::from(*n)).sum::<f32>().max(1.0);
    let letter = ((ROOM - GAP * (n - 1) as f32 - PAD * n as f32) / all).min(LETTER);
    let wide = |i: usize| PAD + letter * f32::from(letters[i]);
    area(LEFT + (0..i).map(|i| wide(i) + GAP).sum::<f32>(), ACTIONS, wide(i), 36.0)
}

/// The question: a sheet in the middle of the panel, `y` and height, and where its words start and end.
const DIALOG: [f32; 2] = [404.0, 252.0];
const DIALOG_WORDS: [f32; 2] = [184.0, 744.0];
/// Around its words.
const DIALOG_PAD: f32 = 32.0;

fn button_area(i: usize, of: usize) -> Area {
    const GAP: f32 = 12.0;
    let [from, to] = DIALOG_WORDS;
    let w = (to - from - GAP * (of.max(1) - 1) as f32) / of.max(1) as f32;
    area(from + (w + GAP) * i as f32, DIALOG[0] + DIALOG[1] - 68.0, w, 40.0)
}

/// What is under `point`.
pub(super) fn hit(point: [f32; 2], shown: Shown) -> Option<Hit> {
    if shown.buttons > 0 {
        return (0..shown.buttons).find(|&i| inside(button_area(i, shown.buttons), point)).map(Hit::Button);
    }
    if inside(close(), point) {
        return Some(Hit::Close);
    }
    if let Some(i) = (0..shown.categories).find(|&i| inside(category(i), point)) {
        return Some(Hit::Category(i));
    }
    if let Some(i) = (0..4).filter(|&i| shown.actions[i] > 0).find(|&i| inside(action_area(i, shown.actions), point)) {
        return Some(Hit::Action(i));
    }
    let slot = (0..shown.rows).find(|&slot| inside(row_area(slot, shown.heads), point))?;
    let x = point[0];
    let is = |bits: u32| bits >> slot & 1 != 0;
    // A longer field keeps the arrow where the short one has it too: a value that becomes long under the pointer
    // does not turn the next click into another thing.
    let start = if is(shown.long) { LONG_FIELD } else { FIELD[0] };
    let spot = if is(shown.levels) {
        if (RESET[0]..RESET[1]).contains(&x) { Spot::Reset } else { Spot::Body }
    } else if !is(shown.arrows) {
        // A key, a result or something to press: all of it is one thing to click.
        Spot::Body
    } else if (start..FIELD[0] + ARROW).contains(&x) {
        Spot::Previous
    } else if (FIELD[1] - ARROW..FIELD[1]).contains(&x) {
        Spot::Next
    } else {
        Spot::Body
    };
    Some(Hit::Row(slot, spot))
}

/// The middle of row `slot`, down.
#[cfg(test)]
pub(super) fn row_middle(shown: Shown, slot: usize) -> f32 {
    row_area(slot, shown.heads).y + PITCH / 2.0
}

/// A point on the "next" arrow of row `slot`.
#[cfg(test)]
pub(super) fn next_arrow(shown: Shown, slot: usize) -> [f32; 2] {
    [FIELD[1] - ARROW / 2.0, row_middle(shown, slot)]
}

/// A point on action `i`.
#[cfg(test)]
pub(super) fn action_middle(shown: Shown, i: usize) -> [f32; 2] {
    let a = action_area(i, shown.actions);
    [a.x + a.w / 2.0, a.y + a.h / 2.0]
}

// ---- The drawing ---------------------------------------------------------------------

fn words(text: impl Into<String>, size: f32, weight: Weight, colour: Rgb) -> Part {
    Part::Text { text: text.into(), size, weight, colour, spacing: 0.0 }
}

/// `text` ending at `x`, cut past `max`.
fn ending(s: &mut Scene, x: f32, y: f32, text: &str, size: f32, colour: Rgb, max: f32) {
    s.items.push(Item::Text { x, y, text: text.into(), size, weight: Weight::Semibold, colour, align: Align::Right, max });
}

fn centred(s: &mut Scene, a: Area, text: &str, size: f32, weight: Weight, colour: Rgb, max: f32) {
    s.items.push(Item::Text { x: a.x + a.w / 2.0, y: a.y + a.h / 2.0, text: text.into(), size, weight, colour, align: Align::Center, max });
}

/// About how wide `text` is, and rather more: the drawing measures it, this only shares out the room beside it.
fn about_wide(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.56
}

/// The name of a group: small capitals, spaced.
pub(super) fn heading(s: &mut Scene, x: f32, y: f32, text: &str) {
    s.flow(x, y, Align::Left, 0.0, vec![Part::Text { text: text.to_uppercase(), size: 12.0, weight: Weight::Semibold, colour: theme::TEXT, spacing: 2.0 }]);
}

/// The panel itself: its glass, the line under its header, the one beside the categories and the one over the keys.
fn frame(card: bool) -> Scene {
    let mut s = Scene::new(if card { WITH_CARD } else { WIDTH }, HEIGHT);
    let glass = panel();
    s.plate(glass, RADIUS);
    // The header and the foot are a shade darker, under the glass's edge: round with it outside, square inside.
    let edge = s.items.pop();
    for (y, high, square) in [(INSET, HEADER - INSET, INSET + RADIUS), (FOOT, BOTTOM - FOOT, FOOT)] {
        let end = if y == FOOT { BOTTOM - 2.0 * RADIUS } else { INSET };
        s.rect(area(INSET, end, glass.w, 2.0 * RADIUS), RADIUS, theme::EDGE);
        s.rect(area(INSET, square, glass.w, high - RADIUS), 0.0, theme::EDGE);
    }
    s.items.extend(edge);
    // Clear of the glass's own edge.
    for y in [HEADER, FOOT] {
        s.separator(glass.x + 2.0, y, glass.w - 4.0);
    }
    s.divider(SIDE, HEADER, FOOT - HEADER);
    s
}

fn wordmark(s: &mut Scene) {
    s.signature(area(36.0, 41.0, 20.0, 22.0));
    let name = |text: &str, colour: Rgb| Part::Text { text: text.to_uppercase(), size: 13.0, weight: Weight::Semibold, colour, spacing: 2.0 };
    let version = words(VERSION, 12.0, Weight::Regular, theme::DIM);
    s.flow(WORDMARK_X, 52.0, Align::Left, 6.0, vec![name(PRODUCT_NAME, theme::WHITE), name(EDITION, theme::TEXT), Part::Gap(2.0), version]);
}

fn header(s: &mut Scene, v: &View) {
    /// Where the figures end, before the button that closes the menu.
    const FIGURES: f32 = 849.0;
    wordmark(s);
    // The last second as measured, the frame rate first; under it how the picture is made, or what waits for a restart.
    let mut parts = Vec::new();
    for (i, (name, value, colour)) in v.live.iter().enumerate() {
        if i > 0 {
            parts.push(Part::Gap(12.0));
        }
        let large = i == 0 && value.chars().all(|c| c.is_ascii_digit());
        let size = if large { 26.0 } else { 15.0 };
        parts.push(words(value.as_str(), size, Weight::Semibold, *colour));
        parts.push(Part::Unit { text: (*name).into(), size: 11.5, colour: theme::DIM, beside: size });
    }
    s.flow(FIGURES, 42.0, Align::Right, 5.0, parts);
    let parts = match &v.pending {
        Some(pending) => vec![Part::Mark(theme::WARN), words(pending.as_str(), 12.5, Weight::Semibold, theme::WARN)],
        None => {
            let mut parts = Vec::new();
            for (i, (text, colour)) in v.chain.iter().enumerate() {
                if i > 0 {
                    parts.push(words("\u{203A}", 13.0, Weight::Semibold, theme::DIM));
                }
                parts.push(words(text.as_str(), 12.5, Weight::Semibold, *colour));
            }
            parts
        }
    };
    s.flow(FIGURES, 67.0, Align::Right, 7.0, parts);
    let a = close();
    s.icon(a.x + a.w / 2.0, a.y + a.h / 2.0, 14.0, Icon::Close, theme::TEXT);
}

fn sidebar(s: &mut Scene, v: &View) {
    /// The pill of the shown one: how far inside the bar, and how high.
    const PILL: [f32; 2] = [10.0, 32.0];
    for (i, &(glyph, name, active)) in v.categories.iter().enumerate() {
        let a = category(i);
        let middle = a.y + a.h / 2.0;
        let (colour, weight) = if active { (theme::WHITE, Weight::Semibold) } else { (theme::TEXT, Weight::Regular) };
        if active {
            s.pill(area(a.x + PILL[0], middle - PILL[1] / 2.0, a.w - 2.0 * PILL[0], PILL[1]));
        }
        s.text(a.x + 34.0, middle, glyph.to_string(), 16.0, Weight::Icon, colour, Align::Center);
        s.text_max(a.x + 56.0, middle, name, 15.0, weight, colour, a.w - 56.0 - PILL[0] - 12.0);
    }
}

/// Room for a value's words where they are longer than the field.
const LONGEST: f32 = 340.0;

/// How much is seen of what cannot be changed now: the part of a switch or of a level that is on.
const FADED: f32 = 0.4;

/// Whether the value asks for the longer field.
pub(super) fn is_long(r: &RowView) -> bool {
    r.arrows && about_wide(&r.value, VALUE) > RIGHT - FIELD[0] - 2.0 * GLYPH
}

/// Where the field of the row's value starts.
fn field_start(r: &RowView) -> f32 {
    if is_long(r) { LONG_FIELD } else { FIELD[0] }
}

/// Where the row's value starts: the row's own words end before it.
fn value_start(r: &RowView, selected: bool) -> f32 {
    match r.control {
        Control::Level(_) => if selected { RESET[0] } else { TRACK[0] - KNOB / 2.0 },
        Control::Switch(_) if selected => SWITCH - 14.0 - about_wide(&r.value, 14.0),
        Control::Switch(_) => SWITCH,
        Control::Button => BUTTON,
        _ if r.editing || (selected && r.arrows) => field_start(r),
        Control::Share(_) => share_bar(r).x,
        Control::Words => RIGHT - about_wide(&r.value, VALUE).min(LONGEST),
    }
}

/// The bar of a share, before its words; `y` from the row's middle.
fn share_bar(r: &RowView) -> Area {
    const WIDE: f32 = 96.0;
    area(RIGHT - about_wide(&r.value, VALUE).max(48.0) - 14.0 - WIDE, -2.0, WIDE, 4.0)
}

fn switch(s: &mut Scene, middle: f32, on: bool, quiet: bool) {
    if !quiet {
        return s.switch(SWITCH, middle, on);
    }
    let (w, h) = suspect_gpu::overlay::suspect::scene::SWITCH;
    let across = h - 6.0;
    let knob = if on { SWITCH + w - h / 2.0 } else { SWITCH + h / 2.0 };
    s.fill(area(SWITCH, middle - h / 2.0, w, h), h / 2.0, Fill::veil(if on { theme::ACCENT } else { theme::TRACK }, FADED));
    s.rect(area(knob - across / 2.0, middle - across / 2.0, across, across), across / 2.0, theme::DIM);
}

/// A level: its track, the part of it that is reached and the knob, whose middle is where the mouse takes it.
fn level(s: &mut Scene, middle: f32, share: f32, quiet: bool) {
    let (from, wide) = (TRACK[0] - KNOB / 2.0, TRACK[1] - TRACK[0] + KNOB);
    if !quiet {
        return s.slider(from, middle, wide, share);
    }
    let at = TRACK[0] + (TRACK[1] - TRACK[0]) * share.clamp(0.0, 1.0);
    s.rect(area(from, middle - 2.0, wide, 4.0), 2.0, theme::TRACK);
    s.fill(area(from, middle - 2.0, at - from, 4.0), 2.0, Fill::veil(theme::ACCENT, FADED));
    s.rect(area(at - KNOB / 2.0, middle - KNOB / 2.0, KNOB, KNOB), KNOB / 2.0, theme::DIM);
}

fn value(s: &mut Scene, middle: f32, r: &RowView, selected: bool) {
    let colour = if r.editing || r.staged {
        theme::ACCENT
    } else if r.quiet {
        theme::DIM
    } else {
        theme::WHITE
    };
    let field = r.editing || (selected && r.arrows);
    match r.control {
        Control::Level(mark) => {
            level(s, middle, mark, r.quiet);
            let max = RIGHT - TRACK[1] - KNOB / 2.0 - 10.0;
            let size = if about_wide(&r.value, VALUE) > max - 6.0 { 13.5 } else { VALUE };
            ending(s, RIGHT, middle, &r.value, size, colour, max);
            if selected {
                let a = area(RESET[0], middle - 14.0, RESET[1] - RESET[0], 28.0);
                s.rim(a, 14.0, Fill::solid(theme::RIM));
                centred(s, a, "\u{E7A7}", 12.0, Weight::Icon, theme::TEXT, 0.0);
            }
        }
        Control::Switch(on) => {
            switch(s, middle, on, r.quiet);
            if selected {
                ending(s, SWITCH - 14.0, middle, &r.value, 14.0, colour, 180.0);
            }
        }
        Control::Button => {
            // The main button is one of the actions: this one only lights up.
            let a = area(BUTTON, middle - 15.0, RIGHT - BUTTON, 30.0);
            if selected {
                s.fill(a, a.h / 2.0, Fill::veil(theme::PILL, theme::PILL_COVER));
            }
            s.button(a, false);
            centred(s, a, &r.value, 14.0, Weight::Semibold, colour, a.w - 26.0);
        }
        Control::Words if field => {
            // A well in the lifted row: the value between its two arrows, with the accent's line while it is chosen.
            let a = area(field_start(r), middle - 15.0, RIGHT - field_start(r), 30.0);
            s.rect(a, a.h / 2.0, theme::EDGE);
            if r.editing {
                s.rim(a, a.h / 2.0, Fill::solid(theme::ACCENT));
            }
            if r.arrows {
                for (x, icon) in [(a.x + ARROW / 2.0, Icon::Left), (a.x + a.w - ARROW / 2.0, Icon::Right)] {
                    s.icon(x, middle, 14.0, icon, if r.editing { theme::ACCENT } else { theme::TEXT });
                }
            }
            let max = a.w - 2.0 * if r.arrows { GLYPH } else { 16.0 };
            let size = if about_wide(&r.value, VALUE) > max { 13.5 } else { VALUE };
            centred(s, a, &r.value, size, Weight::Semibold, colour, max);
        }
        Control::Share(part) => {
            let bar = share_bar(r);
            s.bar(Area { y: middle + bar.y, ..bar }, part, if r.quiet { theme::DIM } else { theme::ACCENT });
            ending(s, RIGHT, middle, &r.value, VALUE, colour, LONGEST);
        }
        Control::Words => ending(s, RIGHT, middle, &r.value, VALUE, colour, LONGEST),
    }
}

/// `line`: with the hairline under it, which the row over the chosen one leaves out.
fn row(s: &mut Scene, a: Area, r: &RowView, selected: bool, line: bool) {
    let middle = a.y + a.h / 2.0;
    if let Some(group) = r.group {
        heading(s, LEFT, a.y - 12.0, group);
    }
    if selected {
        s.chosen(area(a.x, a.y + 1.0, a.w, a.h - 2.0));
    } else if line {
        s.separator(LEFT, a.y + a.h, RIGHT - LEFT);
    }
    let colour = if r.quiet && !selected { theme::TEXT } else { theme::WHITE };
    const BETWEEN: f32 = 11.0;
    let tag = r.tag.map(|(text, colour)| Part::Text { text: text.to_uppercase(), size: 10.5, weight: Weight::Semibold, colour, spacing: 1.0 });
    let tagged = r.tag.map_or(0.0, |(text, _)| text.chars().count() as f32 * 8.0 + BETWEEN);
    // What the value leaves the row's words: the least of it in the chosen row.
    let room = |selected: bool| (value_start(r, selected) - LEFT - 14.0 - tagged).max(60.0);
    // Words too long for it are smaller before they are cut, and as small while the row is not the chosen one.
    let size = if about_wide(&r.label, LABEL) * 0.94 > room(true).min(room(selected)) { 14.5 } else { LABEL };
    let label = Part::Cut { text: r.label.clone(), size, weight: Weight::Regular, colour, max: room(selected) };
    s.flow(LEFT, middle, Align::Left, BETWEEN, [label].into_iter().chain(tag).collect());
    value(s, middle, r, selected);
}

/// The width of the help under the rows, and the lines a reason has there: more of it is cut.
pub(super) const WIDE: f32 = RIGHT - LEFT;
pub(super) const REASON_LINES: usize = 2;

/// What the selected row does: under a line below the rows, each piece where the one before it ends.
fn help(s: &mut Scene, h: &Help) {
    /// The name's line, the room under the last of the others, their pitch and the room of a fact's value in its line.
    const NAME: f32 = 32.0;
    const UNDER: f32 = 6.0;
    const PITCH: f32 = 18.0;
    const FACT: f32 = 250.0;
    s.separator(LEFT, HELP[0], RIGHT - LEFT);
    s.text_max(LEFT, HELP[0] + 21.0, h.name.as_str(), 16.0, Weight::Semibold, theme::WHITE, WIDE);
    let mut blocks = Vec::new();
    let mut say = |text: &str, size: f32, weight: Weight, colour: Rgb, lines: usize| {
        blocks.push(Block::Words { text: text.into(), size, weight, colour, lines });
    };
    if !h.about.is_empty() {
        say(&h.about, 14.0, Weight::Regular, theme::TEXT, if h.reason.is_some() { 5 } else { 6 });
    }
    if let Some((text, colour)) = &h.reason {
        say(text, SMALL, Weight::Semibold, *colour, REASON_LINES);
    }
    if !blocks.is_empty() {
        blocks.push(Block::Space(4.0));
    }
    let mut runs = Vec::new();
    // A fact too long to go beside the others has lines of its own, under them.
    let mut wordy = Vec::new();
    for (name, value, colour) in h.facts.iter().filter(|_| !h.card) {
        if about_wide(value, SMALL) > FACT {
            wordy.push(Block::Words { text: format!("{name}: {value}"), size: SMALL, weight: Weight::Semibold, colour: *colour, lines: 2 });
        } else {
            runs.push(vec![
                words(name.as_str(), 13.0, Weight::Regular, theme::DIM),
                Part::Cut { text: value.clone(), size: SMALL, weight: Weight::Semibold, colour: *colour, max: FACT },
            ]);
        }
    }
    // A short one goes on beside the facts, a long one over them. There may be no room for all: what is left out is
    // a fact then.
    let (short, long): (Vec<_>, Vec<_>) = h.effect.iter().partition(|(text, _)| text.chars().count() < 60);
    let at = if h.reason.is_some() { 0 } else { runs.len() };
    for (text, colour) in short {
        runs.insert(at, vec![words(text.as_str(), SMALL, Weight::Semibold, *colour)]);
    }
    for (text, colour) in long {
        blocks.push(Block::Words { text: text.clone(), size: SMALL, weight: Weight::Semibold, colour: *colour, lines: 3 });
    }
    if !runs.is_empty() {
        blocks.push(Block::Runs { runs, gap: 20.0 });
    }
    blocks.extend(wordy);
    if let Some((text, colour)) = h.status.as_ref().filter(|_| !h.card) {
        blocks.push(Block::Words { text: text.clone(), size: 13.0, weight: Weight::Regular, colour: *colour, lines: 3 });
    }
    s.stack(area(LEFT, HELP[0] + NAME, WIDE, HELP[1] - HELP[0] - NAME - UNDER), PITCH, blocks);
}

/// The text's lines in `width` at `size`, about, and rather one more: how much of the card they are given.
pub(super) fn lines(text: &str, width: f32, size: f32) -> usize {
    (about_wide(text, size) * 0.92 / width + 0.2).ceil() as usize
}

/// The table beside the panel: a card of the same glass, as high as its lines ask.
fn card(s: &mut Scene, h: &Help) {
    const PAD: f32 = 24.0;
    const LINE: f32 = 26.0;
    const NOTE: f32 = 18.0;
    let (x, wide) = (END + CARD_GAP + PAD, CARD - 2.0 * PAD);
    let title = CARD_AT + 30.0;
    let table = CARD_AT + 54.0;
    let pairs = h.pairs.get(1..).unwrap_or_default();
    let rows = if pairs.is_empty() { h.facts.len() } else { pairs.len() };
    let under = table + LINE * rows as f32;
    let note = h.status.as_ref().map_or(0, |(text, _)| lines(text, wide, 13.0).min(8)) as f32 * NOTE;
    let end = under + if note > 0.0 { 14.0 + note } else { 0.0 } + 18.0;
    s.plate(area(END + CARD_GAP, CARD_AT, CARD, end - CARD_AT), RADIUS);
    heading(s, x, title, t("menu.card.details"));
    /// Where each column of a comparison ends.
    const COLUMNS: [f32; 3] = [0.58, 0.77, 1.0];
    let column = |s: &mut Scene, y: f32, i: usize, text: &str, colour: Rgb| ending(s, x + wide * COLUMNS[i], y, text, SMALL, colour, 0.0);
    if let Some((_, first, second, ..)) = h.pairs.first() {
        column(s, title, 0, first, theme::ACCENT_DEEP);
        column(s, title, 1, second, theme::ACCENT);
    }
    for (i, (name, first, second, change, colour)) in pairs.iter().enumerate() {
        let y = table + LINE * (i as f32 + 0.5);
        s.separator(x, y - LINE / 2.0, wide);
        s.text_max(x, y, name.as_str(), 13.0, Weight::Regular, theme::DIM, wide * 0.43);
        column(s, y, 0, first, theme::TEXT);
        column(s, y, 1, second, theme::WHITE);
        column(s, y, 2, change, *colour);
    }
    for (i, (name, value, colour)) in h.facts.iter().enumerate().filter(|_| pairs.is_empty()) {
        let y = table + LINE * (i as f32 + 0.5);
        // A value without a name goes on with the one over it.
        if !name.is_empty() {
            s.separator(x, y - LINE / 2.0, wide);
        }
        // The name has what a short value leaves of the line.
        let room = (wide - about_wide(value, SMALL) - 12.0).max(wide * 0.54);
        s.text_max(x, y, name.as_str(), 13.0, Weight::Regular, theme::DIM, room);
        ending(s, x + wide, y, value, SMALL, *colour, wide * 0.44);
    }
    if let Some((text, colour)) = &h.status {
        s.separator(x, under, wide);
        let block = Block::Words { text: text.clone(), size: 13.0, weight: Weight::Regular, colour: *colour, lines: 8 };
        s.stack(area(x, under + 14.0, wide, note), NOTE, vec![block]);
    }
}

/// A button's pill with its words: the main one in silver, any other outlined; the line of the accent around the one
/// the keys are on.
pub(super) fn button(s: &mut Scene, a: Area, text: &str, focused: bool, usable: bool, main: bool) {
    let main = main && usable;
    if main {
        s.button(a, true);
    } else {
        if focused {
            s.fill(a, a.h / 2.0, Fill::veil(theme::PILL, theme::PILL_COVER));
        }
        s.rim(a, a.h / 2.0, Fill::solid(if usable { theme::RIM } else { theme::LINE }));
    }
    if focused {
        s.focus(a, a.h / 2.0);
    }
    let colour = if main {
        theme::INK
    } else if usable {
        theme::WHITE
    } else {
        theme::DIM
    };
    let room = a.w - 20.0;
    centred(s, a, text, if about_wide(text, 15.0) > room { 13.5 } else { 15.0 }, Weight::Semibold, colour, room);
}

fn actions(s: &mut Scene, v: &View, shown: Shown) {
    for (i, action) in v.actions.iter().take(4).enumerate() {
        button(s, action_area(i, shown.actions), action.text, v.action == Some(i), action.usable, action.main);
    }
    if let Some(note) = &v.note {
        s.paragraph(LEFT, NOTE, RIGHT - LEFT, 16.0, 2, note.as_str(), 13.0, note_colour(note));
    }
}

fn footer(s: &mut Scene, v: &View) {
    const X: f32 = 36.0;
    const PITCH: f32 = 22.0;
    const GAP: f32 = 14.0;
    const SIZE: f32 = 12.5;
    let wide = END - 20.0 - X;
    // One line of keys is in the middle of the foot; keys that may ask for a second one start higher.
    let long = v.hints.iter().map(|(key, what)| (about_wide(key, 12.0) + 18.0).max(40.0) + 8.0 + about_wide(what, SIZE) + GAP).sum::<f32>() - GAP;
    let high = PITCH * if long > wide { 2.0 } else { 1.0 };
    let run = |&(key, what): &(&'static str, &'static str)| vec![Part::Key { text: key.into(), size: 12.0 }, words(what, SIZE, Weight::Regular, theme::DIM)];
    s.stack(area(X, (FOOT + BOTTOM - high) / 2.0, wide, high), PITCH, vec![Block::Runs { runs: v.hints.iter().map(run).collect(), gap: GAP }]);
}

fn dialog(s: &mut Scene, d: &DialogView) {
    let [top, high] = DIALOG;
    let [from, to] = DIALOG_WORDS;
    // What is under it waits for the answer.
    for (glass, radius) in s.plates.clone() {
        s.fill(glass, radius, Fill::veil(theme::SCRIM, theme::SCRIM_COVER));
    }
    s.sheet(area(from - DIALOG_PAD, top, to - from + 2.0 * DIALOG_PAD, high), RADIUS);
    s.text_max(from, top + 44.0, d.title.as_str(), 22.0, Weight::Semibold, theme::WHITE, to - from);
    s.stack(area(from, top + 66.0, to - from, 110.0), 22.0, vec![Block::Words {
        text: d.about.clone(),
        size: 15.0,
        weight: Weight::Regular,
        colour: theme::TEXT,
        lines: 5,
    }]);
    // The answer the keys are on is the one in silver.
    for (i, text) in d.buttons.iter().enumerate() {
        button(s, button_area(i, d.buttons.len()), text, d.at == i, true, d.at == i);
    }
}

/// The menu as `v` has it, everything where `shown` says it is.
pub(super) fn draw(v: &View, shown: Shown) -> Scene {
    let mut s = frame(v.help.card);
    header(&mut s, v);
    sidebar(&mut s, v);
    s.flow(LEFT, 112.0, Align::Left, 0.0, vec![Part::Text { text: v.title.into(), size: 26.0, weight: Weight::Semibold, colour: theme::WHITE, spacing: -1.0 }]);
    if about_wide(v.about_title, 14.0) * 0.92 < RIGHT - LEFT {
        s.text_max(LEFT, 139.0, v.about_title, 14.0, Weight::Regular, theme::DIM, RIGHT - LEFT);
    } else {
        s.paragraph(LEFT, 136.0, RIGHT - LEFT, 15.0, 2, v.about_title, 12.5, theme::DIM);
    }
    if let Some(selected) = v.selected.filter(|_| v.total > 0) {
        s.text(RIGHT, 116.0, format!("{} / {}", selected + 1, v.total), 13.0, Weight::Semibold, theme::DIM, Align::Right);
    }
    for (slot, r) in v.rows.iter().enumerate() {
        let at = v.first + slot;
        // (Under the last one is the line over what the selected row does.)
        row(&mut s, row_area(slot, shown.heads), r, v.selected == Some(at), v.selected != Some(at + 1) && slot + 1 < v.rows.len());
    }
    if v.total > v.rows.len() {
        let track = area(ROW[1] + 6.0, ROWS[0] + FIRST_HEAD, 3.0, ROWS[1] - ROWS[0] - FIRST_HEAD);
        let of = |rows: usize| track.h * rows as f32 / v.total as f32;
        s.rect(track, 1.5, theme::LINE);
        s.rect(Area { y: track.y + of(v.first), h: of(v.rows.len()), ..track }, 1.5, theme::RIM);
    }
    help(&mut s, &v.help);
    actions(&mut s, v, shown);
    footer(&mut s, v);
    if v.help.card {
        card(&mut s, &v.help);
    }
    if let Some(d) = &v.dialog {
        dialog(&mut s, d);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_logo_sits_left_of_the_wordmark_and_inside_the_header() {
        let mut s = Scene::new(WIDTH, HEIGHT);
        wordmark(&mut s);
        let logo = s.items.iter().find_map(|i| match i {
            Item::Logo { area, colour } => Some((*area, *colour)),
            _ => None,
        });
        let (logo, colour) = logo.expect("the header draws the logo");
        assert!(logo.x >= INSET && logo.y >= INSET && logo.y + logo.h <= HEADER);
        assert!(logo.x + logo.w < WORDMARK_X, "the logo does not cover the wordmark");
        assert_eq!(colour, theme::MARK, "the brand is cold white, never the accent");
        assert_eq!(s.texts(), format!("VI\nDX12\n{VERSION}"));
    }

    /// Nothing overlaps, and nothing goes past the panel's glass.
    #[test]
    fn the_zones_do_not_overlap() {
        let on = |a: Area| a.x >= INSET && a.y >= INSET && a.x + a.w <= END && a.y + a.h <= BOTTOM;
        assert!(on(close()) && close().y + close().h < HEADER);
        let (first, last) = (category(0), category(super::super::rows::PAGES.len() - 1));
        assert!(HEADER <= CATEGORY_AT && last.y + last.h <= FOOT && on(first) && first.x + first.w <= SIDE, "{}", last.y + last.h);
        assert!(SIDE < ROW[0] && ROW[0] < LEFT && RIGHT < ROW[1] && ROW[1] < END);
        assert!(HEADER < ROWS[0] && ROWS[1] <= HELP[0] && HELP[1] <= ACTIONS && ACTIONS + 36.0 < NOTE && NOTE < FOOT && FOOT + 44.0 < BOTTOM);
        assert!(LEFT < RESET[0] && RESET[1] < TRACK[0] && TRACK[1] < RIGHT && LEFT < FIELD[0] && FIELD[0] + 2.0 * ARROW < FIELD[1] && FIELD[1] <= ROW[1]);
        // A drag starts a little before the track, where the half of the knob that stands out of it is.
        let near = super::super::mouse::NEAR;
        assert!(RESET[1] + 4.0 <= TRACK[0] - near && KNOB / 2.0 <= near && LEFT < LONG_FIELD && LONG_FIELD < FIELD[0]);
        assert!(SWITCH > FIELD[0] && BUTTON < RIGHT && RIGHT <= FIELD[1]);
        for letters in [[7, 9, 11, 14], [7, 18, 11, 14], [5, 7, 5, 11], [20, 30, 25, 40], [7, 9, 0, 0]] {
            let all: Vec<Area> = (0..4).filter(|&i| letters[i] > 0).map(|i| action_area(i, letters)).collect();
            // (The line around the one the keys are on goes four units out of it.)
            assert!(all.windows(2).all(|a| a[0].x + a[0].w + 8.0 < a[1].x), "{all:?}");
            assert!(all.iter().all(|&a| a.x >= LEFT && a.x + a.w <= RIGHT + 0.01 && on(a) && a.y + a.h < NOTE - 8.0), "{all:?}");
        }
        let sheet = area(DIALOG_WORDS[0] - DIALOG_PAD, DIALOG[0], DIALOG_WORDS[1] - DIALOG_WORDS[0] + 2.0 * DIALOG_PAD, DIALOG[1]);
        assert!(on(sheet));
        for of in 1..=3 {
            let all: Vec<Area> = (0..of).map(|i| button_area(i, of)).collect();
            let inside = |a: &Area| a.x >= DIALOG_WORDS[0] && a.x + a.w <= DIALOG_WORDS[1] + 0.01 && a.y + a.h + 8.0 < sheet.y + sheet.h;
            assert!(all.windows(2).all(|a| a[0].x + a[0].w + 8.0 < a[1].x) && all.iter().all(inside), "{all:?}");
        }
        assert!(END + CARD_GAP + CARD + INSET <= WITH_CARD && CARD_AT >= INSET);
    }

    /// The panel is glass with round corners, and so are the card beside it and a question over it; nothing of it is
    /// cut on a slant, softened behind or seen through more at one side.
    #[test]
    fn the_panel_is_round_glass_and_nothing_is_slanted() {
        let asked = DialogView { title: "A question".into(), about: "About it.".into(), buttons: vec!["Yes", "No"], at: 0 };
        let facts = vec![("A fact".to_owned(), "Its value".to_owned(), theme::WHITE)];
        let view = View { help: Help { card: true, facts, ..Help::default() }, dialog: Some(asked), ..View::default() };
        let s = draw(&view, Shown { buttons: 2, ..Shown::default() });
        assert_eq!((s.width, s.height), (WITH_CARD, HEIGHT));
        assert!(s.outline.is_empty() && s.aside.is_empty() && s.veil.is_none() && !s.glass && s.at.is_none());
        assert_eq!(s.plates.len(), 2, "the panel and the card; the question is on the panel");
        assert_eq!(s.plates[0], (panel(), RADIUS));
        assert!(s.plates.iter().all(|(a, radius)| *radius == RADIUS && a.x >= INSET && a.x + a.w <= s.width - INSET + 0.01 && a.y >= INSET && a.y + a.h <= BOTTOM));
        assert!(!s.items.iter().any(|item| matches!(item, Item::Shape { .. } | Item::Glow { .. })));
    }

    /// Every row of a list can be gone to, is shown whole with the heading of its group, and nothing jumps as long as
    /// the cursor stays among those shown.
    #[test]
    fn the_list_scrolls_by_its_real_heights() {
        let lists: [Vec<bool>; 5] = [
            (0..80).map(|i| i % 3 == 0).collect(),
            (0..80).map(|i| i == 5 || i == 40).collect(),
            (0..12).map(|_| true).collect(),
            vec![false; 13],
            vec![true],
        ];
        for starts in &lists {
            for way in [0, 1] {
                let mut top = 0;
                for i in 0..starts.len() {
                    let at = if way == 0 { i } else { starts.len() - 1 - i };
                    let (first, count) = window(starts, top, at);
                    assert!((first..first + count).contains(&at), "{at}: {first} {count}");
                    assert_eq!(window(starts, first, at), (first, count), "it stays");
                    let mut heads = u32::from(starts[..=first].contains(&true));
                    heads |= (1..count).filter(|slot| starts[first + slot]).fold(0, |bits, slot| bits | 1 << slot);
                    let last = row_area(count - 1, heads);
                    assert!(last.y + last.h <= ROWS[1] + 0.01, "{first} {count}: {}", last.y + last.h);
                    top = first;
                }
            }
        }
        // Scrolled down, and then only four rows are left.
        assert_eq!(window(&[false; 4], 60, 60), (0, 4));
        assert_eq!(window(&[], 3, 5), (0, 0));
        assert_eq!(window(&[false; 80], 60, 79), (67, 13), "the last one at the end of the room");
    }

    #[test]
    fn a_question_takes_every_click() {
        let shown = Shown { categories: 14, rows: 11, buttons: 2, heads: 1, arrows: 1 << 3, actions: [7, 9, 11, 14], ..Shown::default() };
        assert_eq!(hit(action_middle(shown, 0), shown), None);
        let b = button_area(1, 2);
        assert_eq!(hit([b.x + 5.0, b.y + 5.0], shown), Some(Hit::Button(1)));
        let shown = Shown { buttons: 0, ..shown };
        assert_eq!(hit(action_middle(shown, 2), shown), Some(Hit::Action(2)));
        assert_eq!(hit(next_arrow(shown, 3), shown), Some(Hit::Row(3, Spot::Next)));
        assert_eq!(hit([FIELD[0] + 5.0, row_middle(shown, 3)], shown), Some(Hit::Row(3, Spot::Previous)));
        assert_eq!(hit([LONG_FIELD + 5.0, row_middle(shown, 3)], shown), Some(Hit::Row(3, Spot::Body)));
        let long = Shown { long: 1 << 3, ..shown };
        for x in [LONG_FIELD + 5.0, FIELD[0] + 5.0] {
            assert_eq!(hit([x, row_middle(long, 3)], long), Some(Hit::Row(3, Spot::Previous)));
        }
        for x in [FIELD[0] + 5.0, FIELD[1] - 5.0] {
            assert_eq!(hit([x, row_middle(shown, 4)], shown), Some(Hit::Row(4, Spot::Body)), "no arrows are drawn there");
        }
        assert_eq!(hit([LEFT, row_middle(shown, 0) - PITCH], shown), None, "the heading is no row");
        let shown = Shown { levels: 1 << 3, ..shown };
        assert_eq!(hit([TRACK[0] + 5.0, row_middle(shown, 3)], shown), Some(Hit::Row(3, Spot::Body)));
        assert_eq!(hit([RESET[0] + 5.0, row_middle(shown, 3)], shown), Some(Hit::Row(3, Spot::Reset)));
    }

    /// A row is found where it is drawn, whatever headings are over it.
    #[test]
    fn the_mouse_finds_each_row_where_it_is_drawn() {
        let shown = Shown { rows: 10, heads: 0b1_0010_1001, ..Shown::default() };
        let mut before = ROWS[0];
        for slot in 0..shown.rows {
            let a = row_area(slot, shown.heads);
            assert!(a.y >= before, "{slot}");
            before = a.y + a.h;
            assert_eq!(hit([LEFT, a.y + 1.0], shown), Some(Hit::Row(slot, Spot::Body)));
            assert_eq!(hit([LEFT, a.y + a.h - 1.0], shown), Some(Hit::Row(slot, Spot::Body)));
        }
    }
}
