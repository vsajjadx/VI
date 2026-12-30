//! The values of the options only VIctory Suspect has (`suspect_settings_core::own`), while the title runs.
//!
//! One owner for the F10 menu, the ported features and the start: a feature reads [`get`] or registers with
//! [`on_change`]; the menu calls [`set`]. Its lock is its own and is never held while anything else runs, so a
//! caller may hold any other lock. (The picture mode is read from the settings file, not inside an edit of it.)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use suspect_settings_core::own::{OWN, OwnDef, PICTURE_MODE, SECTION, find};
use suspect_settings_core::presets;
use suspect_settings_core::registry::When;
use suspect_settings_core::toml::UnifiedDoc;

use super::unified_config::{self, UnifiedValue};
use crate::speakers;

type Listener = fn(&'static OwnDef, &'static str);

#[derive(Default)]
struct Values {
    words: BTreeMap<&'static str, &'static str>,
    /// Set by a variable for this start: shown, not changed and not saved.
    locked: Vec<&'static str>,
}

static VALUES: Mutex<Option<Values>> = Mutex::new(None);
static LISTENERS: Mutex<Vec<(&'static str, Listener)>> = Mutex::new(Vec::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn read(doc: &UnifiedDoc, var: impl Fn(&str) -> Option<String>) -> Values {
    let mut values = Values::default();
    for def in OWN {
        let given = def.env.and_then(&var);
        let forced = given.as_deref().and_then(|text| {
            // One only the variable's own reader knows: the option stays at its default, which leaves the variable alone.
            def.word(text).or_else(|| reader_takes(def, text).then_some(def.default))
        });
        if forced.is_some() {
            values.locked.push(def.key);
        }
        values.words.insert(def.key, forced.unwrap_or_else(|| def.read(doc)));
    }
    values
}

/// Whether what reads the option's variable takes `text`, which is none of the option's words.
fn reader_takes(def: &OwnDef, text: &str) -> bool {
    def.takes_number(text)
        || (def.key == "vram_zones" && suspect_gpu::vramzones::Lines::parse(text).is_some())
        || (def.key == speakers::KEY && speakers::Asked::parse(text).is_some())
}

/// Takes the options from the settings file, before any thread reads them. Gives back the variables that the
/// parts of the engine that decide once, at their start, read: only options that are not at their default.
pub fn start(doc: &UnifiedDoc) -> Vec<(&'static str, &'static str)> {
    // What another option of the file set (low memory's sizes) is not the player's word on this one.
    let given = |name: &str| (!super::extra::is_set_by_menu(name)).then(|| std::env::var(name).ok()).flatten();
    let mut values = read(doc, given);
    if let Ok(mode) = std::env::var("VI_HUD_START") {
        let level = match mode.as_str() { "full" => "advanced", "mini" => "compact", _ => "off" };
        values.words.insert("monitor", level);
        values.words.insert("menu_key", "F1");
        values.words.insert("monitor_key", "F10");
        values.words.insert("compare_key", "off");
    }
    // VI launch choices seed the live controller and monitor rows without locking them.
    for key in ["left_stick_curve", "right_stick_curve", "left_stick_sensitivity", "right_stick_sensitivity",
                "monitor_corner", "monitor_scale", "monitor_opacity"] {
        if let Ok(choice) = std::env::var(format!("VI_OPTION_{}", key.to_ascii_uppercase()))
            && let Some(word) = def_of(key).word(&choice) {
            values.words.insert(key, word);
        }
    }
    let vars = OWN
        .iter()
        .filter(|def| def.when != When::Live && !values.locked.contains(&def.key))
        .filter_map(|def| Some((def.env?, *values.words.get(def.key)?, def.default)))
        .filter(|(_, word, default)| word != default)
        .map(|(var, word, _)| (var, word))
        .collect();
    *lock(&VALUES) = Some(values);
    vars
}

fn word_of(def: &'static OwnDef) -> &'static str {
    if def.key == PICTURE_MODE
        && let Some(mode) = picture_mode_now()
    {
        return mode;
    }
    lock(&VALUES).as_ref().and_then(|values| values.words.get(def.key).copied()).unwrap_or(def.default)
}

/// The picture mode as the settings file has it now: a change of any option of its set, here or in the engine's
/// settings, ends it. `None` without a file.
fn picture_mode_now() -> Option<&'static str> {
    static KNOWN: Mutex<Option<(PathBuf, u64, &'static str)>> = Mutex::new(None);
    let path = unified_config::active_path()?;
    let edits = unified_config::edits();
    if let Some((of, at, mode)) = &*lock(&KNOWN)
        && *at == edits
        && *of == path
    {
        return Some(*mode);
    }
    let mode = presets::picture_mode_in(&unified_config::canonical_snapshot(&path).ok()?);
    *lock(&KNOWN) = Some((path, edits, mode));
    Some(mode)
}

fn def_of(key: &str) -> &'static OwnDef {
    find(key).unwrap_or_else(|| panic!("no option {key} in [suspect]"))
}

/// The option's word now, its default before [`start`].
pub fn get(key: &str) -> &'static str {
    word_of(def_of(key))
}

/// The number behind the option's word.
pub fn number(key: &str) -> f64 {
    let def = def_of(key);
    def.number(word_of(def)).unwrap_or_default()
}

pub fn on(key: &str) -> bool {
    get(key) == "on"
}

/// Whether a variable set the option for this start.
pub fn locked(key: &str) -> bool {
    let def = def_of(key);
    lock(&VALUES).as_ref().is_some_and(|values| values.locked.contains(&def.key))
}

/// Calls `listener` at once with the option's word, and again each time a live option changes.
pub fn on_change(key: &str, listener: Listener) {
    let def = def_of(key);
    lock(&LISTENERS).push((def.key, listener));
    listener(def, word_of(def));
}

/// Changes the option and saves it. `false` when the option does not take `text` or a variable locks it.
/// A `When::Restart` option is saved, and its listeners hear of it at the next start.
pub fn set(key: &str, text: &str) -> bool {
    set_saved(key, text).unwrap_or(true)
}

/// [`set`], with an error where the option is in force and the settings file does not take it.
pub fn set_saved(key: &str, text: &str) -> std::io::Result<bool> {
    let def = def_of(key);
    let Some(word) = def.word(text) else { return Ok(false) };
    {
        let mut guard = lock(&VALUES);
        let values = guard.get_or_insert_with(Values::default);
        if values.locked.contains(&def.key) {
            return Ok(false);
        }
        // A picture mode picked again writes its set again: options of it may have changed since.
        if values.words.insert(def.key, word) == Some(word) && def.key != PICTURE_MODE {
            return Ok(true);
        }
    }
    if def.when == When::Live {
        tell(def, word);
    }
    save(def, word)?;
    Ok(true)
}

fn tell(def: &'static OwnDef, word: &'static str) {
    let listeners: Vec<Listener> = lock(&LISTENERS).iter().filter(|(of, _)| *of == def.key).map(|&(_, f)| f).collect();
    for listener in listeners {
        listener(def, word);
    }
}

/// Has what follows a live option go by `text`, to try it, or by the option's own word again (`None`). The option keeps
/// that word: a tried one is neither held nor saved. `false` where the option does not take it.
pub fn try_word(key: &str, text: Option<&str>) -> bool {
    let def = def_of(key);
    if def.when != When::Live || locked(key) {
        return false;
    }
    let Some(word) = text.map_or_else(|| Some(word_of(def)), |text| def.word(text)) else { return false };
    tell(def, word);
    true
}

fn save(def: &'static OwnDef, word: &'static str) -> std::io::Result<()> {
    let Some(path) = unified_config::active_path() else { return Ok(()) };
    if def.key == PICTURE_MODE {
        return save_picture_mode(&path, word);
    }
    let to = (word != def.default).then(|| UnifiedValue::Str(word.to_owned()));
    let governs = !presets::governed(def.key, word).is_empty();
    unified_config::update_async(&path, move |doc| {
        match to {
            Some(value) => doc.set(SECTION, def.key, value),
            None => doc.remove(SECTION, def.key),
        }
        // The fields a preset or a picture mode left would win over the option, as the launcher has it.
        if governs {
            let mut canonical = doc.canonical_doc();
            presets::clear_governed(&mut canonical, def.key, word);
            *doc = unified_config::UnifiedDocument::from_file_text(&canonical.to_toml());
        }
    })
    .inspect_err(|e| tracing::warn!("settings: [suspect] {} not saved ({e})", def.key))?;
    if governs {
        super::store::saved_options_changed();
    }
    Ok(())
}

/// Picking a picture mode writes its whole set, as the launcher does (`presets::apply_picture_mode`).
fn save_picture_mode(path: &Path, word: &'static str) -> std::io::Result<()> {
    let saved = unified_config::update_async_returning(path, |doc| {
        let mut canonical = doc.canonical_doc();
        presets::apply_picture_mode(&mut canonical, word);
        *doc = unified_config::UnifiedDocument::from_file_text(&canonical.to_toml());
        canonical
    });
    match saved {
        Ok(doc) => {
            take_set(lock(&VALUES).get_or_insert_with(Values::default), &doc, word);
            println!("settings       menu: picture_mode at the next start -> {word}");
            super::store::saved_options_changed();
            Ok(())
        }
        Err(e) => {
            tracing::warn!("settings: picture mode {word} not saved ({e})");
            Err(e)
        }
    }
}

/// The options of this section a picture mode wrote, as `doc` has them now. All of them wait for the next start, so no
/// listener has to hear of it.
fn take_set(values: &mut Values, doc: &UnifiedDoc, mode: &str) {
    let set = presets::picture_mode(mode).map_or(&[][..], |mode| mode.sets);
    for def in set.iter().filter(|(section, ..)| *section == SECTION).filter_map(|&(_, key, _)| find(key)) {
        if !values.locked.contains(&def.key) {
            values.words.insert(def.key, def.read(doc));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_wins_and_locks_and_a_wrong_one_is_ignored() {
        let doc = UnifiedDoc::parse("[suspect]\ncrowd_density = \"50%\"\ntraffic_density = \"25%\"\n");
        let values = read(&doc, |name| match name {
            "SUSPECT_CROWD_DENSITY" => Some("75%".to_owned()),
            "SUSPECT_TRAFFIC_DENSITY" => Some("many".to_owned()),
            _ => None,
        });
        assert_eq!(values.words["crowd_density"], "75%");
        assert_eq!(values.words["traffic_density"], "25%");
        assert_eq!(values.locked, ["crowd_density"]);
        // The style of DLSS 5 by the number that its variable had before there was an option.
        let doc = UnifiedDoc::parse("[suspect]\nneural_rendering_style = \"standard\"\n");
        for (text, style, locked) in [(Some("1"), "natural", true), (Some("c"), "cinematic", true), (Some("warm"), "standard", false), (None, "standard", false)] {
            let values = read(&doc, |name| text.filter(|_| name == "SUSPECT_DLSS_NR_MODEL").map(str::to_owned));
            assert_eq!((values.words["neural_rendering_style"], !values.locked.is_empty()), (style, locked), "{text:?}");
        }
    }

    #[test]
    fn a_value_only_the_variables_reader_knows_wins_over_the_file_too() {
        let doc = UnifiedDoc::parse(
            "[suspect]\nframe_warp_reach = \"3.0\"\nvram_zones = \"early\"\nanisotropy = \"16x\"\nkept_textures_mb = \"512\"\n",
        );
        for (key, var, text) in [
            ("frame_warp_reach", "SUSPECT_FRAME_WARP_MAX_DEG", "2.2"),
            ("vram_zones", "SUSPECT_VRAM_ZONES", "75,85,90,95"),
            ("anisotropy", "SUSPECT_ANISOTROPY", "12"),
            ("anisotropy", "SUSPECT_ANISOTROPY", "8"),
            ("kept_textures_mb", "SUSPECT_KEPT_MIPS_MB", "300"),
        ] {
            let def = find(key).unwrap();
            assert_ne!(def.read(&doc), def.default, "{key}");
            let values = read(&doc, |name| (name == var).then(|| text.to_owned()));
            assert_eq!((values.words[key], &values.locked[..]), (def.default, &[key][..]), "{var}={text}");
        }
        for (key, var, text) in [
            ("frame_warp_reach", "SUSPECT_FRAME_WARP_MAX_DEG", "50"),
            ("vram_zones", "SUSPECT_VRAM_ZONES", "95,85"),
            ("anisotropy", "SUSPECT_ANISOTROPY", "64"),
        ] {
            let values = read(&doc, |name| (name == var).then(|| text.to_owned()));
            assert_eq!(values.words[key], find(key).unwrap().read(&doc), "{var}={text}, which nothing takes");
            assert!(values.locked.is_empty());
        }
    }

    #[test]
    fn a_picture_mode_can_be_picked_again_and_its_options_set_back() {
        // The options and the settings file are the process's: give this one of its own.
        const CHILD: &str = "SUSPECT_TEST_OWN_MODE";
        const NAME: &str = "settings::own::tests::a_picture_mode_can_be_picked_again_and_its_options_set_back";
        let Some(dir) = std::env::var_os(CHILD).map(PathBuf::from) else {
            let dir = std::env::temp_dir().join(format!("suspect-own-mode-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("a scratch folder");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env(CHILD, &dir)
                .output()
                .unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        };
        let path = dir.join("suspect.toml");
        std::fs::write(&path, "[suspect]\nray_tracing = \"off\"\n").expect("written");
        unified_config::set_active_path(Some(path.clone()));
        let saved = || {
            unified_config::flush_unified_writes_sync().expect("flushed");
            UnifiedDoc::parse(&std::fs::read_to_string(&path).unwrap())
        };
        // The place where Neural Rendering works: nothing is said of it unless the player chose the other one.
        assert_eq!(start(&UnifiedDoc::parse("[suspect]\nneural_rendering_place = \"picture\"\n")), [("SUSPECT_DLSS_NR_PLACE", "picture")]);
        assert_eq!(start(&UnifiedDoc::parse("[suspect]\nneural_rendering_place = \"light\"\n")), []);
        assert!(start(&saved()).contains(&("SUSPECT_RT_PRESET", "off")));
        assert_eq!((get(PICTURE_MODE), get("ray_tracing")), ("custom", "off"));

        assert!(set(PICTURE_MODE, "series-s"));
        assert_eq!(get(PICTURE_MODE), "series-s");
        assert_eq!(saved().get("graphics", "upscaler").and_then(|v| v.scalar_text()).as_deref(), Some("off"));
        // The upscaler turned on again, by the engine's own settings.
        unified_config::update_atomic(&path, |doc| unified_config::set_game_setting(doc, "upscaler", "dlss")).unwrap();
        assert_eq!(get(PICTURE_MODE), "custom");
        assert!(set(PICTURE_MODE, "series-s"));
        assert_eq!(get(PICTURE_MODE), "series-s");
        assert_eq!(saved().get("graphics", "upscaler").and_then(|v| v.scalar_text()).as_deref(), Some("off"));

        assert!(set(PICTURE_MODE, "ps5-pro"));
        assert_eq!((get(PICTURE_MODE), get("ray_tracing")), ("ps5-pro", "full"));
        assert_eq!(find("ray_tracing").unwrap().read(&saved()), "full");
        let field = |key: &str| saved().get("raw_block", key).is_some();
        assert!(field("bvh_quality") && field("rt_lod_light_shadows"));
        assert!(set("ray_tracing", "off"));
        assert_eq!((get(PICTURE_MODE), get("ray_tracing")), ("custom", "off"));
        assert_eq!(find("ray_tracing").unwrap().read(&saved()), "off");
        assert!(!field("bvh_quality") && !field("rt_lod_light_shadows"), "they would win over the option");
        assert!(field("global_illumination_quality"), "it governs nothing else");

        assert!(matches!(set_saved("fps_mode", "banana"), Ok(false)));
        unified_config::refuse_writes(&path);
        assert!(set_saved("fps_mode", "on").is_err(), "the file is another engine's");
        assert_eq!(get("fps_mode"), "on", "in force all the same");
        assert!(set("fps_mode", "max"));
    }

    #[test]
    fn a_picture_mode_saved_from_the_menu_reaches_the_file_whole() {
        let dir = std::env::temp_dir().join(format!("suspect-own-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let path = dir.join("suspect.toml");
        std::fs::write(&path, "[display]\nvsync = true\n\n[graphics]\nupscaler = \"dlss\"\nfg_multiplier = \"2x\"\n").expect("written");
        save_picture_mode(&path, "native-1440p").expect("saved");
        unified_config::flush_unified_writes_sync().expect("flushed");
        let doc = UnifiedDoc::parse(&std::fs::read_to_string(&path).unwrap_or_default());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(find(PICTURE_MODE).unwrap().read(&doc), "native-1440p");
        let text = |section: &str, key: &str| doc.get(section, key).and_then(|value| value.scalar_text());
        assert_eq!(text("graphics", "scaling_mode").as_deref(), Some("1/1"));
        assert_eq!(text("graphics", "upscaler").as_deref(), Some("off"));
        assert_eq!(text("display", "resolution").as_deref(), Some("2560x1440"));
        assert_eq!(text("display", "vsync").as_deref(), Some("true"));
    }

    #[test]
    fn every_option_has_a_value_without_a_file() {
        let values = read(&UnifiedDoc::new(), |_| None);
        assert_eq!(values.words.len(), OWN.len());
        assert!(OWN.iter().all(|def| values.words[def.key] == def.default));
        assert!(values.locked.is_empty());
    }
}
