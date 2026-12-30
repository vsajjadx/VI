//! What a picture mode does with the resolution, said beside it before it is applied.

use super::*;

/// The menu's text with the picture mode `word` prepared.
fn prepared(rig: &mut Rig, word: &str) -> String {
    let mode = own("picture_mode").unwrap();
    go_to(&mut rig.menu, mode);
    rig.menu.set(mode, saved::of_word(mode, word).unwrap());
    text_of(&mut rig.menu)
}

#[test]
fn a_picture_mode_says_what_becomes_of_the_size_the_player_chose() {
    let own_size = "[display]\nresolution = \"1920x1080\"\n\n[graphics]\nupscaler = \"dlss\"\n";
    let Some(mut rig) = alone_with("size::a_picture_mode_says_what_becomes_of_the_size_the_player_chose", own_size) else { return };
    let size = engine(SettingId::Resolution);
    let file = |rig: &Rig| rig.saved("display", "resolution");

    let text = prepared(&mut rig, "native-1440p");
    assert!(text.contains("Changes the resolution from 1920x1080 to 2560x1440"), "{text}");
    assert_eq!(file(&rig).as_deref(), Some("1920x1080"), "said before anything is written");
    let text = prepared(&mut rig, "series-x");
    assert!(text.contains("Keeps the resolution you chose, 1920x1080"), "{text}");
    rig.apply();
    assert_eq!((file(&rig).as_deref(), rig.saved("suspect", "picture_mode").as_deref()), (Some("1920x1080"), Some("series-x")));
    assert_eq!(rig.menu.held.text(size, rig.menu.held.value(size)), "1920x1080");

    // While its choices are gone through, too.
    let mode = own("picture_mode").unwrap();
    rig.menu.edit = saved::of_word(mode, "1080p-upscaled");
    assert!(text_of(&mut rig.menu).contains("Changes the resolution from 1920x1080 to 2560x1440"));
    rig.menu.edit = None;
    // A resolution prepared with it is the player's own word, and wins.
    rig.menu.set(size, 0);
    let text = prepared(&mut rig, "native-1440p");
    assert!(!text.contains("Changes the resolution") && !text.contains("Keeps the resolution"), "{text}");
    draft::act(&mut rig.menu, 1);

    prepared(&mut rig, "native-1440p");
    rig.apply();
    assert_eq!(file(&rig).as_deref(), Some("2560x1440"));
    let text = prepared(&mut rig, "series-x");
    assert!(text.contains("Changes the resolution from 2560x1440 to Match monitor"), "{text}");
    let text = prepared(&mut rig, "ps5-pro");
    assert!(!text.contains("Changes the resolution") && !text.contains("Keeps the resolution"), "it leaves it alone: {text}");
}

/// A mode that asks for the monitor's size takes away the one the mode in the file wrote. A copy with that same size as
/// the player's own brings it back all the same.
#[test]
fn a_copy_of_the_settings_brings_the_players_own_size_back_with_its_mode() {
    let own_size = "[display]\nresolution = \"2560x1440\"\n\n[graphics]\nupscaler = \"dlss\"\n";
    let Some(mut rig) = alone_with("size::a_copy_of_the_settings_brings_the_players_own_size_back_with_its_mode", own_size) else { return };
    let mode = own("picture_mode").unwrap();
    let file = |rig: &Rig| [rig.saved("suspect", "picture_mode"), rig.saved("display", "resolution")].map(Option::unwrap_or_default);
    let pick = |rig: &mut Rig, word: &str| rig.choose(mode, saved::of_word(mode, word).unwrap());
    pick(&mut rig, "series-x");
    assert_eq!(file(&rig), ["series-x", "2560x1440"]);
    let kept = unified_config::canonical_snapshot(&rig.file).unwrap();
    crate::settings::copies::write(&crate::settings::copies::stable_path(&rig.file), &kept).unwrap();

    pick(&mut rig, "native-1440p");
    draft::act(&mut rig.menu, 3);
    go_to(&mut rig.menu, mode);
    let text = text_of(&mut rig.menu);
    assert!(!text.contains("Changes the resolution"), "it comes with its size: {text}");
    rig.apply();
    assert_eq!(file(&rig), ["series-x", "2560x1440"], "the last stable settings");
    draft::act(&mut rig.menu, 3);
    assert_eq!(rig.note(), "You already have your last stable settings.");

    // Another mode chosen by hand over the prepared one goes by its own word, and says so.
    pick(&mut rig, "native-1440p");
    draft::act(&mut rig.menu, 3);
    let text = prepared(&mut rig, "series-s");
    assert!(text.contains("Changes the resolution from 2560x1440 to Match monitor"), "{text}");
    rig.apply();
    assert_eq!(file(&rig)[0], "series-s");
    assert!(["", "match_monitor"].contains(&file(&rig)[1].as_str()), "{:?}", file(&rig));
}

/// The interface goes to the edges of a wide screen without being asked. The row said "Centered" there all the same, and
/// choosing just that changed nothing.
#[test]
fn on_a_wide_screen_the_placement_nobody_chose_is_the_edges_and_centered_can_be_chosen() {
    use suspect_gpu::hud_layout::selected_virtual_size;
    const WIDE: (u32, u32) = (3440, 1440);
    let Some(mut rig) = alone("size::on_a_wide_screen_the_placement_nobody_chose_is_the_edges_and_centered_can_be_chosen") else { return };
    let row = engine(SettingId::HudPlacement);
    let shown = |rig: &Rig| rig.menu.held.value(row).and_then(|v| saved::word(row, v));
    let file = |rig: &Rig| rig.saved("graphics.game", "hud_placement");
    assert_eq!(shown(&rig), Some("centered"), "no wide screen");

    suspect_core::NATIVE_OUTPUT.set(WIDE).unwrap();
    rig.menu.held.read();
    assert_eq!((shown(&rig), selected_virtual_size(WIDE)), (Some("screen edges"), Some((5160, 2160))));
    assert_eq!(file(&rig), None, "nobody chose it");
    rig.choose(row, saved::of_word(row, "centered").unwrap());
    assert_eq!((shown(&rig), selected_virtual_size(WIDE)), (Some("centered"), Some((3840, 2160))));
    assert_eq!(file(&rig).as_deref(), Some("centered"));
    rig.choose(row, rig.menu.held.default_of(row).unwrap());
    assert_eq!((shown(&rig), selected_virtual_size(WIDE)), (Some("screen edges"), Some((5160, 2160))));
    assert!(file(&rig).is_none_or(|word| word == "default"), "no choice again");
}
