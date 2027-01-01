use std::path::PathBuf;

use suspect_gpu::overlay::suspect::theme;
use suspect_ingame_ui::OverlayHost;
use suspect_settings_core::own::OWN;
use suspect_settings_core::presets;
use suspect_settings_core::toml::UnifiedDoc;

use super::pages::{go_to, tag_of, text_of};
use super::rows::{Notice, Press, left_out, own};
use super::*;
use crate::settings::{OverlaySettings, unified_config};

mod share;
mod size;
mod snapshots;
mod sound;

const ENTER: Poll<'static> = Poll { held: CONFIRM, anything: true, keys: &[0x0D], buttons: [false; 5], pointer: None, wheel: 0 };
pub(super) const NOTHING: Poll<'static> = Poll { held: 0, anything: false, keys: &[], buttons: [false; 5], pointer: None, wheel: 0 };

/// The settings, the file and the menu are the process's, so each of these tests runs in one of its own. `None` in
/// the one that only starts it. `test` is its whole path where it is not in this module.
pub(super) fn alone(test: &str) -> Option<Rig> {
    alone_with(test, "[graphics]\nupscaler = \"dlss\"\n")
}

/// The same with `settings` as the settings file.
pub(super) fn alone_with(test: &str, settings: &str) -> Option<Rig> {
    alone_in(test, settings, &[])
}

/// The same with the variables the start of the engine makes of such a file.
pub(super) fn alone_in(test: &str, settings: &str, start: &[(&str, &str)]) -> Option<Rig> {
    const CHILD: &str = "SUSPECT_TEST_MENU";
    let path = if test.starts_with("settings::") { test.to_owned() } else { format!("settings::menu::tests::{test}") };
    if std::env::var(CHILD).as_deref() != Ok(test) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &path, "--nocapture"])
            .env(CHILD, test)
            .env("SUSPECT_CONTROLS", "mnk")
            .env("SUSPECT_LANGUAGE", "en")
            .envs(start.iter().copied())
            .env_remove("SUSPECT_LOCK_ENV")
            .env_remove("SUSPECT_BENCH_PROFILE")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&output.stderr));
        return None;
    }
    suspect_core::i18n::initialize(Some("en"));
    let dir = std::env::temp_dir().join(format!("suspect-menu-{}-{}", std::process::id(), test.replace("::", "-")));
    std::fs::create_dir_all(&dir).unwrap();
    let portable = start.iter().any(|(key, _)| *key == "VI_F1_FG_LIMITS");
    let file = dir.join(if portable { "settings.ini" } else { "suspect.toml" });
    std::fs::write(&file, settings).unwrap();
    unified_config::set_active_path((!portable).then(|| file.clone()));
    crate::settings::own::start(&UnifiedDoc::parse(&std::fs::read_to_string(&file).unwrap()));
    crate::settings::load(dir.join("settings.ini"));
    follow_keys();
    let mut menu = Menu::at_start();
    menu.open();
    Some(Rig { dir, file, menu })
}

#[test]
fn vi_f1_portable_roundtrip() {
    let Some(mut r) = alone_in("vi_f1_portable_roundtrip",
        "frame_generator = fsr\nframe_generation = 2x\nupscaler = dlss\nlocal_shadow_quality = high\n",
        &[("VI_F1_FG_LIMITS", "0,0,0,0,2,2,6")]) else { return };
    crate::settings::state().as_mut().unwrap().live = true;
    r.menu.held.read();
    let backend = engine(SettingId::StreamlineFg);
    let factor = engine(SettingId::FrameGen);
    assert_eq!(r.menu.held.value(backend), Some(4));
    assert_eq!(draft::choices(&r.menu, factor), [0, 1]);
    assert!(r.menu.held.launcher_only(backend));
    assert!(!r.menu.held.launcher_only(factor));
    assert!(r.menu.held.launcher_only(engine(SettingId::Reflex)));
    assert!(r.menu.held.launcher_only(own("audio_output").unwrap()));
    r.menu.set(backend, 6);
    assert_eq!(draft::prepared(&r.menu), 0);
    let visible: Vec<_> = r.menu.held.pages().map(|def| def.page).collect();
    assert!(!visible.contains(&Page::RayTracing));
    r.menu.page = visible[0];
    for &page in &visible {
        assert_eq!(r.menu.page, page);
        assert!(!r.menu.rows().is_empty());
        r.menu.step_page(true);
        r.menu.step_page(false);
        assert_eq!(r.menu.page, page);
        r.menu.step_page(true);
    }
    r.choose(engine(SettingId::RawTweaks), value::ON);
    for category in rows::PAGES.iter() {
        r.menu.page = category.page;
        for row in r.menu.rows() {
            for v in r.menu.held.choices(row) {
                assert_ne!(r.menu.held.timing(row,v), suspect_ingame_ui::When::Start, "{row:?}");
            }
        }
    }
    r.choose(factor, 0);
    assert!(std::fs::read_to_string(&r.file).unwrap().contains("frame_generation = off"));
    r.choose(factor, 1);
    let ini = std::fs::read_to_string(&r.file).unwrap();
    assert!(ini.contains("frame_generator = fsr") && ini.contains("frame_generation = 2x"), "{ini}");
    r.choose(engine(SettingId::LocalShadowQuality), 2);
    let ini = std::fs::read_to_string(&r.file).unwrap();
    assert!(ini.contains("local_shadow_quality = medium"), "{ini}");
}

pub(super) struct Rig {
    pub(super) dir: PathBuf,
    pub(super) file: PathBuf,
    pub(super) menu: Menu,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Rig {
    pub(super) fn saved(&self, section: &str, key: &str) -> Option<String> {
        unified_config::flush_unified_writes_sync().unwrap();
        UnifiedDoc::parse(&std::fs::read_to_string(&self.file).unwrap()).get(section, key).and_then(|value| value.scalar_text())
    }

    /// The value the settings file has for `row`, its default where it has none.
    fn in_file(&self, row: Row) -> Option<u16> {
        saved::value_or(&unified_config::canonical_snapshot(&self.file).unwrap(), row, self.menu.held.default_of(row))
    }

    /// Puts the cursor on a line of the recommendations' page.
    fn tune(&mut self, line: optimize::Line) {
        self.menu.page = Page::Optimize;
        let at = self.menu.rows().iter().position(|row| *row == Row::Tune(line));
        self.menu.set_cursor(at.unwrap_or_else(|| panic!("{line:?} is not shown")));
    }

    fn items(&self) -> usize {
        self.menu.rows().iter().filter(|row| matches!(row, Row::Tune(optimize::Line::Item(_)))).count()
    }

    /// A press of `action`, let go again.
    pub(super) fn tap(&mut self, action: u32) {
        self.menu.poll(&Poll { held: action, anything: true, ..NOTHING });
        self.menu.poll(&NOTHING);
    }

    /// Chooses `v` for `row` as the arrows would, and applies it.
    pub(super) fn choose(&mut self, row: Row, v: u16) {
        go_to(&mut self.menu, row);
        self.menu.set(row, v);
        self.apply();
    }

    pub(super) fn apply(&mut self) {
        if draft::prepared(&self.menu) == 0 {
            return;
        }
        self.tap(APPLY);
        while self.menu.dialog.is_some() {
            // "Save for the next start", "Keep it".
            self.tap(CONFIRM);
        }
    }

    /// Reset, everything: only prepared.
    pub(super) fn reset_everything(&mut self) {
        draft::act(&mut self.menu, 2);
        self.tap(RIGHT);
        self.tap(CONFIRM);
    }

    pub(super) fn note(&self) -> &str {
        self.menu.note.as_deref().unwrap_or_default()
    }

    fn click(&mut self, at: [f32; 2]) {
        for down in [false, true, false] {
            mouse::step(&mut self.menu, at, [down, false], 0);
        }
        self.menu.show_if_open();
    }

    /// The middle of the row the cursor is on.
    fn slot(&self) -> usize {
        self.menu.cursor() - self.menu.top[self.menu.page as usize]
    }
}

pub(super) fn engine(id: SettingId) -> Row {
    Row::Engine(id)
}

/// Alt+Enter to a window is kept in suspect.toml, where no mode at all means borderless.
#[test]
fn alt_enter_to_a_window_is_kept_for_the_next_start() {
    if std::env::var_os("SUSPECT_DISPLAY_MODE").is_some() {
        return; // the option is fixed where the tests run
    }
    let Some(rig) = alone("alt_enter_to_a_window_is_kept_for_the_next_start") else { return };
    let mode = |rig: &Rig| rig.saved("display", "window_mode");
    assert_eq!(mode(&rig), None);
    for (borderless, kept) in [(false, "windowed"), (true, "borderless"), (false, "windowed")] {
        crate::settings::alt_enter_switched(borderless);
        assert_eq!(mode(&rig).as_deref(), Some(kept));
    }
}

/// The launcher's "fullscreen" covers the screen too: Alt+Enter to it leaves the word as it is.
#[test]
fn alt_enter_keeps_the_fullscreen_of_the_launcher() {
    if std::env::var_os("SUSPECT_DISPLAY_MODE").is_some() {
        return; // the option is fixed where the tests run
    }
    let Some(rig) = alone_with("alt_enter_keeps_the_fullscreen_of_the_launcher", "[display]\nwindow_mode = \"fullscreen\"\n") else { return };
    crate::settings::alt_enter_switched(true);
    assert_eq!(rig.saved("display", "window_mode").as_deref(), Some("fullscreen"));
    crate::settings::alt_enter_switched(false);
    assert_eq!(rig.saved("display", "window_mode").as_deref(), Some("windowed"));
}

/// A start script gives the mode in the environment (docs/launchers), and the row shows that one. After Alt+Enter it
/// shows what the file keeps, which is what is on the screen. The monitor chosen stays as it was written.
#[test]
fn after_alt_enter_the_row_and_the_file_say_the_same() {
    let Some(mut rig) = alone_with(
        "after_alt_enter_the_row_and_the_file_say_the_same",
        "[display]\nmonitor = \"\\\\\\\\.\\\\DISPLAY2\"\nwindow_mode = \"borderless\"\n",
    ) else {
        return;
    };
    // SAFETY: this process runs this test alone.
    unsafe { std::env::set_var("SUSPECT_DISPLAY_MODE", "borderless") };
    let row = engine(SettingId::WindowMode);
    for (borderless, kept) in [(false, "windowed"), (true, "borderless"), (false, "windowed")] {
        crate::settings::alt_enter_switched(borderless);
        rig.menu.held.read();
        let shown = rig.menu.held.value(row).and_then(|v| saved::word(row, v));
        assert_eq!((shown, rig.saved("display", "window_mode").as_deref()), (Some(kept), Some(kept)));
        assert_eq!(rig.saved("display", "monitor").as_deref(), Some(r"\\.\DISPLAY2"));
    }
}

fn same(saved: &str, token: &str) -> bool {
    let (saved, token) = (saved.trim_end_matches('%'), token.trim_end_matches('%'));
    let on = |text: &str| suspect_settings_core::toml::parse_tolerant_bool(text);
    saved.eq_ignore_ascii_case(token)
        || matches!((saved.parse::<f64>(), token.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-6)
        || matches!((on(saved), on(token)), (Some(a), Some(b)) if a == b)
}

/// The HUD had the paper white of the start until the next one, while the scene's changed at once.
#[test]
fn the_paper_white_changes_the_scene_and_the_hud_at_once() {
    let Some(mut rig) = alone_with(
        "the_paper_white_changes_the_scene_and_the_hud_at_once",
        "[display]\nhdr = true\nhdr_paper_white = 203\n",
    ) else {
        return;
    };
    let row = engine(SettingId::HdrPaperWhite);
    let of = |text: &str| SettingId::HdrPaperWhite.spec().options.iter().position(|name| *name == text).unwrap() as u16;
    for (name, nits) in [("300 nits", 300.0), ("120 nits", 120.0), ("203 nits", 203.0)] {
        rig.choose(row, of(name));
        assert_eq!(rig.in_file(row), Some(of(name)));
        assert_eq!(suspect_gpu::hdr::paper_white(), nits, "the HUD's with {name}");
    }
}

/// A word that does nothing here is not one of the choices, unless the file has it: then it is shown, and stays.
#[test]
fn a_word_that_is_not_offered_is_a_choice_only_while_the_file_has_it() {
    let Some(rig) = alone_with(
        "a_word_that_is_not_offered_is_a_choice_only_while_the_file_has_it",
        "[display]\nwindow_mode = \"fullscreen\"\n[graphics]\nupscaler = \"dlss\"\n[suspect]\nnative_dive_key = \"Mouse2\"\n",
    ) else {
        return;
    };
    let words = |row: Row| -> Vec<&'static str> {
        rig.menu.held.choices(row).into_iter().filter_map(|v| saved::word(row, v)).collect()
    };
    let own_words = |key: &str| words(own(key).unwrap());
    assert!(own_words("native_dive_key").contains(&"Mouse2"), "the file has it");
    assert!(!own_words("native_throw_key").contains(&"Mouse2"), "{:?}", own_words("native_throw_key"));
    assert!(!own_words("native_vehicle_aim_key").contains(&"Ctrl"));
    assert!(!words(engine(SettingId::Upscaler)).contains(&"dittosr"));
    assert!(words(engine(SettingId::WindowMode)).contains(&"fullscreen"), "the file has it");
    let strength = words(engine(SettingId::HdrGradeStrength));
    assert!(strength.iter().filter_map(|word| word.parse::<f64>().ok()).all(|n| n <= 1.0), "{strength:?}");
    assert!(strength.contains(&"1.00") && strength.len() > 2, "{strength:?}");
}

#[test]
fn every_row_of_the_engine_is_changed_and_saved_under_its_own_key() {
    let Some(mut rig) = alone("every_row_of_the_engine_is_changed_and_saved_under_its_own_key") else { return };
    // Two views of one option, a set of the others, and a switch of this menu.
    const APART: [SettingId; 7] = [
        SettingId::Upscaler,
        SettingId::RayReconstruction,
        SettingId::RrRaw,
        SettingId::FrameWarp,
        SettingId::GraphicsPreset,
        SettingId::RawTweaks,
        SettingId::ControlPreset,
    ];
    rig.choose(engine(SettingId::RawTweaks), value::ON);
    let (mut checked, mut wrong) = (0, Vec::new());
    for id in SettingId::ALL.into_iter().filter(|id| !left_out(*id) && !APART.contains(id)) {
        let row = engine(id);
        let now = rig.menu.held.value(row);
        let choices = rig.menu.held.choices(row);
        let v = *choices.iter().rev().find(|&&v| Some(v) != now).unwrap_or_else(|| panic!("{id:?} has nothing to choose"));
        rig.choose(row, v);
        assert_eq!(OverlaySettings.current(id), Some(v), "{id:?}: {:?}", rig.menu.note);
        assert_eq!(rig.menu.held.value(row), Some(v), "{id:?}");
        let option = id.spec().options[usize::from(v)];
        let (section, key, token) = match (id.canon(), id.game_key()) {
            (Some(canon), _) => (canon.section, canon.key, canon.tokens[usize::from(v)]),
            (None, Some(key)) => {
                let (section, key) = unified_config::game_setting_location(key);
                (section, key, option)
            }
            (None, None) => {
                let key = match id {
                    SettingId::LookSensitivity => "sensitivity",
                    SettingId::InvertY => "invert_y",
                    SettingId::WheelInvert => "wheel_invert",
                    SettingId::VehicleAutoCenter => "vehicle_auto_center",
                    _ => panic!("{id:?} is saved nowhere known"),
                };
                ("controls", key, option)
            }
        };
        let saved = rig.saved(section, key);
        let kept = match (id, saved.as_deref()) {
            // The strength is a key of its own.
            (SettingId::MotionBlur, saved) => saved.is_some_and(|text| same(text, "on") || same(text, token)),
            // An option at its default may have no key.
            (_, None) => token.is_empty() || v == id.spec().default,
            (_, Some(text)) => same(text, token),
        };
        if !kept {
            wrong.push(format!("{id:?}: {saved:?} for {token:?}"));
        }
        // And what a copy of the file is read as.
        let read = rig.in_file(row);
        if !at_once(row) && read != Some(v) {
            wrong.push(format!("{id:?}: read back as {read:?} for {v}"));
        }
        checked += 1;
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(checked > 178, "{checked}");
}

#[test]
fn every_option_of_the_suspect_section_is_changed_and_saved() {
    let Some(mut rig) = alone("every_option_of_the_suspect_section_is_changed_and_saved") else { return };
    for (i, def) in OWN.iter().enumerate() {
        let row = Row::Own(i);
        let words = words::own_words(def);
        assert_eq!(rig.menu.held.value(row).map(|v| words[usize::from(v)]), Some(crate::settings::own::get(def.key)), "{}", def.key);
        // The keys are never the same: the monitor has Home by now.
        let wished = |word: &str| word != def.default && if matches!(def.key, "menu_key" | "compare_key") { word == "Insert" } else { word != "F10" };
        let other = words.iter().rposition(|word| wished(word)).unwrap();
        rig.choose(row, u16::try_from(other).unwrap());
        assert_eq!(crate::settings::own::get(def.key), words[other], "{}: {:?}", def.key, rig.menu.note);
        if def.key == "menu_key" {
            assert_eq!(key(), def.number(words[other]).unwrap() as u8);
            rig.choose(row, rig.menu.held.default_of(row).unwrap());
            assert_eq!(rig.saved("suspect", def.key), None, "a default needs no key");
            continue;
        }
        assert_eq!(rig.saved("suspect", def.key).as_deref(), Some(words[other]), "{}", def.key);
    }
}

#[test]
fn choices_wait_until_they_are_applied_together_and_can_be_undone() {
    let Some(mut rig) = alone("choices_wait_until_they_are_applied_together_and_can_be_undone") else { return };
    let (sharpen, detail) = (engine(SettingId::Sharpening), engine(SettingId::TextureDetail));
    go_to(&mut rig.menu, sharpen);
    rig.tap(RIGHT);
    rig.tap(RIGHT);
    rig.menu.set(detail, 1);
    assert_eq!((OverlaySettings.current(SettingId::Sharpening), OverlaySettings.current(SettingId::TextureDetail)), (Some(0), Some(0)));
    assert_eq!(tag_of(&rig.menu, sharpen), Some("Prepared"));
    assert!(text_of(&mut rig.menu).contains("Prepared, not applied: 2."));

    rig.tap(DISCARD);
    assert!(rig.menu.draft.is_empty());
    assert_eq!(rig.saved("graphics", "sharpening"), None);

    rig.menu.set(sharpen, 3);
    rig.menu.set(detail, 1);
    rig.menu.set(detail, 0);
    assert_eq!(rig.menu.draft, [(sharpen, 3)], "a choice put back is none");
    rig.menu.set(detail, 2);
    rig.tap(APPLY);
    assert!(rig.menu.dialog.is_none(), "nothing of it waits for a restart");
    assert_eq!((OverlaySettings.current(SettingId::Sharpening), OverlaySettings.current(SettingId::TextureDetail)), (Some(3), Some(2)));
    assert_eq!(rig.saved("graphics", "sharpening").as_deref(), Some("0.3"));

    rig.tap(DISCARD);
    assert_eq!((OverlaySettings.current(SettingId::Sharpening), OverlaySettings.current(SettingId::TextureDetail)), (Some(0), Some(0)));
    assert!(rig.menu.note.as_deref().unwrap().contains("undone: 2"), "{:?}", rig.menu.note);
}

#[test]
fn what_waits_for_a_restart_is_asked_about_and_told_afterwards() {
    let Some(mut rig) = alone("what_waits_for_a_restart_is_asked_about_and_told_afterwards") else { return };
    let row = engine(SettingId::Resolution);
    go_to(&mut rig.menu, row);
    rig.tap(RIGHT);
    assert_eq!(tag_of(&rig.menu, row), Some("Restart"));
    rig.tap(APPLY);
    let text = text_of(&mut rig.menu);
    assert!(text.contains("Changes for the next start: 1") && text.contains("Resolution."), "{text}");
    rig.tap(BACK);
    assert!(rig.menu.dialog.is_none() && !rig.menu.draft.is_empty(), "going back keeps it prepared");
    assert_eq!(rig.saved("display", "resolution"), None);
    rig.tap(APPLY);
    rig.tap(CONFIRM);
    assert_eq!(rig.saved("display", "resolution").as_deref(), Some("5120x2160"));
    assert_eq!(tag_of(&rig.menu, row), Some("Next start"));
    let text = text_of(&mut rig.menu);
    assert!(text.contains("Restart to apply: 1") && text.contains("Saved, after a restart"), "{text}");

    let own_row = own("fps_mode").unwrap();
    rig.choose(own_row, 1);
    assert_eq!(tag_of(&rig.menu, own_row), Some("Next start"));
    // Without the camera's hook of a start that wanted it.
    let camera = engine(SettingId::VehicleAutoCenter);
    rig.choose(camera, 1);
    assert!(rig.menu.note.as_deref().unwrap().contains("from the next start"), "{:?}", rig.menu.note);
    assert_eq!(tag_of(&rig.menu, camera), Some("Next start"));
    rig.choose(camera, 0);
    rig.choose(own_row, 0);
    rig.choose(row, 0);
    for row in [camera, own_row, row] {
        assert_eq!(tag_of(&rig.menu, row), None, "back at what runs");
    }
}

const NR_STRENGTHS: [SettingId; 4] =
    [SettingId::DlssNrIntensity, SettingId::DlssNrStructure, SettingId::DlssNrTone, SettingId::DlssNrSkin];
const NR_FILE: &str = "[graphics]\nupscaler = \"dlss\"\ndlss_nr = true\ndlss_nr_tone = 25\n";

/// They were saved and nothing else, so a player who lowered them saw the same picture until a restart.
#[test]
fn the_strengths_of_dlss_5_are_the_models_as_they_change() {
    use suspect_gpu::nr::asked;
    let Some(mut rig) = alone_with("the_strengths_of_dlss_5_are_the_models_as_they_change", NR_FILE) else { return };
    assert_eq!(rig.menu.held.value(engine(SettingId::DlssNrTone)), Some(5), "the player's own of before");
    for (field, id) in (0u8..).zip(NR_STRENGTHS) {
        let row = engine(id);
        assert_eq!((asked(field), rig.menu.held.timing(row, 3)), (None, When::Now), "{id:?}");
        rig.choose(row, 4 + u16::from(field));
        let percent = 20 + 5 * i32::from(field);
        assert_eq!(asked(field), Some(percent as f32 / 100.0), "{id:?}");
        assert_eq!(rig.saved("graphics", id.canon().unwrap().key), Some(percent.to_string()), "{id:?}");
        assert!(!rig.menu.held.pending(row) && tag_of(&rig.menu, row) != Some("Next start"), "{id:?}");
    }
    // Fixed by the launcher's variables, it stays what it is.
    crate::settings::extra::record_override("SUSPECT_DLSS_NR_SKIN");
    assert!(OverlaySettings.apply_live_setting(SettingId::DlssNrSkin, 0, When::Now).is_err());
    assert_eq!(asked(3), Some(0.35));
}

/// `SUSPECT_DLSS_NR_LIVE=0`, as up to 2.1.0.
#[test]
fn the_strengths_of_dlss_5_can_be_left_for_the_next_start() {
    let start = [("SUSPECT_DLSS_NR_LIVE", "0")];
    let Some(mut rig) = alone_in("the_strengths_of_dlss_5_can_be_left_for_the_next_start", NR_FILE, &start) else { return };
    for (field, id) in (0u8..).zip(NR_STRENGTHS) {
        let row = engine(id);
        rig.choose(row, 3);
        assert_eq!((suspect_gpu::nr::asked(field), rig.menu.held.timing(row, 3)), (None, When::Start), "{id:?}");
        assert_eq!(rig.saved("graphics", id.canon().unwrap().key).as_deref(), Some("15"), "{id:?}");
        assert!(rig.menu.held.pending(row), "{id:?}");
    }
}

/// The line of what runs is too short for it: it said that DLSS 5 has the look of before, and not what brings the new one.
#[test]
fn what_dlss_5_says_of_its_look_is_not_cut() {
    use super::pages::{running_line, with_sentence};
    let engines = || Some(("the engine's words".to_owned(), theme::DIM));
    for key in ["running.nr_look_restart", "running.nr_look_memory"] {
        let says = words::t(key);
        assert_ne!(says, key);
        let (line, sentence) = running_line(says.to_owned());
        assert_eq!((line.as_str(), sentence.as_deref()), (words::t("menu.choice.on"), Some(says)));
        let said = Some((says.to_owned(), theme::WARN));
        assert_eq!(with_sentence(sentence.clone(), None, engines()), (said.clone(), engines()), "under the rows");
        let locked = Some(("why it is fixed".to_owned(), theme::DIM));
        assert_eq!(with_sentence(sentence, locked.clone(), engines()), (locked, said), "on the card");
    }
    let usual = "DLSS Quality  \u{00B7}  preset K";
    assert_eq!(running_line(usual.to_owned()), (usual.to_owned(), None));
    assert_eq!(with_sentence(None, None, engines()), (None, engines()));
}

/// Beer RR was shown on, and nothing else, where the engine had left it off at the start.
#[test]
fn raw_reflections_left_off_at_the_start_say_so_and_why() {
    use suspect_gpu::rrraw::state::{ArmReport, TitleMode, arm};
    let file = "[graphics]\nupscaler = \"dlss\"\nray_reconstruction = true\nrr_raw = true\nrt_ultra = \"crisp\"\n";
    let start = [("SUSPECT_RR_RAW", "1"), ("SUSPECT_RR_RAW_TITLE", "beer")];
    let Some(mut rig) = alone_in("raw_reflections_left_off_at_the_start_say_so_and_why", file, &start) else { return };
    let row = engine(SettingId::RrRaw);
    go_to(&mut rig.menu, row);
    assert_eq!([rig.menu.held.value(row), rig.menu.held.running(row)], [Some(value::ON); 2]);
    assert_eq!(tag_of(&rig.menu, row), None, "not decided yet");
    assert!(text_of(&mut rig.menu).contains(words::t("running.why.starting")));

    assert!(!arm(ArmReport { sites: 0, hooks: 0, title: TitleMode::Beer, reason: "alias_pool_shared" }));
    let why = words::t("running.why.raw_memory");
    assert!(why.contains("normal reflections"), "{why}");
    assert_eq!(tag_of(&rig.menu, row), Some("Unavailable"));
    let text = text_of(&mut rig.menu);
    assert!(text.contains(why) && text.contains(words::t("perf.not_running")), "{text}");

    // A choice that is only prepared, or waits for the next start, is no failure.
    rig.menu.set(row, value::OFF);
    assert_eq!(tag_of(&rig.menu, row), Some("Restart"));
    assert!(!text_of(&mut rig.menu).contains(why));
    rig.apply();
    assert_eq!(tag_of(&rig.menu, row), Some("Next start"));
    assert!(!text_of(&mut rig.menu).contains(why));
}

/// Beer RR keeps the upscaler it started with (`suspect_gpu::dlss::ask_upscaler`): another one waits for the next start,
/// and the comparison and the search for a culprit leave it out.
#[test]
fn with_raw_reflections_running_another_upscaler_waits_for_the_next_start() {
    use suspect_gpu::{dlss, rrraw::state::{ArmReport, TitleMode, arm}};
    use suspect_ingame_ui::When;
    let file = "[graphics]\nupscaler = \"dlss\"\nray_reconstruction = true\nrr_raw = true\nrt_ultra = \"crisp\"\n";
    let start = [("SUSPECT_RR_RAW", "1"), ("SUSPECT_RR_RAW_TITLE", "beer")];
    let Some(rig) = alone_in("with_raw_reflections_running_another_upscaler_waits_for_the_next_start", file, &start) else { return };
    dlss::reset_hooked(std::ptr::from_mut(Box::leak(Box::new(0u8))) as usize);
    dlss::render_thread_hooked();
    let timing = |id: SettingId, v: u16| rig.menu.held.timing(engine(id), v);
    let others = [(SettingId::Upscaler, value::UPSCALER_OFF), (SettingId::RayReconstruction, value::OFF)];
    for (id, v) in others {
        assert_eq!(timing(id, v), When::Reset, "{id:?} without Beer RR");
    }
    assert!(arm(ArmReport { sites: ArmReport::ALL_SITES, hooks: 0, title: TitleMode::Beer, reason: "ok" }));
    let runs = dlss::effective_upscaler();
    for (id, v) in others {
        assert_eq!(timing(id, v), When::Start, "{id:?}");
        assert_eq!(OverlaySettings.apply_live_setting(id, v, OverlaySettings.timing(id)), Ok(When::Start), "{id:?}");
    }
    assert_eq!(dlss::effective_upscaler(), runs);
    assert_eq!(timing(SettingId::Upscaler, value::UPSCALER_DLSS_RR), When::Reset, "the one that runs");
}

/// `settings::floor` holds the reflections at Ultra under Beer RR, whatever the player or the FPS mode asks for.
#[test]
fn the_reflections_beer_rr_holds_say_so() {
    let Some(mut rig) = alone_with("the_reflections_beer_rr_holds_say_so", "[suspect]\nfps_mode = \"on\"\n") else { return };
    let rows = [engine(SettingId::ReflectionQuality), own("fps_mode").unwrap()];
    let why = words::t("menu.why.raw_holds_reflections");
    for row in rows {
        go_to(&mut rig.menu, row);
        assert!(!text_of(&mut rig.menu).contains(why), "{row:?} without Beer RR");
    }
    let _armed = crate::rrtitle::title_guard::ArmedAs::new(crate::rrtitle::TitleMode::Beer);
    for row in rows {
        go_to(&mut rig.menu, row);
        let text = text_of(&mut rig.menu);
        assert!(text.contains(why), "{row:?}: {text}");
    }
}

/// A start whose options gave no Ray Reconstruction asks the engine for no raw reflections.
#[test]
fn raw_reflections_the_start_did_not_ask_for_say_what_they_need() {
    let file = "[graphics]\nupscaler = \"dlss\"\nray_reconstruction = true\nrr_raw = true\nrt_ultra = \"crisp\"\n";
    let Some(mut rig) = alone_with("raw_reflections_the_start_did_not_ask_for_say_what_they_need", file) else { return };
    let row = engine(SettingId::RrRaw);
    go_to(&mut rig.menu, row);
    assert_eq!(tag_of(&rig.menu, row), Some("No effect"));
    let text = text_of(&mut rig.menu);
    assert!(text.contains(words::t("running.why.raw_needs_rr")), "{text}");
}

#[test]
fn raw_reflections_that_are_off_are_nothing_to_warn_about() {
    let Some(mut rig) = alone("raw_reflections_that_are_off_are_nothing_to_warn_about") else { return };
    let row = engine(SettingId::RrRaw);
    go_to(&mut rig.menu, row);
    assert_eq!(tag_of(&rig.menu, row), None);
    assert!(!text_of(&mut rig.menu).contains("Beer RR needs it"));
    // Prepared, it brings Ray Reconstruction with it and waits for the next start.
    rig.menu.set(row, value::ON);
    assert_eq!(tag_of(&rig.menu, row), Some("Restart"));
}

#[test]
fn a_change_of_the_screen_goes_back_unless_it_is_kept() {
    let Some(mut rig) = alone("a_change_of_the_screen_goes_back_unless_it_is_kept") else { return };
    let row = engine(SettingId::Vsync);
    let try_it = |rig: &mut Rig| {
        rig.menu.set(row, value::ON);
        rig.tap(APPLY);
        assert!(matches!(&rig.menu.dialog, Some(draft::Dialog { ask: draft::Ask::Keep { .. }, .. })));
        assert_eq!(OverlaySettings.current(SettingId::Vsync), Some(value::ON), "in force while it is asked");
    };
    go_to(&mut rig.menu, row);
    try_it(&mut rig);
    assert!(!draft::tick(&mut rig.menu, Instant::now()));
    assert!(draft::tick(&mut rig.menu, Instant::now() + draft::KEEP_WITHIN + Duration::from_secs(1)));
    assert_eq!(OverlaySettings.current(SettingId::Vsync), Some(value::OFF));
    try_it(&mut rig);
    rig.tap(CONFIRM);
    assert_eq!((OverlaySettings.current(SettingId::Vsync), rig.menu.note.as_deref()), (Some(value::ON), Some("Kept.")));
    // Closing without an answer is no yes.
    rig.choose(row, value::OFF);
    try_it(&mut rig);
    rig.tap(TOGGLE);
    assert!(!rig.menu.open);
    assert_eq!(OverlaySettings.current(SettingId::Vsync), Some(value::OFF));
}

#[test]
fn closing_with_prepared_changes_asks_first() {
    let Some(mut rig) = alone("closing_with_prepared_changes_asks_first") else { return };
    let row = engine(SettingId::Sharpening);
    go_to(&mut rig.menu, row);
    rig.tap(RIGHT);
    rig.tap(BACK);
    assert!(rig.menu.open && text_of(&mut rig.menu).contains("Changes not applied: 1"));
    rig.tap(BACK);
    assert!(rig.menu.open && rig.menu.dialog.is_none(), "keep editing");
    rig.tap(TOGGLE);
    rig.tap(TOGGLE);
    assert!(!rig.menu.open, "the menu's key again leaves them");
    assert_eq!(OverlaySettings.current(SettingId::Sharpening), Some(0));

    rig.tap(TOGGLE);
    assert!(rig.menu.open && rig.menu.draft.is_empty());
    go_to(&mut rig.menu, row);
    rig.tap(RIGHT);
    rig.tap(TOGGLE);
    rig.tap(CONFIRM);
    assert!(!rig.menu.open, "apply and close");
    assert_eq!(OverlaySettings.current(SettingId::Sharpening), Some(1));
}

#[test]
fn rows_that_are_one_option_move_together() {
    let Some(mut rig) = alone("rows_that_are_one_option_move_together") else { return };
    use SettingId::{FrameWarp, MotionBlur, MotionBlurScale, RayReconstruction, Reflex, RrRaw, RtQuality, Upscaler};
    let now = |rig: &Rig, id| draft::chosen(&rig.menu, engine(id));
    rig.menu.set(engine(RayReconstruction), value::ON);
    assert_eq!(now(&rig, Upscaler), Some(value::UPSCALER_DLSS_RR));
    rig.menu.set(engine(Upscaler), 1);
    assert_eq!(now(&rig, RayReconstruction), Some(value::OFF));
    rig.menu.set(engine(RayReconstruction), value::ON);
    assert_eq!(now(&rig, RayReconstruction), Some(value::OFF), "not with FSR");
    assert!(rig.menu.note.as_deref().unwrap().contains("DLSS"), "{:?}", rig.menu.note);

    rig.menu.set(engine(RrRaw), value::ON);
    assert_eq!((now(&rig, Upscaler), now(&rig, RtQuality)), (Some(value::UPSCALER_DLSS_RR), Some(value::RT_CRISP)));
    rig.menu.set(engine(Upscaler), 0);
    assert_eq!(now(&rig, RrRaw), Some(value::OFF), "raw reflections need Ray Reconstruction");
    rig.menu.set(engine(RrRaw), value::ON);
    rig.apply();
    for (id, v) in [(Upscaler, value::UPSCALER_DLSS_RR), (RayReconstruction, value::ON), (RrRaw, value::ON), (RtQuality, value::RT_CRISP)] {
        assert_eq!(OverlaySettings.current(id), Some(v), "{id:?}");
    }

    rig.choose(engine(Reflex), 3);
    assert_eq!(OverlaySettings.current(FrameWarp), Some(value::ON));
    assert_eq!(rig.saved("graphics", "latency_mode").as_deref(), Some("frame_warp"));
    rig.choose(engine(FrameWarp), value::OFF);
    assert_eq!(OverlaySettings.current(Reflex), Some(1));
    rig.choose(engine(MotionBlur), 2);
    assert_eq!(OverlaySettings.current(MotionBlurScale), Some(1));
    rig.choose(engine(MotionBlurScale), 5);
    assert_eq!(OverlaySettings.current(MotionBlur), Some(6));
}

#[test]
fn the_mouse_steps_drags_resets_and_presses() {
    let Some(mut rig) = alone("the_mouse_steps_drags_resets_and_presses") else { return };
    let vsync = engine(SettingId::Vsync);
    go_to(&mut rig.menu, vsync);
    rig.menu.show();
    let at = view::next_arrow(rig.menu.shown, rig.slot());
    rig.click(at);
    assert_eq!(rig.menu.draft, [(vsync, value::ON)]);
    rig.click(view::action_middle(rig.menu.shown, 1));
    assert!(rig.menu.draft.is_empty(), "Discard");

    let sharpen = engine(SettingId::Sharpening);
    go_to(&mut rig.menu, sharpen);
    rig.menu.show();
    let y = view::row_middle(rig.menu.shown, rig.slot());
    let track = view::TRACK;
    mouse::step(&mut rig.menu, [track[0], y], [false, false], 0);
    mouse::step(&mut rig.menu, [track[0], y], [true, false], 0);
    mouse::step(&mut rig.menu, [track[1] + 60.0, y + 200.0], [true, false], 0);
    assert_eq!(rig.menu.edit, Some(10), "past the end is the end");
    mouse::step(&mut rig.menu, [(track[0] + track[1]) / 2.0, y], [true, false], 0);
    assert!(rig.menu.draft.is_empty());
    mouse::step(&mut rig.menu, [(track[0] + track[1]) / 2.0, y], [false, false], 0);
    assert_eq!((rig.menu.draft.as_slice(), rig.menu.edit), (&[(sharpen, 5)][..], None));
    rig.menu.show();
    rig.click([view::RESET[0] + 5.0, y]);
    assert!(rig.menu.draft.is_empty(), "back to the default");

    let row = rig.menu.cursor();
    mouse::step(&mut rig.menu, [track[0], y], [false, false], 0);
    mouse::step(&mut rig.menu, [track[0], y], [false, false], -2);
    assert_eq!(rig.menu.cursor(), row + 2);
    // The right button at the rows leaves.
    for down in [true, false] {
        mouse::step(&mut rig.menu, [track[0], y], [false, down], 0);
    }
    assert!(!rig.menu.open);
}

#[test]
fn the_field_of_view_is_seen_while_it_is_chosen_and_kept_only_when_set() {
    let Some(mut rig) = alone("the_field_of_view_is_seen_while_it_is_chosen_and_kept_only_when_set") else { return };
    let row = engine(SettingId::FirstPersonFov);
    go_to(&mut rig.menu, row);
    rig.menu.poll(&ENTER);
    rig.menu.poll(&NOTHING);
    rig.tap(RIGHT);
    rig.tap(RIGHT);
    assert_eq!(crate::settings::first_person_fov(), Some(61.0));
    assert_eq!(rig.saved("controls", "first_person_fov"), None);
    rig.tap(BACK);
    assert_eq!(crate::settings::first_person_fov(), None, "Escape puts it back");
    rig.tap(CONFIRM);
    rig.tap(RIGHT);
    rig.tap(CONFIRM);
    assert_eq!(crate::settings::first_person_fov(), Some(60.0));
    let canon = SettingId::FirstPersonFov.canon().unwrap();
    assert_eq!(rig.saved(canon.section, canon.key).as_deref(), Some("60"));
    assert!(rig.menu.draft.is_empty());
}

#[test]
fn a_new_key_is_waited_for_and_bound() {
    let Some(mut rig) = alone("a_new_key_is_waited_for_and_bound") else { return };
    let at = rebind::binds().iter().position(|key| *key == "horn").unwrap();
    let row = Row::Bind(at);
    let press = |rig: &mut Rig, keys: &'static [u8], buttons: [bool; 5], held: u32| {
        assert!(rig.menu.poll(&Poll { held, anything: true, keys, buttons, ..NOTHING }));
    };
    let begin = |rig: &mut Rig| {
        go_to(&mut rig.menu, row);
        press(rig, &[0x0D], [false; 5], CONFIRM);
        assert!(rig.menu.rebind.is_some());
        press(rig, &[0x0D, b'K'], [false; 5], CONFIRM);
        press(rig, b"K", [false; 5], 0);
        press(rig, b"K", [false; 5], 0);
        assert!(rig.menu.rebind.is_some(), "a key held since before is not the new one");
        rig.menu.poll(&NOTHING);
    };
    begin(&mut rig);
    press(&mut rig, b"K", [false; 5], 0);
    assert_eq!(rebind::keys_of("horn"), [b'K'], "{:?}", rig.menu.note);
    assert!(rig.menu.rebind.is_none());
    assert_eq!(rig.saved("controls.bindings", "horn").as_deref(), Some("K"));
    assert!(text_of(&mut rig.menu).contains("Horn is now on K."));

    begin(&mut rig);
    press(&mut rig, &[], [false, false, false, true, false], 0);
    assert_eq!(rebind::keys_of("horn"), [5], "a side button of the mouse");
    begin(&mut rig);
    press(&mut rig, &[0x74], [false; 5], 0);
    assert_eq!(rebind::keys_of("horn"), [5], "F5 is the engine's");
    begin(&mut rig);
    press(&mut rig, &[0x1B], [false; 5], BACK);
    assert_eq!((rebind::keys_of("horn").as_slice(), rig.menu.open), (&[5][..], true), "Escape leaves it as it was");
    rig.menu.poll(&NOTHING);
    begin(&mut rig);
    press(&mut rig, &[0x2E], [false; 5], 0);
    assert!(rebind::keys_of("horn").is_empty(), "Delete leaves it without one");

    go_to(&mut rig.menu, Row::Press(Press::ResetKeys));
    rig.tap(CONFIRM);
    assert_eq!(crate::modules::gameinput::mouse::profile(), crate::modules::gameinput::mouse::Profile::Modern);
}

#[test]
fn the_keys_of_the_menu_and_the_monitor_are_never_the_same() {
    let Some(mut rig) = alone("the_keys_of_the_menu_and_the_monitor_are_never_the_same") else { return };
    let (menu_key, monitor_key) = (own("menu_key").unwrap(), own("monitor_key").unwrap());
    let word = |row: Row, word: &str| {
        let Row::Own(i) = row else { unreachable!() };
        words::own_words(&OWN[i]).iter().position(|w| *w == word).and_then(|i| u16::try_from(i).ok()).unwrap()
    };
    rig.menu.set(menu_key, word(menu_key, "F9"));
    assert!(rig.menu.draft.is_empty());
    assert!(rig.menu.note.as_deref().unwrap().contains("Monitor key"), "{:?}", rig.menu.note);
    rig.menu.set(monitor_key, word(monitor_key, "F2"));
    rig.menu.set(menu_key, word(menu_key, "F9"));
    rig.apply();
    assert_eq!((key(), suspect_gpu::overlay::perf::key_code()), (0x78, 0x71));
    // Back to the defaults together, though the menu has the monitor's own key now; and where the two are swapped.
    let keys = || (crate::settings::own::get("menu_key"), crate::settings::own::get("monitor_key"));
    rig.reset_everything();
    rig.apply();
    assert_eq!(keys(), ("F10", "F9"));
    for (row, name) in [(monitor_key, "F2"), (menu_key, "F9"), (monitor_key, "F10")] {
        rig.choose(row, word(row, name));
    }
    assert_eq!(keys(), ("F9", "F10"));
    rig.menu.page = Page::Monitor;
    draft::act(&mut rig.menu, 2);
    rig.tap(CONFIRM);
    rig.apply();
    assert_eq!(keys(), ("F10", "F9"));
    // An action of the game's on one of the two defaults keeps both keys as they are.
    for (row, name) in [(monitor_key, "F2"), (menu_key, "F9")] {
        rig.choose(row, word(row, name));
    }
    rebind::bind("horn", Some(0x79)).unwrap();
    rig.reset_everything();
    rig.apply();
    assert_eq!(keys(), ("F9", "F2"));
    // And the pad's way in follows its switch.
    assert!(chord());
    rig.choose(engine(SettingId::PadChord), value::OFF);
    assert!(!chord());
}

#[test]
fn the_titles_achievements_button_opens_them() {
    let Some(mut rig) = alone("the_titles_achievements_button_opens_them") else { return };
    rig.tap(TOGGLE);
    assert!(!rig.menu.open);
    suspect_gpu::overlay::ingame::request_open_achievements();
    assert!(rig.menu.poll(&NOTHING));
    assert_eq!((rig.menu.open, rig.menu.page), (true, Page::Achievements));
    let text = text_of(&mut rig.menu);
    for word in ["Achievements", "Notices", "Position", "Sound volume", "Progress notices", "Hide the secret ones", "Show a sample notice", "List"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    let volume = Row::Notice(Notice::Volume);
    let was = rig.menu.held.value(volume).unwrap();
    go_to(&mut rig.menu, volume);
    rig.tap(RIGHT);
    assert_eq!(crate::achievements::config().volume, (was as u8 + 1) * 10);
    assert_eq!(rig.saved("achievements", "volume").as_deref(), Some(((was + 1) * 10).to_string().as_str()));
}

#[test]
fn defaults_come_back_prepared_and_a_page_at_a_time() {
    let Some(mut rig) = alone("defaults_come_back_prepared_and_a_page_at_a_time") else { return };
    let (sharpen, exposure) = (engine(SettingId::Sharpening), engine(SettingId::Exposure));
    rig.choose(sharpen, 4);
    rig.choose(exposure, 2);
    go_to(&mut rig.menu, sharpen);
    draft::act(&mut rig.menu, 2);
    rig.tap(CONFIRM);
    assert!(draft::staged(&rig.menu, sharpen) && !draft::staged(&rig.menu, exposure), "{:?}", rig.menu.draft);
    assert_eq!(OverlaySettings.current(SettingId::Sharpening), Some(4), "only prepared");
    rig.tap(DISCARD);
    draft::act(&mut rig.menu, 2);
    rig.tap(RIGHT);
    rig.tap(CONFIRM);
    assert!(draft::staged(&rig.menu, sharpen) && draft::staged(&rig.menu, exposure));
    assert!(!rig.menu.draft.iter().any(|(row, _)| at_once(*row)));
}

/// The game's own fields of these rows are shown while nobody chose a value; the interval's says nothing of what runs.
#[test]
fn rows_that_show_the_games_own_value_go_back_to_no_choice() {
    let Some(mut rig) = alone("rows_that_show_the_games_own_value_go_back_to_no_choice") else { return };
    let (interval, taa) = (engine(SettingId::SyncInterval), engine(SettingId::Taa));
    for (key, own) in [("sync_interval", 2.0), ("taa", 1.0)] {
        crate::settings::state().as_mut().unwrap().opts.iter_mut().find(|o| o.def.key == key).unwrap().title = Some(own);
    }
    rig.menu.held.read();
    let shown = |rig: &Rig| (rig.menu.held.text(interval, rig.menu.held.value(interval)), rig.menu.held.text(taa, rig.menu.held.value(taa)));
    assert_eq!(shown(&rig), ("Default".to_owned(), "Low".to_owned()));
    rig.reset_everything();
    assert_eq!(rig.menu.draft, [(engine(SettingId::Language), 0)], "only the language, which this test chooses");
    rig.tap(DISCARD);

    rig.menu.set(interval, 1);
    rig.menu.set(taa, 3);
    rig.apply();
    assert_eq!((rig.saved("display", "sync_interval").as_deref(), rig.saved("graphics", "taa").as_deref()), (Some("1"), Some("2")));
    rig.tap(DISCARD);
    assert_eq!(rig.note(), "Changes undone: 2.");
    assert_eq!((rig.saved("display", "sync_interval"), rig.saved("graphics", "taa")), (None, None), "nobody chose them before");
    assert_eq!(shown(&rig), ("Default".to_owned(), "Low".to_owned()));
}

/// A sharpening of 0.35, which the engine does not take from the file: undone, the picture is as it was and so is the
/// file.
#[test]
fn a_value_the_engine_does_not_take_comes_back_with_what_ran() {
    let text = "[graphics]\nsharpening = 0.35\n";
    let Some(mut rig) = alone_with("a_value_the_engine_does_not_take_comes_back_with_what_ran", text) else { return };
    let sharpen = engine(SettingId::Sharpening);
    assert_eq!((rig.menu.held.value(sharpen), rig.saved("graphics", "sharpening").as_deref()), (Some(0), Some("0.35")));
    rig.choose(sharpen, 8);
    rig.tap(DISCARD);
    assert_eq!((rig.note(), OverlaySettings.current(SettingId::Sharpening)), ("Changes undone: 1.", Some(0)));
    assert_eq!(rig.saved("graphics", "sharpening").as_deref(), Some("0.35"));
}

#[test]
fn a_settings_file_that_is_not_written_is_said() {
    let Some(mut rig) = alone("a_settings_file_that_is_not_written_is_said") else { return };
    const NOT_SAVED: &str = "Could not save suspect.toml. Check access to the file and try again.";
    let (mode, sharpen, native) = (own("fps_mode").unwrap(), engine(SettingId::Sharpening), own("native_wheel").unwrap());
    let read_only = |rig: &Rig, on: bool| {
        let mut access = std::fs::metadata(&rig.file).unwrap().permissions();
        access.set_readonly(on);
        std::fs::set_permissions(&rig.file, access).unwrap();
    };
    read_only(&rig, true);
    for (row, v) in [(mode, 1), (sharpen, 3), (native, 0)] {
        rig.choose(row, v);
        assert_eq!(rig.note(), NOT_SAVED, "{row:?}");
    }
    go_to(&mut rig.menu, engine(SettingId::FirstPersonFov));
    for action in [CONFIRM, RIGHT, CONFIRM] {
        rig.tap(action);
    }
    assert_eq!((rig.note(), crate::settings::first_person_fov()), (NOT_SAVED, Some(60.0)), "seen while it is chosen");
    // "Apply and close" stays open to say it.
    rig.menu.set(sharpen, 5);
    rig.tap(TOGGLE);
    rig.tap(CONFIRM);
    assert_eq!((rig.menu.open, rig.note()), (true, NOT_SAVED));
    rig.tap(DISCARD);
    assert_eq!(rig.note(), NOT_SAVED, "nor is the way back");
    read_only(&rig, false);
    rig.choose(sharpen, 4);
    assert_eq!(rig.note(), "Changes applied: 1.");
    assert_eq!((rig.saved("suspect", "fps_mode").as_deref(), rig.saved("graphics", "sharpening").as_deref()), (Some("on"), Some("0.4")));
    // The file of another engine that runs.
    unified_config::refuse_writes(&rig.file);
    rig.choose(mode, 2);
    assert_eq!(rig.note(), NOT_SAVED);
}

#[test]
fn a_ray_tracing_preset_or_an_fps_mode_takes_out_what_a_graphics_preset_left() {
    let Some(mut rig) = alone("a_ray_tracing_preset_or_an_fps_mode_takes_out_what_a_graphics_preset_left") else { return };
    let (preset, tracing, fps) = (engine(SettingId::GraphicsPreset), own("ray_tracing").unwrap(), own("fps_mode").unwrap());
    let (bvh, reflections) = (engine(SettingId::RawBvhQuality), engine(SettingId::ReflectionQuality));
    let off = saved::of_word(tracing, "off").unwrap();
    let (series_x, high_end) = (2, 5);
    rig.choose(preset, high_end);
    assert_eq!((rig.saved("raw_block", "bvh_quality").as_deref(), rig.saved("graphics", "reflection_quality").as_deref()), (Some("ultra+"), Some("ultra")));
    rig.menu.set(tracing, off);
    rig.menu.set(fps, 1);
    rig.apply();
    for (section, key) in [("raw_block", "bvh_quality"), ("raw_block", "rt_lod_light_shadows"), ("raw_block", "mirror_quality"), ("graphics", "reflection_quality")] {
        assert_eq!(rig.saved(section, key), None, "{key}");
    }
    assert_eq!(rig.saved("raw_block", "texture_quality").as_deref(), Some("ultra"), "the rest of the preset stays");
    assert_eq!([bvh, reflections].map(|row| rig.menu.held.value(row)), [bvh, reflections].map(|row| rig.menu.held.default_of(row)), "and the rows say so");
    rig.tap(DISCARD);
    assert_eq!(rig.note(), "Changes undone: 2.");
    assert_eq!((rig.saved("raw_block", "bvh_quality").as_deref(), rig.saved("graphics", "reflection_quality").as_deref()), (Some("ultra+"), Some("ultra")), "with what they took out");
    assert_eq!((rig.saved("suspect", "ray_tracing"), rig.saved("suspect", "fps_mode")), (None, None));

    // A field chosen with it, or after it, is the player's.
    rig.menu.set(bvh, 2);
    rig.menu.set(tracing, off);
    rig.apply();
    assert_eq!(rig.saved("raw_block", "bvh_quality"), saved::word(bvh, 2).map(str::to_owned));

    // The other way round: a preset that sets those fields leaves nothing for the option to do.
    assert_eq!(crate::settings::own::get("ray_tracing"), "off");
    rig.choose(preset, series_x);
    assert_eq!(crate::settings::own::get("ray_tracing"), "off", "this one sets none of them");
    rig.choose(preset, high_end);
    assert_eq!((crate::settings::own::get("ray_tracing"), rig.saved("suspect", "ray_tracing")), ("full", None));
    assert_eq!(rig.menu.held.value(tracing), rig.menu.held.default_of(tracing));
}

/// A frame limit of 144 and a budget between the steps: what the launcher takes and no choice of the menu's is.
#[test]
fn a_number_that_is_none_of_the_choices_comes_back() {
    use optimize::Line;
    let text = "[display]\nframe_rate = 144\n\n[graphics]\ncard_budget = 7000\n";
    let Some(mut rig) = alone_with("a_number_that_is_none_of_the_choices_comes_back", text) else { return };
    let (limit, budget) = (engine(SettingId::Refresh), engine(SettingId::CardBudget));
    let of_file = |rig: &Rig| [rig.saved("display", "frame_rate"), rig.saved("graphics", "card_budget")].map(Option::unwrap_or_default);
    let shown = |rig: &Rig| [limit, budget].map(|row| rig.menu.held.text(row, rig.menu.held.value(row)));
    assert_eq!(shown(&rig), ["144 FPS", "7000 MB"]);
    rig.tune(Line::Profile);
    for _ in 0..3 {
        rig.tap(RIGHT);
    }
    rig.tune(Line::Keep);
    rig.tap(CONFIRM);
    let ran = stable::ran(&rig.menu, unified_config::canonical_snapshot(&rig.file).unwrap());
    crate::settings::copies::write(&crate::settings::copies::stable_path(&rig.file), &ran).unwrap();
    let others = |rig: &mut Rig| {
        rig.menu.set(limit, saved::of_word(limit, "60").unwrap());
        rig.menu.set(budget, saved::of_word(budget, "8192").unwrap());
        rig.apply();
        assert_eq!(of_file(rig), ["60", "8192"]);
    };
    others(&mut rig);
    // Not tried yet: a run with these keeps what it began with.
    let ran = stable::ran(&rig.menu, unified_config::canonical_snapshot(&rig.file).unwrap());
    assert_eq!(ran.get("graphics", "card_budget").and_then(|value| value.scalar_text()).as_deref(), Some("7000"));
    rig.tap(DISCARD);
    assert_eq!((rig.note(), of_file(&rig)), ("Changes undone: 2.", ["144".to_owned(), "7000".to_owned()]));
    assert_eq!(shown(&rig), ["144 FPS", "7000 MB"]);

    others(&mut rig);
    draft::act(&mut rig.menu, 3);
    assert_eq!(rig.note(), "Changes prepared: 2. Review them and apply.");
    assert!(tag_of(&rig.menu, limit).is_some());
    go_to(&mut rig.menu, limit);
    assert!(text_of(&mut rig.menu).contains("Prepared, not applied\n144"), "{}", text_of(&mut rig.menu));
    // Another choice for the same row takes its place.
    rig.menu.set(limit, saved::of_word(limit, "120").unwrap());
    assert_eq!((draft::prepared(&rig.menu), rig.menu.beside.len()), (2, 1));
    draft::act(&mut rig.menu, 3);
    rig.apply();
    assert_eq!(of_file(&rig), ["144", "7000"]);
    draft::act(&mut rig.menu, 3);
    assert_eq!(rig.note(), "You already have your last stable settings.");

    others(&mut rig);
    rig.tune(Line::StageAll);
    rig.tap(CONFIRM);
    assert_eq!(rig.note(), "Changes prepared: 1. Review them and apply.", "the frame limit is not of a profile");
    rig.apply();
    assert_eq!(of_file(&rig), ["60", "7000"]);
}

/// The console and the memory mode, which a picture mode and a graphics preset write and no row shows.
#[test]
fn what_a_set_wrote_and_no_row_shows_goes_back_too() {
    let Some(mut rig) = alone("what_a_set_wrote_and_no_row_shows_goes_back_too") else { return };
    let (mode, preset) = (own("picture_mode").unwrap(), engine(SettingId::GraphicsPreset));
    let hidden = |rig: &Rig| (rig.saved("meta", "console"), rig.saved("graphics", "low_memory"));
    let ran = stable::ran(&rig.menu, unified_config::canonical_snapshot(&rig.file).unwrap());
    crate::settings::copies::write(&crate::settings::copies::stable_path(&rig.file), &ran).unwrap();

    rig.choose(mode, saved::of_word(mode, "series-s").unwrap());
    assert_eq!(hidden(&rig).0.as_deref(), Some("series-s"));
    rig.reset_everything();
    rig.tap(APPLY);
    assert!(text_of(&mut rig.menu).contains("Console base profile"), "{}", text_of(&mut rig.menu));
    rig.tap(CONFIRM);
    assert_eq!(hidden(&rig), (None, None));

    let small = 4;
    rig.choose(preset, small);
    assert_eq!(hidden(&rig), (Some("series-s".to_owned()), Some("on".to_owned())));
    draft::act(&mut rig.menu, 3);
    rig.apply();
    assert_eq!(hidden(&rig), (None, None), "the last stable settings");

    rig.choose(preset, small);
    rig.reset_everything();
    rig.apply();
    assert_eq!(hidden(&rig), (None, None));
    rig.reset_everything();
    // In the PC's language by now.
    assert_eq!(rig.note(), t("menu.note.already_default"), "{:?}", rig.menu.draft);
}

/// The preset the settings file makes up, as the launcher and the menu name it.
fn preset_in(rig: &Rig) -> String {
    unified_config::flush_unified_writes_sync().unwrap();
    let doc = unified_config::canonical_snapshot(&rig.file).unwrap();
    presets::detect_active_preset(&doc, &*presets::BUILTIN_PRESETS).to_owned()
}

/// A field of a preset that is not offered has no line and is one of its values: without it the preset is another.
#[test]
fn the_last_stable_settings_bring_a_preset_back_with_what_is_not_offered() {
    let Some(mut rig) = alone("the_last_stable_settings_bring_a_preset_back_with_what_is_not_offered") else { return };
    let preset = engine(SettingId::GraphicsPreset);
    let (series_x, high_end) = (2, 5);
    rig.choose(preset, high_end);
    let name = preset_in(&rig);
    assert_ne!(name, "Custom");
    let kept = unified_config::canonical_snapshot(&rig.file).unwrap();
    crate::settings::copies::write(&crate::settings::copies::stable_path(&rig.file), &kept).unwrap();
    rig.choose(preset, series_x);
    assert_ne!(preset_in(&rig), name);
    draft::act(&mut rig.menu, 3);
    rig.apply();
    assert_eq!((rig.saved("raw_block", "texture_quality").as_deref(), preset_in(&rig)), (Some("ultra"), name));
}

/// The sixth, whose values are for a card with the memory that the file names here, whatever the PC has.
#[test]
fn best_picture_is_the_one_for_the_memory_of_the_card() {
    let text = "[overrides]\nSUSPECT_BEST_PICTURE_GB = \"16\"\n";
    let Some(mut rig) = alone_with("best_picture_is_the_one_for_the_memory_of_the_card", text) else { return };
    let (preset, series_x, best) = (engine(SettingId::GraphicsPreset), 2, 6);
    assert_eq!(rig.menu.held.text(preset, Some(best)), "Best picture");
    let of_file = |rig: &Rig| [("raw_block", "bvh_quality"), ("raw_block", "tree_quality"), ("graphics", "view_distance")].map(|(section, key)| rig.saved(section, key).unwrap_or_default());
    rig.choose(preset, best);
    assert_eq!((preset_in(&rig).as_str(), rig.menu.held.value(preset)), ("best_picture", Some(best)));
    assert_eq!(of_file(&rig), ["ultra+", "ultra", "1.5"]);
    // Another preset leaves none of it.
    rig.choose(preset, series_x);
    assert_eq!((preset_in(&rig).as_str(), of_file(&rig)), ("series_x", ["", "", ""].map(str::to_owned)));
}

/// The same for a profile of the player's.
#[test]
fn a_profile_of_the_players_brings_a_preset_back_with_what_is_not_offered() {
    use optimize::Line;
    let Some(mut rig) = alone("a_profile_of_the_players_brings_a_preset_back_with_what_is_not_offered") else { return };
    let preset = engine(SettingId::GraphicsPreset);
    let (series_x, high_end) = (2, 5);
    rig.choose(preset, high_end);
    let name = preset_in(&rig);
    rig.tune(Line::Profile);
    for _ in 0..3 {
        rig.tap(RIGHT);
    }
    rig.tune(Line::Keep);
    rig.tap(CONFIRM);
    rig.choose(preset, series_x);
    optimize::look(&mut rig.menu);
    rig.tune(Line::StageAll);
    rig.tap(CONFIRM);
    rig.apply();
    assert_eq!((rig.saved("raw_block", "texture_quality").as_deref(), preset_in(&rig)), (Some("ultra"), name));
}

/// "Reset all" clears what the file has of the options that are not offered, and undoing it brings them back.
#[test]
fn everything_reset_takes_what_is_not_offered_too_and_undone_it_is_back() {
    let text = "[graphics]\nsharpening = 0.4\ntree_tessellation = true\n\n[display]\nframe_pacing = \"auto_vrr\"\n\n[raw_block]\ntexture_quality = \"high\"\n";
    let Some(mut rig) = alone_with("everything_reset_takes_what_is_not_offered_too_and_undone_it_is_back", text) else { return };
    let hidden = [("graphics", "tree_tessellation"), ("display", "frame_pacing"), ("raw_block", "texture_quality")];
    let of_file = |rig: &Rig| hidden.map(|(section, key)| rig.saved(section, key));
    let had = of_file(&rig);
    assert!(had.iter().all(Option::is_some), "{had:?}");
    rig.reset_everything();
    assert!(draft::prepared(&rig.menu) > 0);
    rig.apply();
    let usual = |word: &Option<String>| word.as_deref().is_none_or(|word| ["false", "manual"].contains(&word));
    assert!(of_file(&rig).iter().all(usual), "{:?}", of_file(&rig));
    rig.tap(DISCARD);
    assert_eq!(of_file(&rig), had, "undone");
}

#[test]
fn the_monitors_key_shows_on_its_row_while_the_menu_is_open() {
    let Some(mut rig) = alone("the_monitors_key_shows_on_its_row_while_the_menu_is_open") else { return };
    let row = own("monitor").unwrap();
    go_to(&mut rig.menu, row);
    assert_eq!(rig.menu.held.value(row), Some(0));
    assert!(crate::settings::own::set("monitor", "compact"));
    let rows = rig.menu.rows();
    rig.menu.held.glance(&rows);
    assert_eq!(rig.menu.held.value(row), Some(1));
    rig.choose(row, 0);
    assert_eq!(crate::settings::own::get("monitor"), "off");
}

#[test]
fn a_press_taken_as_a_new_key_does_not_switch_first_person() {
    let Some(_rig) = alone("a_press_taken_as_a_new_key_does_not_switch_first_person") else { return };
    let on = || OverlaySettings.current(SettingId::FirstPerson) == Some(value::ON);
    // The poll that gives the key to an action, and the others of the same press.
    crate::settings::first_person_key(true, true);
    crate::settings::first_person_key(true, false);
    assert!(!on());
    crate::settings::first_person_key(false, false);
    crate::settings::first_person_key(true, false);
    assert!(on(), "the next press is its own");
    crate::settings::first_person_key(true, false);
    assert!(on());
}

#[test]
fn a_fresh_file_is_read_as_the_engine_holds_it() {
    let Some(rig) = alone("a_fresh_file_is_read_as_the_engine_holds_it") else { return };
    // What nobody chose is shown as the engine has it; the file says nothing of it.
    let unsaid = |row: Row| rig.in_file(row).and_then(|v| saved::word(row, v)).is_some_and(|word| word.eq_ignore_ascii_case("default"));
    let differ: Vec<String> = rows::options()
        .filter(|&row| !at_once(row) && rig.menu.held.default_of(row).is_some() && rig.in_file(row) != rig.menu.held.value(row) && !unsaid(row))
        .map(|row| format!("{row:?}: {:?} in the file, {:?} held", rig.in_file(row), rig.menu.held.value(row)))
        .collect();
    assert!(differ.is_empty(), "{differ:?}");
}

/// A set written into the file for the next start is what the rows say is saved, and nothing of it is said to run.
#[test]
fn what_a_picture_mode_writes_is_shown_as_saved() {
    let Some(mut rig) = alone("what_a_picture_mode_writes_is_shown_as_saved") else { return };
    let (upscaler, size) = (engine(SettingId::Upscaler), engine(SettingId::Resolution));
    let mode = own("picture_mode").unwrap();
    rig.choose(mode, saved::of_word(mode, "native-1440p").unwrap());
    assert_eq!((rig.menu.held.value(upscaler), rig.menu.held.running(upscaler)), (Some(value::UPSCALER_OFF), Some(value::UPSCALER_DLSS)));
    assert_eq!(rig.menu.held.text(size, rig.menu.held.value(size)), "2560x1440");
    go_to(&mut rig.menu, upscaler);
    assert_eq!(tag_of(&rig.menu, upscaler), Some("Next start"));
    rig.menu.held.glance(&[upscaler]);
    assert_eq!(rig.menu.held.value(upscaler), Some(value::UPSCALER_OFF), "at each look");
    // One of them changed afterwards is the player's again.
    rig.choose(size, 0);
    assert_eq!((rig.menu.held.value(size), rig.saved("display", "resolution").as_deref()), (Some(0), Some("match_monitor")));
    assert_eq!(rig.menu.held.value(mode), Some(0), "and ends the mode");
}

fn this_pc() -> suspect_gpu::hardware::Hardware {
    suspect_gpu::hardware::Hardware {
        gpu: "NVIDIA GeForce RTX 3070".into(),
        nvidia: true,
        driver: Some("621.47".into()),
        vram: 8018 << 20,
        budget: Some(7250 << 20),
        threads: 12,
        resizable_bar: Some(true),
        ..Default::default()
    }
}

#[test]
fn the_recommendations_are_prepared_and_the_player_applies_them() {
    let Some(mut rig) = alone("the_recommendations_are_prepared_and_the_player_applies_them") else { return };
    use optimize::Line;
    rig.choose(engine(SettingId::Resolution), 10);
    rig.menu.page = Page::Optimize;
    let known = [Line::Auto(tuner::Line::Target), Line::Auto(tuner::Line::Measure), Line::Profile];
    assert_eq!(rig.menu.rows(), known.map(Row::Tune), "nothing of a profile before this PC is known");
    optimize::pretend(this_pc());
    rig.tune(Line::Profile);
    let text = text_of(&mut rig.menu);
    for word in ["RTX 3070", "Balanced (8 GB)", "1920x1080", "Balanced", "NOW AND RECOMMENDED", "Your settings are", "Custom"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    let textures = engine(SettingId::TextureDetail);
    let word = |rig: &Rig, row: Row| saved::word(row, rig.menu.held.value(row).unwrap()).unwrap();
    rig.tune(Line::StageAll);
    rig.tap(CONFIRM);
    assert_eq!((draft::chosen(&rig.menu, textures), OverlaySettings.current(SettingId::TextureDetail)), (Some(1), Some(0)), "only prepared");
    rig.apply();
    for (section, key, value) in [
        ("graphics", "upscaler", "dlss"),
        ("graphics", "upscaler_mode", "balanced"),
        ("graphics", "texture_detail", "1 level down"),
        ("graphics", "latency_mode", "reflex"),
        ("suspect", "ray_tracing", "off"),
        ("suspect", "draw_scale", "60%"),
        ("suspect", "fps_mode", "on"),
    ] {
        assert_eq!(word(&rig, saved::row_of(section, key).unwrap()), value, "{key}");
    }
    assert_eq!(rig.saved("display", "resolution").as_deref(), Some("1920x1080"), "the size is the player's");
    assert_eq!(optimize::current(&rig.menu), "balanced");
    rig.tune(Line::StageAll);
    rig.tap(CONFIRM);
    assert_eq!(rig.menu.note.as_deref(), Some("You already have every value of this profile."));

    // Another profile, one value of it: prepared, and as it was again.
    rig.tune(Line::Profile);
    rig.tap(LEFT);
    rig.tap(LEFT);
    assert!(text_of(&mut rig.menu).contains("Competitive"));
    let reflex = engine(SettingId::Reflex);
    rig.tune(optimize::line_of(&rig.menu, reflex).expect("its latency is offered"));
    rig.tap(CONFIRM);
    assert_eq!(draft::chosen(&rig.menu, reflex), Some(2));
    assert!(text_of(&mut rig.menu).contains("On + Boost"));
    rig.tap(CONFIRM);
    assert!(rig.menu.draft.is_empty(), "{:?}", rig.menu.draft);
    // Said at the option's own row too.
    go_to(&mut rig.menu, textures);
    assert!(text_of(&mut rig.menu).contains("Recommended (Balanced)\n1 level down"));
}

#[test]
fn a_profile_of_the_players_keeps_the_graphics_and_gives_them_back() {
    let Some(mut rig) = alone("a_profile_of_the_players_keeps_the_graphics_and_gives_them_back") else { return };
    use optimize::Line;
    let (sharpen, blur, crowd, size) = (engine(SettingId::Sharpening), engine(SettingId::MotionBlur), own("crowd_density").unwrap(), engine(SettingId::Resolution));
    let half = saved::of_word(crowd, "50%").unwrap();
    for (row, v) in [(sharpen, 4), (blur, 2), (crowd, half)] {
        rig.choose(row, v);
    }
    rig.tune(Line::Profile);
    for _ in 0..3 {
        rig.tap(RIGHT);
    }
    let text = text_of(&mut rig.menu);
    assert!(text.contains("My profile 1") && text.contains("This profile is empty") && rig.items() == 0, "{text}");
    rig.tune(Line::Keep);
    rig.tap(CONFIRM);
    assert_eq!(rig.menu.note.as_deref(), Some("Your settings are kept in My profile 1."));
    let kept = std::fs::read_to_string(rig.dir.join("profiles").join("personal-1.toml")).unwrap();
    assert!(kept.contains("sharpening") && kept.contains("crowd_density = \"50%\"") && kept.contains("[raw_block]"), "{kept}");
    for other in ["resolution", "window_mode", "hdr", "[controls]", "monitor", "language", "menu_key"] {
        assert!(!kept.lines().any(|line| line.starts_with(other)), "{other} is not of a profile: {kept}");
    }

    for (row, v) in [(sharpen, 0), (blur, 0), (size, 10)] {
        rig.choose(row, v);
    }
    // As the file has it, after another opening.
    optimize::look(&mut rig.menu);
    rig.tune(Line::StageAll);
    assert_eq!(rig.items(), 2, "sharpening and motion blur");
    rig.tap(CONFIRM);
    rig.apply();
    assert_eq!([sharpen, blur, crowd, size].map(|row| rig.menu.held.value(row)), [Some(4), Some(2), Some(half), Some(10)]);
    assert_eq!((rig.saved("graphics", "sharpening").as_deref(), rig.items()), (Some("0.4"), 0));
}

#[test]
fn the_stable_settings_are_those_that_ran_and_come_back_prepared() {
    let Some(mut rig) = alone("the_stable_settings_are_those_that_ran_and_come_back_prepared") else { return };
    let (size, sharpen, upscaler) = (engine(SettingId::Resolution), engine(SettingId::Sharpening), engine(SettingId::Upscaler));
    let mode = own("picture_mode").unwrap();
    assert!(!rig.menu.has_stable);
    draft::act(&mut rig.menu, 3);
    assert_eq!(rig.menu.note.as_deref(), Some("There are none yet: they are kept after 5 minutes of play."));

    rig.choose(sharpen, 3);
    rig.choose(size, 10);
    let doc = stable::ran(&rig.menu, unified_config::canonical_snapshot(&rig.file).unwrap());
    let said = |section: &str, key: &str| doc.get(section, key).and_then(|value| value.scalar_text());
    assert_eq!((said("graphics", "sharpening").as_deref(), said("display", "resolution").as_deref()), (Some("0.3"), Some("match_monitor")));
    assert_eq!(said("graphics", "upscaler").as_deref(), Some("dlss"));
    crate::settings::copies::write(&crate::settings::copies::stable_path(&rig.file), &doc).unwrap();

    rig.choose(sharpen, 0);
    rig.choose(mode, saved::of_word(mode, "series-s").unwrap());
    assert_eq!((rig.saved("meta", "console").as_deref(), rig.saved("graphics", "upscaler").as_deref()), (Some("series-s"), Some("off")));
    rig.tap(TOGGLE);
    rig.tap(TOGGLE);
    assert!(rig.menu.open && rig.menu.has_stable);
    draft::act(&mut rig.menu, 3);
    assert_eq!([sharpen, size, upscaler].map(|row| draft::chosen(&rig.menu, row)), [Some(3), Some(0), Some(value::UPSCALER_DLSS)]);
    assert_eq!(draft::loose_text(&rig.menu, mode).as_deref(), Some("Custom"), "the mode by its name, so that this can be undone");
    assert_eq!(rig.saved("graphics", "upscaler").as_deref(), Some("off"), "only prepared");
    rig.apply();
    assert_eq!(rig.saved("meta", "console"), None, "the console it ran on");
    assert_eq!((rig.saved("graphics", "upscaler").as_deref(), rig.saved("graphics", "sharpening").as_deref()), (Some("dlss"), Some("0.3")));
    assert_eq!(rig.menu.held.value(size), Some(0));
    draft::act(&mut rig.menu, 3);
    assert_eq!(rig.menu.note.as_deref(), Some("You already have your last stable settings."), "{:?}", rig.menu.draft);
}

const MEASURE: optimize::Line = optimize::Line::Auto(tuner::Line::Measure);
const WINNER: optimize::Line = optimize::Line::Auto(tuner::Line::Winner);

/// The line the cursor is on.
fn at(menu: &Menu) -> Row {
    menu.rows()[menu.cursor()]
}

#[test]
fn an_adjustment_saves_nothing_until_the_player_applies_what_went_best() {
    let test = "an_adjustment_saves_nothing_until_the_player_applies_what_went_best";
    let Some(mut rig) = alone_with(test, "# mine\n[graphics]\nupscaler   = \"dlss\"\n\n[suspect]\ndraw_scale = \"100%\" # far\n") else { return };
    let (mode, far) = (engine(SettingId::UpscaleQuality), own("draw_scale").unwrap());
    let bytes = |rig: &Rig| {
        unified_config::flush_unified_writes_sync().unwrap();
        std::fs::read(&rig.file).unwrap()
    };
    let was = [mode, far].map(|row| rig.menu.held.value(row));
    let before = bytes(&rig);
    let run = |rig: &mut Rig| tuner::pretend(&mut rig.menu, 30, |plan| autotune::tests::play(plan, [20.0, 8.0]));

    // An achievement opens the menu after it: nothing is prepared, then or at a later opening, but the result is there.
    rig.menu.page = Page::Bench;
    rig.tap(TOGGLE);
    run(&mut rig);
    rig.menu.open();
    assert!(rig.menu.draft.is_empty() && rig.menu.page == Page::Bench);
    rig.tap(TOGGLE);
    rig.tap(TOGGLE);
    assert!(rig.menu.open && rig.menu.draft.is_empty() && rig.menu.page == Page::Bench);
    rig.tune(MEASURE);
    let text = text_of(&mut rig.menu);
    for word in ["Result for 30 FPS", "Your settings, again", "26.3", "Before: 26.3.", "Measured in this place only", "What went best"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    assert!(bytes(&rig) == before);

    // The player opens it after another: on the winner, prepared and not applied.
    rig.tap(TOGGLE);
    run(&mut rig);
    rig.tap(TOGGLE);
    assert!(rig.menu.open && rig.menu.page == Page::Optimize && at(&rig.menu) == Row::Tune(WINNER));
    let picks = [mode, far].map(|row| draft::chosen(&rig.menu, row));
    assert!(picks[0] != was[0] && picks[1] != was[1], "both help here: {picks:?}");
    assert!(rig.note().contains('2') && text_of(&mut rig.menu).contains("PREPARED"), "{}", rig.note());
    assert!(bytes(&rig) == before, "only prepared");
    rig.apply();
    assert_eq!([mode, far].map(|row| rig.in_file(row)), picks);
    assert_eq!(rig.saved("suspect", "draw_scale").as_deref(), saved::word(far, picks[1].unwrap()));
    draft::act(&mut rig.menu, 1);
    assert_eq!([mode, far].map(|row| rig.in_file(row)), was, "undone");
}

#[test]
fn the_menus_key_stops_an_adjustment_and_the_next_press_says_so() {
    let Some(mut rig) = alone("the_menus_key_stops_an_adjustment_and_the_next_press_says_so") else { return };
    unified_config::flush_unified_writes_sync().unwrap();
    let before = std::fs::read(&rig.file).unwrap();
    rig.menu.page = Page::Bench;
    rig.tap(TOGGLE);
    tuner::pretend(&mut rig.menu, 60, autotune::tests::going);
    rig.tap(TOGGLE);
    assert!(!rig.menu.open && crate::settings::own_fields::tried().is_none(), "the settings are back at once");
    autotune::tests::ended();
    rig.tap(TOGGLE);
    assert!(rig.menu.open && rig.menu.page == Page::Optimize && at(&rig.menu) == Row::Tune(MEASURE));
    assert_eq!(rig.note(), "Cancelled: your settings are back.");
    assert!(rig.menu.draft.is_empty() && !text_of(&mut rig.menu).contains("What went best"));
    unified_config::flush_unified_writes_sync().unwrap();
    assert!(std::fs::read(&rig.file).unwrap() == before);
}

/// The plan an adjustment would have now.
fn planned(menu: &mut Menu) -> autotune::Plan {
    let mut now = None;
    tuner::pretend(menu, 30, |plan| now = Some(plan));
    now.unwrap()
}

#[test]
fn an_adjustment_starts_from_what_is_in_force_and_not_from_the_start_of_the_session() {
    let test = "an_adjustment_starts_from_what_is_in_force_and_not_from_the_start_of_the_session";
    let Some(mut rig) = alone_with(test, "[graphics]\nupscaler = \"dlss\"\n[suspect]\ndraw_scale = \"100%\"\n") else { return };
    let (mode, far) = (engine(SettingId::UpscaleQuality), own("draw_scale").unwrap());
    let word = |word: &str| saved::of_word(far, word).unwrap();
    let step = |menu: &mut Menu| {
        let plan = planned(menu);
        (plan.modes[plan.mode].0, plan.fars[plan.far])
    };
    let first = step(&mut rig.menu);
    assert_eq!(first.1, 1.0);
    // The player's own change, then the way back up: the picture there is, not the one the session began with.
    for (to, share) in [("60%", 0.6), ("90%", 0.9), ("100%", 1.0)] {
        rig.choose(far, word(to));
        assert_eq!(step(&mut rig.menu), (first.0, share), "{to}");
        let ran = bench::conditions(&rig.menu).into_iter().find(|(key, _)| key == "setting.draw_scale").unwrap().1.shown();
        assert_eq!(ran, to, "what a benchmark says it ran with");
    }

    // What went best is applied, and measured again.
    rig.tap(TOGGLE);
    tuner::pretend(&mut rig.menu, 30, |plan| autotune::tests::play(plan, [20.0, 8.0]));
    rig.tap(TOGGLE);
    let picks = [mode, far].map(|row| draft::chosen(&rig.menu, row));
    rig.apply();
    assert_eq!([mode, far].map(|row| rig.menu.held.value(row)), picks);
    let again = step(&mut rig.menu);
    // (No frame reset of the title's is hooked here: the mode is saved and waits, so the one in force stays the step.)
    assert!(again.0 == first.0 && again.1 < 1.0, "{again:?}");
    assert_eq!(Some(rig.menu.held.text(far, picks[1])), Some(format!("{:.0}%", 100.0 * again.1)));
    tuner::pretend(&mut rig.menu, 30, |plan| {
        assert!(!plan.fars[..plan.far].is_empty(), "a longer distance can be offered: {plan:?}");
        autotune::tests::play(plan, [20.0, 8.0]);
    });
}

#[test]
fn the_distance_is_not_tried_where_the_game_would_not_take_it() {
    let Some(mut rig) = alone("the_distance_is_not_tried_where_the_game_would_not_take_it") else { return };
    use crate::settings::own_fields::tests::TEST_MANAGER;
    crate::settings::hooked(&TEST_MANAGER, true);
    assert!(tuner::fars_free(&rig.menu));
    // A game version whose settings are given to it at the start alone.
    crate::settings::hooked(&TEST_MANAGER, false);
    assert!(!tuner::fars_free(&rig.menu));
    rig.menu.close_with(0);
}

#[test]
fn an_adjustment_an_achievement_ends_is_told_there_and_never_later() {
    let Some(mut rig) = alone("an_adjustment_an_achievement_ends_is_told_there_and_never_later") else { return };
    rig.tap(TOGGLE);
    tuner::pretend(&mut rig.menu, 60, autotune::tests::going);
    autotune::tests::held(|| rig.menu.open_on(Page::Achievements));
    assert!(rig.menu.open && crate::settings::own_fields::tried().is_none(), "the settings are back at once");
    let said = rig.note().to_owned();
    autotune::tests::ended();
    rig.tap(TOGGLE);
    rig.menu.page = Page::Bench;
    rig.tap(TOGGLE);
    assert_eq!((rig.menu.open, rig.menu.page, rig.note()), (true, Page::Bench, ""), "an hour later");
    assert_eq!(said, "Cancelled: your settings are back.");
}

#[test]
fn what_an_adjustment_prepared_is_what_the_recommendations_show() {
    let Some(mut rig) = alone("what_an_adjustment_prepared_is_what_the_recommendations_show") else { return };
    optimize::pretend(this_pc());
    let rows = [engine(SettingId::UpscaleQuality), own("draw_scale").unwrap()];
    let shown = |menu: &Menu, row: Row| optimize::row_view(menu, optimize::line_of(menu, row).expect("it is recommended")).value;
    let advised = rows.map(|row| shown(&rig.menu, row));
    rig.tap(TOGGLE);
    tuner::pretend(&mut rig.menu, 30, |plan| autotune::tests::play(plan, [20.0, 8.0]));
    rig.tap(TOGGLE);
    for (row, advised) in rows.into_iter().zip(&advised) {
        let [now, next] = [rig.menu.held.value(row), draft::chosen(&rig.menu, row)].map(|v| rig.menu.held.text(row, v));
        assert!(now != next, "{row:?} is prepared");
        assert_eq!(shown(&rig.menu, row), format!("{now}  \u{2192}  {next}"), "what is applied, and not the advice ({advised})");
    }
    draft::act(&mut rig.menu, 1);
    assert_eq!(rows.map(|row| shown(&rig.menu, row)), advised, "the advice again");
}
#[test]
fn an_adjustment_that_proposes_nothing_says_why() {
    let Some(mut rig) = alone("an_adjustment_that_proposes_nothing_says_why") else { return };
    let answers: [(u32, fn(autotune::Plan), &str); 2] = [
        (20, autotune::tests::play_uneven, "Your settings give 23.9 FPS here on average, enough for 20, but some frames take too long."),
        (30, autotune::tests::play_without_rr, "Ray Reconstruction failed in one of the tests"),
    ];
    for (target, play, said) in answers {
        rig.tap(TOGGLE);
        tuner::pretend(&mut rig.menu, target, play);
        rig.tap(TOGGLE);
        assert!(rig.menu.page == Page::Optimize && rig.menu.draft.is_empty());
        let text = text_of(&mut rig.menu);
        assert!(text.contains(said) && !text.contains("What went best"), "{text}");
    }
}

#[test]
fn an_adjustment_is_asked_for_and_refused_from_the_menu() {
    let Some(mut rig) = alone("an_adjustment_is_asked_for_and_refused_from_the_menu") else { return };
    rig.tune(optimize::Line::Auto(tuner::Line::Target));
    let text = text_of(&mut rig.menu);
    for word in ["AUTOMATIC ADJUSTMENT", "FPS you want", "60", "Stand still in free play", "never the generated ones"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    rig.tap(RIGHT);
    assert!(text_of(&mut rig.menu).contains("75"));
    rig.tap(LEFT);
    rig.tap(LEFT);
    assert!(text_of(&mut rig.menu).contains("50"));
    rig.tune(MEASURE);
    rig.tap(CONFIRM);
    assert_eq!((rig.note(), rig.menu.open), ("The game is not drawing frames now.", true));
    rig.menu.set(engine(SettingId::Sharpening), 2);
    rig.tap(CONFIRM);
    assert_eq!(rig.note(), "Apply or discard the prepared changes first.");
    assert!(!autotune::running());
}

#[test]
fn a_run_is_named_started_and_cancelled_from_the_menu() {
    let Some(mut rig) = alone("a_run_is_named_started_and_cancelled_from_the_menu") else { return };
    rig.menu.page = Page::Bench;
    rig.menu.set_cursor(1);
    rig.menu.poll(&ENTER);
    assert!(bench::is_typing(&rig.menu));
    for keys in [&b"R"[..], b"U", b"T", b"A"] {
        assert!(rig.menu.poll(&Poll { anything: true, keys, ..NOTHING }));
        rig.menu.poll(&NOTHING);
    }
    rig.menu.poll(&ENTER);
    rig.menu.poll(&NOTHING);
    assert!(!bench::is_typing(&rig.menu) && text_of(&mut rig.menu).contains("Ruta"));

    rig.menu.set_cursor(2);
    rig.tap(CONFIRM);
    assert_eq!(rig.menu.note.as_deref(), Some("The game is not drawing frames now."));
    rig.menu.set(engine(SettingId::Sharpening), 2);
    rig.tap(CONFIRM);
    assert_eq!(rig.menu.note.as_deref(), Some("Apply or discard the prepared changes first."));
    rig.tap(DISCARD);

    // The menu's key stops a run and does not open the menu.
    let folder = benchmark::folder().unwrap();
    assert_eq!(folder, rig.dir.join("benchmarks"), "beside the title's settings.ini, where the launcher looks");
    rig.tap(TOGGLE);
    assert!(!is_open());
    assert!(benchmark::start(folder, "Ruta".into(), bench::conditions(&rig.menu)));
    rig.menu.poll(&Poll { held: TOGGLE, anything: true, ..NOTHING });
    rig.menu.poll(&NOTHING);
    assert!(!rig.menu.open);
    let end = (0..200).find_map(|_| {
        std::thread::sleep(Duration::from_millis(50));
        benchmark::take_last()
    });
    assert_eq!(end, Some(Err("bench.cancelled")));
    assert!(!benchmark::folder().unwrap().exists(), "nothing is written");
}

#[test]
fn results_say_what_ran_and_two_are_put_side_by_side() {
    let Some(mut rig) = alone("results_say_what_ran_and_two_are_put_side_by_side") else { return };
    rig.choose(engine(SettingId::Resolution), 10);
    rig.choose(engine(SettingId::TextureDetail), 1);
    let conditions = bench::conditions(&rig.menu);
    let of = |key: &str| conditions.iter().find(|(of, _)| of == key).map(|(_, value)| value.shown());
    assert_eq!(of("profile").as_deref(), Some("custom"));
    assert_eq!(of("fps_limit").as_deref(), Some("unlimited"));
    assert_eq!(of("setting.texture_detail").as_deref(), Some("1 level down"));
    assert_eq!(of("setting.resolution").as_deref(), Some("match_monitor"), "what waits for the next start did not run");
    assert!(of("setting.crowd_density").is_some() && of("setting.monitor").is_none() && of("setting.bvh_quality").is_none());
    for (key, _) in &conditions {
        assert!(!benchmark::name(key).contains('_'), "{key} has no name");
    }

    let two = [(25.0, "Beach"), (20.0, "Beach")].map(|(ms, scene)| benchmark::tests::simulated(ms, scene).0);
    let results: Vec<_> = two.into_iter().zip(["20261217-180409", "20261217-181009"]).map(|(bench, stem)| benchmark::Bench { stem: stem.into(), ..bench }).collect();
    rig.menu.page = Page::Bench;
    bench::pretend(&mut rig.menu, results, false);
    rig.menu.set_cursor(3);
    let text = text_of(&mut rig.menu);
    assert!(text.contains("Beach") && text.contains("1% low") && text.contains("Choose it to compare it (A)."), "{text}");
    rig.tap(CONFIRM);
    rig.tap(DOWN);
    rig.tap(CONFIRM);
    let text = text_of(&mut rig.menu);
    for word in ["A against B", "+25.0 %", "Not the same in both", "One run each proves little"] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

/// An option nobody reads would be a row that does nothing: its name, or its variable's, is in the sources of the
/// engine outside the tables and this menu.
#[test]
fn every_option_of_the_suspect_section_has_a_reader() {
    fn sources(dir: &std::path::Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).unwrap().flatten().map(|entry| entry.path()) {
            let name = entry.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            if entry.is_dir() {
                if name != "menu" && name != "tests" {
                    sources(&entry, out);
                }
            } else if name.ends_with(".rs") && !matches!(name, "own.rs" | "tests.rs" | "contract.rs") {
                let text = std::fs::read_to_string(&entry).unwrap();
                out.push_str(text.split("#[cfg(test)]\nmod tests").next().unwrap_or_default());
            }
        }
    }
    let engine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut text = String::new();
    for part in ["apps/suspect/src", "crates/suspect-hle/src", "crates/suspect-gpu/src"] {
        sources(&engine.join(part), &mut text);
    }
    let named = |word: &str| text.contains(&format!("\"{word}\""));
    // Read in a loop over their list, the picture mode where it is written.
    let listed = |key: &str| key.starts_with("pad_") || key == suspect_settings_core::own::PICTURE_MODE;
    let unread: Vec<&str> = OWN.iter().filter(|def| !named(def.key) && !def.env.is_some_and(named) && !listed(def.key)).map(|def| def.key).collect();
    assert!(unread.is_empty(), "{unread:?}");
    assert!(text.contains("PAD_KEYS"));
}

/// The pages as pictures, to look at: `SUSPECT_TEST_MENU_PICTURES` says where, and `SUSPECT_TEST_MENU_LANGUAGE` in
/// which language.
#[test]
#[ignore = "writes pictures"]
fn pictures() {
    let Some(dir) = std::env::var_os("SUSPECT_TEST_MENU_PICTURES").map(PathBuf::from) else { return };
    let home = std::env::temp_dir().join(format!("suspect-menu-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("suspect.toml");
    std::fs::write(&file, "[graphics]\nupscaler = \"dlss\"\naim_vignette = false\n").unwrap();
    suspect_core::i18n::initialize(Some(&std::env::var("SUSPECT_TEST_MENU_LANGUAGE").unwrap_or_else(|_| "en".into())));
    unified_config::set_active_path(Some(file.clone()));
    crate::settings::own::start(&UnifiedDoc::new());
    crate::settings::load(file.with_extension("ini"));
    std::fs::create_dir_all(&dir).unwrap();
    follow_keys();
    let mut menu = Menu::at_start();
    menu.open();
    menu.held.output = (1920, 1080);
    menu.has_stable = true;
    optimize::pretend(this_pc());
    let results = [(25.0, "Vice City"), (20.0, "Vice City"), (22.0, "Playa")].map(|(ms, scene)| benchmark::tests::simulated(ms, scene).0);
    let named = results.into_iter().enumerate().map(|(i, bench)| benchmark::Bench { stem: format!("2026121{i}-180409"), ..bench }).collect();
    bench::pretend(&mut menu, named, true);
    let picture = |menu: &mut Menu, name: &str| {
        let png = suspect_gpu::overlay::suspect::scene::snapshot(&pages::scene(menu), 1.0);
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
    };
    for def in &PAGES {
        menu.page = def.page;
        menu.set_cursor(if def.page == Page::Bench { 3 } else { 2 });
        picture(&mut menu, &format!("{:?}", def.page));
    }
    for (press, name) in [(Press::ShareCopy, "code-copied"), (Press::SharePaste, "code-used")] {
        go_to(&mut menu, Row::Press(press));
        menu.confirm();
        picture(&mut menu, name);
        clipboard::testing::put(Ok(Some("VS10ZVTFPV813")));
    }
    // The longest that is said of one, and a code with nearly every option in it.
    menu.note = Some(say("menu.note.code_partly", &[&24, &3]));
    picture(&mut menu, "code-partly");
    menu.note = Some(say("menu.note.code_copied_file", &[&format!("VS1{}", "W7M4".repeat(30))]));
    picture(&mut menu, "code-long");
    draft::act(&mut menu, 1);
    go_to(&mut menu, engine(SettingId::Resolution));
    menu.step_row(true);
    draft::request_apply(&mut menu);
    picture(&mut menu, "question");
    menu.dialog = None;
    menu.bar = Some(0);
    menu.note = Some(t("menu.note.not_saved").to_owned());
    picture(&mut menu, "actions");
    menu.bar = None;
    go_to(&mut menu, engine(SettingId::Sharpening));
    menu.step_row(true);
    picture(&mut menu, "level");
    let on = |menu: &mut Menu, line: optimize::Line| {
        menu.page = Page::Optimize;
        let at = menu.rows().iter().position(|row| *row == Row::Tune(line));
        menu.set_cursor(at.unwrap());
    };
    on(&mut menu, optimize::Line::Profile);
    picture(&mut menu, "this-pc");
    menu.draft.clear();
    menu.note = None;
    on(&mut menu, MEASURE);
    picture(&mut menu, "adjust-before");
    for (name, target, costs) in [("adjust-winner", 30, [20.0, 8.0]), ("adjust-closest", 60, [2.0, 9.0]), ("adjust-nothing", 60, [0.0, 0.0])] {
        menu.close_with(0);
        tuner::pretend(&mut menu, target, |plan| autotune::tests::play(plan, costs));
        menu.open();
        tuner::offer(&mut menu);
        picture(&mut menu, name);
        menu.draft.clear();
        menu.note = None;
    }
    for (name, target, play) in [("adjust-uneven", 20, autotune::tests::play_uneven as fn(autotune::Plan)), ("adjust-fell-back", 30, autotune::tests::play_without_rr)] {
        menu.close_with(0);
        tuner::pretend(&mut menu, target, play);
        menu.open();
        tuner::offer(&mut menu);
        picture(&mut menu, name);
        menu.note = None;
    }
    let step = say("tune.card.step", &[&3, &format!("{}, {}", words::engine_choice(SettingId::UpscaleQuality, "Performance"), say("tune.distance", &[&100]))]);
    for (name, title, line, colour) in [
        ("adjust-card", step.as_str(), say("tune.card.freeze", &[&"F10"]), theme::WARN),
        ("adjust-card-end", t("tune.card.done"), say("tune.card.see", &[&"F10"]), theme::ACCENT),
    ] {
        let png = suspect_gpu::overlay::suspect::scene::snapshot(&benchmark::card_scene(title, &line, colour), 1.0);
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
    }
    menu.page = Page::Bench;
    bench::unmark(&mut menu);
    picture(&mut menu, "result");
    menu.set_cursor(0);
    menu.draft.clear();
    picture(&mut menu, "compare-nothing");
    for (id, v) in [(SettingId::UpscaleQuality, 0), (SettingId::Sharpening, 6), (SettingId::TextureDetail, 1), (SettingId::FrameGen, 1), (SettingId::Resolution, 3)] {
        menu.set(engine(id), v);
    }
    picture(&mut menu, "compare");
    menu.note = Some(say("compare.saved", &[&"compare-20261223-181502.png", &"F3"]));
    picture(&mut menu, "compare-saved");
    menu.draft.clear();
    menu.note = None;
    assert!(draft::keep(&mut menu, &[(engine(SettingId::TextureBias), 3), (engine(SettingId::TextureDetail), 1), (own("dark_edges").unwrap(), 1)]));
    go_to(&mut menu, Row::Press(Press::Culprit));
    menu.note = None;
    picture(&mut menu, "culprit");
    for (name, scene) in culprit::tests::cards(&menu) {
        std::fs::write(dir.join(format!("{name}.png")), suspect_gpu::overlay::suspect::scene::snapshot(&scene, 1.0)).unwrap();
    }
    go_to(&mut menu, Row::Bind(4));
    menu.confirm();
    picture(&mut menu, "new-key");
    let _ = std::fs::remove_dir_all(home);
}
