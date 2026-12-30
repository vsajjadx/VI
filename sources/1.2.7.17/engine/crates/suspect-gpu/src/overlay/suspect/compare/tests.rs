use super::*;

fn shot(width: u32, height: u32, pixel: impl Fn(u32, u32) -> Rgb) -> Shot {
    let rgb = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
    Shot { width, height, rgb }
}

fn words(changes: usize) -> Words {
    let side = |name: &str, fps: &str| Side { name: name.into(), fps: fps.into(), card: format!("{fps} ms") };
    let change = |i| Change { name: format!("option {i}"), before: format!("old {i}"), after: format!("new {i}") };
    Words {
        sides: [side("Before", "71"), side("After", "58")],
        changed: "What changes".into(),
        changes: (0..changes).map(change).collect(),
        more: "+2 more".into(),
        place: "The same place".into(),
        foot: "Two seconds here".into(),
        edition: "Edition".into(),
    }
}

fn pixel(shot: &Shot, x: u32, y: u32) -> Rgb {
    let at = (y * shot.width + x) as usize * 3;
    [shot.rgb[at], shot.rgb[at + 1], shot.rgb[at + 2]]
}

const RED: Rgb = [200, 30, 30];
const BLUE: Rgb = [30, 30, 200];

/// The screens the game is played at: a deck's, the usual ones, wide and very wide.
const SCREENS: [(u32, u32); 7] = [(1280, 800), (1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160), (5120, 1440), (1024, 768)];

#[test]
fn each_half_and_each_cut_out_is_from_its_own_frame() {
    for (width, height) in SCREENS {
        let made = compose(&shot(width, height, |_, _| RED), &shot(width, height, |_, _| BLUE), &words(2)).unwrap();
        let plan = Plan::of(width, height).unwrap();
        assert_eq!((made.width, made.height), (plan.width, plan.height));
        assert_eq!(made.rgb.len(), (made.width * made.height * 3) as usize);
        assert_eq!((made.width, plan.main), (width.min(1920), (height as f32 * width.min(1920) as f32 / width as f32) as u32));
        // Both sides of the line, at the top, the middle (beside its handle) and the bottom of the large picture.
        for share in [0.3f32, 0.5, 0.95] {
            let y = plan.main as f32 * share;
            let line = plan.line();
            let away = 24.0 * plan.s;
            let sides = [(line - away, RED), (line + away, BLUE), (2.0, RED), (plan.width as f32 - 3.0, BLUE)];
            for (x, colour) in sides {
                assert_eq!(pixel(&made, x as u32, y as u32), colour, "{width}x{height} at {x}, {y}");
            }
        }
        for (at, colour) in plan.cuts.into_iter().zip([RED, BLUE]) {
            for (x, y) in [(plan.cut[0] / 2, plan.cut[1] / 2), (plan.cut[0] - 6, plan.cut[1] - 6), (6, plan.cut[1] - 6)] {
                assert_eq!(pixel(&made, at[0] + x, at[1] + y), colour, "{width}x{height}: the cut-out at {at:?}, {x} {y}");
            }
        }
    }
}

/// Nothing goes past the picture, and the two cut-outs neither touch nor leave their margins.
#[test]
fn everything_fits_at_every_size() {
    for (width, height) in SCREENS {
        let plan = Plan::of(width, height).unwrap();
        let [left, right] = plan.cuts;
        assert!(left[0] + plan.cut[0] < right[0], "{width}x{height}: the cut-outs touch");
        assert!(right[0] + plan.cut[0] < plan.width && left[1] + plan.cut[1] < plan.height);
        assert_eq!(plan.cut, plan.piece.map(|side| side * plan.zoom), "whole pixels only");
        assert!(plan.piece[0] <= width && plan.piece[1] <= height / 2);
        // The line is down the middle: each side has its half.
        assert_eq!(plan.line() * 2.0, plan.width as f32, "{width}x{height}");
    }
}

#[test]
fn a_piece_of_the_frame_is_shown_pixel_for_pixel() {
    // A different colour for each pixel of a small area, so that a shift of one is seen.
    let fine = |x: u32, y: u32| [(x % 251) as u8, (y % 241) as u8, ((x * 7 + y * 13) % 239) as u8];
    for (width, height, zoom) in [(1920, 1080, 2), (2560, 1440, 2), (3840, 2160, 1)] {
        let frame = shot(width, height, fine);
        let plan = Plan::of(width, height).unwrap();
        assert_eq!((plan.zoom, zoom_of(width)), (zoom, zoom));
        let at = [100, 60];
        let mut pixels = vec![[0; 3]; (plan.width * plan.height) as usize];
        cut_out(&mut pixels, &plan, &frame, at, plan.cuts[1]);
        let [left, top] = plan.cuts[1];
        let made = |x: u32, y: u32| pixels[((top + y) * plan.width + left + x) as usize];
        // Its four sides, past the round corners, and inside it.
        for (x, y) in [(20, 0), (21, 0), (0, 20), (plan.cut[0] - 1, plan.cut[1] - 21), (plan.cut[0] - 21, plan.cut[1] - 1), (301, 77)] {
            assert_eq!(made(x, y), fine(at[0] + x / zoom, at[1] + y / zoom), "{width}x{height} at {x} {y}");
        }
        // Nothing in the corners, which are round, nor over it.
        for (x, y) in [(0, 0), (plan.cut[0] - 1, 0), (0, plan.cut[1] - 1), (plan.cut[0] - 1, plan.cut[1] - 1)] {
            assert_eq!(made(x, y), [0; 3], "{width}x{height}: the corner at {x} {y}");
        }
        assert_eq!(pixels[((top - 1) * plan.width + left + 40) as usize], [0; 3], "nothing over it");
    }
}

#[test]
fn a_smaller_picture_is_the_mean_of_what_it_covers() {
    // Columns of 0 and 200 become an even 100, at half the size; the size of the frame itself is a copy.
    let columns = shot(64, 32, |x, _| if x % 2 == 0 { [0; 3] } else { [200; 3] });
    assert!(shrunk(&columns, 32, 16).iter().all(|&p| p == [100; 3]));
    assert_eq!(shrunk(&columns, 64, 32).into_flattened(), columns.rgb);
    // Three to two: each takes one whole pixel and half of the middle one.
    let three = Shot { width: 3, height: 1, rgb: vec![0, 0, 0, 90, 90, 90, 240, 240, 240] };
    assert_eq!(shrunk(&three, 2, 1), [[30; 3], [190; 3]]);
    // An even colour stays what it is at any ratio.
    assert!(shrunk(&shot(997, 331, |_, _| RED), 640, 213).iter().all(|&p| p == RED));
}

/// The place with the most detail in both: what one frame alone has, such as a car that went by, does not count.
#[test]
fn the_piece_is_where_both_frames_have_detail() {
    let (width, height) = (1920, 1080);
    let within = |x: u32, y: u32, [left, top]: [u32; 2]| (left..left + 380).contains(&x) && (top..top + 220).contains(&y);
    let checks = |x: u32, y: u32| if (x / 2 + y / 2) % 2 == 0 { [20; 3] } else { [230; 3] };
    let (both, one) = ([1200, 500], [300, 300]);
    let frame = |places: Vec<[u32; 2]>| shot(width, height, move |x, y| if places.iter().any(|&p| within(x, y, p)) { checks(x, y) } else { [90; 3] });
    let piece = Plan::of(width, height).unwrap().piece;
    let at = busiest(&frame(vec![both]), &frame(vec![one, both]), piece);
    let covers = |at: [u32; 2], place: [u32; 2]| at[0] < place[0] + 380 && place[0] < at[0] + piece[0] && at[1] < place[1] + 220 && place[1] < at[1] + piece[1];
    assert!(covers(at, both) && !covers(at, one), "{at:?}");
    // With nothing to choose by, the middle; and always inside the frame.
    let even = shot(width, height, |_, _| RED);
    let at = busiest(&even, &even, piece);
    assert!(at[0].abs_diff((width - piece[0]) / 2) < 60 && at[1] < height - piece[1], "{at:?}");
}

#[test]
fn what_cannot_be_put_together_makes_no_picture() {
    let (small, large) = (shot(1280, 720, |_, _| RED), shot(1920, 1080, |_, _| BLUE));
    assert!(compose(&small, &large, &words(1)).is_none(), "two sizes");
    let mut short = large.clone();
    short.rgb.pop();
    assert!(compose(&large, &short, &words(1)).is_none(), "a buffer that is short");
    let tiny = shot(320, 180, |_, _| RED);
    assert!(compose(&tiny, &tiny, &words(1)).is_none(), "too small to be read");
    let none = Shot { width: 0, height: 0, rgb: Vec::new() };
    assert!(compose(&none, &none, &words(1)).is_none());
}

/// A made-up frame of a game: a sky at dusk, a town with its windows lit and the ground before it. `fine`: as sharp
/// as its size; else as one rendered at a third of it.
fn game(width: u32, height: u32, fine: bool) -> Shot {
    let step = if fine { 1 } else { 3 };
    shot(width, height, move |x, y| {
        let (x, y) = (x / step * step, y / step * step);
        // In the units of a 1080p frame, so that every size shows the same scene.
        let by = 1920.0 / width as f32;
        let (u, v) = (x as f32 * by, y as f32 * by);
        let ground = 700.0 + 30.0 * (u / 210.0).sin() + 14.0 * (u / 67.0).sin();
        let block = (u / 80.0) as u32;
        let top = 640.0 - (block.wrapping_mul(2_654_435_761) >> 24) as f32 * 1.5;
        if v > ground {
            let lit = 34 + ((u + v * 2.0) as u32 / 9 % 2) as u8 * 16;
            [lit / 2, lit, lit / 2 + 12]
        } else if v > top && u % 80.0 > 12.0 {
            if (u as u32 / 6) % 3 == 0 && (v as u32 / 9) % 2 == 0 { [250, 214, 140] } else { [30, 40, 62] }
        } else {
            let down = (v / 700.0).clamp(0.0, 1.0).powf(1.6);
            [24.0 + 216.0 * down, 44.0 + 126.0 * down, 92.0 + 28.0 * down].map(|c| c as u8)
        }
    })
}

/// With `SUSPECT_UI_SNAPSHOT` (a folder) the picture of two made-up frames is written there, as a 1080p and a 720p
/// output make it, with the words of the menu's catalog (`SUSPECT_UI_SNAPSHOT_LANGUAGE`: in that language).
#[test]
fn a_picture_is_written_where_asked() {
    let Ok(dir) = std::env::var("SUSPECT_UI_SNAPSHOT") else { return };
    // The language is the whole process's, and the other tests read English: a process of its own.
    if let Ok(language) = std::env::var("SUSPECT_UI_SNAPSHOT_LANGUAGE") {
        if crate::overlay::ingame::tests::run_in_child_of("overlay::suspect::compare::tests", "a_picture_is_written_where_asked") {
            return;
        }
        suspect_core::i18n::set_language(Some(&language));
    }
    let spanish = suspect_core::i18n::language() == "es";
    let (t, say) = (suspect_core::i18n::own::text, suspect_core::i18n::own::format);
    let side = |key: &str, fps: &str, card: &str| Side { name: t(key).to_owned(), fps: fps.into(), card: say("compare.card_time", &[&card]) };
    let options: [[&str; 3]; 6] = if spanish {
        [
            ["Escalador", "DLSS Calidad", "DLSS Rendimiento"],
            ["Trazado de rayos", "Completo", "Medio"],
            ["Generaci\u{00F3}n de fotogramas", "Desactivada", "2x"],
            ["Detalle de texturas", "Alto", "Medio"],
            ["Sombras", "Ultra", "Altas"],
            ["Niebla", "Alta", "Baja"],
        ]
    } else {
        [
            ["Upscaler", "DLSS Quality", "DLSS Performance"],
            ["Ray tracing", "Full", "Medium"],
            ["Frame generation", "Off", "2x"],
            ["Texture detail", "High", "Medium"],
            ["Shadows", "Ultra", "High"],
            ["Fog", "High", "Low"],
        ]
    };
    for (width, height) in [(1920, 1080), (1280, 720)] {
        let words = Words {
            sides: [side("compare.side_before", "41", "22.5"), side("compare.side_after", "63", "14.8")],
            changed: t("compare.changed").to_owned(),
            changes: options.iter().map(|[name, before, after]| Change { name: (*name).into(), before: (*before).into(), after: (*after).into() }).collect(),
            more: say("compare.more", &[&(options.len() - MOST)]),
            place: t(if zoom_of(width) > 1 { "compare.place" } else { "compare.place_real" }).to_owned(),
            foot: t("compare.figures").to_owned(),
            edition: format!("{} {}", crate::branding::EDITION.to_uppercase(), crate::branding::VERSION),
        };
        let made = compose(&game(width, height, false), &game(width, height, true), &words).unwrap();
        let path = std::path::Path::new(&dir).join(format!("f3-compare-{height}p-{}.png", suspect_core::i18n::language()));
        std::fs::write(path, crate::capture::photo::png(&made)).unwrap();
    }
}

#[test]
fn both_sides_figures_and_every_change_are_named() {
    let plan = Plan::of(2560, 1440).unwrap();
    let said = |changes: usize| layout(&plan, [300, 300], 2560, &words(changes)).texts();
    let few = said(2);
    for text in ["BEFORE", "AFTER", "71", "58", "71 ms", "58 ms", "FPS", "WHAT CHANGES", "option 0", "old 0", "new 0", "option 1", "THE SAME PLACE", "Two seconds here", "SUSPECT\nEdition"] {
        assert!(few.contains(text), "{text} is missing: {few}");
    }
    assert!(!few.contains("+2 more") && !few.contains("VICTORY"), "{few}");
    // Past four, the rest are counted.
    let many = said(MOST + 2);
    assert!(many.contains("option 3") && !many.contains("option 4") && many.contains("+2 more"), "{many}");
    // The card's time is left out where the card gave none.
    let mut quiet = words(1);
    quiet.sides[0].card.clear();
    assert!(!layout(&plan, [0, 0], 2560, &quiet).texts().contains("71 ms"));
}
