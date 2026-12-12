//! Regression for larpcity/larp #3958. Both reservations in each local
//! shadow trace must rank lanes with the same ballot that sized the atomic
//! allocation, even if the compiler splits control flow around the atomic.
//! Keep this outside src so a test change does not invalidate translations.

use std::path::Path;

#[test]
fn shadow_tile_indices_reuse_the_reservation_ballot() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    // Shader, then (predicate, reserved ballot, count mask, rank ballot).
    // First reservation allocates atlas cells, second appends denoiser jobs.
    for (hash, reservations) in [
        ("96ccb14ef981fd85", [(22448, 22449, 22450, 22470), (22516, 22517, 22518, 22536)]),
        ("002e93a6cc2aa355", [(17684, 17685, 17686, 17706), (17749, 17750, 17751, 17769)]),
        ("0e64f14fae060d04", [(19378, 19379, 19380, 19400), (19446, 19447, 19448, 19466)]),
        ("dbdbf36298727135", [(33430, 33431, 33432, 33460), (33514, 33515, 33516, 33546)]),
    ] {
        let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        for (slot, (predicate, saved, count, rank)) in reservations.into_iter().enumerate() {
            let vote = format!("WaveActiveBallot(_{predicate})");
            assert_eq!(text.matches(&vote).count(), 1, "{hash}: repeated {vote}");
            let (_, rest) = text.split_once(&format!("uint4 _{saved} = {vote};")).unwrap();
            let (allocation, indices) = rest.split_once(&format!("uint4 _{rank} = _{saved};"))
                .unwrap_or_else(|| panic!("{hash}: rank must reuse _{saved}"));
            assert!(allocation.contains(&format!("uint _{count} = _{saved}.x;")));
            assert!(allocation.lines().any(|line| {
                line.contains(".InterlockedAdd(") && line.contains(&format!("countbits(_{count})"))
            }), "{hash}: reservation changed");
            let mask = if slot == 0 {
                let name = format!("_{}", rank + 1);
                assert!(indices.contains(&format!("uint {name} = _{rank}.x;")));
                name
            } else {
                format!("_{rank}.x")
            };
            assert!(indices.contains(&format!("countbits({mask} &")), "{hash}: index mask changed");
        }
    }
}
