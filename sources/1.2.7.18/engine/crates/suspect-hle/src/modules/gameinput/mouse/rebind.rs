//! One key at a time for the menu's controls page: what each action is bound to now, and a new key for it, kept
//! where the rest of the controls are (`mutate_and_save`). Binding a key by hand makes the profile Custom.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::LazyLock;

use super::{
    CONTROLS, ControlMeta, HIDDEN_BINDS, Profile, SINGLE_KEY_CONTROLS, apply_profile_to, lookup_order, mutate_and_save, normalize_rebind_vk,
    parse_vk, store, upsert_ini_key, vk_matches,
};

/// The actions a key can be given to, in the menu's order.
pub(crate) fn binds() -> &'static [&'static str] {
    static BINDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| CONTROLS.iter().chain(HIDDEN_BINDS).map(|meta| meta.key).collect());
    &BINDS
}

fn meta_of(key: &str) -> Option<&'static ControlMeta> {
    CONTROLS.iter().chain(HIDDEN_BINDS).find(|meta| meta.key == key)
}

/// The key of an action without one in the file (`build_bindings`).
fn default_vk(key: &str) -> Option<u8> {
    Some(match key {
        "move_up" => b'W',
        "move_down" => b'S',
        "move_left" => b'A',
        "move_right" => b'D',
        "sprint" => 0x10,
        "jump" | "handbrake" => 0x20,
        "reload" => b'R',
        "enter_vehicle" => b'F',
        "interact" => b'E',
        "weapon_wheel" => 0x09,
        "cover" => b'Q',
        "crouch" => 0x11,
        "look_behind" => b'C',
        "focus" => 0x14,
        "menu" => 0x1B,
        "view" => b'V',
        "dpad_up" => 0x26,
        "dpad_down" => 0x28,
        "dpad_left" => 0x25,
        "dpad_right" => 0x27,
        "shoot_key" => b'X',
        "aim_key" => b'Z',
        "partial_trigger" => b'N',
        "right_stick_mouse" => 0x12,
        "confirm" => 0x0D,
        "cancel" => 0x08,
        "pause" => b'P',
        "map" => b'M',
        _ => return None,
    })
}

/// The action whose key an action without one uses.
fn follows(key: &str) -> Option<&'static str> {
    match key {
        "vehicle_throttle" => Some("move_up"),
        "vehicle_brake" => Some("move_down"),
        _ => None,
    }
}

fn keys_in(entries: &HashMap<String, String>, key: &str) -> Vec<u8> {
    let Some(meta) = meta_of(key) else { return Vec::new() };
    for text in lookup_order(meta).iter().filter_map(|name| entries.get(*name)) {
        let text = text.trim();
        if text.eq_ignore_ascii_case("none") || text.eq_ignore_ascii_case("unbound") {
            return Vec::new();
        }
        let mut keys: Vec<u8> = text.split(',').filter_map(|part| parse_vk(part.trim())).collect();
        if SINGLE_KEY_CONTROLS.contains(&meta.key) {
            keys.truncate(1);
        }
        if !keys.is_empty() {
            return keys;
        }
    }
    match follows(meta.key) {
        Some(other) => keys_in(entries, other),
        None => default_vk(meta.key).into_iter().collect(),
    }
}

/// The keys `key` is bound to now.
pub(crate) fn keys_of(key: &str) -> Vec<u8> {
    keys_in(&store().lock().unwrap_or_else(|e| e.into_inner()).entries, key)
}

/// The keys `key` has in the default layout.
pub(crate) fn default_keys(key: &str) -> Vec<u8> {
    keys_in(&HashMap::new(), key)
}

/// The name a key is written with.
pub(crate) fn name(vk: u8) -> String {
    super::vk_name(vk)
}

/// The other actions `vk` is bound to.
pub(crate) fn also_on(key: &str, vk: u8) -> Vec<&'static str> {
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let uses = |other: &str| keys_in(&guard.entries, other).iter().any(|&bound| vk_matches(bound, vk) || vk_matches(vk, bound));
    binds().iter().copied().filter(|&other| other != key && follows(other) != Some(key) && uses(other)).collect()
}

/// Gives `key` the one key `vk`, or none, and saves it. The file it is saved in.
pub(crate) fn bind(key: &'static str, vk: Option<u8>) -> Result<PathBuf, String> {
    let meta = meta_of(key).ok_or_else(|| format!("no action {key}"))?;
    let to = vk.map_or_else(|| "none".to_owned(), |vk| name(normalize_rebind_vk(vk)));
    mutate_and_save(|s| {
        s.ephemeral_profile = None;
        if s.profile != Profile::Custom {
            apply_profile_to(&mut s.raw_text, &mut s.entries, Profile::Custom);
            s.profile = Profile::Custom;
        }
        for alias in meta.aliases {
            s.entries.remove(*alias);
        }
        s.entries.insert(meta.key.to_owned(), to.clone());
        s.raw_text = upsert_ini_key(&s.raw_text, meta.key, meta.aliases, &to);
    })
}

#[cfg(test)]
mod tests {
    use super::super::{build_bindings, parse_unified_controls_doc};
    use super::*;

    fn entries(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|&(key, value)| (key.to_owned(), value.to_owned())).collect()
    }

    #[test]
    fn the_defaults_are_the_ones_the_input_is_built_with() {
        let explicit = binds()
            .iter()
            .filter(|key| !default_keys(key).is_empty())
            .map(|&key| (key.to_owned(), default_keys(key).into_iter().map(name).collect::<Vec<_>>().join(", ")))
            .collect();
        assert_eq!(build_bindings(&explicit), build_bindings(&HashMap::new()));
        // And none of the others has one that is not shown.
        let without = binds().iter().filter(|key| default_keys(key).is_empty()).map(|&key| (key.to_owned(), "none".to_owned())).collect();
        assert_eq!(build_bindings(&without), build_bindings(&HashMap::new()));
    }

    #[test]
    fn every_key_name_is_read_back_as_the_same_key() {
        for vk in 1..=0xFE_u8 {
            assert_eq!(parse_vk(&name(vk)), Some(vk), "{}", name(vk));
        }
    }

    #[test]
    fn an_action_shows_the_keys_the_input_takes_for_it() {
        let set = entries(&[("a", "Enter, Shift"), ("sprint", "G"), ("move_up", "T, Y"), ("horn", "none"), ("reload", "nonsense")]);
        assert_eq!(keys_in(&set, "sprint"), [0x0D, 0x10], "an alias goes before its action's own name");
        assert_eq!(keys_in(&set, "move_up"), [b'T'], "one key only");
        assert_eq!(keys_in(&set, "vehicle_throttle"), [b'T'], "the pedal follows the walking key");
        assert!(keys_in(&set, "horn").is_empty());
        assert_eq!(keys_in(&set, "reload"), [b'R'], "a value without a key leaves the default");
    }

    #[test]
    fn a_bound_key_is_saved_makes_the_profile_custom_and_comes_back() {
        // The controls' store is the process's: give this one of its own.
        const CHILD: &str = "SUSPECT_TEST_REBIND";
        const NAME: &str = "modules::gameinput::mouse::rebind::tests::a_bound_key_is_saved_makes_the_profile_custom_and_comes_back";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env(CHILD, "1")
                .env("SUSPECT_CONTROLS", "mnk")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        use crate::settings::unified_config::{UnifiedDocument, set_active_path};
        let dir = std::env::temp_dir().join(format!("suspect-rebind-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("suspect.toml");
        std::fs::write(&path, "[controls]\npreset = \"vodka\"\nbindings_rev = 2\n").unwrap();
        set_active_path(Some(path.clone()));
        assert_eq!(super::super::profile(), Profile::Vodka);
        assert_eq!(keys_of("jump"), [b'E']);
        assert_eq!(also_on("horn", b'E'), ["jump", "flight_yaw_right"]);

        assert_eq!(bind("jump", Some(0xA0)).as_deref(), Ok(path.as_path()), "the left Shift is taken as Shift");
        assert_eq!(keys_of("jump"), [0x10]);
        assert_eq!(super::super::profile(), Profile::Custom);
        assert_eq!(keys_of("enter_vehicle"), [b'F'], "the rest of the layout stays");
        bind("horn", None).unwrap();
        assert!(keys_of("horn").is_empty());

        let (_, saved) = parse_unified_controls_doc(&UnifiedDocument::load_file(&path).unwrap());
        assert_eq!(saved.get("jump").map(String::as_str), Some("Shift"));
        assert_eq!(saved.get("horn").map(String::as_str), Some("none"));
        assert_eq!(saved.get("enter_vehicle").map(String::as_str), Some("F"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
