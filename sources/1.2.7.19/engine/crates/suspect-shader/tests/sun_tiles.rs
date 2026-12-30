//! The two programs that pack two numbers of four bits into a sun tile's byte: the rules of
//! `code.rs` keep the upper one from running over (dark squares of 16x16 pixels in sunlight).
//!
//! The rules are read from the text of `code.rs`, as in `reflection_cache.rs`, and so tied to
//! its layout: each rule starts at `Code {` and has a field a line.

use suspect_shader::gfx10::decode;

/// `(from, to, word)` of every rule of `code.rs` for the code of `len` bytes whose key is `fnv`.
fn rules(len: &str, fnv: &str) -> Vec<(usize, usize, u32)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/emit/by_hash/code.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let hex = |rule: &str, field: &str| {
        let value = rule.split(field).nth(1).unwrap().split(',').next().unwrap();
        u32::from_str_radix(&value.trim().trim_start_matches("0x").replace('_', ""), 16).unwrap()
    };
    text.split("Code {")
        .skip(1)
        .filter(|rule| rule.contains(&format!("fnv: {fnv},")))
        .map(|rule| {
            assert!(rule.contains(&format!("len: {len},")) && rule.contains("every_host: true,"), "{fnv}");
            (hex(rule, "from: ") as usize, hex(rule, "to: ") as usize, hex(rule, "words: &["))
        })
        .collect()
}

fn text(word: u32) -> String {
    let bytes: Vec<u8> = [word, 0xBF81_0000].iter().flat_map(|w| w.to_le_bytes()).collect(); // s_endpgm
    let insts = decode(&bytes).unwrap();
    assert_eq!(insts.len(), 2, "one instruction of one word");
    insts[0].text(true)
}

#[test]
fn a_sun_tiles_upper_number_keeps_its_four_bits() {
    for (len, fnv, shift, or, mask, pack) in [
        (
            "7424",
            "0x7c6d_ae8c_1b0c_607b", // 2f03a2df10503cef
            (0x1330, 0x8F09_8414, "s_lshl_b32 s9, s20, 4"),
            (0x1354, 0x882E_0908, "s_or_b32 s46, s8, s9"),
            "s_and_b32 s9, s20, 15",
            "s_lshl4_add_u32 s46, s9, s8",
        ),
        (
            "5376",
            "0xef59_5edc_73bc_edba", // 6298cb5bfeb38e94
            (0xc6c, 0x8F0B_8410, "s_lshl_b32 s11, s16, 4"),
            (0xca4, 0x882C_0B0A, "s_or_b32 s44, s10, s11"),
            "s_and_b32 s11, s16, 15",
            "s_lshl4_add_u32 s44, s11, s10",
        ),
    ] {
        // The instructions replaced have the same registers and one word each.
        assert_eq!((text(shift.1), text(or.1)), (shift.2.to_owned(), or.2.to_owned()));
        let rules = rules(len, fnv);
        let places: Vec<(usize, usize)> = rules.iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(places, [(shift.0, shift.0 + 4), (or.0, or.0 + 4)], "{fnv}");
        assert_eq!((text(rules[0].2), text(rules[1].2)), (mask.to_owned(), pack.to_owned()));
    }
}

/// What the two instructions make of the numbers, against the title's own, whose byte runs over
/// with a fifth bit in the upper one.
#[test]
fn the_two_numbers_stay_apart() {
    for (upper, lower) in (0..64u32).flat_map(|u| (0..16u32).map(move |l| (u, l))) {
        let byte = ((upper & 15) << 4) + lower;
        assert_eq!((byte >> 4, byte & 15), (upper & 15, lower));
        if upper < 16 {
            assert_eq!(byte, (upper << 4) | lower, "as the title has it");
        }
    }
}
