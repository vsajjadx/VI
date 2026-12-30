//! Copies of the settings beside `suspect.toml`, with its own sections and keys: the last settings that held a stretch
//! of play (`suspect.stable.toml`) and the player's own profiles (`profiles\personal-N.toml`); and starting a run from
//! the first.
//!
//! Nothing here puts a value in force: the menu prepares what differs and the player applies it.

use std::path::{Path, PathBuf};

use suspect_settings_core::toml::UnifiedDoc;

use super::unified_config::write_atomic_bytes;

/// The player's own profiles.
pub(super) const SLOTS: usize = 3;
const FROM: &str = "SUSPECT_SETTINGS_FROM";
/// What the settings file held before the stable ones took its place.
const BEFORE: &str = "suspect.before.toml";

pub(super) fn stable_path(settings: &Path) -> PathBuf {
    settings.with_file_name("suspect.stable.toml")
}

pub(super) fn slot_path(settings: &Path, slot: usize) -> PathBuf {
    settings.with_file_name("profiles").join(format!("personal-{}.toml", slot + 1))
}

/// The copy at `path`; `None` where there is none or it says nothing.
pub(super) fn read(path: &Path) -> Option<UnifiedDoc> {
    let doc = UnifiedDoc::parse(&std::fs::read_to_string(path).ok()?);
    (!doc.to_toml().trim().is_empty()).then_some(doc)
}

/// Keeps `doc` at `path`, whose date stays while it says the same.
pub(super) fn write(path: &Path, doc: &UnifiedDoc) -> std::io::Result<()> {
    let text = doc.to_toml();
    if std::fs::read_to_string(path).is_ok_and(|before| before == text) {
        return Ok(());
    }
    write_atomic_bytes(path, text.as_bytes())
}

/// `SUSPECT_SETTINGS_FROM=stable`: this start takes the last stable settings in place of the file's, which stay beside
/// them (`suspect.before.toml`). The way back where the game does not start with a change and the menu is out of
/// reach. Before the settings are read, by the process that owns the file.
pub fn start_from(settings: &Path) {
    if !std::env::var(FROM).is_ok_and(|v| v.trim().eq_ignore_ascii_case("stable")) {
        return;
    }
    match restore(settings) {
        Ok(()) => println!("settings       the last stable settings taken ({FROM}); the former ones are in {BEFORE}"),
        Err(e) => tracing::warn!("settings: no stable settings to start from ({e}), the file is left as it is"),
    }
}

fn restore(settings: &Path) -> std::io::Result<()> {
    let stable = read(&stable_path(settings)).ok_or(std::io::ErrorKind::NotFound)?.to_toml();
    match std::fs::read_to_string(settings) {
        Ok(now) if now == stable => return Ok(()),
        Ok(now) => write_atomic_bytes(&settings.with_file_name(BEFORE), now.as_bytes())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    write_atomic_bytes(settings, stable.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stable_settings_take_the_files_place_and_the_former_ones_stay() {
        let dir = std::env::temp_dir().join(format!("suspect-copies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("suspect.toml");
        let now = "[graphics]\nupscaler = \"fsr\"\n";
        std::fs::write(&settings, now).unwrap();
        assert!(restore(&settings).is_err(), "there are none");
        std::fs::write(stable_path(&settings), "\n").unwrap();
        assert!(restore(&settings).is_err(), "an empty one is none");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), now);

        write(&stable_path(&settings), &UnifiedDoc::parse("[graphics]\nupscaler = \"dlss\"\n\n[mine]\nkey = 7\n")).unwrap();
        restore(&settings).unwrap();
        let back = read(&settings).unwrap();
        assert_eq!(back.get("graphics", "upscaler").and_then(|v| v.scalar_text()).as_deref(), Some("dlss"));
        assert_eq!(back.get("mine", "key").and_then(|v| v.scalar_text()).as_deref(), Some("7"), "whole, unknown sections too");
        assert_eq!(std::fs::read_to_string(dir.join(BEFORE)).unwrap(), now);
        restore(&settings).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(BEFORE)).unwrap(), now, "the same again changes nothing");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
