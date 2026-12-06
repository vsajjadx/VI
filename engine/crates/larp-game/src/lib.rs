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

/// Layout identity for the locally audited 1.0.2.1 executable. Keep the
/// real original hash for loader and cache identity. Only this exact local
/// hash is recognized. All 123 explicit Function/Load signatures and ten
/// additional signatures matched. The local Series X UI pool immediate differs;
/// run.rs uses a separate byte-checked patch before starting that profile.
/// Series X remains experimental; stock equivalence is not claimed.
pub const LOCAL_1_0_2_1: &str = "a874ba1441252ae17a8e799b38debc129a8c45f31d539793e8fa59a2edc949a6";
pub const STOCK_1_0_2_1: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

pub fn layout_hash(actual: &str, _series_s: bool) -> &str {
    if actual.eq_ignore_ascii_case(LOCAL_1_0_2_1) { STOCK_1_0_2_1 } else { actual }
}

#[cfg(test)]
mod layout_compat_tests {
    use super::*;
    #[test]
    fn exact_local_build_maps_to_audited_layout_for_both_profiles() {
        assert_eq!(layout_hash(LOCAL_1_0_2_1, true), STOCK_1_0_2_1);
        assert_eq!(layout_hash(LOCAL_1_0_2_1, false), STOCK_1_0_2_1);
        assert_eq!(layout_hash(STOCK_1_0_2_1, false), STOCK_1_0_2_1);
        assert!(identify(layout_hash(LOCAL_1_0_2_1, true)).is_some());
        assert!(hooks::hooks(layout_hash(LOCAL_1_0_2_1, true)).and_then(|h|h.pieces).is_some());
        assert!(mips::mips(layout_hash(LOCAL_1_0_2_1, true)).is_some());
        let unknown = format!("{}0", &LOCAL_1_0_2_1[..63]);
        assert_eq!(layout_hash(&unknown, true),unknown);
        assert_eq!(layout_hash(&unknown, false),unknown);
        assert!(identify(layout_hash(&unknown, true)).is_none());
    }
}

/// Looks up a build by the BLAKE3 hash of its executable.
pub fn identify(blake3_hex: &str) -> Option<&'static KnownBuild> {
    KNOWN_BUILDS
        .iter()
        .find(|b| b.blake3.eq_ignore_ascii_case(blake3_hex))
}
