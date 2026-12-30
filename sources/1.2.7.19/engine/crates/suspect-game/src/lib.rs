//! Everything specific to the title: its container formats, build
//! identities, and the hooks we place in its code (located by per-build
//! offsets or byte-pattern signatures).

pub mod addon_records;
pub mod cull_area;
pub mod hooks;
pub mod mips;
pub mod phone_exposure;
pub mod population;
pub mod prompts;
pub mod seed_pipelines;
pub mod settings;
pub mod sgd5;
pub mod spatial_audio;
pub mod subrender;

/// A specific build of the title executable we know how to run.
#[derive(Debug, Clone, Copy)]
pub struct KnownBuild {
    /// Our own label, e.g. "1.0.0 retail".
    pub label: &'static str,
    /// BLAKE3 of the original executable, hex.
    pub blake3: &'static str,
    /// Original Series X UI allocation, checked before the selected output is applied.
    pub ui_pool_x_bytes: u32,
    /// Checked offsets for the button prompt hook.
    pub key_prompts: prompts::HookOffsets,
    /// The script dispatch slot and pause Exit binding verified on build 1.0.2.1.
    pub has_native_pause_exit: bool,
    /// Pipeline keys its draws asked for in earlier runs.
    pub seed_pipelines: seed_pipelines::SeedPipelines,
}

/// Builds we support.
const SERIES_X_1021_KNOWN_BUILDS: KnownBuild = KnownBuild {
    ui_pool_x_bytes: 0x0400_0000,
    label: "Xbox Series master",
    blake3: "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    key_prompts: prompts::HookOffsets {
        movie_address_builder: prompts::PointerOffset(0x62f_3388),
        string_assign: prompts::CodeOffset(0xeb_ba60),
        class_lookup: prompts::CodeOffset(0x58f_2b90),
        class_lookup_entry: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x60],
    },
    has_native_pause_exit: true,
    seed_pipelines: seed_pipelines::XBOX_SERIES_MASTER,
};

// This installation has a distinct file identity and the same verified layout.
const VI_LOCAL_ID: &str = "a874ba1441252ae17a8e799b38debc129a8c45f31d539793e8fa59a2edc949a6";

pub const KNOWN_BUILDS: &[KnownBuild] = &[
    SERIES_X_1021_KNOWN_BUILDS,
    KnownBuild {
        label: "Series X 1.0.2.1 (VI local)",
        blake3: VI_LOCAL_ID,
        ui_pool_x_bytes: 0x0120_0000,
        ..SERIES_X_1021_KNOWN_BUILDS
    },
];

/// Looks up a build by the BLAKE3 hash of its executable.
pub fn identify(blake3_hex: &str) -> Option<&'static KnownBuild> {
    KNOWN_BUILDS
        .iter()
        .find(|b| b.blake3.eq_ignore_ascii_case(blake3_hex))
}

#[cfg(test)]
#[test]
fn separate_series_x_variants() {
    for build in KNOWN_BUILDS {
        let id = build.blake3;
        assert_eq!(identify(id).unwrap().blake3, id);
        assert!(hooks::hooks(id).is_some());
        assert!(mips::mips(id).is_some());
    }
    assert_ne!(KNOWN_BUILDS[0].blake3, VI_LOCAL_ID);
    assert_eq!(identify(VI_LOCAL_ID).unwrap().label, "Series X 1.0.2.1 (VI local)");
    let other = "0".repeat(64);
    assert!(identify(&other).is_none());
    assert!(hooks::hooks(&other).is_none());
    assert!(mips::mips(&other).is_none());
}

#[cfg(test)]
#[test]
fn local_backbuffer_budget() {
    let get = |id: &str| identify(id).unwrap().ui_pool_x_bytes;
    assert_eq!(get(KNOWN_BUILDS[0].blake3), 64 << 20);
    assert_eq!(get(VI_LOCAL_ID), 18 << 20);
}
