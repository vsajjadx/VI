//! Xbox Series shaders to host shaders.
//!
//! An Xbox Series shader is a standard DXBC container ([`dxbc`]). Its `DXIL`
//! part ([`dxil`]) may carry Xbox additions around the LLVM bitcode: an
//! `XDAT` table before it indexing blobs after it, among them `xbop`
//! (compiler options) and the zlib-compressed GFX10 code. The bitcode may use
//! console-only intrinsics, so the GFX10 code is translated in general.

pub mod bvh;
pub mod dxbc;
pub mod det;
pub mod dxil;
pub mod emit;
pub mod gfx10;
pub mod io;
pub mod ir;
pub mod native;
pub mod resource;
pub mod spill;
pub mod structure;
mod tile_alloc;

pub use dxbc::{Container, FourCC, Part};
pub use dxil::{DxilProgram, ShaderKind, XboxExtras};
pub use native::{
    HwStage, NativeProgram, ResourceType, RootParam, RootType, UsedResource, native_programs,
};

// Adapted from hodenbaer's #1505 (bbc4959765855a2c1938f800e5d4c37eae6aa3af).
/// Pipeline workers catch translation panics and reuse the thread. Restore
/// each temporary mode on unwind too, before another shader can inherit it.
pub(crate) fn with_translation_setting<T: Copy + 'static, R>(
    key: &'static std::thread::LocalKey<std::cell::Cell<T>>,
    value: T,
    f: impl FnOnce() -> R,
) -> R {
    struct Restore<'a, T: Copy>(&'a std::cell::Cell<T>, T);
    impl<T: Copy> Drop for Restore<'_, T> {
        fn drop(&mut self) {
            self.0.set(self.1);
        }
    }

    key.with(|cell| {
        let _restore = Restore(cell, cell.replace(value));
        f()
    })
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ShaderError {
    #[error("not a DXBC container")]
    NotDxbc,
    #[error("malformed shader: {0}")]
    Malformed(&'static str),
    #[error("GFX10 code at {offset:#x}: {reason}")]
    Isa { offset: usize, reason: &'static str },
    /// Valid code the translator cannot handle yet: an opcode name or a construct.
    #[error("GFX10 code at {offset:#x}: {what} is not supported")]
    Unsupported { offset: usize, what: &'static str },
}

include!(concat!(env!("OUT_DIR"), "/translator_digest.rs"));

/// The translator's own sources under `src/`, normalized into [`TRANSLATOR_DIGEST`]: what a
/// translation kept on disk is keyed by (`suspect-gpu` `shader_cache`).
pub fn sources() -> &'static [&'static str] {
    SOURCE_LIST
}

/// Sources reached only by programs a gate in [`emit::rules_for`] admits: each one's
/// [`SCOPED_DIGESTS`] entry keys only those programs.
pub fn scoped_sources() -> &'static [&'static str] {
    SCOPED_SOURCE_LIST
}

/// The rules by hash tables, keyed by their values per program ([`emit::rules_for`]).
pub fn data_sources() -> &'static [&'static str] {
    DATA_SOURCE_LIST
}

/// Test-only and host-only sources that no translation runs.
pub fn aux_sources() -> &'static [&'static str] {
    AUX_SOURCE_LIST
}

/// The switches the translation of a shader reads (`SUSPECT_...`): part of
/// what a kept translation was made with.
pub const SWITCHES: &[&str] = &[
    "SUSPECT_ABI_WIDE_LOADS",
    "SUSPECT_BLACKWELL_REG_OPT",
    "SUSPECT_BLACKWELL_REG_TABLE",
    "SUSPECT_BOUNDED_LOOPS",
    "SUSPECT_E3_DEMAND_SINK",
    "SUSPECT_E3_FMAD_CONTRACT",
    "SUSPECT_E3_LOAD_VEC_WIDE",
    "SUSPECT_E3_MESH_FOLD_DYN",
    "SUSPECT_E3_NATIVE_F16_EXT",
    "SUSPECT_E3_UNIFORM_VIEWID",
    "SUSPECT_EXEC_CLEANUP",
    "SUSPECT_W32_PRESSURE_HOIST",
    "SUSPECT_LEGACY_MUL_ZERO_SIGN",
    "SUSPECT_W32_PRESSURE_V2",
    "SUSPECT_NV_UNIFORM_SIZE_VIEW",
    "SUSPECT_F16_SSA",
    "SUSPECT_FLM_FMAD",
    "SUSPECT_W32_CBV_REMAT",
    "SUSPECT_LANE_GUARD_DEMAND",
    "SUSPECT_W4_BYTE_LOOP",
    "SUSPECT_W4_EARLY_COUNTS",
    "SUSPECT_MESH_GUARD_MERGE",
    "SUSPECT_W4_TABLE_SPAN",
    "SUSPECT_W4_CLIFF",
    "SUSPECT_CS_PROMO_CAP",
    "SUSPECT_CS_SPACE4_MIN_INSTS",
    "SUSPECT_GFX_ULDC_PS_S2_CAP",
    "SUSPECT_GFX_ULDC_S3",
    "SUSPECT_PS_SPACE4",
    "SUSPECT_PS_SPACE4_MAX_INPUTS",
    "SUSPECT_STATIC_VIEW_PROMO",
    "SUSPECT_CS_CANON_ROOT",
    "SUSPECT_CS_S23_SINGLE_BANK",
    "SUSPECT_CS_SINGLE_ROOT",
    "SUSPECT_FLAT_TABLE_ULDC",
    "SUSPECT_GFX_STATIC_SAMPLER_ROOT",
    "SUSPECT_HOST_NATIVE_16BIT",
    "SUSPECT_PROMO_CBV_ULDC",
    "SUSPECT_PROMO_WINDOW",
    "SUSPECT_QUAD_BRANCHES",
    "SUSPECT_ULDC_COMPUTE_ONLY",
    "SUSPECT_BVH_FENCES",
    "SUSPECT_COHERENT_VIEWS",
    "SUSPECT_F1_FAST_SCAN",
    "SUSPECT_F16_NATIVE",
    "SUSPECT_FAST_FP",
    "SUSPECT_FIXED_LDS_STORES",
    "SUSPECT_FLM3",
    "SUSPECT_FLM3_FAST",
    "SUSPECT_FOLD_PHI_FORWARDERS",
    "SUSPECT_FORWARD_RAW_LANES",
    "SUSPECT_GFX_REG_OPT",
    "SUSPECT_HAIR_SHADOWS",
    "SUSPECT_HEAP_FIRST_LANE",
    "SUSPECT_HOST_FLOAT",
    "SUSPECT_INTERP_HIGH_HALF",
    "SUSPECT_LICM_CBUF",
    "SUSPECT_LIGHTING_GATES",
    "SUSPECT_LOOP_LIGHTING_GATES",
    "SUSPECT_LOOP_REPORT",
    "SUSPECT_MATERIAL_READS",
    "SUSPECT_MESH_EDGE_FLAGS",
    "SUSPECT_MESH_EXACT",
    "SUSPECT_NATIVE_F16",
    "SUSPECT_NEXTGEN_CODEGEN",
    "SUSPECT_NO_LIVE_QUADS",
    "SUSPECT_OPT_ACTIVE",
    "SUSPECT_OPT_BISECT",
    "SUSPECT_PIXEL_WAVE_SKIP",
    "SUSPECT_RR_RT_BLEND",
    "SUSPECT_RT_NVAPI_NATIVE",
    "SUSPECT_RT_SKIP_PROCEDURAL",
    "SUSPECT_SHADER_D2",
    "SUSPECT_SHADER_DENSE_USER_DATA",
    "SUSPECT_SHADER_LOOP_LIMIT",
    "SUSPECT_SHADER_OPT",
    "SUSPECT_SHADER_SINK_LCA",
    "SUSPECT_SHADER_TUNE_JSON",
    "SUSPECT_SINK_CERTAIN_LOADS",
    "SUSPECT_SITES_LOCAL",
    "SUSPECT_SITES_LOCAL_ONLY",
    "SUSPECT_SM120_PICKS",
    "SUSPECT_SOFTWARE_RT",
    "SUSPECT_SUN_LEAF_ALPHA",
    "SUSPECT_SUN_LEAF_LOD_SCALE",
    "SUSPECT_SUN_LEAF_MIP0",
    "SUSPECT_SUN_RR",
    "SUSPECT_TILED_SHADOWS",
    "SUSPECT_TILED_SHADOWS_OPEN",
    "SUSPECT_TILE_ALLOC_PATCH",
    "SUSPECT_TILE_BALANCE_CLAMP",
    "SUSPECT_UNREAD_QUERY_STATE_DROP",
    "SUSPECT_USE_RECOMPUTE",
    "SUSPECT_191ECAED_WAVE32",
    "SUSPECT_WAVEC_BARRIERS",
    "SUSPECT_WAVEC_OPT",
    "SUSPECT_WAVE_FAST_SKIP",
    "SUSPECT_WAVE_SCALAR_TESTS",
    "SUSPECT_WIDE_JOINS_ANY_GROUP",
    "SUSPECT_WRITE_ONLY_LDS_STRIP",
];

const TYPED_SWITCHES: &[&str] = &[
    "SUSPECT_BVH_FENCES",
    "SUSPECT_COHERENT_VIEWS",
    "SUSPECT_CS_PROMO_CAP",
    "SUSPECT_F1_FAST_SCAN",
    "SUSPECT_FIXED_LDS_STORES",
    "SUSPECT_HAIR_SHADOWS",
    "SUSPECT_HEAP_FIRST_LANE",
    "SUSPECT_HOST_FLOAT",
    "SUSPECT_NO_LIVE_QUADS",
    "SUSPECT_RR_RT_BLEND",
    "SUSPECT_RT_NVAPI_NATIVE",
    "SUSPECT_RT_SKIP_PROCEDURAL",
    "SUSPECT_SHADER_DENSE_USER_DATA",
    "SUSPECT_SHADER_LOOP_LIMIT",
    "SUSPECT_SHADER_OPT",
    "SUSPECT_SHADER_TUNE_JSON",
    "SUSPECT_SITES_LOCAL",
    "SUSPECT_SITES_LOCAL_ONLY",
    "SUSPECT_SOFTWARE_RT",
    "SUSPECT_SUN_LEAF_ALPHA",
    "SUSPECT_SUN_LEAF_LOD_SCALE",
    "SUSPECT_SUN_LEAF_MIP0",
    "SUSPECT_SUN_RR",
    "SUSPECT_TILED_SHADOWS_OPEN",
    "SUSPECT_UNREAD_QUERY_STATE_DROP",
    "SUSPECT_WAVE_SCALAR_TESTS",
    "SUSPECT_WIDE_JOINS_ANY_GROUP",
    "SUSPECT_WRITE_ONLY_LDS_STRIP",
];

fn parse_bool_token(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn parse_env_or_opt_effective(raw: &str, opt_active: &str, opt_name: &str, default: bool) -> Option<Vec<u8>> {
    let opt_val = emit::parse_opt_active_flag_default(opt_active, opt_name, default);
    let effective = parse_bool_token(raw).unwrap_or(opt_val);
    (effective != opt_val).then(|| if effective { b"1".to_vec() } else { b"0".to_vec() })
}

fn normalize_switch_value(name: &str, raw_os: std::ffi::OsString, opt_active: &str) -> Option<Vec<u8>> {
    let raw = match raw_os.into_string() {
        Ok(s) => s,
        // Non-UTF-8 values cannot match ASCII tokens; preserve raw bytes conservatively.
        Err(orig) => return Some(orig.into_encoded_bytes()),
    };
    let trimmed = raw.trim();
    match name {
        // Default-ON switches accepting `0|off|false|no` (case-sensitive trim in readers).
        "SUSPECT_BOUNDED_LOOPS"
        | "SUSPECT_F16_NATIVE"
        | "SUSPECT_NATIVE_F16"
        | "SUSPECT_SHADER_D2"
        | "SUSPECT_SHADER_SINK_LCA" => {
            matches!(trimmed, "0" | "off" | "false" | "no").then(|| b"0".to_vec())
        }
        // Default-ON switches with case-insensitive `parse_bool_env` / `static_sampler_root_from`.
        "SUSPECT_CS_S23_SINGLE_BANK" | "SUSPECT_CS_SINGLE_ROOT" | "SUSPECT_GFX_STATIC_SAMPLER_ROOT" => {
            matches!(trimmed.to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
                .then(|| b"0".to_vec())
        }
        // Default-OFF switch using `parse_bool_env(..., false)`.
        "SUSPECT_CS_CANON_ROOT" | "SUSPECT_QUAD_BRANCHES" => {
            matches!(trimmed.to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes")
                .then(|| b"1".to_vec())
        }
        // Default-ON switches disabled only by exact `"0"`.
        "SUSPECT_TILE_ALLOC_PATCH" | "SUSPECT_TILE_BALANCE_CLAMP" => (raw == "0").then(|| b"0".to_vec()),
        // `SUSPECT_FLM3` defaults to `!W14-FINITE-LEGACY-MUL` (ON when `SUSPECT_OPT_ACTIVE` leaves it off).
        "SUSPECT_FLM3" => {
            if trimmed.is_empty() {
                return None;
            }
            let default_on = !emit::parse_opt_active_flag_default(
                opt_active,
                "W14-FINITE-LEGACY-MUL",
                false,
            );
            let on = !matches!(trimmed.to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no");
            (on != default_on).then(|| if on { b"1".to_vec() } else { b"0".to_vec() })
        }
        // `SUSPECT_E3_DEMAND_SINK` is default OFF, but explicit `0|off|false|no` ALSO suppresses
        // `STATIC_TUNE_TABLE` and `w4_cliff`, so `0` must stay distinct from unset.
        "SUSPECT_E3_DEMAND_SINK" => match parse_bool_token(trimmed) {
            Some(true) => Some(b"1".to_vec()),
            Some(false) => Some(b"0".to_vec()),
            None => None,
        },
        // `parse_env_or_opt_flag` switches (default ON).
        "SUSPECT_E3_FMAD_CONTRACT" => parse_env_or_opt_effective(&raw, opt_active, "E3-FMAD-CONTRACT", true),
        "SUSPECT_E3_MESH_FOLD_DYN" => parse_env_or_opt_effective(&raw, opt_active, "E3-MESH-FOLD-DYN", true),
        "SUSPECT_E3_NATIVE_F16_EXT" => parse_env_or_opt_effective(&raw, opt_active, "E3-NATIVE-F16-EXT", true),
        "SUSPECT_W32_PRESSURE_HOIST" => parse_env_or_opt_effective(&raw, opt_active, "W32-PRESSURE-HOIST", true),
        "SUSPECT_W32_PRESSURE_V2" => parse_env_or_opt_effective(&raw, opt_active, "W32-PRESSURE-V2", true),
        "SUSPECT_GFX_ULDC_S3" => parse_env_or_opt_effective(&raw, opt_active, "E3-GFX-ULDC-S3", true),
        // `parse_env_or_opt_flag` switches (default OFF).
        "SUSPECT_E3_LOAD_VEC_WIDE" => parse_env_or_opt_effective(&raw, opt_active, "E3-LOAD-VEC-WIDE", false),
        "SUSPECT_E3_UNIFORM_VIEWID" => parse_env_or_opt_effective(&raw, opt_active, "E3-UNIFORM-VIEWID", false),
        "SUSPECT_LEGACY_MUL_ZERO_SIGN" => parse_env_or_opt_effective(&raw, opt_active, "LEGACY-MUL-ZERO-SIGN", false),
        "SUSPECT_NV_UNIFORM_SIZE_VIEW" => parse_env_or_opt_effective(&raw, opt_active, "NV-UNIFORM-SIZE-VIEW", false),
        "SUSPECT_F16_SSA" => parse_env_or_opt_effective(&raw, opt_active, "F16-SSA", false),
        "SUSPECT_FLM_FMAD" => parse_env_or_opt_effective(&raw, opt_active, "FLM-FMAD", false),
        "SUSPECT_W32_CBV_REMAT" => parse_env_or_opt_effective(&raw, opt_active, "W32-CBV-REMAT", false),
        // `w4_switch!` switches: default OFF, enabled only by exact `1|on|true`.
        "SUSPECT_W4_BYTE_LOOP"
        | "SUSPECT_W4_EARLY_COUNTS"
        | "SUSPECT_MESH_GUARD_MERGE"
        | "SUSPECT_W4_TABLE_SPAN"
        | "SUSPECT_W4_CLIFF" => matches!(trimmed, "1" | "on" | "true").then(|| b"1".to_vec()),
        // `SUSPECT_MESH_EDGE_FLAGS`: default OFF, enabled only by exact `"1"`.
        "SUSPECT_MESH_EDGE_FLAGS" => (raw == "1").then(|| b"1".to_vec()),
        // `SUSPECT_LOOP_REPORT`: default OFF, `"0"` is equivalent to unset.
        "SUSPECT_LOOP_REPORT" => (raw != "0").then(|| b"1".to_vec()),
        // `SUSPECT_LICM_CBUF`: `u32`, default `1`.
        "SUSPECT_LICM_CBUF" => {
            let level = trimmed.parse::<u32>().unwrap_or(1);
            (level != 1).then(|| level.to_string().into_bytes())
        }
        "SUSPECT_GFX_ULDC_PS_S2_CAP" => trimmed.parse::<u8>().ok().map(|cap| cap.min(4).to_string().into_bytes()),
        // `SUSPECT_INTERP_HIGH_HALF`: default `Live` (`""|"1"|"on"` or unknown), `"0"|"off"` -> Off, `"report"` -> Report.
        "SUSPECT_INTERP_HIGH_HALF" => match trimmed.to_ascii_lowercase().as_str() {
            "0" | "off" => Some(b"0".to_vec()),
            "report" => Some(b"report".to_vec()),
            _ => None,
        },
        // `SUSPECT_MESH_EXACT`: default `Live` (`""|"1"|"on"`), `"report"`, `"verify"`, else Off.
        "SUSPECT_MESH_EXACT" => match trimmed.to_ascii_lowercase().as_str() {
            "" | "1" | "on" => None,
            "report" => Some(b"report".to_vec()),
            "verify" => Some(b"verify".to_vec()),
            _ => Some(b"0".to_vec()),
        },
        // `SUSPECT_BLACKWELL_REG_OPT`: default OFF (`""|"0"|"off"|"false"|"no"|"stock"`), `"auto"|"1"|"on"|"true"|"yes"` -> `"auto"`.
        "SUSPECT_BLACKWELL_REG_OPT" => match trimmed.to_ascii_lowercase().as_str() {
            "" | "0" | "off" | "false" | "no" | "stock" => None,
            "auto" | "1" | "on" | "true" | "yes" => Some(b"auto".to_vec()),
            other => Some(other.as_bytes().to_vec()),
        },
        // Non-boolean / token / path switches keep their raw value.
        _ => Some(raw.into_bytes()),
    }
}

/// The set [`SWITCHES`] a kept translation is keyed by, normalized by each reader's
/// effective behavior so setting a boolean/default switch to its own default (`1`/`on`/`true`
/// for default-ON, `0`/`off`/`false` for default-OFF) produces the exact same key as unset.
pub fn switch_values(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<(&'static str, Vec<u8>)> {
    let opt_active = var("SUSPECT_OPT_ACTIVE")
        .and_then(|v| v.into_string().ok())
        .unwrap_or_default();
    SWITCHES
        .iter()
        .filter(|name| !TYPED_SWITCHES.contains(name))
        .filter_map(|&name| {
            let val = var(name)?;
            let normalized = normalize_switch_value(name, val, &opt_active)?;
            Some((name, normalized))
        })
        .collect()
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    fn values(set: &[(&str, &str)]) -> Vec<(&'static str, Vec<u8>)> {
        let env: BTreeMap<String, OsString> = set.iter().map(|(k, v)| ((*k).to_owned(), OsString::from(v))).collect();
        switch_values(|name| env.get(name).cloned())
    }

    #[test]
    fn typed_switches_are_switches() {
        for name in TYPED_SWITCHES {
            assert!(SWITCHES.contains(name), "{name}");
        }
    }

    #[test]
    fn unset_and_default_typed_switches_key_alike_and_raw_ones_key_by_value() {
        assert!(values(&[]).is_empty());
        for name in TYPED_SWITCHES {
            assert!(values(&[(name, "1")]).is_empty(), "{name}");
        }
        // Default-ON switches set to their default (`1`/`on`/`true`/`yes`) key identically to unset.
        for default_on in [
            "SUSPECT_FLM3",
            "SUSPECT_CS_S23_SINGLE_BANK",
            "SUSPECT_CS_SINGLE_ROOT",
            "SUSPECT_SHADER_D2",
            "SUSPECT_W32_PRESSURE_HOIST",
            "SUSPECT_SHADER_SINK_LCA",
        ] {
            for spelling in ["1", "on", "true", "yes"] {
                assert!(
                    values(&[(default_on, spelling)]).is_empty(),
                    "{default_on}={spelling} must normalize to unset"
                );
            }
            assert_eq!(
                values(&[(default_on, "0")]),
                [(default_on, b"0".to_vec())],
                "{default_on}=0 must produce canonical off key"
            );
            assert_eq!(
                values(&[(default_on, "off")]),
                values(&[(default_on, "0")]),
                "{default_on}=off must match =0"
            );
        }
        assert!(values(&[("SUSPECT_FLM3", "")]).is_empty());
        assert_eq!(values(&[("SUSPECT_NOT_A_SWITCH", "1")]), values(&[]));
        for dense in ["0", "1", "off"] {
            assert!(values(&[("SUSPECT_SHADER_DENSE_USER_DATA", dense)]).is_empty(), "{dense}");
        }
        // Only non-default values appear in switch_values.
        let both = values(&[("SUSPECT_SHADER_SINK_LCA", "0"), ("SUSPECT_CS_SINGLE_ROOT", "1")]);
        assert_eq!(both, [("SUSPECT_SHADER_SINK_LCA", b"0".to_vec())]);
        let both_off = values(&[("SUSPECT_SHADER_SINK_LCA", "0"), ("SUSPECT_CS_SINGLE_ROOT", "0")]);
        assert_eq!(both_off, [("SUSPECT_CS_SINGLE_ROOT", b"0".to_vec()), ("SUSPECT_SHADER_SINK_LCA", b"0".to_vec())]);
    }

    #[test]
    fn host_dependent_ps_space2_cap_keys_every_explicit_cap_apart_from_unset() {
        let name = "SUSPECT_GFX_ULDC_PS_S2_CAP";
        for (raw, key) in [("0", "0"), ("4", "4"), (" 2 ", "2"), ("9", "4")] {
            assert_eq!(values(&[(name, raw)]), [(name, key.as_bytes().to_vec())], "{name}={raw:?}");
        }
        assert!(values(&[(name, "")]).is_empty());
        assert!(values(&[(name, "auto")]).is_empty());
    }
}

#[cfg(test)]
mod translation_setting_tests {
    use std::cell::Cell;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    thread_local! {
        static TEST_SETTING: Cell<u32> = const { Cell::new(7) };
    }

    #[test]
    fn with_translation_setting_restores_on_return_and_unwind() {
        assert_eq!(TEST_SETTING.get(), 7);
        let out = crate::with_translation_setting(&TEST_SETTING, 42, || {
            assert_eq!(TEST_SETTING.get(), 42);
            let inner = catch_unwind(AssertUnwindSafe(|| {
                crate::with_translation_setting(&TEST_SETTING, 99, || {
                    assert_eq!(TEST_SETTING.get(), 99);
                    panic!("unwind inside nested setting");
                });
            }));
            assert!(inner.is_err());
            assert_eq!(TEST_SETTING.get(), 42);
            123
        });
        assert_eq!(out, 123);
        assert_eq!(TEST_SETTING.get(), 7);
    }

    #[test]
    fn ir_translation_settings_restore_on_unwind() {
        assert!(!crate::ir::stall_guard_off());
        assert!(!crate::ir::gone_on());
        assert!(!crate::ir::loops_open());

        let r = catch_unwind(AssertUnwindSafe(|| {
            crate::ir::without_stall_guard(|| {
                assert!(crate::ir::stall_guard_off());
                crate::ir::note_still_wide();
                panic!("stall guard unwind");
            })
        }));
        assert!(r.is_err());
        assert!(!crate::ir::stall_guard_off());
        let (_, wide_after) = crate::ir::without_stall_guard(|| ());
        assert!(!wide_after);

        let r = catch_unwind(AssertUnwindSafe(|| {
            crate::ir::with_gone(true, || {
                assert!(crate::ir::gone_on());
                panic!("gone unwind");
            })
        }));
        assert!(r.is_err());
        assert!(!crate::ir::gone_on());

        let r = catch_unwind(AssertUnwindSafe(|| {
            crate::ir::with_loops_open(true, || {
                assert!(crate::ir::loops_open());
                panic!("loops_open unwind");
            })
        }));
        assert!(r.is_err());
        assert!(!crate::ir::loops_open());
    }
}
