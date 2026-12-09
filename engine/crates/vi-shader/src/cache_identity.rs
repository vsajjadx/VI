//! Compatibility identities for the reviewed Vi source rename.
//!
//! The preceding cache format hashes source bytes, including names and comments.
//! An entry below applies only to its exact reviewed current-source BLAKE3.
//! Its readable edits reconstruct the prior fingerprint input. A later source
//! change does not match and is hashed normally. Dynamic options and GPU limits
//! continue to participate in the key, and per-shader rules keep their own keys.
//!
//! This is a frozen, reviewed naming migration. Later translator behavior
//! changes intentionally remain outside this map. Regenerating its entries
//! for such changes would incorrectly reuse translations from the prior behavior.
//!
//! The original names in this file are serialized compatibility identities,
//! documented in COPYING-NOTICES.txt.

use std::borrow::Cow;

struct Edit {
    start: usize,
    end: usize,
    original: &'static str,
}

struct Entry {
    current_digest: &'static str,
    original_digest: &'static str,
    #[cfg(test)]
    current: &'static str,
    edits: &'static [Edit],
}

/// Returns the previous fingerprint input only for a reviewed equivalent source.
pub fn source(current: &str) -> Cow<'_, str> {
    let digest = blake3::hash(current.as_bytes()).to_hex();
    let Some(entry) = ENTRIES.iter().find(|entry| entry.current_digest == digest.as_str()) else {
        return Cow::Borrowed(current);
    };
    let mut previous = String::with_capacity(current.len());
    let mut position = 0;
    for edit in entry.edits {
        previous.push_str(&current[position..edit.start]);
        previous.push_str(edit.original);
        position = edit.end;
    }
    previous.push_str(&current[position..]);
    if blake3::hash(previous.as_bytes()).to_hex().as_str() == entry.original_digest {
        Cow::Owned(previous)
    } else {
        // A damaged compatibility record must never admit a stale translation.
        Cow::Borrowed(current)
    }
}

/// The key labels of already persisted translations. Values use VI environment keys.
pub fn environment_name(name: &str) -> &str {
    match name {
        "VI_BVH_FENCES" => "LARP_BVH_FENCES",
        "VI_JOIN_EDGES" => "LARP_JOIN_EDGES",
        "VI_LOOP_EXIT" => "LARP_LOOP_EXIT",
        "VI_MAD64_CARRY_DWORDS" => "LARP_MAD64_CARRY_DWORDS",
        "VI_INTERP_HIGH_HALF" => "LARP_INTERP_HIGH_HALF",
        "VI_LOOP_REPORT" => "LARP_LOOP_REPORT",
        "VI_MESH_EDGE_FLAGS" => "LARP_MESH_EDGE_FLAGS",
        "VI_MESH_EXACT" => "LARP_MESH_EXACT",
        "VI_NO_VIGNETTE" => "LARP_NO_VIGNETTE",
        "VI_SHADER_LOOP_LIMIT" => "LARP_SHADER_LOOP_LIMIT",
        "VI_SHADER_OPT" => "LARP_SHADER_OPT",
        "VI_SAMPLER_ORDER" => "LARP_SAMPLER_ORDER",
        "VI_SHADER_REPLACE" => "LARP_SHADER_REPLACE",
        _ => name,
    }
}

/// Retained discriminator for translations using native 16-bit arithmetic.
pub const F16_NATIVE: &[u8] = b"LARP_F16_NATIVE=1\0";

const ENTRIES: &[Entry] = &[
    Entry {
        // crates/vi-shader/src/emit/bitcode.rs
        current_digest: "01e8e270333a1f681b0e89f7179263c0926c3c677041a08028ab5c263402f62d",
        original_digest: "e317159c953343befb2922292505d70c2e0e5a83e1a68caaef74d2d42aa5c7b3",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/bitcode.rs"),
        edits: &[
            Edit {
                start: 10023,
                end: 10095,
                original: "    /// Instructions made so far (`LARP_F16_NATIVE`'s operation counts).\r\n",
            },
            Edit {
                start: 16588,
                end: 16684,
                original: "    /// `LARP_JOIN_EDGES` (on by default on AMD cards, `super::join_edges`): a block with no phi\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/bitcode/opt.rs
        current_digest: "7f22353132559aefba356a522119f771bb9cdf1493e81f8044a075321820b8a6",
        original_digest: "e95fd55eaf2d225fda97162267b64f385e1fd2c3bc41bf729fa38e06d8c477fd",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/bitcode/opt.rs"),
        edits: &[
            Edit {
                start: 2575,
                end: 2647,
                original: "//! Which passes run is `emit::shader_opt()` (`LARP_SHADER_OPT`), part of\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/by_hash.rs
        current_digest: "cdfcced78fde36a6882eac13528aea041fc0b895b211e5c65aa2ea5f0e3a4099",
        original_digest: "1a6e1a8da952ae5e9dad11148ebe71b334860a552c0a5ce9b4b49b11ae22766c",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/by_hash.rs"),
        edits: &[
            Edit {
                start: 3437,
                end: 3530,
                original: "/// `LARP_NO_VIGNETTE=1`: entries of [`CODE`]'s kind that leave out the title's vignette (the\r\n",
            },
            Edit {
                start: 5132,
                end: 5217,
                original: "/// Whether `LARP_NO_VIGNETTE=1` (part of the shader cache's key, `crate::SWITCHES`).\r\n",
            },
            Edit {
                start: 5321,
                end: 5407,
                original: "    *ON.get_or_init(|| std::env::var_os(\"LARP_NO_VIGNETTE\").is_some_and(|v| v == \"1\"))\r\n",
            },
            Edit {
                start: 5824,
                end: 5918,
                original: "/// `LARP_NO_VIGNETTE=1`: which listed composite programs this run met (by name and hash; each\r\n",
            },
            Edit {
                start: 6689,
                end: 6823,
                original: "        \"no vignette (LARP_NO_VIGNETTE=1): composite programs matched and patched this run {} of {}: [{}]; listed never seen {never}\",\r\n",
            },
            Edit {
                start: 28427,
                end: 28509,
                original: "/// each translation on it (`larp-gpu` `shader_cache`), and the tables' data files\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/f16native.rs
        current_digest: "d71e673a907b6950dbe810c0354d7118c4d09bdfb15ab3fbb3a48d570351e939",
        original_digest: "e3014a9d19d1e5802474ba9e2432045950ef0f0692578eacec1c833c850c9cd6",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/f16native.rs"),
        edits: &[
            Edit {
                start: 0,
                end: 76,
                original: "//! `LARP_F16_NATIVE`: the console's 16-bit float results, narrowed from the\r\n",
            },
            Edit {
                start: 973,
                end: 1050,
                original: "//! is not emitted (see `LARP-BUILD-NOTES.md`, 6 Dec, for what would prove it\r\n",
            },
            Edit {
                start: 3025,
                end: 3104,
                original: "//!   full count comes from `larp translate` over the pipeline cache's shaders.\r\n",
            },
            Edit {
                start: 3180,
                end: 3255,
                original: "//!   cache's key (`larp-gpu` `shader_cache::build`), with this value only.\r\n",
            },
            Edit {
                start: 4662,
                end: 4714,
                original: "        let v = std::env::var_os(\"LARP_F16_NATIVE\");\r\n",
            },
            Edit {
                start: 4883,
                end: 4936,
                original: "/// The mode translations run in (`LARP_F16_NATIVE`).\r\n",
            },
            Edit {
                start: 10800,
                end: 10907,
                original: "        \"f16 narrowing (LARP_F16_NATIVE={}, {}): programs translated this run {} ({} with a narrowing{}); \\\r\n",
            },
            Edit {
                start: 12004,
                end: 12059,
                original: "/// (`larp translate` prints them with the switch set).\r\n",
            },
            Edit {
                start: 25020,
                end: 25103,
                original: "    /// Every f32 bit pattern, both roundings: `cargo test --release -p larp-shader\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/host.rs
        current_digest: "81237320016d6cba86a7ba4ed3ac8cc32a254eeb5d91006316b50a1f50c21f6d",
        original_digest: "7fa1d9fa83165ce3832339bad46abcca69be85993f98e0f652948b531db0cde0",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/host.rs"),
        edits: &[
            Edit {
                start: 1752,
                end: 1807,
                original: "    /// The default adapter, or WARP with `LARP_WARP=1`.\n",
            },
            Edit {
                start: 1850,
                end: 1919,
                original: "        let warp = std::env::var(\"LARP_WARP\").is_ok_and(|v| v == \"1\");\n",
            },
            Edit {
                start: 2003,
                end: 2070,
                original: "            // `LARP_D3D12_DEBUG`: the debug layer, whose messages a\n",
            },
            Edit {
                start: 2124,
                end: 2186,
                original: "            if std::env::var_os(\"LARP_D3D12_DEBUG\").is_some() {\n",
            },
            Edit {
                start: 10284,
                end: 10351,
                original: "        let _zone = larp_tracy::zone!(\"pipeline: create (compute)\");\n",
            },
            Edit {
                start: 10584,
                end: 10628,
                original: "    /// the layer is on (`LARP_D3D12_DEBUG`).\n",
            },
            Edit {
                start: 15339,
                end: 15407,
                original: "        let _zone = larp_tracy::zone!(\"pipeline: create (graphics)\");\n",
            },
            Edit {
                start: 20001,
                end: 20065,
                original: "        let _zone = larp_tracy::zone!(\"pipeline: create (mesh)\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/interphigh.rs
        current_digest: "52172905a3d35187f3a6d6e777b51e0cfd4b677431b0c210299c88c5aa22bb87",
        original_digest: "b6d27ba9991b69a9cfedbb370c0524a6b2cd281d09bbcd334d74c05831e9252d",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/interphigh.rs"),
        edits: &[
            Edit {
                start: 0,
                end: 75,
                original: "//! `LARP_INTERP_HIGH_HALF`: 16-bit pixel interpolation (`v_interp_p2_f16`)\r\n",
            },
            Edit {
                start: 1018,
                end: 1092,
                original: "//!   printed by `larp-gpu`'s shader cache every 20 s while it changes and\r\n",
            },
            Edit {
                start: 2944,
                end: 3002,
                original: "        let v = std::env::var_os(\"LARP_INTERP_HIGH_HALF\");\r\n",
            },
            Edit {
                start: 3171,
                end: 3241,
                original: "/// The mode translations run in (`LARP_INTERP_HIGH_HALF`, part of the\r\n",
            },
            Edit {
                start: 6202,
                end: 6303,
                original: "        \"interp high half (LARP_INTERP_HIGH_HALF={}, {}): programs translated this run by stage: {}\",\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/lower.rs
        current_digest: "d8856084a71da9ef9aa58f2e68474b3fafbac2f283b597b63f0189dacb0f45f3",
        original_digest: "e707f0d71796c381ae183ceef9acab89705028a03f81dadc5c2e580000ebcd9d",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/lower.rs"),
        edits: &[
            Edit {
                start: 1517,
                end: 1616,
                original: "/// A mesh program's own counts (`LARP_MESH_EXACT`, [`super::meshexact`]), a child module likewise.\r\n",
            },
            Edit {
                start: 3056,
                end: 3143,
                original: "    /// A mesh program with `LARP_MESH_EXACT` set: `exact`, or why it keeps the maxima.\r\n",
            },
            Edit {
                start: 3186,
                end: 3279,
                original: "    /// A mesh program with `LARP_MESH_EXACT=verify`: what verify compares between the forms.\r\n",
            },
            Edit {
                start: 3333,
                end: 3416,
                original: "    /// `LARP_F16_NATIVE` set: the 16-bit float narrowings, by producing operation.\r\n",
            },
            Edit {
                start: 4474,
                end: 4525,
                original: "    let _zone = larp_tracy::zone!(\"shader: lower\");\r\n",
            },
            Edit {
                start: 20556,
                end: 20650,
                original: "    /// `LARP_LOOP_EXIT`: latches whose one predecessor counted the iteration, with the count.\r\n",
            },
            Edit {
                start: 23651,
                end: 23723,
                original: "    /// `LARP_MESH_EXACT` for this lowering (off for every other stage).\r\n",
            },
            Edit {
                start: 24526,
                end: 24614,
                original: "    /// `LARP_F16_NATIVE` set: the 16-bit float narrowings emitted ([`Self::f16_bits`]).\r\n",
            },
            Edit {
                start: 173928,
                end: 173992,
                original: "            let _zone = larp_tracy::zone!(\"shader: write DXIL\");\r\n",
            },
            Edit {
                start: 222960,
                end: 223027,
                original: "    // infinity or a NaN (`LARP_F16_NATIVE`, [`super::f16native`]).\r\n",
            },
            Edit {
                start: 223191,
                end: 223280,
                original: "    /// [`Self::f16_emulated`], or with `LARP_F16_NATIVE=1` [`Self::f16_short`] (the same\r\n",
            },
            Edit {
                start: 287896,
                end: 287972,
                original: "        // `LARP_MESH_EXACT=1` with a plan: the call and the culls go at the\r\n",
            },
            Edit {
                start: 300730,
                end: 300822,
                original: "    /// [from larp/main 9d5ce7a8] `v_readfirstlane_b32`'s result `first` of `own` in a pixel\r\n",
            },
            Edit {
                start: 571062,
                end: 571160,
                original: "                        // `LARP_INTERP_HIGH_HALF=1`: omod, then clamp, before the one rounding to\r\n",
            },
            Edit {
                start: 576793,
                end: 576857,
                original: "    /// GIMZZY (Darner's fix, VIctory e29391f): `x` as the low half of VGPR\r\n",
            },
            Edit {
                start: 647473,
                end: 647565,
                original: "            // `LARP_MESH_EXACT=1`: a lane at or past the program's own count writes nothing\r\n",
            },
            Edit {
                start: 651366,
                end: 651462,
                original: "        // `LARP_MESH_EXACT=1`: a lane at or past the program's own primitive count writes none.\r\n",
            },
            Edit {
                start: 652988,
                end: 653081,
                original: "        // `LARP_MESH_EXACT`: a primitive naming a vertex at or past the program's own vertex\r\n",
            },
            Edit {
                start: 654756,
                end: 654842,
                original: "                // (`LARP_LOOP_EXIT`: counted and limited by the branch that led here)\r\n",
            },
            Edit {
                start: 661103,
                end: 661196,
                original: "                // (`LARP_LOOP_EXIT`: a latch of its own behind this branch is counted here.)\r\n",
            },
            Edit {
                start: 665417,
                end: 665512,
                original: "    /// `LARP_LOOP_EXIT` ([`super::loop_exit`]): the loop header `latch` jumps back to, when IR\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/meshcounts.rs
        current_digest: "0dcb01a91403b665886e50da5458c41e3648ee69976ea6fe7a4476791606a32e",
        original_digest: "65ad1175c4df44d9cd146fe8c59c9b624846339a1db9a2d6187c613dca55f575",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/meshcounts.rs"),
        edits: &[
            Edit {
                start: 65,
                end: 137,
                original: "//! (`LARP_MESH_EXACT`, `super::super::meshexact`): the lowering's side.\r\n",
            },
            Edit {
                start: 1066,
                end: 1143,
                original: "    /// (`LARP_MESH_EXACT=1` and a plan that holds). First drops a plan whose\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/meshexact.rs
        current_digest: "d1cf16833f93c28f5046cb30e7ecfc28b4b3d0d05164b80d0f80f1f76822a5af",
        original_digest: "b2bc79b6f35d1e30f35a34ee09ee10cce636f60e391ddddf8e2a20a830798b2a",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/meshexact.rs"),
        edits: &[
            Edit {
                start: 0,
                end: 71,
                original: "//! `LARP_MESH_EXACT`: mesh programs tell the host their own vertex and\r\n",
            },
            Edit {
                start: 843,
                end: 919,
                original: "//!   prints them (`larp-gpu`'s `meshreport`); programs are tallied by class\r\n",
            },
            Edit {
                start: 2522,
                end: 2586,
                original: "        let Some(v) = std::env::var_os(\"LARP_MESH_EXACT\") else {\r\n",
            },
            Edit {
                start: 3226,
                end: 3297,
                original: "/// The mode translations run in: `LARP_MESH_EXACT` (part of the shader\r\n",
            },
            Edit {
                start: 12298,
                end: 12409,
                original: "        \"mesh exact (LARP_MESH_EXACT={}): mesh programs lowered this run {total}: exact {exact} ({pct:.1} %), \\\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/mod.rs
        current_digest: "d7ab6640bc7c906ffb8b4a5c69ae2b333e43545e7e54cfa23991cb100c1f28ac",
        original_digest: "8f982ff593e7df05d16f82633dbf5f8ddbe60ca5ae84faecac42937cd9178079",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/mod.rs"),
        edits: &[
            Edit {
                start: 8396,
                end: 8468,
                original: "/// With the `diagnostics` feature, `LARP_SHADER_LOOP_LIMIT` (decimal or\r\n",
            },
            Edit {
                start: 8763,
                end: 8835,
                original: "/// translation, so the shader cache must key on it (`larp-gpu`'s does).\r\n",
            },
            Edit {
                start: 9012,
                end: 9097,
                original: "            parse_loop_limit(std::env::var(\"LARP_SHADER_LOOP_LIMIT\").ok().as_deref())\r\n",
            },
            Edit {
                start: 9247,
                end: 9319,
                original: "/// with the `diagnostics` feature and `LARP_LOOP_REPORT` set (not `0`),\r\n",
            },
            Edit {
                start: 9528,
                end: 9598,
                original: "/// each loop once (`larp-gpu`'s `loopreport`). So one run names every\r\n",
            },
            Edit {
                start: 10134,
                end: 10237,
                original: "        cfg!(feature = \"diagnostics\") && std::env::var_os(\"LARP_LOOP_REPORT\").is_some_and(|v| v != \"0\")\r\n",
            },
            Edit {
                start: 10536,
                end: 10558,
                original: "/// `LARP_SHADER_OPT`:\r\n",
            },
            Edit {
                start: 11111,
                end: 11181,
                original: "/// Part of the translation: the shader cache keys on it (`larp-gpu`'s\r\n",
            },
            Edit {
                start: 11298,
                end: 11403,
                original: "    let all = *PASSES.get_or_init(|| parse_shader_opt(std::env::var(\"LARP_SHADER_OPT\").ok().as_deref()));\r\n",
            },
            Edit {
                start: 11621,
                end: 11682,
                original: "/// `LARP_SHADER_OPT`'s value; every pass when it is unset or\r\n",
            },
            Edit {
                start: 12032,
                end: 12099,
                original: "/// `LARP_SHADER_LOOP_LIMIT`'s value; the default when it is unset,\r\n",
            },
            Edit {
                start: 12272,
                end: 12346,
                original: "/// `larp-gpu` when the host device is made, before the first translation.\r\n",
            },
            Edit {
                start: 12725,
                end: 12821,
                original: "/// where the host GPU is AMD's on Windows (`larp-gpu` says vendor 0 under Wine), off elsewhere.\r\n",
            },
            Edit {
                start: 13404,
                end: 13496,
                original: "/// `LARP_LOOP_EXIT`: a loop whose back edge is a block of its own (a latch reached from one\r\n",
            },
            Edit {
                start: 14454,
                end: 14494,
                original: "    amd_switch(&ASKED, \"LARP_LOOP_EXIT\")\r\n",
            },
            Edit {
                start: 14499,
                end: 14566,
                original: "/// `LARP_JOIN_EDGES`: empty edge blocks are left out of the module\r\n",
            },
            Edit {
                start: 15221,
                end: 15262,
                original: "    amd_switch(&ASKED, \"LARP_JOIN_EDGES\")\r\n",
            },
            Edit {
                start: 15267,
                end: 15361,
                original: "/// `LARP_MAD64_CARRY_DWORDS`: the carry out of `v_mad_u64_u32` (`r < c` unsigned, `r` the low\r\n",
            },
            Edit {
                start: 15839,
                end: 15888,
                original: "    amd_switch(&ASKED, \"LARP_MAD64_CARRY_DWORDS\")\r\n",
            },
            Edit {
                start: 15893,
                end: 15988,
                original: "/// `LARP_BVH_FENCES`: in the console's ray-tracing structure builder (the programs that read a\r\n",
            },
            Edit {
                start: 16178,
                end: 16254,
                original: "/// default on AMD cards ([`amd_default`]; Belobug's AMD fork 72e748ea, Darner\r\n",
            },
            Edit {
                start: 16418,
                end: 16459,
                original: "    amd_switch(&ASKED, \"LARP_BVH_FENCES\")\r\n",
            },
            Edit {
                start: 21921,
                end: 21976,
                original: "    let _zone = larp_tracy::zone!(\"shader: translate\");\r\n",
            },
            Edit {
                start: 30387,
                end: 30529,
                original: "    let _zone = larp_tracy::zone!(\"shader: emit\");\r\n    // `LARP_INTERP_HIGH_HALF` (report or 1): the program's f16 interpolations counted once.\r\n",
            },
            Edit {
                start: 30670,
                end: 30763,
                original: "    // `LARP_F16_NATIVE` (report or 1): the narrowings of the form that stands, counted once.\r\n",
            },
            Edit {
                start: 48594,
                end: 48678,
                original: "/// 19 and 29), which is no part of the index. `LARP_MESH_EDGE_FLAGS=1` reads it so;\r\n",
            },
            Edit {
                start: 48933,
                end: 49028,
                original: "    if *ON.get_or_init(|| std::env::var_os(\"LARP_MESH_EDGE_FLAGS\").is_some_and(|v| v == \"1\")) {\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/rayquery.rs
        current_digest: "7048663513eef46f781e9cec5225d51c6877ee7c1725d9f967e8cdccc52124a3",
        original_digest: "92900e30595c42886b490aa4091b7c465639e9234df5416653c89ac469e63f60",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/rayquery.rs"),
        edits: &[
            Edit {
                start: 1915,
                end: 1989,
                original: "/// `larp-gpu::rt` contain triangle geometry only (no procedural AABBs), so\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/shader.rs
        current_digest: "f444bbd3d23a72cf32e9dcb14822dacf06b9837eadb089e5f050f15ea1e31684",
        original_digest: "4e439f5bbeee6bde048a01c3439db2948418eec6ee7bd2e54bf5bbd09b1d4e7e",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/shader.rs"),
        edits: &[
            Edit {
                start: 3002,
                end: 3083,
                original: "/// (`shaders/replace/trace_shadow_rays.hlsli` `shows_structure`). From larp-amd.\r\n",
            },
            Edit {
                start: 7572,
                end: 7648,
                original: "/// The cells of a bucket of the mesh count report (`LARP_MESH_EXACT=report`\r\n",
            },
            Edit {
                start: 13202,
                end: 13269,
                original: "/// (objects drawn black or flashing; larp #433, #2811, by cafeoh).\r\n",
            },
            Edit {
                start: 50224,
                end: 50266,
                original: "        let ident = self.m.md_str(\"larp\");\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/sites.rs
        current_digest: "4433208ddb2451feb34c2611e426f61cec6f029506d378f4ca727f1d2a3cd372",
        original_digest: "054556490459c50aa8e58c6b2328903d2522d101dc64e62d12c8ac9bbab27a10",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/sites.rs"),
        edits: &[
            Edit {
                start: 423,
                end: 505,
                original: "//! structure the layer builds (`larp-gpu` `rt`). Everything else of the program is\n",
            },
            Edit {
                start: 133471,
                end: 133531,
                original: "    let _zone = larp_tracy::zone!(\"shader: ray-query sites\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/validator.rs
        current_digest: "0982aff232a1b8e802c343b3af1fa4da4d318ba3a7b1bc1f65439efa6eb888f5",
        original_digest: "fecb7eb5646668b574f4788e405a82edcec8bd9766db6015910e5bad7a9d3c0f",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/validator.rs"),
        edits: &[
            Edit {
                start: 188,
                end: 260,
                original: "//! The DLL is found at `LARP_DXIL` if set, else the newest Windows SDK's\n",
            },
            Edit {
                start: 3551,
                end: 3606,
                original: "        if let Some(p) = std::env::var_os(\"LARP_DXIL\") {\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/io.rs
        current_digest: "c079442b70b887d70a3528269eac1fd5a3513f7c4d7c40373801e01a7a7f426c",
        original_digest: "c3347031b97eb5e59abad161f624c96874e4790238d081c98b130e54e075034c",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/io.rs"),
        edits: &[
            Edit {
                start: 7023,
                end: 7071,
                original: "    let _zone = larp_tracy::zone!(\"shader: I/O\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/ir.rs
        current_digest: "9102b4c940e6d113fcf0829df5be6a88bc0757f1f63f64eb53b547a0d4c6b833",
        original_digest: "cf8541e1dab2737d97691bdc73ff6df7854ce5db3450b64747279d21dc71a2cd",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/ir.rs"),
        edits: &[
            Edit {
                start: 9736,
                end: 9822,
                original: "/// to the lanes on the way ([`site_pairs`]; ported from our VIctory commit 077f9da, Bruno\n",
            },
            Edit {
                start: 51302,
                end: 51390,
                original: "/// left out and the code goes on there. The far jump form is ported from our VIctory commit\n",
            },
            Edit {
                start: 56103,
                end: 56190,
                original: "    // Port of Darner water mosaic fix (`water_shading:CS_TransmissionVolumetrics_Tiled`):\n",
            },
            Edit {
                start: 70103,
                end: 70195,
                original: "/// added, for a phi may pass through the ones before it. Ported from our VIctory commit 077f9da\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/lib.rs
        current_digest: "8e4c7a98b9eb9fafd42dd6a2f6af3ede680ea2c3ebcbfda175c70e7c738b2b78",
        original_digest: "2f94f0b444d065524c95f420eb841f35ff6a8edb2e153a02cba604329fb8c0fa",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/lib.rs"),
        edits: &[
            Edit {
                start: 1331,
                end: 1356,
                original: "",
            },
            Edit {
                start: 1431,
                end: 1567,
                original: "/// whether this translator made them (`larp-gpu` `shader_cache`): a\r\n/// rebuild that changed no file here keeps them (the fork larp-amd,\r\n",
            },
            Edit {
                start: 3558,
                end: 3630,
                original: "/// The switches the translation of a shader reads (`LARP_...`): part of\r\n",
            },
            Edit {
                start: 3708,
                end: 3977,
                original: "    \"LARP_BVH_FENCES\",\r\n    \"LARP_JOIN_EDGES\",\r\n    \"LARP_LOOP_EXIT\",\r\n    \"LARP_MAD64_CARRY_DWORDS\",\r\n    \"LARP_INTERP_HIGH_HALF\",\r\n    \"LARP_LOOP_REPORT\",\r\n    \"LARP_MESH_EDGE_FLAGS\",\r\n    \"LARP_MESH_EXACT\",\r\n    \"LARP_NO_VIGNETTE\",\r\n    \"LARP_SHADER_LOOP_LIMIT\",\r\n    \"LARP_SHADER_OPT\",\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/native.rs
        current_digest: "3c5d8ab0c622db492d9509548093fd872af46746a47a9aca40fa59f565f1af88",
        original_digest: "2f1fff7b693588920e6d13b1be31386d2b2fbab85c5988434412363ec1198cad",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/native.rs"),
        edits: &[
            Edit {
                start: 14830,
                end: 14881,
                original: "    let _zone = larp_tracy::zone!(\"shader: decode\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/resource.rs
        current_digest: "428379682dae4269e212ad01eb49b1e8e1558e544b8caf85b4260e2e7e1aadd4",
        original_digest: "8f5136879c941e92539bfee7a2c15e38091f95fa21b0d20643be2c9aad2643b7",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/resource.rs"),
        edits: &[
            Edit {
                start: 8804,
                end: 8866,
                original: "    let _zone = larp_tracy::zone!(\"shader: resource tracking\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/spill.rs
        current_digest: "f110591c5f19b47e5f758dde2573ba1df58b4383b6938c0413ee57d8f4aee986",
        original_digest: "daefe09633ef7065428866f123e35466569304b5d83adadb044681ae06914f63",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/spill.rs"),
        edits: &[
            Edit {
                start: 1517,
                end: 1570,
                original: "    let _zone = larp_tracy::zone!(\"shader: build IR\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/structure.rs
        current_digest: "0f6ae8418af33de01fe8c91b90529bf586ed3f9b5434ef01f3d76b4f793540bf",
        original_digest: "a366e700127348e73b72721f406cb084dda7dce7d174d43d48382f21694bb65b",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/structure.rs"),
        edits: &[
            Edit {
                start: 26681,
                end: 26737,
                original: "    let _zone = larp_tracy::zone!(\"shader: structurise\");\n",
            },
        ],
    },
    Entry {
        // crates/vi-gpu/src/shader_cache.rs
        current_digest: "b143e31f2e2c140cea877f149a53d2a3b12689e98e896c96ecb8aa5a598ec57b",
        original_digest: "694d96a3008ea670ebdc6b4caabaa90c40b8ee09c91ff8e38661219400d5196c",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-gpu/src/shader_cache.rs"),
        edits: &[
            Edit {
                start: 291,
                end: 365,
                original: "//! (`larp_shader::emit::rules_for`), so a changed translator never serves\r\n",
            },
            Edit {
                start: 579,
                end: 643,
                original: "//! `larp-pipeline`'s content-addressed cache, which writes them\r\n",
            },
            Edit {
                start: 1006,
                end: 1185,
                original: "use larp_pipeline::{Cache, Converter};\r\nuse larp_shader::emit::{HostShader, StaticSampler, UserData};\r\nuse larp_shader::resource::RootIndexedView;\r\nuse larp_shader::{HwStage, RootType};\r\n",
            },
            Edit {
                start: 1897,
                end: 1968,
                original: "/// (`larp_shader::sources`: the rules by hash are not among them, each\r\n",
            },
            Edit {
                start: 2246,
                end: 2309,
                original: "/// `LARP_` switch a translation reads, `larp_shader::SWITCHES`).\r\n",
            },
            Edit {
                start: 2429,
                end: 2540,
                original: "        let limit = larp_shader::emit::loop_limit();\r\n        if limit != larp_shader::emit::DEFAULT_LOOP_LIMIT {\r\n",
            },
            Edit {
                start: 2593,
                end: 2663,
                original: "                \"LARP_SHADER_LOOP_LIMIT: translated loops stop sooner\"\r\n",
            },
            Edit {
                start: 2737,
                end: 2909,
                original: "        for source in larp_shader::sources().iter().copied().chain([include_str!(\"shader_cache.rs\")]) {\r\n",
            },
            Edit {
                start: 3469,
                end: 3616,
                original: "        hash.update(&larp_shader::emit::view_heap_limit().to_le_bytes());\r\n        hash.update(&larp_shader::emit::view_title_limit().to_le_bytes());\r\n",
            },
            Edit {
                start: 3763,
                end: 3835,
                original: "        hash.update(&[u8::from(larp_shader::emit::host_uses_wave32())]);\r\n",
            },
            Edit {
                start: 3923,
                end: 4146,
                original: "            u8::from(larp_shader::emit::bvh_fences()),\r\n            u8::from(larp_shader::emit::loop_exit()),\r\n            u8::from(larp_shader::emit::join_edges()),\r\n            u8::from(larp_shader::emit::mad64_carry_dwords()),\r\n",
            },
            Edit {
                start: 4384,
                end: 4515,
                original: "        for name in larp_shader::SWITCHES {\r\n            hash.update(name.as_bytes());\r\n",
            },
            Edit {
                start: 4720,
                end: 4809,
                original: "        // `LARP_F16_NATIVE` only when it changes the DXIL (`1`): unset and `report` emit\r\n",
            },
            Edit {
                start: 4891,
                end: 5005,
                original: "        if larp_shader::emit::f16_native_live() {\r\n            hash.update(b\"LARP_F16_NATIVE=1\\0\");\r\n",
            },
            Edit {
                start: 5084,
                end: 5152,
                original: "        hash.update(&larp_shader::emit::shader_opt().to_le_bytes());\r\n",
            },
            Edit {
                start: 5370,
                end: 5460,
                original: "    let translate = |c: &[u8]| larp_shader::emit::translate(c).map_err(|e| e.to_string());\r\n",
            },
            Edit {
                start: 5579,
                end: 5654,
                original: "/// (`larp_shader::emit::translate_quad_masked`), from the cache when there\r\n",
            },
            Edit {
                start: 5811,
                end: 5913,
                original: "    let translate = |c: &[u8]| larp_shader::emit::translate_quad_masked(c).map_err(|e| e.to_string());\r\n",
            },
            Edit {
                start: 6355,
                end: 6523,
                original: "            larp_shader::emit::host_uses_wave32(),\r\n            larp_shader::emit::differs_by_diagnostics(container),\r\n            &larp_shader::emit::rules_for(container),\r\n",
            },
            Edit {
                start: 6634,
                end: 6773,
                original: "/// `LARP_INTERP_HIGH_HALF` (`report` or `1`): the translation tally\r\n/// (`larp_shader::emit::interp_high_half_summary`) every 20 s while it\r\n",
            },
            Edit {
                start: 7091,
                end: 7163,
                original: "    let (mode, unknown) = larp_shader::emit::interp_high_half_setting();\r\n",
            },
            Edit {
                start: 7195,
                end: 7279,
                original: "        tracing::warn!(value = v, \"LARP_INTERP_HIGH_HALF: not report, 1 or 0; off\");\r\n",
            },
            Edit {
                start: 7286,
                end: 7337,
                original: "    if mode == larp_shader::emit::InterpHigh::Off {\r\n",
            },
            Edit {
                start: 7382,
                end: 7501,
                original: "        \"interp high half (LARP_INTERP_HIGH_HALF={}): f16 pixel interpolations counted at translation{}; a line every \\\r\n",
            },
            Edit {
                start: 7570,
                end: 7685,
                original: "        if mode == larp_shader::emit::InterpHigh::Live { \" and written into the half op_sel[3] names\" } else { \"\" }\r\n",
            },
            Edit {
                start: 7750,
                end: 7840,
                original: "    let spawned = std::thread::Builder::new().name(\"larp-interp-report\".into()).spawn(|| {\r\n",
            },
            Edit {
                start: 8333,
                end: 8416,
                original: "    let Some(line) = larp_shader::emit::interp_high_half_summary() else { return };\r\n",
            },
            Edit {
                start: 8678,
                end: 8812,
                original: "/// `LARP_F16_NATIVE` (`report` or `1`): the narrowing tally\r\n/// (`larp_shader::emit::f16_native_summary`) every 20 s while it changes,\r\n",
            },
            Edit {
                start: 9111,
                end: 9169,
                original: "/// is `larp translate` over the pipeline cache's shaders.\r\n",
            },
            Edit {
                start: 9359,
                end: 9425,
                original: "    let (mode, unknown) = larp_shader::emit::f16_native_setting();\r\n",
            },
            Edit {
                start: 9457,
                end: 9535,
                original: "        tracing::warn!(value = v, \"LARP_F16_NATIVE: not report, 1 or 0; off\");\r\n",
            },
            Edit {
                start: 9542,
                end: 9592,
                original: "    if mode == larp_shader::emit::F16Native::Off {\r\n",
            },
            Edit {
                start: 9637,
                end: 9837,
                original: "        \"f16 narrowing (LARP_F16_NATIVE={}): 16-bit float narrowings counted at translation{}; a line every 20 s while it changes, and at exit (programs served from the shader cache are not counted)\",\r\n",
            },
            Edit {
                start: 9859,
                end: 9982,
                original: "        if mode == larp_shader::emit::F16Native::Live { \", emitted in the short exact form\" } else { \", output unchanged\" }\r\n",
            },
            Edit {
                start: 10044,
                end: 10131,
                original: "    let spawned = std::thread::Builder::new().name(\"larp-f16-report\".into()).spawn(|| {\r\n",
            },
            Edit {
                start: 10612,
                end: 10689,
                original: "    let Some(line) = larp_shader::emit::f16_native_summary() else { return };\r\n",
            },
            Edit {
                start: 10951,
                end: 11025,
                original: "/// `LARP_NO_VIGNETTE=1`: which listed composite programs were matched and\r\n",
            },
            Edit {
                start: 11089,
                end: 11161,
                original: "/// (`larp_shader::emit::no_vignette_summary`): a line when that changes\r\n",
            },
            Edit {
                start: 11464,
                end: 11506,
                original: "    if !larp_shader::emit::no_vignette() {\r\n",
            },
            Edit {
                start: 11551,
                end: 11666,
                original: "        \"no vignette (LARP_NO_VIGNETTE=1): the composite pass's edge darkening is left out of 12 listed programs; \\\r\n",
            },
            Edit {
                start: 11793,
                end: 11885,
                original: "    let spawned = std::thread::Builder::new().name(\"larp-vignette-report\".into()).spawn(|| {\r\n",
            },
            Edit {
                start: 12371,
                end: 12449,
                original: "    let Some(line) = larp_shader::emit::no_vignette_summary() else { return };\r\n",
            },
            Edit {
                start: 13572,
                end: 13634,
                original: "        let _zone = larp_tracy::zone!(\"shader cache: encode\");\r\n",
            },
            Edit {
                start: 13967,
                end: 14040,
                original: "/// (`larp_shader::emit::differs_by_diagnostics`). Only those entries are\r\n",
            },
            Edit {
                start: 14191,
                end: 14248,
                original: "/// container's program (`larp_shader::emit::rules_for`).\r\n",
            },
            Edit {
                start: 14973,
                end: 15037,
                original: "            let _zone = larp_tracy::zone!(\"shader cache: read\");\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/by_hash/whole.rs
        current_digest: "4087047b3ddd4660934ad577b4201a0cce30d67998dfab5d0effba397ee866e5",
        original_digest: "a924015d36e755b246380ba2562ea0e5536e91565690f9ab607ae82b1c5b6592",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/by_hash/whole.rs"),
        edits: &[
            Edit {
                start: 618,
                end: 710,
                original: "    // \"staircase\" tiles); leaving the program out of the run (LARP_LEAVE_OUT) removes them,\r\n",
            },
        ],
    },
    Entry {
        // crates/vi-shader/src/emit/by_hash/opt_passes.rs
        current_digest: "afe903fe14697bca1c5bcd597bc0545fb1f0c961aac105ddf737474ac28f5121",
        original_digest: "d4ee4c9844e6fe835c9dd970f9d91a15318ad6dccb67530a55f1a7ce008b125e",
        #[cfg(test)]
        current: include_str!("../../../crates/vi-shader/src/emit/by_hash/opt_passes.rs"),
        edits: &[
            Edit {
                start: 346,
                end: 439,
                original: "// entry's bits, with `LARP_SHADER_OPT` on top: for telling a translator fault from a clean-up\n",
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_sources_restore_exact_original_bytes() {
        for entry in ENTRIES {
            let restored = source(entry.current);
            if blake3::hash(entry.current.as_bytes()).to_hex().as_str() == entry.current_digest {
                assert_eq!(
                    blake3::hash(restored.as_bytes()).to_hex().as_str(),
                    entry.original_digest
                );
            } else {
                // Further source edits deliberately leave the compatibility set.
                assert_eq!(restored, entry.current);
            }
        }
    }

    #[test]
    fn later_source_changes_invalidate_the_old_identity() {
        let current = ENTRIES[0].current;
        let changed = format!("{current}\n// subsequent source edit\n");
        assert!(matches!(source(&changed), Cow::Borrowed(_)));
        assert_ne!(
            blake3::hash(source(current).as_bytes()),
            blake3::hash(source(&changed).as_bytes())
        );
    }

    #[test]
    fn environment_values_keep_their_persisted_key_labels() {
        assert_eq!(environment_name("VI_SHADER_OPT"), "LARP_SHADER_OPT");
        assert_eq!(environment_name("VI_SAMPLER_ORDER"), "LARP_SAMPLER_ORDER");
        assert_eq!(environment_name("VI_FUTURE_OPTION"), "VI_FUTURE_OPTION");
    }
}
