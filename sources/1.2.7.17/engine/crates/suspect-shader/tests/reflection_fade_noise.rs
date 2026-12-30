//! The noise CS_GenerateMaterialMasks fades reflections with, by the rules of `code.rs`:
//! nine places read `frame & 7`, and the rules make each of them read the whole frame number.
//!
//! Here, not in `src/`, and read from the text of the data file, as `reflection_cache.rs`
//! does and for the reason it gives.

use std::path::Path;

/// The words of the program's rules: where each goes, and the word.
fn rules() -> Vec<(usize, u32)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/emit/by_hash/code.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let hex = |rule: &str, key: &str| {
        let digits = rule.split(key).nth(1).unwrap().trim_start_matches("0x");
        let end = digits.find([',', ']']).unwrap();
        u32::from_str_radix(&digits[..end].replace('_', ""), 16).unwrap()
    };
    text.split("Code {")
        .filter(|rule| rule.contains("fnv: 0xdba2_8495_e5b3_36c0,"))
        .map(|rule| {
            let (from, to) = (hex(rule, "from: "), hex(rule, "to: "));
            assert_eq!(to, from + 4);
            (from as usize, hex(rule, "words: &["))
        })
        .collect()
}

#[test]
fn every_read_of_the_frame_takes_the_whole_number() {
    let rules = rules();
    assert_eq!(
        rules.iter().map(|r| r.0).collect::<Vec<_>>(),
        [0x32ac, 0x3368, 0x3428, 0x3690, 0x374c, 0x37fc, 0x39c8, 0x3a84, 0x3b34]
    );
    for (at, word) in rules {
        // The decoder reads up to an s_endpgm.
        let code = [word, 0xBF81_0000].map(u32::to_le_bytes).concat();
        let code = suspect_shader::gfx10::decode(&code).unwrap();
        let text = code[0].text(true);
        assert!(
            text.starts_with("s_mov_b32 s") && text.ends_with(", s48"),
            "{at:#x}: {text}"
        );
    }
}

/// The program's noise at a pixel. It adds 4 to the frame number it reads and converts the low
/// byte of the sum.
fn noise(x: f32, y: f32, frame: u32) -> f32 {
    let shift = 5.588238 * ((frame + 4) & 0xff) as f32;
    (52.982_918 * (0.067_110_56 * (x + shift) + 0.005_837_15 * (y + shift)).fract()).fract()
}

/// The largest gap, over a block of pixels, between a fade and the share of frames that pass it
/// when only one frame in `stride` is seen, as a jitter position of a cycle that long sees them:
/// what is left on screen of the noise.
fn worst_gap(stride: u32, read: fn(u32) -> u32) -> f32 {
    let mut worst = 0.0f32;
    for (x, y) in (0..64).flat_map(|y| (0..64).map(move |x| (x as f32 + 0.5, y as f32 + 0.5))) {
        for fade in [0.25, 0.5, 0.75] {
            let passes = (0..8).filter(|n| fade > noise(x, y, read(n * stride))).count();
            worst = worst.max((passes as f32 / 8.0 - fade).abs());
        }
    }
    worst
}

#[test]
fn the_noise_averages_to_the_fade_at_every_jitter_position() {
    // The shortest cycles suspect-gpu asks the title for: without DLSS, with it, with Ray
    // Reconstruction (`dlss::jitter_phase_count_for`).
    for stride in [8, 16, 32] {
        let (title, ours) = (worst_gap(stride, |f| f & 7), worst_gap(stride, |f| f));
        assert!(title >= 0.75, "{stride}: {title}");
        assert!(ours <= 0.26, "{stride}: {ours}");
    }
}
