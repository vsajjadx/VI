use std::path::PathBuf;

use suspect_ingame_ui::host::ScreenshotNotice;
use suspect_ingame_ui::line::Line;
use suspect_ingame_ui::prewarm::{boot_bar, boot_card};
use suspect_ingame_ui::settings::{SettingId, Settings, value};
use suspect_ingame_ui::showcase::{RecordingHost, display_4k};
use suspect_ingame_ui::{
    AchievementNotice, AchievementTier, AchievementToastPosition, BundleNotice, OverlayShell, PrewarmLook, PrewarmReport, ToastKind, When,
};
use suspect_ui::primitives::{FramePacket, OutputSpec, SLOT_TOP};
use suspect_ui::views::Painter;
use suspect_ui::raster::{Image, render};
use suspect_ui::shade::UiParams;
use suspect_ui::text::{ATLAS_SIZE, TextSystem};

const W: u32 = 1920;
const H: u32 = 1080;

fn solid(rgb: [u8; 3]) -> Image {
    let rgba = (0..W * H).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
    Image { width: W, height: H, rgba }
}

fn bright_scene() -> Image {
    let mut rgba = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let v = y as f32 / H as f32;
            let sun = (1.0 - ((x as f32 - 1300.0).hypot(y as f32 - 160.0) / 900.0)).max(0.0);
            let [r, g, b] = if v < 0.62 {
                [168.0 + 80.0 * sun + 40.0 * v, 206.0 + 49.0 * sun, 244.0 + 11.0 * sun]
            } else {
                [196.0 - 60.0 * (v - 0.62), 182.0 - 70.0 * (v - 0.62), 150.0 - 60.0 * (v - 0.62)]
            };
            rgba.extend([r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8, 255]);
        }
    }
    Image { width: W, height: H, rgba }
}

fn shot(report: PrewarmReport, backdrop: &Image) -> Image {
    shot_with(report, backdrop, None)
}

fn shot_with(report: PrewarmReport, backdrop: &Image, heading: Option<&str>) -> Image {
    let quiet = Settings::defaults().with(SettingId::BootHint, value::OFF).with(SettingId::PerfHud, value::HUD_OFF);
    let spec = OutputSpec::new(W, H, 1);
    let mut shell = OverlayShell::new(quiet, display_4k(), 0.0);
    if let Some(heading) = heading {
        shell.set_prewarm_titles(heading, heading);
    }
    let mut host = RecordingHost::default();
    let mut text = TextSystem::new();
    let mut packet = FramePacket::with_capacity();
    shell.set_prewarm(report, 0.1);
    let t = 1.5;
    shell.set_prewarm(report, t);
    shell.tick(t, &mut host);
    assert_ne!(shell.build(&mut packet, &mut text, spec, 1).unwrap(), 0);
    render(&packet, backdrop, text.atlas().pixels(), ATLAS_SIZE, UiParams::default())
}

fn changed(shown: &Image, backdrop: &Image) -> Vec<(u32, u32)> {
    shown
        .rgba
        .chunks_exact(4)
        .zip(backdrop.rgba.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| (i as u32 % W, i as u32 / W))
        .collect()
}

fn bounds(px: &[(u32, u32)]) -> (u32, u32, u32, u32) {
    px.iter().fold((u32::MAX, u32::MAX, 0, 0), |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)))
}

fn save(name: &str, img: &Image) {
    let Some(dir) = std::env::var_os("SUSPECT_PREWARM_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    suspect_ui::soft::write_png(img, &dir.join(name)).unwrap();
}

const BOOT_SLATE: [u8; 3] = [0x35, 0x36, 0x43];

/// The boot screen is its card: in the middle, inside the band of rows the overlay's own proof on the GPU keeps free
/// (35 % to 65 %), and no wider than the bar and its margins.
fn assert_centered(px: &[(u32, u32)], name: &str) {
    let (x0, y0, x1, y1) = bounds(px);
    let mid_x = (x0 + x1) as i64 / 2 - W as i64 / 2;
    assert!(mid_x.abs() <= 2, "{name}: drawn {x0}..{x1}, off center by {mid_x}");
    assert!(y0 >= H * 35 / 100 && y1 <= H * 60 / 100, "{name}: drawn rows {y0}..{y1}");
    assert!(x1 - x0 <= 640, "{name}: {} px wide", x1 - x0);
}

/// The pixels of `px` as light as the S or the text: the card's ground and its rim are darker.
fn light(img: &Image, px: &[(u32, u32)]) -> Vec<(u32, u32)> {
    px.iter().copied().filter(|&(x, y)| img.rgba[((y * W + x) * 4) as usize] >= 0xB8).collect()
}

#[test]
fn the_boot_screen_sits_in_the_middle_of_the_slate_boot_backdrop() {
    let backdrop = solid(BOOT_SLATE);
    let bar = boot_bar(W as f32, H as f32);
    for (name, report) in [
        ("01_boot_compiling_97pct_1080p.png", PrewarmReport::active(58_565, 60_620, false, PrewarmLook::Boot)),
        ("02_boot_loading_42pct_1080p.png", PrewarmReport::active(25_460, 60_620, true, PrewarmLook::Boot)),
    ] {
        let img = shot(report, &backdrop);
        let px = changed(&img, &backdrop);
        assert!(px.len() > 3000, "{name}: {} pixels", px.len());
        assert_centered(&px, name);
        assert!(px.iter().any(|&(_, y)| y as f32 > bar.bottom() + 4.0), "{name}: no readout under the bar");
        // The S, in its cold silver, as tall as the web's mark is for its width (its tips are too fine to count as light).
        let above: Vec<_> = px.iter().copied().filter(|&(_, y)| (y as f32) < bar.y - 58.0).collect();
        let logo = light(&img, &above);
        let (x0, y0, x1, y1) = bounds(&logo);
        assert!(logo.len() > 1000, "{name}: the logo has {} pixels", logo.len());
        assert!((((x0 + x1) / 2) as i64 - W as i64 / 2).abs() <= 2, "{name}: the logo spans {x0}..{x1}");
        assert!((y1 - y0).abs_diff(53) <= 2 && (x1 - x0).abs_diff(45) <= 3, "{name}: the logo is {} by {}", x1 - x0, y1 - y0);
        assert!(logo.iter().all(|&(x, y)| { let i = ((y * W + x) * 4) as usize; img.rgba[i] <= img.rgba[i + 1] && img.rgba[i + 1] <= img.rgba[i + 2] }), "{name}: the logo is not cold");
        // The ground is the card's own night blue, whatever is behind it.
        let card = boot_card(W as f32, H as f32);
        let i = (((card.y as u32 + 20) * W + card.x as u32 + 20) * 4) as usize;
        assert!(img.rgba[i..i + 3].iter().all(|&c| c < 0x40), "{name}: the ground is {:?}", &img.rgba[i..i + 3]);
        save(name, &img);
    }
}

/// What a first start in two steps says over its count, whole in every language.
#[test]
fn the_first_of_two_steps_fits_the_boot_screen_in_every_language() {
    let backdrop = solid(BOOT_SLATE);
    for (language, texts) in [
        ("en", include_str!("../../../locales/en.json")),
        ("es", include_str!("../../../locales/es.json")),
        ("fr", include_str!("../../../locales/fr.json")),
        ("de", include_str!("../../../locales/de.json")),
        ("pl", include_str!("../../../locales/pl.json")),
        ("pt-BR", include_str!("../../../locales/pt-BR.json")),
        ("ru", include_str!("../../../locales/ru.json")),
        ("tr", include_str!("../../../locales/tr.json")),
        ("zh-CN", include_str!("../../../locales/zh-CN.json")),
        ("zh-TW", include_str!("../../../locales/zh-TW.json")),
    ] {
        for (number, key) in [(5, "overlay.first_step"), (6, "overlay.first_step_world")] {
            let after = texts.split_once(&format!("\"{key}\": \"")).unwrap_or_else(|| panic!("{language}: {key}")).1;
            let heading = after.split_once('"').unwrap().0;
            assert!(heading.len() <= 96, "{language}: {key} is cut");
            assert!(heading.contains('1') && heading.contains('2'), "{language}: {key} says which step it is");
            let img = shot_with(PrewarmReport::active(1_964, 5_525, false, PrewarmLook::Boot), &backdrop, Some(heading));
            let px = changed(&img, &backdrop);
            let (x0, y0, x1, y1) = bounds(&px);
            assert!(((x0 + x1) as i64 / 2 - W as i64 / 2).abs() <= 2, "{language}: {key} spans {x0}..{x1}");
            assert!(x1 - x0 <= 640 && y0 >= H * 35 / 100 && y1 <= H * 60 / 100, "{language}: {key} spans {x0}..{x1}, {y0}..{y1}");
            // The words over the bar are no wider than it.
            let bar = boot_bar(W as f32, H as f32);
            let words: Vec<_> = light(&img, &px).into_iter().filter(|&(_, y)| (y as f32) < bar.y - 4.0 && (y as f32) > bar.y - 34.0).collect();
            let (x0, _, x1, _) = bounds(&words);
            assert!(words.len() > 300 && x0 as f32 >= bar.x - 1.0 && x1 as f32 <= bar.right() + 1.0, "{language}: {key}: the words span {x0}..{x1}");
            if matches!(language, "en" | "es") {
                save(&format!("{number:02}_boot_{}_{language}_1080p.png", key.trim_start_matches("overlay.")), &img);
            }
        }
    }
}

#[test]
fn an_unknown_total_pulses_the_bar_and_shows_no_count() {
    let backdrop = solid(BOOT_SLATE);
    let bar = boot_bar(W as f32, H as f32);
    let img = shot(PrewarmReport::active(0, 0, false, PrewarmLook::Boot), &backdrop);
    let px = changed(&img, &backdrop);
    assert_centered(&px, "of == 0");
    let under: Vec<_> = px.iter().copied().filter(|&(x, y)| y as f32 > bar.bottom() + 1.0 && (x as f32) >= bar.x && (x as f32) <= bar.right()).collect();
    assert!(light(&img, &under).is_empty(), "a count or percent was drawn for an unknown total");
    save("03_boot_compiling_0pct_init_1080p.png", &img);
}

#[test]
fn the_gameplay_banner_is_a_top_pill_that_leaves_the_middle_alone() {
    let backdrop = bright_scene();
    let img = shot(PrewarmReport::active(812, 4_096, false, PrewarmLook::Banner), &backdrop);
    let px = changed(&img, &backdrop);
    let (x0, y0, x1, y1) = bounds(&px);
    assert!(px.len() > 2000, "{} pixels", px.len());
    assert!(y0 >= 4 && y1 <= 40, "the pill spans rows {y0}..{y1}");
    assert!(((x0 + x1) as i64 / 2 - W as i64 / 2).abs() <= 2, "the pill spans {x0}..{x1}");
    assert!(x1 - x0 < W / 3);
    save("04_gameplay_banner_optin_1080p.png", &img);
}

fn quiet_shell() -> OverlayShell {
    let quiet = Settings::defaults().with(SettingId::BootHint, value::OFF).with(SettingId::PerfHud, value::HUD_OFF);
    OverlayShell::new(quiet, display_4k(), 0.0)
}

/// What the shell shows a second and a half after `from`, once `host`'s notices have come in, drawn over `backdrop`.
fn settled(shell: &mut OverlayShell, host: &mut RecordingHost, backdrop: &Image, from: f64) -> (FramePacket, Image) {
    let (mut text, mut packet) = (TextSystem::new(), FramePacket::with_capacity());
    for step in 1..=180 {
        shell.tick(from + step as f64 / 120.0, host);
    }
    assert_ne!(shell.build(&mut packet, &mut text, OutputSpec::new(W, H, 1), 1).unwrap(), 0);
    let img = render(&packet, backdrop, text.atlas().pixels(), ATLAS_SIZE, UiParams::default());
    (packet, img)
}

/// A notice is a flat pill at the top: no glass (nothing of the frame is read back), in the middle, signed with the S.
fn assert_notice(name: &str, packet: &FramePacket, img: &Image, backdrop: &Image, rows: (u32, u32)) {
    assert_eq!(packet.slot_mask(), SLOT_TOP, "{name}");
    assert!(packet.glass().is_empty(), "{name}: a notice reads the frame back");
    let px = changed(img, backdrop);
    let (x0, y0, x1, y1) = bounds(&px);
    assert!(px.len() > 4000, "{name}: {} pixels", px.len());
    assert!(y0 >= rows.0 && y1 <= rows.1, "{name}: drawn rows {y0}..{y1}");
    assert!(((x0 + x1) as i64 / 2 - W as i64 / 2).abs() <= 2, "{name}: drawn {x0}..{x1}");
    // The S at the right end, well inside the plate: 18 rows of light pixels.
    let sign: Vec<_> = light(img, &px).into_iter().filter(|&(x, y)| x + 38 >= x1 && x + 16 <= x1 && y >= y0 + 8 && y + 8 <= y1).collect();
    let (_, s0, _, s1) = bounds(&sign);
    assert!(sign.len() > 60 && (s1 - s0).abs_diff(17) <= 2, "{name}: the S has {} pixels in rows {s0}..{s1}", sign.len());
    save(name, img);
}

/// The notices of a capture, of a bug bundle and of a setting, over a bright scene and over a dark one.
#[test]
fn the_notices_are_flat_pills_signed_with_the_s() {
    let (bright, dark) = (bright_scene(), solid([0x0B, 0x0D, 0x12]));
    let shot = Line::format(format_args!("screenshots\\Suspect 2026-12-26 21.14.03.png"));
    for (name, done, backdrop) in [
        ("07_notice_screenshot_saved_1080p.png", ScreenshotNotice::Saved(shot), &bright),
        ("08_notice_screenshot_saved_dark_1080p.png", ScreenshotNotice::Saved(shot), &dark),
        ("09_notice_screenshot_failed_1080p.png", ScreenshotNotice::Failed(Line::format(format_args!("the disk is full"))), &bright),
    ] {
        let (mut shell, mut host) = (quiet_shell(), RecordingHost { shot_done: Some(done), ..RecordingHost::default() });
        let (packet, img) = settled(&mut shell, &mut host, backdrop, 0.0);
        assert_notice(name, &packet, &img, backdrop, (30, 84));
    }

    let (mut shell, mut host) = (quiet_shell(), RecordingHost::default());
    assert!(shell.request_bug_bundle(0.0, &mut host));
    let (packet, img) = settled(&mut shell, &mut host, &bright, 0.0);
    assert_notice("10_notice_bug_bundle_capturing_1080p.png", &packet, &img, &bright, (30, 84));
    host.bundle_done = Some(BundleNotice::saved("bug-repro-20261226-211403.zip"));
    let (packet, img) = settled(&mut shell, &mut host, &bright, 1.5);
    assert_notice("11_notice_bug_bundle_saved_1080p.png", &packet, &img, &bright, (30, 84));

    for (name, kind) in [
        ("12_notice_setting_saved_restart_1080p.png", ToastKind::SettingSaved(SettingId::Upscaler, When::Start)),
        ("13_notice_setting_applied_live_1080p.png", ToastKind::SettingSaved(SettingId::Sharpening, When::Now)),
    ] {
        let mut view = quiet_shell().view();
        (view.notice, view.notice_kind) = (1.0, kind);
        let (mut text, mut packet) = (TextSystem::new(), FramePacket::with_capacity());
        packet.reset(OutputSpec::new(W, H, 1), 1);
        let mut p = Painter::new(&mut packet, &mut text);
        suspect_ingame_ui::paint::overlay(&mut p, &view);
        assert!(p.error().is_none());
        packet.finish();
        let img = render(&packet, &bright, text.atlas().pixels(), ATLAS_SIZE, UiParams::default());
        assert_notice(name, &packet, &img, &bright, (30, 84));
    }
}

/// The notice of an achievement: the same flat card for every tier, told apart by its emblem and its text.
#[test]
fn the_achievement_notice_is_a_flat_card_signed_with_the_s() {
    let (bright, dark) = (bright_scene(), solid([0x0B, 0x0D, 0x12]));
    for (name, title, subtitle, gamerscore, tier, backdrop) in [
        ("14_achievement_silver_1080p.png", "Daredevil Circuit", "Achievement unlocked", 40, AchievementTier::Silver, &bright),
        ("15_achievement_gold_dark_1080p.png", "Master of the Festival", "Achievement unlocked", 100, AchievementTier::Gold, &dark),
        ("16_achievement_mythic_1080p.png", "Legend of the Horizon", "Achievement unlocked", 0, AchievementTier::Mythic, &bright),
    ] {
        let (mut shell, mut host) = (quiet_shell(), RecordingHost::default());
        shell.push_achievement_toast(
            AchievementNotice {
                id: 14,
                title: Line::format(format_args!("{title}")),
                subtitle: Line::format(format_args!("{subtitle}")),
                gamerscore,
                tier,
                secret: false,
                progress_only: false,
                position: AchievementToastPosition::TopCenter,
            },
            0.0,
        );
        let (packet, img) = settled(&mut shell, &mut host, backdrop, 0.0);
        assert_notice(name, &packet, &img, backdrop, (30, 108));
        // No tier has a colour of its own: nothing drawn is warm (gold) or green.
        let px = changed(&img, backdrop);
        let warm = light(&img, &px).into_iter().filter(|&(x, y)| { let i = ((y * W + x) * 4) as usize; img.rgba[i] > img.rgba[i + 2] }).count();
        assert_eq!(warm, 0, "{name}");
    }
}