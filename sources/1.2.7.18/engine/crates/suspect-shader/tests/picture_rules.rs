//! The rules for single programs of the picture: which programs they reach. A program that none of
//! them reaches keeps its key, and with it what the player's cache holds.

use std::collections::BTreeSet;
use std::path::PathBuf;

use suspect_shader::{Container, FourCC, emit, native};

/// The programs whose code a rule of `by_hash/code.rs` changes: the program, and the length and the
/// FNV-1a of its code, by which the rule finds it.
const BY_CODE: [(u64, usize, u64); 17] = [
    // the far trees and models
    (0x1c4b_3c05_47e3_e6fa, 21376, 0x0d55_91d8_3a5a_8bcb),
    (0x651c_3e09_4924_61e5, 11136, 0x0454_e1ad_b35e_9aac),
    (0x038b_dace_6570_bb21, 8832, 0x3038_4946_b5c4_c819),
    (0x508b_d37c_5156_bbe2, 8832, 0x9b23_a084_7bc3_2624),
    (0xa808_75c4_2562_d595, 19584, 0x3f88_2082_9385_7e16),
    (0x6798_8243_e32a_d516, 19584, 0xf37f_3f88_02d6_64ce),
    // the reflections' fade
    (0xf0c9_1b4d_2578_f5bf, 16512, 0xdba2_8495_e5b3_36c0),
    // the lamps' shadows
    (0xb1eb_5db3_61c1_0621, 9536, 0xb4e6_f7a4_f66f_a67a),
    (0xc078_2359_1d4c_66c0, 9536, 0xc068_29c0_7137_5be2),
    (0x07c9_3bfb_77fe_cebb, 36608, 0x9505_05c0_774f_7e5b),
    (0x559d_9f01_84e1_5fe3, 11648, 0x8cf4_fea5_e616_778d),
    (0x002e_93a6_cc2a_a355, 41664, 0x5690_0878_bb3a_ee8d),
    (0x0e64_f14f_ae06_0d04, 46144, 0x45c8_7111_6503_c504),
    (0x96cc_b14e_f981_fd85, 54848, 0x7d4f_6a98_8048_f8a5),
    (0xdbdb_f362_9872_7135, 72512, 0xb9d2_35c2_9630_452e),
    (0xeb9a_057a_81d1_8c42, 29632, 0x40c3_10aa_bce1_82f4),
    (0xe6ac_855a_4cdd_b16d, 32896, 0x342a_9848_c7dc_1377),
];

/// The programs that a rule names by their own hash: the reflections' cut-out surfaces
/// (`emit/sites/table`) and a lamp's shadow over the whole picture (`by_hash/whole.rs`).
const BY_NAME: [u64; 7] = [
    0x08e5_0a38_1bf0_a55d,
    0x0fa0_a1fc_b90a_8d21,
    0x381e_f164_94cc_782d,
    0x41d9_4341_5588_0e8a,
    0x6d7f_e774_5ab9_c6d8,
    0x8e5d_070d_8d47_93ea,
    0x4e81_6e1e_f600_ddcf,
];

#[test]
fn every_program_the_picture_rules_find_by_its_code_has_rules_in_the_table() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/emit/by_hash/code.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let flat: String = text.split_whitespace().collect();
    for (program, len, fnv) in BY_CODE {
        let hex = format!("{fnv:016x}");
        let key = format!("len:{len},fnv:0x{}_{}_{}_{},", &hex[..4], &hex[4..8], &hex[8..12], &hex[12..]);
        let plain = format!("len:{len},fnv:0x{hex},");
        assert!(flat.contains(&key) || flat.contains(&plain), "{program:016x}: no rule by {len} and {fnv:#018x}");
    }
    let named: BTreeSet<u64> = BY_CODE.iter().map(|r| r.0).chain(BY_NAME).collect();
    assert_eq!(named.len(), BY_CODE.len() + BY_NAME.len(), "a program twice");
}

/// Containers that differ only around the code share a rule: none of the title's others does.
#[test]
#[ignore = "requires SUSPECT_DETERMINISM_CORPUS, a folder with the title's programs as <hash>.dxbc"]
fn the_picture_rules_reach_the_programs_they_name_and_no_other() {
    let dir = PathBuf::from(std::env::var_os("SUSPECT_DETERMINISM_CORPUS").expect("SUSPECT_DETERMINISM_CORPUS must be set"));
    emit::set_host_max_wave(32);
    let mut reached = BTreeSet::new();
    let mut seen = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| u64::from_str_radix(s, 16).ok()) else { continue };
        let raw = std::fs::read(&path).unwrap();
        let Ok(container) = Container::parse(&raw) else { continue };
        let Some(dxil) = container.part(FourCC::DXIL) else { continue };
        let Ok(programs) = native::native_programs(dxil.data) else { continue };
        seen += 1;
        for program in programs {
            let key = (program.code.len(), emit::code_key(&program.code));
            if BY_CODE.iter().any(|r| (r.1, r.2) == key) {
                assert!(program.patched_code() != program.code, "{name:016x}: its rules change nothing");
                reached.insert(name);
            }
        }
    }
    let named: BTreeSet<u64> = BY_CODE.iter().map(|r| r.0).collect();
    assert_eq!(reached, named, "of {seen} programs");
    assert!(seen > 1000, "{seen} programs are too few to tell");
}
