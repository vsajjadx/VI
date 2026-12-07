//! Everything specific to the title: its container formats, build
//! identities, and the hooks we place in its code (located by per-build
//! offsets or byte-pattern signatures).

pub mod hooks;
pub mod mips;
pub mod prompts;
pub mod settings;
pub mod sgd5;
pub mod subrender;

/// A specific build of the title executable we know how to run.
#[derive(Debug, Clone, Copy)]
pub struct KnownBuild {
    /// Our own label, e.g. "1.0.0 retail".
    pub label: &'static str,
    /// BLAKE3 of the original executable, hex.
    pub blake3: &'static str,
    /// Checked offsets for the button prompt hook.
    pub key_prompts: prompts::HookOffsets,
}

/// Builds we support.
pub const KNOWN_BUILDS: &[KnownBuild] = &[KnownBuild {
    label: "Xbox Series master",
    blake3: "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    key_prompts: prompts::HookOffsets {
        movie_address_builder: prompts::PointerOffset(0x62f_3388),
        string_assign: prompts::CodeOffset(0xeb_ba60),
    },
}];

/// Exact local 1.0.2.1 variant previously audited in VI. For the new
/// engine, all 125 explicit Function/Load signatures, including both new
/// entries, matched this executable. This selects only the hook layout;
/// the loader and cache must retain the actual original hash.
pub const LOCAL_1_0_2_1: &str = "a874ba1441252ae17a8e799b38debc129a8c45f31d539793e8fa59a2edc949a6";
pub const STOCK_1_0_2_1: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

pub fn layout_hash(actual: &str) -> &str {
    if actual.eq_ignore_ascii_case(LOCAL_1_0_2_1) {
        STOCK_1_0_2_1
    } else {
        actual
    }
}

#[cfg(test)]
mod local_layout_tests {
    use super::*;

    #[test]
    fn exact_local_build_has_required_tables() {
        let layout = layout_hash(LOCAL_1_0_2_1);
        assert_eq!(layout, STOCK_1_0_2_1);
        assert!(identify(layout).is_some());
        assert!(hooks::hooks(layout).and_then(|h| h.pieces).is_some());
        assert!(mips::mips(layout).is_some());
    }

    #[test]
    fn stock_and_unrecognized_hashes_are_not_rewritten() {
        assert_eq!(layout_hash(STOCK_1_0_2_1), STOCK_1_0_2_1);
        let unknown = format!("{}0", &LOCAL_1_0_2_1[..63]);
        assert_eq!(layout_hash(&unknown), unknown.as_str());
        assert!(identify(layout_hash(&unknown)).is_none());
    }
}

/// Looks up a build by the BLAKE3 hash of its executable.
pub fn identify(blake3_hex: &str) -> Option<&'static KnownBuild> {
    KNOWN_BUILDS
        .iter()
        .find(|b| b.blake3.eq_ignore_ascii_case(blake3_hex))
}
