//! Each wave32 covers 64 samples in Half and FullAdaptive. A vote on
//! the right-hand side of && omits lanes that disagree in HLSL 2021.
use std::path::Path;

#[test]
fn visibility_and_history_vote_on_both_pixels_in_all_lanes() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    let helper = std::fs::read_to_string(dir.join("trace_shadow_rays.hlsli")).unwrap();
    let body = helper.split_once("uint vi_shadow_pair_uniform(").unwrap().1
        .split_once('}').unwrap().0;
    assert!(body.contains("uint reference = WaveReadLaneFirst(first);"));
    assert!(body.contains("bool same = (first == reference) && (second == reference);"));
    assert!(body.contains("return WaveActiveAllTrue(same) ? 0xffffffffu : 0u;"));
    for (hash, pairs) in [
        ("002e93a6cc2aa355", [(17513, 17485, 17487), (17539, 17483, 17480)]),
        ("dbdbf36298727135", [(33258, 33228, 33229), (33284, 33231, 33227)]),
    ] {
        let source = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        for (result, first, second) in pairs {
            let vote = format!("uint _{result} = vi_shadow_pair_uniform(_{first}, _{second});");
            assert_eq!(source.matches(&vote).count(), 1, "{hash} needs {vote}");
        }
    }
}
