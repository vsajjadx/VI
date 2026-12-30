//! Suspect's look inside the game: every colour the engine's own panels are drawn with, in one place, named by what
//! it is for. Dark blue glass with a thin ice-blue edge, cold white and blue-grey text, ice blue for what is on or
//! chosen, silver for the one main button, a muted amber for what waits and a muted red only for what is wrong.
//!
//! Colours are display (sRGB) values; a `_COVER` beside one is how much of it covers what is under it.

/// An sRGB colour.
pub type Rgb = [u8; 3];

// --- Grounds: what a translucent panel lets the game through ------------------

/// Over the game beside a menu that takes the whole screen.
pub const SCRIM: Rgb = [0x02, 0x03, 0x07];
pub const SCRIM_COVER: f32 = 0.55;
/// A panel's ground, and the lower end of the glass's fill.
pub const GROUND: Rgb = [0x09, 0x17, 0x27];
/// The upper end of the glass's fill: from it at the top to [`GROUND`] at [`GROUND_REACH`] of the height.
pub const GROUND_TOP: Rgb = [0x0E, 0x22, 0x3B];
pub const GROUND_REACH: f32 = 0.4;
/// The header, the footer and the ground of a graph: darker than the ground.
pub const EDGE: Rgb = [0x05, 0x0C, 0x16];
/// The chosen row, and what the pointer is over.
pub const LIFT: Rgb = [0x13, 0x2F, 0x52];
/// The empty part of a bar, a switch that is off, a keycap's ground.
pub const TRACK: Rgb = [0x3A, 0x4D, 0x68];

/// Whether `c` is a ground: what a translucent panel lets the game through.
/// Text, marks and figures stay opaque over it.
pub fn is_ground(c: Rgb) -> bool {
    [GROUND, GROUND_TOP, EDGE, LIFT, TRACK].contains(&c)
}

/// A question over a panel: as dark as the ground, and opaque.
pub const SHEET: Rgb = [0x0B, 0x1C, 0x31];

// --- Lines --------------------------------------------------------------------

/// Hairlines between rows and sections.
pub const LINE: Rgb = [0x2A, 0x3C, 0x55];
/// The outline of what can be switched or pressed, and of the second button.
pub const RIM: Rgb = [0x6F, 0x8B, 0xA8];
/// The glass's edge, one pixel around a panel.
pub const BORDER: Rgb = [0x9A, 0xE2, 0xFF];
pub const BORDER_COVER: f32 = 0.60;
/// The light on the glass's upper edge, one pixel just inside it.
pub const BORDER_HI: Rgb = [0xF8, 0xFA, 0xFF];
pub const BORDER_HI_COVER: f32 = 0.25;

// --- What is on, and what is chosen -------------------------------------------

/// Ice blue: a switch that is on, the focus, the chosen row's marker, the value being changed, progress, a graph.
pub const ACCENT: Rgb = [0x9A, 0xE2, 0xFF];
/// A second, deeper one: the far end of a bar, what is pressed.
pub const ACCENT_DEEP: Rgb = [0x5F, 0xA9, 0xD6];
/// The chosen tab or category: a pill of a little white, and its edge.
pub const PILL: Rgb = WHITE;
pub const PILL_COVER: f32 = 0.15;
pub const PILL_RIM: Rgb = WHITE;
pub const PILL_RIM_COVER: f32 = 0.40;

// --- The main button, the knobs and the mark ----------------------------------

/// The one main button, silver from its top to its bottom, with [`INK`] on it.
pub const SILVER_TOP: Rgb = [0xFF, 0xFF, 0xFF];
pub const SILVER_BOT: Rgb = [0xCC, 0xDD, 0xF3];
/// Text on the accent and on the silver.
pub const INK: Rgb = [0x02, 0x03, 0x07];
/// A switch's and a slider's knob, and the line around it that stands for its shadow.
pub const KNOB: Rgb = WHITE;
pub const KNOB_RING: Rgb = [0x13, 0x2F, 0x52];
/// The S and the name beside it: the brand is cold white, never the accent.
pub const MARK: Rgb = WHITE;

// --- Text ---------------------------------------------------------------------

/// The main text. In HDR a white field is as bright as the paper: white is for text, knobs and the main button.
pub const WHITE: Rgb = [0xF8, 0xFA, 0xFF];
/// The second text: labels, what only informs.
pub const TEXT: Rgb = [0xC3, 0xD1, 0xE4];
/// The third: help, legends, what is off.
pub const DIM: Rgb = [0x93, 0xA3, 0xBB];

// --- Status -------------------------------------------------------------------

/// Waits for a restart, or is near its limit.
pub const WARN: Rgb = [0xF2, 0xD2, 0x9B];
/// Wrong, or over its limit.
pub const ERROR: Rgb = [0xF2, 0xA0, 0xA8];

// --- The memory bar's pools (F9) ----------------------------------------------

pub const POOL_STREAMED: Rgb = ACCENT;
pub const POOL_TEXTURES: Rgb = ACCENT_DEEP;
pub const POOL_COPIES: Rgb = [0x3A, 0x78, 0xB0];
pub const POOL_FED_HEAP: Rgb = TEXT;
pub const POOL_GEOMETRY: Rgb = [0x7F, 0x90, 0xA8];
pub const POOL_RAY_TRACING: Rgb = [0x6C, 0x7F, 0xDB];
pub const POOL_BIND: Rgb = [0x4F, 0xB5, 0xC4];
pub const POOL_FRAME_GEN: Rgb = [0x8E, 0xD9, 0xDC];
pub const POOL_SHARPEN: Rgb = [0xDC, 0xF1, 0xFF];
pub const POOL_UPLOAD: Rgb = [0x5E, 0x86, 0x9C];
pub const POOL_READ_BACK: Rgb = [0xC2, 0x9A, 0x6B];
pub const POOL_DIAGNOSTICS: Rgb = [0xA3, 0x9F, 0xA8];
pub const POOL_ALIAS: Rgb = [0xA8, 0xB8, 0xE8];
pub const POOL_FREE: Rgb = [0x44, 0x56, 0x70];
pub const POOL_OTHER: Rgb = [0x5C, 0x6C, 0x84];
pub const POOL_SMALLER: Rgb = DIM;

#[cfg(test)]
mod tests {
    use super::*;

    /// The relative luminance of `c` (WCAG 2.x).
    fn luminance(c: Rgb) -> f32 {
        let lin = |v: u8| {
            let c = f32::from(v) / 255.0;
            if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    /// The WCAG contrast ratio of `a` on `b`.
    fn contrast(a: Rgb, b: Rgb) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Where text is drawn: the grounds but the bars' track, and the opaque sheet.
    const UNDER_TEXT: [Rgb; 5] = [GROUND, GROUND_TOP, EDGE, LIFT, SHEET];

    /// The colours are the launcher's and the web's, value for value: the three are one family.
    #[test]
    fn the_palette_is_the_shared_one() {
        assert_eq!([GROUND, GROUND_TOP, EDGE, LIFT], [[0x09, 0x17, 0x27], [0x0E, 0x22, 0x3B], [0x05, 0x0C, 0x16], [0x13, 0x2F, 0x52]]);
        assert_eq!([LINE, TRACK, RIM], [[0x2A, 0x3C, 0x55], [0x3A, 0x4D, 0x68], [0x6F, 0x8B, 0xA8]]);
        assert_eq!([ACCENT, ACCENT_DEEP, BORDER], [[0x9A, 0xE2, 0xFF], [0x5F, 0xA9, 0xD6], [0x9A, 0xE2, 0xFF]]);
        assert_eq!([WHITE, TEXT, DIM, INK], [[0xF8, 0xFA, 0xFF], [0xC3, 0xD1, 0xE4], [0x93, 0xA3, 0xBB], [0x02, 0x03, 0x07]]);
        assert_eq!([SILVER_TOP, SILVER_BOT, WARN, ERROR], [[0xFF; 3], [0xCC, 0xDD, 0xF3], [0xF2, 0xD2, 0x9B], [0xF2, 0xA0, 0xA8]]);
        assert_eq!((BORDER_COVER, BORDER_HI_COVER, PILL_COVER, PILL_RIM_COVER, SCRIM_COVER), (0.60, 0.25, 0.15, 0.40, 0.55));
    }

    /// The accent is ice blue and the brand cold white.
    #[test]
    fn the_accent_is_ice_blue_and_the_mark_is_white() {
        for (name, c) in [("accent", ACCENT), ("deep", ACCENT_DEEP), ("border", BORDER), ("ground", GROUND), ("top", GROUND_TOP), ("edge", EDGE), ("lift", LIFT), ("line", LINE), ("track", TRACK), ("rim", RIM), ("sheet", SHEET)] {
            assert!(c[2] > c[1] && c[1] > c[0], "{name} {c:?}: blue over green over red");
        }
        assert_eq!((MARK, KNOB), (WHITE, WHITE));
        assert_ne!(MARK, ACCENT);
        assert!(luminance(ACCENT_DEEP) < luminance(ACCENT) && luminance(ACCENT) < luminance(WHITE));
    }

    /// The grounds let the game through and nothing that is read does: a ground is told by its colour.
    #[test]
    fn only_the_grounds_are_grounds() {
        for ground in [GROUND, GROUND_TOP, EDGE, LIFT, TRACK] {
            assert!(is_ground(ground), "{ground:?}");
        }
        for (name, c) in [("sheet", SHEET), ("line", LINE), ("rim", RIM), ("border", BORDER), ("accent", ACCENT), ("deep", ACCENT_DEEP), ("white", WHITE), ("text", TEXT), ("dim", DIM), ("ink", INK), ("silver", SILVER_BOT), ("warn", WARN), ("error", ERROR), ("scrim", SCRIM)] {
            assert!(!is_ground(c), "{name}");
        }
        let pools = [POOL_STREAMED, POOL_TEXTURES, POOL_COPIES, POOL_FED_HEAP, POOL_GEOMETRY, POOL_RAY_TRACING, POOL_BIND, POOL_FRAME_GEN, POOL_SHARPEN, POOL_UPLOAD, POOL_READ_BACK, POOL_DIAGNOSTICS, POOL_ALIAS, POOL_FREE, POOL_OTHER, POOL_SMALLER];
        // A warning's colour is a warning's alone.
        assert!(!pools.contains(&WARN) && !pools.contains(&ERROR));
        for (i, pool) in pools.iter().enumerate() {
            assert!(!is_ground(*pool) && !pools[..i].contains(pool), "pool {i}: {pool:?}");
            assert!(contrast(*pool, EDGE) >= 2.0, "pool {i} on the bar's ground: {:.2}", contrast(*pool, EDGE));
        }
    }

    /// Every text colour stays readable (WCAG 2.2 AA, 4.5:1) on every ground
    /// it is drawn on.
    #[test]
    fn should_keep_aa_contrast_when_text_sits_on_any_ground() {
        for ground in UNDER_TEXT {
            for (name, text) in [("white", WHITE), ("text", TEXT), ("dim", DIM), ("accent", ACCENT), ("deep", ACCENT_DEEP), ("warn", WARN), ("error", ERROR)] {
                let ratio = contrast(text, ground);
                assert!(ratio >= 4.5, "{name} on {ground:?}: {ratio:.2}");
            }
        }
        // A keycap's words on its own ground.
        assert!(contrast(TEXT, TRACK) >= 4.5, "{:.2}", contrast(TEXT, TRACK));
    }

    /// The words on the accent (the chosen value) and on the main button, at both ends of its silver.
    #[test]
    fn ink_reads_on_the_accent_and_on_the_silver() {
        for field in [ACCENT, ACCENT_DEEP, SILVER_TOP, SILVER_BOT, WHITE] {
            assert!(contrast(INK, field) >= 7.0, "{field:?}: {:.2}", contrast(INK, field));
        }
    }

    /// A control is told from its ground without its colour (WCAG 2.2, 1.4.11: 3:1): its outline on every ground, a
    /// switch that is on from one that is off, the knob on the track that is off and its ring on the one that is on.
    #[test]
    fn the_outline_of_a_control_stands_out_of_the_ground() {
        for ground in UNDER_TEXT {
            assert!(contrast(RIM, ground) >= 3.0, "{ground:?}: {:.2}", contrast(RIM, ground));
            assert!(contrast(ACCENT, ground) >= 3.0 && contrast(TRACK, ACCENT) >= 3.0);
        }
        assert!(contrast(KNOB, TRACK) >= 3.0, "{:.2}", contrast(KNOB, TRACK));
        assert!(contrast(KNOB_RING, ACCENT) >= 3.0 && contrast(KNOB_RING, KNOB) >= 3.0);
    }

    #[test]
    fn should_keep_hairlines_quiet_but_visible_when_on_the_ground() {
        for ground in [GROUND, GROUND_TOP, EDGE] {
            let ratio = contrast(LINE, ground);
            assert!((1.4..3.0).contains(&ratio), "{ground:?}: {ratio:.2}");
        }
    }
}
