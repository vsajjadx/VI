use suspect_ui::backdrop;
use suspect_ui::primitives::{FramePacket, OutputSpec};
use suspect_ui::raster::render;
use suspect_ui::shade::UiParams;
use suspect_ui::text::{ATLAS_SIZE, TextSystem};
use suspect_ui::views::{Scene, SceneState, build};
use sha2::{Digest, Sha256};

/// The four mock scenes in the identity of Suspect 3.0.0 (`theme::vd`). They stay, launcher ones included, though the
/// launcher is another program now: the renderer's own tests are written over them.
const GOLDENS_1080P: [(Scene, &str); 4] = [
    (
        Scene::LauncherHome,
        "8a5cf1a105ac6579dca4d6e2b8d175a45e8c1bce7b760441f5c713f026ec3fa8",
    ),
    (
        Scene::LauncherGraphics,
        "3a91002f47e051f6f97a84378a837b0508c5d444cf88c96136725a1a07cad684",
    ),
    (
        Scene::IngameQuicksheetHud,
        "7ae1db75e3712f67e678562a91bb2214136b3830ee98887aac1419323418fbed",
    ),
    (
        Scene::IngameCompactHud,
        "cd2695538c78c9840cbb010b2b99d87258836008d00ad4330bc9488249e743a5",
    ),
];

fn rendered_hash(scene: Scene, width: u32, height: u32) -> String {
    let mut text = TextSystem::new();
    let mut packet = FramePacket::with_capacity();
    build(
        scene,
        &mut packet,
        &mut text,
        OutputSpec::new(width, height, 1),
        1,
        &SceneState::default(),
    )
    .unwrap();
    let bg = backdrop::for_scene(scene.is_launcher(), width, height, None);
    let image = render(
        &packet,
        &bg,
        text.atlas().pixels(),
        ATLAS_SIZE,
        UiParams::default(),
    );
    // To look at them (`--features soft`): the folder the boot screen's shots go to (`suspect-ingame-ui`'s `prewarm_shots`).
    #[cfg(feature = "soft")]
    if let Some(dir) = std::env::var_os("SUSPECT_PREWARM_SHOTS").filter(|_| (width, height) == (1920, 1080)) {
        let dir = std::path::Path::new(&dir).join("mock");
        std::fs::create_dir_all(&dir).unwrap();
        suspect_ui::soft::write_png(&image, &dir.join(scene.file_name())).unwrap();
    }
    Sha256::digest(&image.rgba)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn procedural_1080p_scenes_match_their_goldens() {
    let mismatches: Vec<String> = GOLDENS_1080P
        .iter()
        .filter_map(|(scene, golden)| {
            let actual = rendered_hash(*scene, 1920, 1080);
            (actual != *golden).then(|| format!("{}: {actual}", scene.file_name()))
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "golden mismatch:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn rendering_twice_is_bit_identical() {
    assert_eq!(
        rendered_hash(Scene::IngameQuicksheetHud, 640, 360),
        rendered_hash(Scene::IngameQuicksheetHud, 640, 360)
    );
}
