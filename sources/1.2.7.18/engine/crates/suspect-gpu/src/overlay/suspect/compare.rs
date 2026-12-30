//! The comparison picture: one frame with the settings as they were and one with the prepared ones, put together to be
//! shared. The large picture is parted by a line down its middle, before on its left and after on its right; under it
//! are what changes with the figures of each side, and the same place of both frames, for the two halves show
//! different parts of the scene. It is drawn as the panels are: the look's dark blue, its ice-blue accent for the side
//! that was prepared, round corners and the brand's S at its foot.
//!
//! All of it is a pure function of two pictures and their words: no card, no window and no file.

use super::font;
use super::scene::{self, Align, Area, Fill, Icon, Item, Part, Rgb, Scene, Weight, area};
use super::theme;
use crate::branding::PRODUCT_NAME;

/// A picture as 8-bit RGB, rows top to bottom with nothing between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// One of the two sides: its name and its figures as they are read, none where there is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub name: String,
    pub fps: String,
    /// The card's time for a frame, with its unit and what it is.
    pub card: String,
}

/// An option that is not the same on both sides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub name: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub sides: [Side; 2],
    /// Over the list of the changes, and what is said for those past [`MOST`].
    pub changed: String,
    pub changes: Vec<Change>,
    pub more: String,
    /// Over the two cut-outs, for the scale they are shown at ([`zoom_of`]).
    pub place: String,
    /// What the figures are.
    pub foot: String,
    /// Under the wordmark.
    pub edition: String,
}

/// The options named one by one.
pub const MOST: usize = 4;

/// The picture's width in units, which are its pixels unless the frame is narrower: one of this size is read on a
/// page and small enough to be shared, whatever the output's.
const WIDE: f32 = 1920.0;
const MARGIN: f32 = 40.0;
/// The band with the figures and what changes.
const BAND: f32 = 244.0;
/// Over the cut-outs, a cut-out's height, between the two, and under them.
const OVER: f32 = 58.0;
const CUT: f32 = 500.0;
const BETWEEN: f32 = 24.0;
const FOOT: f32 = 128.0;
/// The columns of the figures: where the hairlines beside them stand.
const COLUMN: f32 = 430.0;
/// The line between before and after, across.
const LINE: f32 = 3.0;
/// The corners of the cut-outs, and of the line around where they are from.
const ROUND: f32 = 12.0;
/// The round handle in the middle of the line, across.
const HANDLE: f32 = 40.0;

/// How many times each pixel of the frame is drawn in the cut-outs: of a small frame a piece at its real size is
/// about what the large picture shows already.
pub fn zoom_of(width: u32) -> u32 {
    if width <= 2560 { 2 } else { 1 }
}

/// Where everything goes, in pixels of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    /// Pixels to a unit.
    s: f32,
    width: u32,
    height: u32,
    /// The large picture's height.
    main: u32,
    /// The left top corner of each cut-out, and the size of both.
    cuts: [[u32; 2]; 2],
    cut: [u32; 2],
    zoom: u32,
    /// The piece of the frame that they show, in its own pixels.
    piece: [u32; 2],
}

impl Plan {
    /// `None` for a frame too small or too long to be shown.
    fn of(width: u32, height: u32) -> Option<Plan> {
        const LEAST: u32 = 640;
        if width < LEAST || height < LEAST / 4 || height > width.saturating_mul(2) {
            return None;
        }
        let wide = width.min(WIDE as u32);
        let s = wide as f32 / WIDE;
        let px = |units: f32| (units * s).round() as u32;
        let main = (u64::from(height) * u64::from(wide) / u64::from(width)) as u32;
        let zoom = zoom_of(width);
        // Whole pixels of the frame, and no more of it than there is.
        let piece = [px((WIDE - 2.0 * MARGIN - BETWEEN) / 2.0) / zoom, (px(CUT) / zoom).min(height / 2)];
        let cut = piece.map(|side| side * zoom);
        let top = main + px(BAND) + px(OVER);
        let cuts = [[px(MARGIN), top], [wide - px(MARGIN) - cut[0], top]];
        Some(Plan { s, width: wide, height: top + cut[1] + px(FOOT), main, cuts, cut, zoom, piece })
    }

    /// Where the line between the halves is: down the middle of the large picture.
    fn line(&self) -> f32 {
        self.width as f32 / 2.0
    }

    fn units(&self, pixels: u32) -> f32 {
        pixels as f32 / self.s
    }
}

/// `before` and `after` as one picture. `None` where their sizes differ, a buffer is short or they are too small.
pub fn compose(before: &Shot, after: &Shot, words: &Words) -> Option<Shot> {
    let whole = |shot: &Shot| shot.rgb.len() == shot.width as usize * shot.height as usize * 3;
    if (before.width, before.height) != (after.width, after.height) || !whole(before) || !whole(after) {
        return None;
    }
    let plan = Plan::of(before.width, before.height)?;
    let at = busiest(before, after, plan.piece);
    let mut pixels: Vec<Rgb> = vec![theme::GROUND; plan.width as usize * plan.height as usize];
    halves(&mut pixels, &plan, [before, after]);
    for (shot, to) in [before, after].into_iter().zip(plan.cuts) {
        cut_out(&mut pixels, &plan, shot, at, to);
    }
    let pixels = scene::over(&layout(&plan, at, before.width, words), plan.s, (plan.width, plan.height), pixels);
    Some(Shot { width: plan.width, height: plan.height, rgb: pixels.into_iter().flatten().collect() })
}

/// The large picture: each side's half of it.
fn halves(pixels: &mut [Rgb], plan: &Plan, shots: [&Shot; 2]) {
    let [before, after] = shots.map(|shot| shrunk(shot, plan.width, plan.main));
    let wide = plan.width as usize;
    let line = (plan.line().round() as usize).min(wide);
    for (y, row) in pixels.chunks_exact_mut(wide).take(plan.main as usize).enumerate() {
        let from = y * wide;
        row[..line].copy_from_slice(&before[from..from + line]);
        row[line..].copy_from_slice(&after[from + line..from + wide]);
    }
}

/// The piece of `shot` at `at`, each of its pixels as it is and [`Plan::zoom`] times as large. Its corners are round
/// ([`ROUND`]): nothing is drawn past them.
fn cut_out(pixels: &mut [Rgb], plan: &Plan, shot: &Shot, at: [u32; 2], to: [u32; 2]) {
    let (round, [wide, high]) = (ROUND * plan.s, plan.cut.map(|side| side as f32));
    for y in 0..plan.cut[1] {
        for x in 0..plan.cut[0] {
            // How far into a corner's square this pixel is, across and down.
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = ((round - px.min(wide - px)).max(0.0), (round - py.min(high - py)).max(0.0));
            if dx * dx + dy * dy > round * round {
                continue;
            }
            let from = ((at[1] + y / plan.zoom) * shot.width + at[0] + x / plan.zoom) as usize * 3;
            pixels[((to[1] + y) * plan.width + to[0] + x) as usize] = [shot.rgb[from], shot.rgb[from + 1], shot.rgb[from + 2]];
        }
    }
}

/// `shot` at a size no larger than its own: each pixel is the mean of those it covers.
fn shrunk(shot: &Shot, width: u32, height: u32) -> Vec<Rgb> {
    // For each pixel of a side, the first one it covers and the share it takes of each.
    fn shares(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
        let by = f64::from(from) / f64::from(to);
        (0..to)
            .map(|i| {
                let (start, end) = (f64::from(i) * by, (f64::from(i + 1) * by).min(f64::from(from)));
                let first = start as u32;
                let last = (end.ceil() as u32).clamp(first + 1, from);
                let of = |at: u32| ((end.min(f64::from(at + 1)) - start.max(f64::from(at))).max(0.0) / (end - start)) as f32;
                (first as usize, (first..last).map(of).collect())
            })
            .collect()
    }
    let row = shot.width as usize * 3;
    if (shot.width, shot.height) == (width, height) {
        return shot.rgb.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    }
    let (across, down) = (shares(shot.width, width), shares(shot.height, height));
    let mut out = Vec::with_capacity(width as usize * height as usize);
    let mut sums = vec![0.0f32; row];
    for (first, parts) in &down {
        sums.fill(0.0);
        for (y, share) in parts.iter().enumerate() {
            let line = &shot.rgb[(first + y) * row..][..row];
            for (sum, &v) in sums.iter_mut().zip(line) {
                *sum += f32::from(v) * share;
            }
        }
        for (first, parts) in &across {
            let mut mean = [0.0f32; 3];
            for (x, share) in parts.iter().enumerate() {
                let pixel = &sums[(first + x) * 3..][..3];
                mean.iter_mut().zip(pixel).for_each(|(m, v)| *m += v * share);
            }
            out.push(mean.map(|m| m.round().clamp(0.0, 255.0) as u8));
        }
    }
    out
}

/// The left top corner of the piece with the most fine detail in both frames: there a change of the picture is seen,
/// and what went through one of them only does not count. Away from the edges, where the title's map and signs are.
fn busiest(before: &Shot, after: &Shot, piece: [u32; 2]) -> [u32; 2] {
    const ACROSS: u32 = 11;
    const DOWN: u32 = 7;
    let detail = |shot: &Shot, [left, top]: [u32; 2]| -> u64 {
        let row = shot.width as usize * 3;
        // The green of a pixel is most of its light. Every other row says as much as all of them.
        let mut sum = 0u64;
        for y in (top..top + piece[1] - 1).step_by(2) {
            let from = y as usize * row + left as usize * 3;
            let (line, under) = (&shot.rgb[from..from + piece[0] as usize * 3], &shot.rgb[from + row..][..piece[0] as usize * 3]);
            for (pixels, below) in line.windows(4).step_by(3).zip(under.chunks_exact(3)) {
                // (Windows of four: the green of this pixel is at 1; the red of the next one stands for its step.)
                sum += u64::from(pixels[1].abs_diff(below[1])) + u64::from(pixels[0].abs_diff(pixels[3]));
            }
        }
        sum
    };
    // The middle of the picture, sideways and down.
    let span = |size: u32, piece: u32, from: f32, to: f32| {
        let (from, to) = ((size as f32 * from) as u32, (size as f32 * to) as u32);
        let to = to.min(size).saturating_sub(piece);
        (from.min(to), to)
    };
    let (x, y) = (span(before.width, piece[0], 0.06, 0.94), span(before.height, piece[1], 0.10, 0.80));
    let place = |(from, to): (u32, u32), i: u32, of: u32| from + (to - from) * i / (of - 1);
    let places = (0..DOWN).flat_map(|j| (0..ACROSS).map(move |i| [place(x, i, ACROSS), place(y, j, DOWN)]));
    let middle = [place(x, ACROSS / 2, ACROSS), place(y, DOWN / 2, DOWN)];
    let away = |at: [u32; 2]| at[0].abs_diff(middle[0]) + at[1].abs_diff(middle[1]);
    // Between equals the one nearest to the middle.
    places.max_by_key(|&at| (detail(before, at).min(detail(after, at)), std::cmp::Reverse(away(at)))).unwrap_or(middle)
}

// ---- What is drawn over the frames -----------------------------------------------------

fn part(text: &str, size: f32, weight: Weight, colour: Rgb, spacing: f32) -> Part {
    Part::Text { text: text.into(), size, weight, colour, spacing }
}

/// How far apart the letters of a name in capitals of `size` are set.
fn apart(size: f32) -> f32 {
    size * 0.12
}

/// A name in capitals set apart: a side's, a group's.
fn caps(text: &str, size: f32, colour: Rgb) -> Part {
    part(&text.to_uppercase(), size, Weight::Semibold, colour, apart(size))
}

/// A side's name on a pill of dark glass, its letters `size` high: from `x` on to its right, or to its left. The side
/// that was prepared has the accent, in its letters and around it.
fn tag(s: &mut Scene, scale: f32, [x, y]: [f32; 2], text: &str, size: f32, after: bool, leftwards: bool) {
    let name = caps(text, size, if after { theme::ACCENT } else { theme::WHITE });
    let Part::Text { text, .. } = &name else { return };
    // As wide as its letters come out; without a font nothing is drawn: about as wide, then.
    let px = (size * scale).round().max(8.0) as u32;
    let letters = font::rasterize_line(text, px, Weight::Semibold, (apart(size) * scale).round() as i32)
        .map_or(text.chars().count() as f32 * size * 0.8, |mask| mask.width as f32 / scale);
    let (wide, high) = (letters + size * 1.7, size * 1.9);
    let a = area(if leftwards { x - wide } else { x }, y, wide, high);
    let rim = if after { Fill::veil(theme::BORDER, theme::BORDER_COVER) } else { Fill::veil(theme::PILL_RIM, theme::PILL_RIM_COVER) };
    s.fill(a, high / 2.0, Fill::veil(theme::GROUND, 0.9));
    s.items.push(Item::Border { area: a, radius: high / 2.0, width: 2.0, fill: rim, lit: false });
    s.flow(a.x + wide / 2.0, y + high / 2.0, Align::Center, 0.0, vec![name]);
}

/// A line around `a` that is seen over any picture: the colour, and a darker one around it.
fn ring(s: &mut Scene, a: Area, colour: Rgb) {
    let around = area(a.x - 2.0, a.y - 2.0, a.w + 4.0, a.h + 4.0);
    s.items.push(Item::Border { area: around, radius: ROUND + 2.0, width: 6.0, fill: Fill::veil(theme::EDGE, 0.7), lit: false });
    s.border(a, ROUND, 3.0, colour);
}

/// A side's figures from `x` on, or up to it: what was prepared in the accent.
fn figures(s: &mut Scene, x: f32, y: f32, side: &Side, after: bool) {
    let align = if after { Align::Right } else { Align::Left };
    let (figure, name) = if after { (theme::ACCENT, theme::ACCENT) } else { (theme::WHITE, theme::TEXT) };
    s.flow(x, y + 40.0, align, 0.0, vec![caps(&side.name, 24.0, name)]);
    s.flow(x, y + 116.0, align, 12.0, vec![
        part(&side.fps, 96.0, Weight::Semibold, figure, 0.0),
        Part::Unit { text: "FPS".into(), size: 30.0, colour: theme::DIM, beside: 96.0 },
    ]);
    if !side.card.is_empty() {
        s.text(x, y + 198.0, side.card.as_str(), 26.0, Weight::Regular, theme::TEXT, align);
    }
}

/// What changes: a line each, the ones past [`MOST`] together.
fn changes(s: &mut Scene, y: f32, words: &Words) {
    const X: f32 = COLUMN + 46.0;
    const ROOM: f32 = WIDE - 2.0 * COLUMN - 92.0;
    const PITCH: f32 = 37.0;
    /// Where the values start, one under another.
    const VALUES: f32 = ROOM * 0.42;
    s.flow(X, y + 40.0, Align::Left, 0.0, vec![caps(&words.changed, 24.0, theme::TEXT)]);
    let more = words.changes.len() > MOST;
    if more {
        s.text(X + ROOM, y + 40.0, words.more.as_str(), 24.0, Weight::Regular, theme::DIM, Align::Right);
    }
    // Few of them stand in the middle of the room for four.
    let shown = words.changes.len().min(MOST);
    let first = y + 88.0 + (MOST - shown) as f32 * PITCH * 0.3;
    for (i, change) in words.changes.iter().take(MOST).enumerate() {
        let cut = |text: &str, weight: Weight, colour: Rgb, share: f32| Part::Cut { text: text.into(), size: 27.0, weight, colour, max: ROOM * share };
        let y = first + PITCH * i as f32;
        s.text_max(X, y, change.name.as_str(), 27.0, Weight::Regular, theme::TEXT, VALUES - 24.0);
        s.flow(X + VALUES, y, Align::Left, 14.0, vec![
            cut(&change.before, Weight::Semibold, theme::WHITE, 0.26),
            part("\u{2192}", 26.0, Weight::Regular, theme::DIM, 0.0),
            cut(&change.after, Weight::Semibold, theme::ACCENT, 0.26),
        ]);
    }
}

/// Everything over the two frames, in units; `at` is the piece of a frame `wide` pixels across in the cut-outs.
fn layout(plan: &Plan, at: [u32; 2], wide: u32, words: &Words) -> Scene {
    let main = plan.units(plan.main);
    let mut s = Scene::new(WIDE, plan.units(plan.height));

    // The large picture: where the cut-outs are from, the line with its handle and the two names.
    let by = WIDE / wide as f32;
    let from: Area = area(at[0] as f32 * by, at[1] as f32 * by, plan.piece[0] as f32 * by, plan.piece[1] as f32 * by);
    ring(&mut s, from, theme::ACCENT);
    let middle = WIDE / 2.0;
    s.fill(area(middle - LINE / 2.0 - 2.0, 0.0, LINE + 4.0, main), 0.0, Fill::veil(theme::EDGE, 0.6));
    s.rect(area(middle - LINE / 2.0, 0.0, LINE, main), 0.0, theme::ACCENT);
    let handle = area(middle - HANDLE / 2.0, main / 2.0 - HANDLE / 2.0, HANDLE, HANDLE);
    s.rect(handle, HANDLE / 2.0, theme::GROUND);
    s.border(handle, HANDLE / 2.0, 2.0, theme::ACCENT);
    s.icon(middle - 7.0, main / 2.0, 18.0, Icon::Left, theme::ACCENT);
    s.icon(middle + 7.0, main / 2.0, 18.0, Icon::Right, theme::ACCENT);
    tag(&mut s, plan.s, [MARGIN, 34.0], &words.sides[0].name, 36.0, false, false);
    tag(&mut s, plan.s, [WIDE - MARGIN, 34.0], &words.sides[1].name, 36.0, true, true);

    // The band: the glass's own ground and its edge over it.
    s.fill(area(0.0, main, WIDE, BAND), 0.0, Fill::from_top(theme::GROUND_TOP, theme::GROUND, 1.0));
    s.fill(area(0.0, main, WIDE, 2.0), 0.0, Fill::veil(theme::BORDER, theme::BORDER_COVER));
    figures(&mut s, MARGIN, main, &words.sides[0], false);
    figures(&mut s, WIDE - MARGIN, main, &words.sides[1], true);
    for x in [COLUMN, WIDE - COLUMN] {
        s.rect(area(x - 1.0, main + 38.0, 2.0, BAND - 70.0), 1.0, theme::LINE);
    }
    changes(&mut s, main, words);

    // The cut-outs.
    let over = main + BAND;
    s.rect(area(MARGIN, over - 1.0, WIDE - 2.0 * MARGIN, 2.0), 0.0, theme::LINE);
    s.flow(MARGIN, over + 26.0, Align::Left, 12.0, vec![Part::Mark(theme::ACCENT), caps(&words.place, 24.0, theme::TEXT)]);
    for (i, [x, y]) in plan.cuts.into_iter().enumerate() {
        let a = area(plan.units(x), plan.units(y), plan.units(plan.cut[0]), plan.units(plan.cut[1]));
        s.border(a, ROUND, 2.0, if i == 1 { theme::ACCENT } else { theme::RIM });
        tag(&mut s, plan.s, [a.x + 14.0, a.y + 14.0], &words.sides[i].name, 22.0, i == 1, false);
    }

    // The foot: the brand's S, its name and the engine's.
    let middle = plan.units(plan.height) - FOOT / 2.0;
    s.signature(area(MARGIN, middle - 24.0, 44.0, 48.0));
    s.flow(MARGIN + 62.0, middle, Align::Left, 16.0, vec![
        part(PRODUCT_NAME, 34.0, Weight::Semibold, theme::WHITE, apart(34.0)),
        Part::Unit { text: words.edition.clone(), size: 24.0, colour: theme::TEXT, beside: 34.0 },
    ]);
    s.text(WIDE - MARGIN, middle, words.foot.as_str(), 24.0, Weight::Regular, theme::DIM, Align::Right);
    s
}

#[cfg(test)]
mod tests;
