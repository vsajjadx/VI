//! Cache-key compatibility pin tests (v0.7.2 incremental shader cache).
//!
//! Pins:
//! 1. Setting any default-ON switch to `1`/`on`/`true`/`yes` produces the exact same
//!    key inputs as leaving it unset (so launcher defaults and bare bench invocations match).
//! 2. Setting any default-OFF boolean switch to `0`/`off`/`false`/`no` produces the exact
//!    same key inputs as leaving it unset (except `SUSPECT_E3_DEMAND_SINK=0`, which explicitly
//!    suppresses `STATIC_TUNE_TABLE` and `w4_cliff`).
//! 3. `SUSPECT_OPT_ACTIVE` interactions are never under-keyed.
//! 4. Editing a comment/doc line in translator sources or adding/editing a per-hash entry
//!    in `emit/by_hash/tune_table_entries.rs` or `emit/bitcode/opt/blackwell_cliff_table.rs`
//!    does NOT shift `TRANSLATOR_DIGEST` or unaffected shaders' `rules_for`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "../build_normalize.rs"]
mod normalize;

fn switch_digest(set: &[(&str, &str)]) -> [u8; 32] {
    let env: BTreeMap<&str, OsString> = set.iter().map(|&(k, v)| (k, OsString::from(v))).collect();
    let mut hash = blake3::Hasher::new();
    for (name, value) in suspect_shader::switch_values(|k| env.get(k).cloned()) {
        hash.update(&(name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update(&(value.len() as u64).to_le_bytes());
        hash.update(&value);
    }
    *hash.finalize().as_bytes()
}

#[test]
fn default_on_switches_match_unset_for_1_on_true_yes_and_differ_for_0_off() {
    let unset = switch_digest(&[]);
    let default_on_switches = [
        // The 5 switches previously exported redundantly by launch.ps1:
        "SUSPECT_CS_S23_SINGLE_BANK",
        "SUSPECT_CS_SINGLE_ROOT",
        "SUSPECT_FLM3",
        "SUSPECT_SHADER_D2",
        "SUSPECT_W32_PRESSURE_HOIST",
        // Other default-ON switches:
        "SUSPECT_BOUNDED_LOOPS",
        "SUSPECT_F16_NATIVE",
        "SUSPECT_NATIVE_F16",
        "SUSPECT_SHADER_SINK_LCA",
        "SUSPECT_GFX_STATIC_SAMPLER_ROOT",
        "SUSPECT_E3_FMAD_CONTRACT",
        "SUSPECT_E3_MESH_FOLD_DYN",
        "SUSPECT_E3_NATIVE_F16_EXT",
        "SUSPECT_W32_PRESSURE_V2",
        "SUSPECT_GFX_ULDC_S3",
    ];

    for sw in default_on_switches {
        for on in ["1", "on", "true", "yes"] {
            assert_eq!(
                switch_digest(&[(sw, on)]),
                unset,
                "{sw}={on} must produce the exact same key as unset"
            );
        }
        let off0 = switch_digest(&[(sw, "0")]);
        assert_ne!(off0, unset, "{sw}=0 must differ from unset");
        for off in ["off", "false", "no"] {
            assert_eq!(
                switch_digest(&[(sw, off)]),
                off0,
                "{sw}={off} must canonicalize to the same key as {sw}=0"
            );
        }
    }

    // Combined launcher-style defaults produce the exact same key as a bare bench invocation.
    let launcher_defaults = switch_digest(&[
        ("SUSPECT_CS_S23_SINGLE_BANK", "1"),
        ("SUSPECT_CS_SINGLE_ROOT", "1"),
        ("SUSPECT_FLM3", "1"),
        ("SUSPECT_SHADER_D2", "1"),
        ("SUSPECT_W32_PRESSURE_HOIST", "1"),
    ]);
    assert_eq!(launcher_defaults, unset);
}

#[test]
fn default_off_and_special_switches_normalize_without_under_keying() {
    let unset = switch_digest(&[]);

    // Standard default-OFF boolean switches: 0/off/false/no == unset, 1/on/true == canonical on.
    for sw in [
        "SUSPECT_CS_CANON_ROOT",
        "SUSPECT_E3_LOAD_VEC_WIDE",
        "SUSPECT_E3_UNIFORM_VIEWID",
        "SUSPECT_LEGACY_MUL_ZERO_SIGN",
        "SUSPECT_NV_UNIFORM_SIZE_VIEW",
        "SUSPECT_F16_SSA",
        "SUSPECT_FLM_FMAD",
        "SUSPECT_W32_CBV_REMAT",
        "SUSPECT_W4_BYTE_LOOP",
        "SUSPECT_W4_EARLY_COUNTS",
        "SUSPECT_MESH_GUARD_MERGE",
        "SUSPECT_W4_TABLE_SPAN",
        "SUSPECT_W4_CLIFF",
        "SUSPECT_BLACKWELL_REG_OPT",
        "SUSPECT_QUAD_BRANCHES",
    ] {
        for off in ["0", "off", "false", "no"] {
            assert_eq!(
                switch_digest(&[(sw, off)]),
                unset,
                "{sw}={off} must normalize to unset"
            );
        }
        let on1 = switch_digest(&[(sw, "1")]);
        assert_ne!(on1, unset, "{sw}=1 must differ from unset");
        assert_eq!(switch_digest(&[(sw, "on")]), on1, "{sw}=on must match =1");
        assert_eq!(switch_digest(&[(sw, "true")]), on1, "{sw}=true must match =1");
    }

    // SUSPECT_E3_DEMAND_SINK=0 explicitly suppresses tune_table/w4_cliff, so 0 != unset != 1.
    let ds0 = switch_digest(&[("SUSPECT_E3_DEMAND_SINK", "0")]);
    let ds1 = switch_digest(&[("SUSPECT_E3_DEMAND_SINK", "1")]);
    assert_ne!(ds0, unset);
    assert_ne!(ds1, unset);
    assert_ne!(ds0, ds1);
    assert_eq!(switch_digest(&[("SUSPECT_E3_DEMAND_SINK", "off")]), ds0);
    assert_eq!(switch_digest(&[("SUSPECT_E3_DEMAND_SINK", "on")]), ds1);

    // Numeric/enum default normalizations:
    assert_eq!(switch_digest(&[("SUSPECT_LICM_CBUF", "1")]), unset);
    assert_ne!(switch_digest(&[("SUSPECT_LICM_CBUF", "2")]), unset);
    assert_ne!(switch_digest(&[("SUSPECT_GFX_ULDC_PS_S2_CAP", "0")]), unset);
    assert_ne!(switch_digest(&[("SUSPECT_GFX_ULDC_PS_S2_CAP", "2")]), unset);
    assert_eq!(switch_digest(&[("SUSPECT_INTERP_HIGH_HALF", "1")]), unset);
    assert_eq!(switch_digest(&[("SUSPECT_INTERP_HIGH_HALF", "on")]), unset);
    assert_ne!(switch_digest(&[("SUSPECT_INTERP_HIGH_HALF", "0")]), unset);
    assert_eq!(switch_digest(&[("SUSPECT_MESH_EXACT", "1")]), unset);
    assert_eq!(switch_digest(&[("SUSPECT_MESH_EXACT", "on")]), unset);
    assert_ne!(switch_digest(&[("SUSPECT_MESH_EXACT", "0")]), unset);

    // SUSPECT_OPT_ACTIVE interaction: when W14-FINITE-LEGACY-MUL=1 suppresses FLM3 by default,
    // explicit SUSPECT_FLM3=1 MUST remain distinct from leaving SUSPECT_FLM3 unset!
    let opt_flm_off = switch_digest(&[("SUSPECT_OPT_ACTIVE", "W14-FINITE-LEGACY-MUL=1")]);
    let opt_flm_forced_on = switch_digest(&[
        ("SUSPECT_OPT_ACTIVE", "W14-FINITE-LEGACY-MUL=1"),
        ("SUSPECT_FLM3", "1"),
    ]);
    assert_ne!(
        opt_flm_off, opt_flm_forced_on,
        "explicit SUSPECT_FLM3=1 must override W14-FINITE-LEGACY-MUL=1 with a distinct key"
    );
}

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_files(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e, "rs" | "ll"))
        {
            out.push(path);
        }
    }
}

fn all_sources() -> BTreeMap<String, String> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    source_files(&src, &mut files);
    files
        .iter()
        .map(|path| {
            let name = path
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect()
}

fn translator_digest(files: &BTreeMap<String, String>) -> [u8; 32] {
    let listed = suspect_shader::sources().iter().map(|&n| (n, files[n].as_str()));
    *blake3::hash(&normalize::digest_input(normalize::TRANSLATOR_DOMAIN, listed)).as_bytes()
}

#[test]
fn comment_and_tune_data_edits_leave_translator_digest_and_unaffected_keys_stable() {
    let files = all_sources();
    let base = suspect_shader::TRANSLATOR_DIGEST;
    assert_eq!(translator_digest(&files), base);

    // Both per-hash tune tables MUST sit in DATA_SOURCES, not core SOURCES.
    for data_file in [
        "emit/by_hash/tune_table_entries.rs",
        "emit/bitcode/opt/blackwell_cliff_table.rs",
    ] {
        assert!(
            suspect_shader::data_sources().contains(&data_file),
            "{data_file} must be in DATA_SOURCES"
        );
        assert!(
            !suspect_shader::sources().contains(&data_file),
            "{data_file} must NOT be in core SOURCES"
        );
    }

    // Mutating comments in a core source + adding entries to both tune tables leaves
    // global TRANSLATOR_DIGEST completely unchanged.
    let mut edited = files.clone();
    edited
        .get_mut("emit/by_hash/tune_table.rs")
        .unwrap()
        .push_str("\n// comment-only edit must not shift TRANSLATOR_DIGEST\n");
    edited
        .get_mut("emit/by_hash/tune_table_entries.rs")
        .unwrap()
        .push_str("\n// simulated new tune entry\n");
    *edited.get_mut("emit/by_hash/tune_table_entries.rs").unwrap() = edited
        ["emit/by_hash/tune_table_entries.rs"]
        .replacen("&[", "&[\n    (0xdead_beef_cafe_babe, TUNE_NO_PRESSURE_HOIST),", 1);
    *edited
        .get_mut("emit/bitcode/opt/blackwell_cliff_table.rs")
        .unwrap() = edited["emit/bitcode/opt/blackwell_cliff_table.rs"].replacen(
        "&[",
        "&[\n    (0xdead_beef_cafe_babe, BlackwellRegProfile::I32Ur),",
        1,
    );
    assert_eq!(
        translator_digest(&edited),
        base,
        "editing comments or per-hash tune tables must not bump TRANSLATOR_DIGEST"
    );

    // Unaffected shader container's rules_for stays bit-identical across unrelated blackwell cliff overrides.
    let fixture = include_bytes!("mesh-fp16-io/ps-fp16-pack2.bin");
    let k_stock = suspect_shader::emit::rules_for(fixture);
    let k_auto_other = suspect_shader::emit::with_blackwell_reg_opt("auto", || {
        suspect_shader::emit::with_blackwell_reg_table(Some("0x1111222233334444 i32-ur\n"), || {
            suspect_shader::emit::rules_for(fixture)
        })
    });
    assert_eq!(
        k_auto_other, k_stock,
        "adding an unrelated Blackwell cliff entry must not change unaffected shader's rules_for"
    );
    let fixture_hash = u64::from_be_bytes(blake3::hash(fixture).as_bytes()[..8].try_into().unwrap());
    let k_auto_target = suspect_shader::emit::with_blackwell_reg_opt("auto", || {
        suspect_shader::emit::with_blackwell_reg_table(
            Some(&format!("{fixture_hash:016x} i32-ur\n")),
            || suspect_shader::emit::rules_for(fixture),
        )
    });
    assert_ne!(
        k_auto_target, k_stock,
        "tuning the target shader's Blackwell cliff profile MUST change that shader's rules_for"
    );
}
