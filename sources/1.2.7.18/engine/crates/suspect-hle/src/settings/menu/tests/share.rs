//! The settings as a short code: copied in the menu, and another player's prepared, applied and undone.

use suspect_settings_core::own::PICTURE_MODE;
use suspect_settings_core::share::{self as codes, Code};
use suspect_settings_core::toml::UnifiedValue;

use super::*;
use crate::settings::{boot, copies};

const PS5_PRO: &str = "VS11JC";
const SERIES_X: &str = "VS1BRR";

impl Rig {
    /// The game started again with `var` = `to` in `[overrides]`, which fixes its option.
    fn start_with(&mut self, var: &str, to: &str) {
        // SAFETY: this process runs this test alone, and nothing else reads its variables now.
        unsafe { std::env::set_var(var, to) };
        crate::settings::record_override(var);
        crate::settings::own::start(&self.file_now());
        crate::settings::load(self.dir.join("settings.ini"));
        self.menu = Menu::at_start();
        self.menu.open();
    }

    fn press(&mut self, press: Press) -> String {
        go_to(&mut self.menu, Row::Press(press));
        self.tap(CONFIRM);
        self.note().to_owned()
    }

    fn copied(&mut self) -> String {
        self.press(Press::ShareCopy);
        clipboard::testing::read().ok().flatten().expect("a code")
    }

    fn paste(&mut self, text: &str) -> String {
        clipboard::testing::put(Ok(Some(text)));
        self.press(Press::SharePaste)
    }

    fn file_now(&self) -> UnifiedDoc {
        unified_config::flush_unified_writes_sync().unwrap();
        unified_config::canonical_snapshot(&self.file).unwrap()
    }
}

/// The options that differ, by the words of the code's table.
fn differ(a: &UnifiedDoc, b: &UnifiedDoc) -> Vec<String> {
    codes::changed(a, b).into_iter().map(|(row, a, b)| format!("{}: {a} / {b}", row.name())).collect()
}

fn undo(rig: &mut Rig) {
    draft::act(&mut rig.menu, 1);
}

#[test]
fn a_code_copied_here_gives_the_same_options_back() {
    let Some(mut rig) = alone("share::a_code_copied_here_gives_the_same_options_back") else { return };
    rig.choose(engine(SettingId::Upscaler), value::UPSCALER_DLSS_RR);
    rig.choose(engine(SettingId::HudScale), saved::of_word(engine(SettingId::HudScale), "125%").unwrap());
    rig.choose(engine(SettingId::MotionBlur), value::OFF);
    rig.choose(own("crowd_density").unwrap(), saved::of_word(own("crowd_density").unwrap(), "50%").unwrap());
    let mine = rig.file_now();
    let code = rig.copied();
    assert_eq!(rig.note(), format!("Copied: {code}"));

    // What is only prepared is not in it, and is told.
    rig.menu.set(engine(SettingId::Vignette), value::OFF);
    assert_eq!(rig.press(Press::ShareCopy), format!("Copied, without what is prepared and not applied: {code}"));
    rig.tap(DISCARD);

    assert_eq!(rig.paste(&code), "You already have these settings.");
    rig.reset_everything();
    rig.apply();
    let usual = rig.file_now();
    assert!(!differ(&mine, &usual).is_empty());
    let note = rig.paste(&format!("mine: `{}`", code.to_lowercase()));
    // Everything as new is also the PC's language, so what the menu says is no longer in English here.
    assert_eq!(note, say("menu.note.code_staged", &[&draft::prepared(&rig.menu)]));
    assert_eq!(differ(&rig.file_now(), &usual), [""; 0], "nothing changes until it is applied");
    rig.apply();
    assert_eq!(differ(&rig.file_now(), &mine), [""; 0]);
    undo(&mut rig);
    assert_eq!(differ(&rig.file_now(), &usual), [""; 0]);
}

/// Every code of the format's vectors, over two files: the launcher writes it at once ([`Code::put`]), the menu as
/// prepared changes, and both leave the same options.
#[test]
fn a_code_leaves_the_same_options_here_and_in_the_launcher() {
    let Some(mut rig) = alone("share::a_code_leaves_the_same_options_here_and_in_the_launcher") else { return };
    let vectors = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../suspect-settings-core/tests/share_codes_v1.txt");
    let vectors = std::fs::read_to_string(vectors).unwrap();
    let mut all: Vec<(String, Code)> = vectors.lines().filter_map(|line| line.split_whitespace().next()).filter_map(|code| Some((code.to_owned(), codes::read(code).ok()?))).collect();
    assert!(all.len() > 15, "{}", all.len());
    // The set of a picture mode without its name.
    let nameless = codes::make(&UnifiedDoc::parse("[graphics]\nupscaler = \"off\"\n")).code;
    all.push((nameless.clone(), codes::read(&nameless).unwrap()));
    // As a player has it: that set chosen by hand; the mode with a value of its set changed; another, and options of the
    // PC; then with what goes together, ray reconstruction and its upscaler.
    let before = [("graphics", "vram_limit", "60%"), ("display", "resolution", "1920x1080"), ("suspect", "monitor", "compact")];
    let row = own(PICTURE_MODE).unwrap();
    for mode in ["none", "by hand", "series-x", "series-s", "custom"] {
        if let Some(v) = saved::of_word(row, mode) {
            rig.choose(row, v);
        }
        match mode {
            "by hand" => rig.choose(engine(SettingId::Upscaler), value::UPSCALER_OFF),
            "series-x" => rig.choose(engine(SettingId::Upscaler), value::UPSCALER_DLSS),
            "custom" => {
                rig.choose(engine(SettingId::Upscaler), value::UPSCALER_DLSS_RR);
                assert_eq!(rig.saved("graphics", "ray_reconstruction").as_deref(), Some("true"));
            }
            _ => {}
        }
        for (section, key, word) in before.into_iter().filter(|_| matches!(mode, "series-s" | "custom")) {
            let row = saved::row_of(section, key).unwrap();
            let v = saved::of_word(row, word).unwrap_or_else(|| panic!("{key} has no {word}"));
            rig.choose(row, v);
        }
        let mine = rig.file_now();
        for (text, code) in &all {
            let mut launcher = mine.clone();
            let kept = code.put(&mut launcher, &boot::boot_caps());
            assert!(kept.is_empty(), "{text}: a card that can do everything");
            rig.paste(text);
            rig.apply();
            assert_eq!(differ(&rig.file_now(), &launcher), [""; 0], "{text} over {mode}");
            for (section, key, _) in before {
                let of = |doc: &UnifiedDoc| doc.get(section, key).and_then(|value| value.scalar_text());
                assert!(key == "monitor" || of(&rig.file_now()) == of(&mine), "{text}: {key} is of this PC");
            }
            if !differ(&launcher, &mine).is_empty() {
                undo(&mut rig);
            }
            assert_eq!(differ(&rig.file_now(), &mine), [""; 0], "{text} over {mode}, undone");
        }
    }
}

#[test]
fn a_clipboard_without_a_code_prepares_nothing_and_one_that_is_held_is_said() {
    let Some(mut rig) = alone("share::a_clipboard_without_a_code_prepares_nothing_and_one_that_is_held_is_said") else { return };
    rig.choose(engine(SettingId::MotionBlur), value::OFF);
    let code = rig.copied();
    rig.menu.set(engine(SettingId::Vignette), value::OFF);
    for (text, said) in [
        ("hello", "There is no settings code on the clipboard. Copy one first."),
        (&code[..code.len() - 1], "The code is cut or has a wrong character. Copy it again."),
        ("VS206S", "This code needs a newer version of Suspect."),
    ] {
        assert_eq!(rig.paste(text), said, "{text}");
        assert_eq!(draft::prepared(&rig.menu), 1, "what was prepared stays");
    }
    rig.tap(DISCARD);
    clipboard::testing::put(Ok(None));
    assert_eq!(rig.press(Press::SharePaste), "There is no settings code on the clipboard. Copy one first.");
    clipboard::testing::put(Err(()));
    assert_eq!(rig.press(Press::SharePaste), "Another program is using the clipboard. Try again.");
    assert_eq!(rig.press(Press::ShareCopy), format!("The clipboard did not take it. The code is {code}"));
    assert!(!copies::stable_path(&rig.file).exists());
}

#[test]
fn an_option_that_a_variable_fixes_stays_and_is_counted() {
    let Some(mut rig) = alone("share::an_option_that_a_variable_fixes_stays_and_is_counted") else { return };
    let row = own("crowd_density").unwrap();
    rig.choose(row, saved::of_word(row, "50%").unwrap());
    rig.choose(engine(SettingId::Vignette), value::OFF);
    let code = rig.copied();
    rig.reset_everything();
    rig.apply();
    // SAFETY: this process runs this test alone, and nothing else reads its variables now.
    unsafe { std::env::set_var("SUSPECT_CROWD_DENSITY", "125%") };
    crate::settings::own::start(&rig.file_now());
    rig.menu.open();
    // In the PC's language by now.
    assert_eq!(rig.paste(&code), say("menu.note.code_partly", &[&1, &1]));
    assert!(!draft::staged(&rig.menu, row));
    rig.apply();
    assert_eq!(rig.saved("suspect", "crowd_density"), None);
    assert_eq!(rig.saved("graphics", "vignette").as_deref(), Some("false"));
}

/// Raw ray reconstruction runs on its own upscaler: with another fixed by a variable the engine refuses it.
#[test]
fn an_option_that_needs_a_fixed_one_stays_and_is_counted() {
    let Some(mut rig) = alone("share::an_option_that_needs_a_fixed_one_stays_and_is_counted") else { return };
    rig.start_with("SUSPECT_UPSCALER", "fsr");
    let mine = rig.file_now();
    let note = rig.paste(PS5_PRO);
    let n = draft::prepared(&rig.menu);
    let fixed = [SettingId::Upscaler, SettingId::RayReconstruction, SettingId::RrRaw];
    assert_eq!(note, say("menu.note.code_partly", &[&n, &fixed.len()]));
    assert!(n > 5 && fixed.iter().all(|&id| !draft::staged(&rig.menu, engine(id))), "{:?}", rig.menu.draft);
    rig.apply();
    assert_eq!((rig.note(), draft::prepared(&rig.menu)), (format!("Changes applied: {n}.").as_str(), 0));
    assert_eq!(rig.saved("graphics", "rr_raw"), None);
    assert_eq!(rig.paste(PS5_PRO), say("menu.note.code_partly", &[&0, &fixed.len()]));
    rig.tap(APPLY);
    undo(&mut rig);
    assert_eq!(rig.note(), format!("Changes undone: {n}."));
    assert_eq!(differ(&rig.file_now(), &mine), [""; 0]);
    // The row says it too.
    rig.menu.set(engine(SettingId::RrRaw), value::ON);
    assert_eq!((rig.note(), draft::prepared(&rig.menu)), ("Fixed by [overrides] in suspect.toml.", 0));
}

/// The same for the latency mode, whose frame warp has a variable of its own.
#[test]
fn a_latency_mode_that_needs_a_fixed_frame_warp_stays_and_is_counted() {
    let Some(mut rig) = alone("share::a_latency_mode_that_needs_a_fixed_frame_warp_stays_and_is_counted") else { return };
    rig.start_with("SUSPECT_FRAME_WARP", "0");
    let code = codes::make(&UnifiedDoc::parse("[graphics]\nlatency_mode = \"frame_warp\"\n")).code;
    assert_eq!(rig.paste(&code), say("menu.note.code_partly", &[&0, &1]));
    rig.menu.set(engine(SettingId::Reflex), 3);
    assert_eq!((rig.note(), draft::prepared(&rig.menu)), ("Fixed by [overrides] in suspect.toml.", 0));
    rig.menu.set(engine(SettingId::Reflex), 2);
    assert_eq!(draft::prepared(&rig.menu), 1, "a choice without it");
}

/// What the engine refuses stays prepared, and applying it again leaves the way back from the rest.
#[test]
fn a_refused_change_applied_again_leaves_what_there_is_to_undo() {
    let Some(mut rig) = alone("share::a_refused_change_applied_again_leaves_what_there_is_to_undo") else { return };
    rig.start_with("SUSPECT_UPSCALER", "fsr");
    let (vignette, raw) = (engine(SettingId::Vignette), engine(SettingId::RrRaw));
    rig.menu.set(vignette, value::OFF);
    rig.menu.draft.push((raw, value::ON));
    for _ in 0..2 {
        rig.apply();
        assert_eq!((rig.note(), draft::staged(&rig.menu, raw)), (say("menu.note.refused", &[&words::label(raw)]).as_str(), true));
        assert_eq!(rig.saved("graphics", "vignette").as_deref(), Some("false"));
    }
    rig.tap(DISCARD);
    assert_eq!(rig.note(), "Changes discarded.");
    rig.tap(DISCARD);
    assert_eq!(rig.note(), "Changes undone: 1.");
    assert_eq!(rig.menu.held.value(vignette), Some(value::ON));
}

/// The set of a picture mode is here and its name is not: the name is a change as any other.
#[test]
fn a_code_that_only_names_the_picture_mode_is_one_change() {
    let test = "share::a_code_that_only_names_the_picture_mode_is_one_change";
    let Some(mut rig) = alone_with(test, "[graphics]\nupscaler = \"off\"\n") else { return };
    let mode = own(PICTURE_MODE).unwrap();
    let named = || crate::settings::own::get(PICTURE_MODE);
    assert_eq!(rig.paste(SERIES_X), "Changes from the code: 1. Look at them and apply.");
    go_to(&mut rig.menu, mode);
    assert!(tag_of(&rig.menu, mode).is_some());
    let text = text_of(&mut rig.menu);
    assert!(text.contains("Prepared, not applied\nSeries X, game's own"), "{text}");
    rig.tap(DISCARD);
    rig.choose(engine(SettingId::Vignette), value::OFF);
    assert_eq!((rig.note(), named()), ("Changes applied: 1.", "custom"), "nothing of a code that was left");
    undo(&mut rig);

    rig.paste(SERIES_X);
    draft::request_apply(&mut rig.menu);
    assert!(rig.menu.dialog.is_none(), "a name waits for no start");
    assert_eq!((rig.note(), named()), ("Changes applied: 1.", "series-x"));
    assert_eq!(rig.paste(SERIES_X), "You already have these settings.");
    undo(&mut rig);
    assert_eq!((rig.note(), named()), ("Changes undone: 1.", "custom"));
    assert_eq!(rig.saved("graphics", "upscaler").as_deref(), Some("off"));
}

/// A mode without an upscaler chosen with Ray Reconstruction on left that on in the file, and any change of its row, by
/// a code or by its undo, brought DLSS back.
#[test]
fn a_mode_without_upscaler_stays_after_a_code_and_its_undo() {
    let Some(mut rig) = alone("share::a_mode_without_upscaler_stays_after_a_code_and_its_undo") else { return };
    let mode = own(PICTURE_MODE).unwrap();
    let up = |rig: &Rig| (rig.saved("graphics", "upscaler").unwrap_or_default(), crate::settings::own::get(PICTURE_MODE));
    for word in ["native-1440p", "series-x", "series-s", "1080p-to-1440p"] {
        rig.choose(engine(SettingId::Upscaler), value::UPSCALER_DLSS_RR);
        rig.choose(engine(SettingId::RrRaw), value::ON);
        rig.choose(mode, saved::of_word(mode, word).unwrap());
        assert_eq!([SettingId::RayReconstruction, SettingId::RrRaw].map(|id| rig.menu.held.value(engine(id))), [Some(value::OFF); 2], "{word}");
        let mine = rig.file_now();
        let code = rig.copied();
        assert_eq!(rig.paste(&code), t("menu.note.code_same"), "{word}: its own code");
        let mut other = mine.clone();
        other.set("suspect", "crowd_density", "50%");
        rig.paste(&codes::make(&other).code);
        assert_eq!(draft::prepared(&rig.menu), 1, "{word}: {:?} {:?}", rig.menu.draft, rig.menu.beside);
        rig.apply();
        assert_eq!(up(&rig), ("off".to_owned(), word), "after a code");
        undo(&mut rig);
        assert_eq!(up(&rig), ("off".to_owned(), word), "and undone");
        assert_eq!(differ(&rig.file_now(), &mine), [""; 0]);
    }
}

/// The row of the preset says the one the file makes up after what goes in it beside the rows too: a preset's console
/// and memory mode come so.
#[test]
fn a_preset_that_comes_by_a_code_or_the_stable_settings_has_its_name() {
    let Some(mut rig) = alone("share::a_preset_that_comes_by_a_code_or_the_stable_settings_has_its_name") else { return };
    let preset = engine(SettingId::GraphicsPreset);
    for (at, one) in presets::BUILTIN_PRESETS.iter().enumerate() {
        let (at, mut doc) = (u16::try_from(at + 1).unwrap(), UnifiedDoc::new());
        presets::apply_preset(&mut doc, one);
        rig.paste(&codes::make(&doc).code);
        rig.apply();
        // A code has nothing of this PC's memory, and this one is also a memory mode.
        let by_code = if one.name != "low_spec_8gb" { (one.name.as_str(), Some(at)) } else { ("Custom", Some(0)) };
        assert_eq!((super::preset_in(&rig).as_str(), rig.menu.held.value(preset)), by_code, "{} by its code", one.name);
        undo(&mut rig);
        assert_eq!((super::preset_in(&rig).as_str(), rig.menu.held.value(preset)), ("Custom", Some(0)), "{} undone", one.name);
        copies::write(&copies::stable_path(&rig.file), &doc).unwrap();
        draft::act(&mut rig.menu, 3);
        rig.apply();
        assert_eq!((super::preset_in(&rig), rig.menu.held.value(preset)), (one.name.clone(), Some(at)), "the last stable settings");
        undo(&mut rig);
    }
}

/// As in the launcher: what no menu offers and does nothing is not a change to tell, nor one to restart for.
#[test]
fn an_option_that_is_not_offered_is_no_change_of_a_code() {
    let Some(mut rig) = alone("share::an_option_that_is_not_offered_is_no_change_of_a_code") else { return };
    let with = |more: &str| codes::make(&UnifiedDoc::parse(&format!("[graphics]\nupscaler = \"dlss\"\nui_half = \"off\"\n{more}"))).code;
    assert_eq!(rig.paste(&with("")), "You already have these settings.");
    assert_eq!(rig.paste(&with("vignette = false\n")), "Changes from the code: 1. Look at them and apply.");
    draft::request_apply(&mut rig.menu);
    assert!(rig.menu.dialog.is_none(), "{}", text_of(&mut rig.menu));
    assert_eq!((rig.note(), rig.saved("graphics", "ui_half").as_deref()), ("Changes applied: 1.", Some("off")), "it goes with the others");
    undo(&mut rig);
    assert_eq!(rig.saved("graphics", "ui_half"), None);
}

/// Both leave the picture mode by its name alone, so there is a way back from them, as from a code.
#[test]
fn the_stable_settings_and_the_defaults_over_a_picture_mode_can_be_undone() {
    let Some(mut rig) = alone("share::the_stable_settings_and_the_defaults_over_a_picture_mode_can_be_undone") else { return };
    let mode = own(PICTURE_MODE).unwrap();
    let mut stable = rig.file_now();
    stable.set("graphics", "motion_blur", UnifiedValue::Bool(false));
    copies::write(&copies::stable_path(&rig.file), &stable).unwrap();
    rig.tap(TOGGLE);
    rig.tap(TOGGLE);
    for word in ["series-x", "series-s", "1080p-upscaled", "ps5-pro"] {
        for all_as_new in [false, true] {
            rig.choose(mode, saved::of_word(mode, word).unwrap());
            let mine = rig.file_now();
            if all_as_new { rig.reset_everything() } else { draft::act(&mut rig.menu, 3) }
            assert!(draft::staged(&rig.menu, mode), "{word}: {:?}", rig.menu.beside);
            rig.apply();
            assert_eq!(crate::settings::own::get(PICTURE_MODE), "custom");
            assert!(all_as_new || differ(&rig.file_now(), &stable).is_empty(), "{word}: {:?}", differ(&rig.file_now(), &stable));
            assert!(!differ(&rig.file_now(), &mine).is_empty());
            undo(&mut rig);
            assert_eq!(differ(&rig.file_now(), &mine), [""; 0], "{word}, all as new: {all_as_new}");
            assert_eq!(rig.saved("display", "resolution").unwrap_or_default(), mine.get("display", "resolution").and_then(|value| value.scalar_text()).unwrap_or_default());
            assert_eq!(crate::settings::own::get(PICTURE_MODE), word);
        }
    }
    // One that is only prepared goes with it.
    rig.choose(mode, 0);
    rig.menu.set(mode, saved::of_word(mode, "series-s").unwrap());
    rig.reset_everything();
    assert!(!draft::staged(&rig.menu, mode), "{:?}", rig.menu.draft);
}

#[test]
fn a_code_that_changes_nothing_leaves_what_was_prepared() {
    let Some(mut rig) = alone("share::a_code_that_changes_nothing_leaves_what_was_prepared") else { return };
    let (vignette, blur) = (engine(SettingId::Vignette), engine(SettingId::MotionBlur));
    let code = rig.copied();
    rig.menu.set(vignette, value::OFF);
    assert_eq!(rig.paste(&code), "You already have these settings.");
    assert_eq!((draft::prepared(&rig.menu), draft::staged(&rig.menu, vignette)), (1, true));
    // One that changes something comes in its place, as the row says.
    let other = codes::make(&UnifiedDoc::parse("[graphics]\nmotion_blur = false\n")).code;
    assert_eq!(rig.paste(&other), "Changes from the code: 1. Look at them and apply.");
    assert!(draft::staged(&rig.menu, blur) && !draft::staged(&rig.menu, vignette));
    go_to(&mut rig.menu, Row::Press(Press::SharePaste));
    assert!(text_of(&mut rig.menu).contains("in place of what was prepared"));
}

/// The way back from a code used in the first minutes, before any settings held a stretch of play.
#[test]
fn what_ran_before_a_code_is_kept_as_the_stable_settings() {
    let Some(mut rig) = alone("share::what_ran_before_a_code_is_kept_as_the_stable_settings") else { return };
    let stable = copies::stable_path(&rig.file);
    let mine = rig.file_now();
    let code = rig.copied();
    rig.paste(&code);
    assert!(!stable.exists() && !rig.menu.has_stable, "the same settings are no change");
    rig.paste("VS14Q6");
    assert!(rig.menu.has_stable);
    assert_eq!(differ(&copies::read(&stable).unwrap(), &mine), [""; 0]);
    rig.apply();
    assert!(!differ(&rig.file_now(), &mine).is_empty());
    let kept = std::fs::read(&stable).unwrap();
    rig.paste("VS130S");
    assert_eq!(std::fs::read(&stable).unwrap(), kept, "those that there are stay");
    rig.tap(DISCARD);
    draft::act(&mut rig.menu, 3);
    rig.apply();
    assert_eq!(differ(&rig.file_now(), &mine), [""; 0]);
}

/// The table of the codes cannot see the title's own options, so their words are looked at here.
#[test]
fn the_codes_have_every_word_of_the_titles_own_options() {
    for row in codes::ROWS.iter().filter(|row| row.section == "graphics.game") {
        let here = saved::row_of(row.section, row.key).unwrap_or_else(|| panic!("{} has no row", row.name()));
        let Row::Engine(id) = here else { panic!("{here:?}") };
        let mut words: Vec<String> = (0..id.spec().options.len()).map(|v| saved::word(here, v as u16).unwrap().to_lowercase()).collect();
        let mut shared: Vec<String> = row.words.iter().map(|word| word.to_lowercase()).collect();
        words.sort_unstable();
        shared.sort_unstable();
        assert_eq!(words, shared, "{}", row.name());
    }
}
