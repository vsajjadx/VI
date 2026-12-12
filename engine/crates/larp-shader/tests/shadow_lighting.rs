//! Structural checks on the replacement shaders. Keep these out of src so
//! updates to the tests leave the translation cache keys unchanged.

use std::path::Path;

fn shader(hash: &str) -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
    text.lines()
        .map(|line| line.split("//").next().unwrap())
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn full_tile_merges_both_waves_before_publication() {
    let s = shader("4e816e1ef600ddcf");
    assert!(s.contains("[WaveSize(32)] [numthreads(64, 1, 1)]"));
    assert!(s.contains("viMoments[lane >> 5u] = float3(sums, minimum); } GroupMemoryBarrierWithGroupSync();"));
    assert!(s.contains("min(viRange[0].x, viRange[1].x) != max(viRange[0].y, viRange[1].y)"));
    assert!(s.contains("(viMoments[0].xy + viMoments[1].xy) * (1.0f / 64.0f)"));
    assert!(s.contains("min(viMoments[0].z, viMoments[1].z)"));
    assert!(s.contains("bool _190 = _204 == 0u;"));
    let (_, owner) = s.split_once("vi_reduce_tile(_204, _6315, _6294, viRadius); if (_190) {").unwrap();
    let (owner, _) = owner.split_once("} GroupMemoryBarrierWithGroupSync(); if (viWord >= 256u)").unwrap();
    assert!(owner.contains("vi_merge_tile(_6384, viAverage, _6215); viWord = _192;"));
    assert!(owner.contains("viWord = _6847;"));
}

#[test]
fn checkerboard_rejects_outside_depth_and_writes_both_pixels() {
    let s = shader("559d9f0184e15fe3");
    assert!(s.contains("uint _5692 = WaveReadLaneFirst(viWord);"));
    assert!(s.contains("uint lane = ((y & 7u) << 2u) | ((x & 7u) >> 1u);"));
    assert!(s.contains("return (x | y) < 8u ? depth : asfloat(0x7f800000u);"));
    assert_eq!(s.matches("vi_checker_depth(viDepth,").count(), 4);
    assert!(s.contains("return atlasX ^ 1u;"));
    assert!(s.contains("isfinite(depth) ? depth : asfloat(0x7f800000u)"));
    assert!(s.contains("0.0f < _5963 && isfinite(_5936)"));
    assert!(s.contains("_5994 = _5110;"));
    assert!(!s.contains("_5994 = _5277;"));
    assert!(s.contains("[uint2(vi_checker_other_x(_5952), _5935)] = asfloat(uint(mad(255.0f, _5997,"));
    assert!(s.contains("[uint2(_5952, _5935)] = asfloat(uint(mad(255.0f, _5276,"));
}

#[test]
fn both_filter_stores_keep_six_visibility_bits_and_two_class_bits() {
    for (hash, inputs) in [("b1eb5db361c10621", [938, 5349]), ("c07823591d4c66c0", [939, 5351])] {
        let s = shader(hash);
        for input in inputs {
            let value = format!("sqrt(saturate(asfloat(_{input})))");
            let pack = s.split(';').find(|stmt| stmt.contains(&value)).unwrap();
            assert!(pack.contains("mad(63.0f,") && pack.contains("<< 2u) |"), "{hash}: {value}");
        }
    }

    // Nine equal samples just over the first overflow boundary used to
    // encode as 256. A wrapped byte would make a bright pixel black.
    let encode = |v: f32| ((63.0 * v.sqrt()).round() as u32) << 2;
    let sum = 9.0 * 29.0 / 256.0;
    assert_eq!(encode(sum), 256);
    assert_eq!(encode(sum.min(1.0)), 252);
}

#[test]
fn half_filter_neighbors_stay_in_their_four_column_record() {
    let s = shader("c07823591d4c66c0");
    assert!(s.contains("uint viRecord = _73 & 4u;"));
    assert!(s.contains("uint _4935 = _4915 ? max(viRecord,"));
    assert!(s.contains("uint _4994 = _4915 ? min(viRecord + 3u,"));
    // Each X offset is used once horizontally and twice diagonally.
    for x in ["_4935", "_4994"] {
        assert_eq!(s.matches(&format!(" + {x})")).count(), 3, "{x}");
    }
}
