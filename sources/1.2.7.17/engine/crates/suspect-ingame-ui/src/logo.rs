//! VI menu mark.
use suspect_ui::primitives::Rect;
use suspect_ui::theme::Rgba;
use suspect_ui::views::Painter;

/// Cold white: the mark's one colour up to 24 units tall.
pub const INK: Rgba = Rgba::hex(0xF8FAFF);
/// The mark's silver from 32 units up, along its diagonal: white, ice blue, cold white. [`paint_silver`] draws it.
pub const SILVER: [Rgba; 3] = [Rgba::hex(0xFFFFFF), Rgba::hex(0xC1D5EF), INK];
/// The drawing's own size, the SVG's view box; [`paint`] scales it.
pub const WIDE: f32 = 42.0;
pub const HIGH: f32 = 46.0;

const UPPER: [(f32, f32); 7] = [
    (0.,2.), (9.,2.), (15.,33.), (22.,2.), (30.,2.), (20.,44.), (10.,44.)
];
const LOWER: [(f32, f32); 4] = [(33.,2.), (42.,2.), (42.,44.), (33.,44.)];
pub const OUTLINES: [&[(f32, f32)]; 2] = [&UPPER, &LOWER];

/// The most pixels a row may have.
const MOST: usize = 640;
/// The lines each pixel row is measured on, and the steps its edges fade in.
const LINES: usize = 4;
const STEPS: f32 = 16.0;

/// Adds the part of each pixel that `from..to` covers, times `share`.
fn cover(row: &mut [f32; MOST], from: f32, to: f32, share: f32) {
    let (from, to) = (from.clamp(0.0, MOST as f32), to.clamp(0.0, MOST as f32));
    let mut x = from;
    while x < to {
        let pixel = x as usize;
        let end = to.min((pixel + 1) as f32);
        if let Some(c) = row.get_mut(pixel) {
            *c += (end - x) * share;
        }
        x = end;
    }
}

/// The spans of the line `y` inside an outline, in the drawing's units.
fn spans(outline: &[(f32, f32)], y: f32, mut span: impl FnMut(f32, f32)) {
    let mut at = [0.0f32; 8];
    let mut n = 0;
    for (i, &(x0, y0)) in outline.iter().enumerate() {
        let (x1, y1) = outline[(i + 1) % outline.len()];
        if (y0 <= y) != (y1 <= y) && n < at.len() {
            at[n] = x0 + (y - y0) / (y1 - y0) * (x1 - x0);
            n += 1;
        }
    }
    at[..n].sort_unstable_by(f32::total_cmp);
    for pair in at[..n].chunks_exact(2) {
        span(pair[0], pair[1]);
    }
}

/// The colour `t` of the way along `stops`.
fn along(stops: [Rgba; 3], t: f32) -> Rgba {
    if t < 0.5 { stops[0].mix_srgb(stops[1], t * 2.0) } else { stops[1].mix_srgb(stops[2], t * 2.0 - 1.0) }
}

/// The logo `high` tall, its left top corner at `x`, `y`.
pub fn paint(p: &mut Painter, x: f32, y: f32, high: f32, color: Rgba) {
    draw(p, x, y, high, [color; 3]);
}

/// The logo in its silver, for 32 units of height and up.
pub fn paint_silver(p: &mut Painter, x: f32, y: f32, high: f32) {
    draw(p, x, y, high, SILVER);
}

/// The logo in `stops`, from its left top corner to its right bottom one.
fn draw(p: &mut Painter, x: f32, y: f32, high: f32, stops: [Rgba; 3]) {
    let s = p.s;
    let (left, top) = ((x * s).round(), (y * s).round());
    let scale = (high * s / HIGH).min(MOST as f32 / WIDE);
    if scale <= 0.0 {
        return;
    }
    let flat = stops[0] == stops[1] && stops[1] == stops[2];
    let (wide, tall) = (WIDE * scale, HIGH * scale);
    let step = STEPS as u8;
    for line in 0..tall.ceil() as usize {
        let mut row = [0.0f32; MOST];
        for k in 0..LINES {
            let y = (line as f32 + (k as f32 + 0.5) / LINES as f32) / scale;
            for outline in OUTLINES {
                spans(outline, y, |a, b| cover(&mut row, a * scale, b * scale, 1.0 / LINES as f32));
            }
        }
        let level = |x: usize| row.get(x).map_or(0, |c| (c * STEPS).round().min(STEPS) as u8);
        let mut start = 0;
        while start < MOST {
            let l = level(start);
            let mut end = start + 1;
            while end < MOST && level(end) == l {
                end += 1;
            }
            if l > 0 {
                let r = Rect::new((left + start as f32) / s, (top + line as f32) / s, (end - start) as f32 / s, 1.0 / s);
                let ink = |at: f32| {
                    let c = along(stops, ((at / wide + line as f32 / tall) * 0.5).clamp(0.0, 1.0));
                    c.with_alpha((u16::from(c.a) * u16::from(l) / u16::from(step)) as u8)
                };
                if flat {
                    p.rect(r, ink(0.0), 0.0);
                } else {
                    let (a, b) = (start as f32, end as f32);
                    p.gradient(r, [ink(a), ink((a + b) * 0.5), ink(b)], 90.0, 0.0);
                }
            }
            start = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(outline: &[(f32, f32)]) -> f32 {
        let twice: f32 = (0..outline.len())
            .map(|i| {
                let ((x0, y0), (x1, y1)) = (outline[i], outline[(i + 1) % outline.len()]);
                x0 * y1 - x1 * y0
            })
            .sum();
        twice.abs() * 0.5
    }

    #[test]
    fn the_rows_cover_the_area_of_the_outline() {
        for outline in OUTLINES {
            let (scale, mut sum) = (2.0, 0.0);
            for line in 0..(HIGH * scale).ceil() as usize {
                let mut row = [0.0f32; MOST];
                for k in 0..LINES {
                    let y = (line as f32 + (k as f32 + 0.5) / LINES as f32) / scale;
                    spans(outline, y, |a, b| cover(&mut row, a * scale, b * scale, 1.0 / LINES as f32));
                }
                assert!(row.iter().all(|&c| c <= 1.001));
                sum += row.iter().sum::<f32>() / (scale * scale);
            }
            assert!((sum - area(outline)).abs() < area(outline) * 0.01, "{sum} for {}", area(outline));
        }
    }

    #[test]
    fn the_outlines_stay_inside_the_drawing() {
        for &(x, y) in OUTLINES.into_iter().flatten() {
            assert!((0.0..=WIDE).contains(&x) && (0.0..=HIGH).contains(&y), "{x}, {y}");
        }
    }

    /// The two pieces of the web's S: each as the SVG's path encloses, the lower one the upper turned half round.
    #[test]
    fn vi_mark_has_disjoint_letters_inside_the_viewbox() {
        assert_eq!((WIDE, HIGH), (42.0, 46.0));
        let [v, i] = OUTLINES;
        // Trapezoid less the notch between the arms, followed by the rectangular I.
        assert_eq!(area(v), (30.0 + 10.0) * 42.0 / 2.0 - 13.0 * 31.0 / 2.0);
        assert_eq!(area(i), 9.0 * 42.0);
        assert!(v.iter().all(|&(x, y)| (0.0..=30.0).contains(&x) && (0.0..=HIGH).contains(&y)));
        assert!(i.iter().all(|&(x, y)| (33.0..=WIDE).contains(&x) && (0.0..=HIGH).contains(&y)));
        assert_eq!(along(SILVER, 0.0), SILVER[0]);
        assert_eq!(along(SILVER, 0.5), SILVER[1]);
        assert_eq!(along(SILVER, 1.0), SILVER[2]);
    }
}
