//! Where the user's files live: each from its environment variable, else
//! the default.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::policy::ensure_outside_repo;

#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's dump of the title (`SUSPECT_GAME_DIR`).
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data (`SUSPECT_CACHE_DIR`). Always outside the
    /// repository.
    pub cache_dir: PathBuf,
    /// What titles write and must keep, persistent local storage
    /// (`SUSPECT_DATA_DIR`). Never inside the cache, which may be deleted at
    /// any time.
    pub data_dir: PathBuf,
}

impl Config {
    /// Loads configuration from the environment.
    pub fn load() -> Result<Self> {
        let env_path = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let cache_dir = env_path("SUSPECT_CACHE_DIR").map_or_else(|| default_dir("cache"), Ok)?;
        let data_dir = env_path("SUSPECT_DATA_DIR").map_or_else(|| default_dir("data"), Ok)?;
        Ok(Config { game_dir: env_path("SUSPECT_GAME_DIR"), cache_dir, data_dir })
    }

    /// Returns `<cache>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub)
    }

    /// Returns `<data>/<sub>`, creating it, after checking that it is outside the source tree.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub)
    }
}

fn subdir(root: &Path, sub: &str) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// What asked for a pipelines folder other than `<cache>/pipelines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelinesFrom {
    /// `SUSPECT_PIPELINE_CACHE_DIR`.
    Env,
    /// `pipeline_cache_dir` in the title's settings file.
    Settings,
}

/// The pipelines folder asked for and what asked: the environment's
/// (`SUSPECT_PIPELINE_CACHE_DIR`) before the settings file's
/// (`pipeline_cache_dir`). An empty value, or `default` in the file, asks
/// for none: `<cache>/pipelines` is then the folder.
pub fn pipelines_override(env: Option<&OsStr>, setting: Option<&str>) -> Option<(PathBuf, PipelinesFrom)> {
    // Surrounding spaces and quotes go, as cmd keeps them (`set X="D:\a b"`);
    // a value that is no Unicode is taken as it is.
    let env = env.map(|v| v.to_str().map_or(v, |s| OsStr::new(unquoted(s))));
    if let Some(dir) = env.filter(|v| !v.is_empty()) {
        return Some((PathBuf::from(dir), PipelinesFrom::Env));
    }
    let dir = setting
        .map(unquoted)
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("default"))?;
    Some((PathBuf::from(dir), PipelinesFrom::Settings))
}

fn unquoted(value: &str) -> &str {
    value.trim().trim_matches('"').trim()
}

/// Returns `dir` as an absolute path, creating it, after checking that it is
/// outside the source tree: a cache folder kept elsewhere than under the
/// cache's root.
pub fn cache_dir_at(dir: &Path) -> Result<PathBuf> {
    let dir = std::path::absolute(dir).with_context(|| format!("resolving {}", dir.display()))?;
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// `<name>` beside the running executable when that folder already exists
/// (a portable install keeps `data` and `cache` there), else
/// `<name>` in Suspect's folder ([`home`]).
fn default_dir(name: &str) -> Result<PathBuf> {
    let exe = std::env::current_exe().ok();
    if let Some(dir) = exe.as_deref().and_then(Path::parent).and_then(|dir| portable_dir(dir, name)) {
        return Ok(dir);
    }
    Ok(home(|key| std::env::var_os(key))?.join(name))
}

/// The variables that name Suspect's folder, the launcher's too: the first one set wins, the second is its name up
/// to 2.4.0.
const HOME_VARS: [&str; 2] = ["SUSPECT_HOME", "VICTORY_SUSPECT_HOME"];
/// Its names in `%LOCALAPPDATA%`: today's, and the one up to 2.4.0.
const HOME_NAMES: [&str; 2] = ["Suspect", "VIctorySuspect"];

/// Every folder of Suspect's own that a file of the player's may be in, today's first: the one a variable names,
/// alone, or `%LOCALAPPDATA%\Suspect` and `%LOCALAPPDATA%\VIctorySuspect` (elsewhere in the XDG or home cache),
/// there or not.
pub fn homes(var: impl Fn(&str) -> Option<OsString>) -> Result<Vec<PathBuf>> {
    // An empty base would put user data in the current working directory.
    let var = |key| var(key).filter(|value| !value.is_empty());
    if let Some((name, dir)) = HOME_VARS.iter().find_map(|name| Some((name, PathBuf::from(var(name)?)))) {
        anyhow::ensure!(dir.is_absolute(), "{name} must be an absolute folder");
        return Ok(vec![dir]);
    }
    let base = var("LOCALAPPDATA")
        .or_else(|| var("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .context("cannot determine a user directory; set SUSPECT_CACHE_DIR and SUSPECT_DATA_DIR")?;
    Ok(HOME_NAMES.map(|name| base.join(name)).to_vec())
}

/// The one of [`homes`] that Suspect writes in. The launcher alone gives the earlier folder its new name; a program
/// started without it uses the one there is, and with both there the one the launcher would (its `home/place.rs`):
/// the earlier one while it has the player's data and the other was never taken by a launcher.
pub fn home(var: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let mut homes = homes(var)?;
    if let [new, old] = &homes[..] {
        // A link to a drive that is not there is there too, and so is a folder Windows tells nothing of: nothing is
        // made elsewhere in its place.
        let there = |dir: &Path| !matches!(dir.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        let has_data = |dir: &Path| ["versions", "data", "native"].iter().any(|part| dir.join(part).is_dir());
        let taken = new.join("launcher").join("home.lock").is_file() && has_data(new);
        if there(old) && !taken && (!there(new) || has_data(old) || !old.is_dir()) {
            return Ok(homes.swap_remove(1));
        }
    }
    Ok(homes.swap_remove(0))
}

/// `<dir>/<name>` when it is an existing folder outside the source tree.
/// A build run from the repository never picks up a folder inside it.
fn portable_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidate = dir.join(name);
    (candidate.is_dir() && ensure_outside_repo(&candidate).is_ok()).then_some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(v: &str) -> Option<&OsStr> {
        Some(OsStr::new(v))
    }

    #[test]
    fn neither_asks_for_no_pipelines_folder() {
        assert_eq!(pipelines_override(None, None), None);
    }

    #[test]
    fn the_environment_names_the_pipelines_folder() {
        assert_eq!(
            pipelines_override(env(r"D:\pso"), None),
            Some((PathBuf::from(r"D:\pso"), PipelinesFrom::Env))
        );
    }

    #[test]
    fn the_settings_file_names_the_pipelines_folder() {
        assert_eq!(
            pipelines_override(None, Some(r"E:\suspect\pipelines")),
            Some((PathBuf::from(r"E:\suspect\pipelines"), PipelinesFrom::Settings))
        );
    }

    #[test]
    fn the_environment_wins_over_the_settings_file() {
        assert_eq!(
            pipelines_override(env(r"D:\pso"), Some(r"E:\suspect\pipelines")),
            Some((PathBuf::from(r"D:\pso"), PipelinesFrom::Env))
        );
    }

    #[test]
    fn an_empty_environment_value_is_as_unset() {
        assert_eq!(pipelines_override(env(""), None), None);
        assert_eq!(
            pipelines_override(env(""), Some(r"E:\suspect\pipelines")),
            Some((PathBuf::from(r"E:\suspect\pipelines"), PipelinesFrom::Settings))
        );
    }

    #[test]
    fn default_or_nothing_in_the_settings_file_is_as_unset() {
        for nothing in ["", "   ", "default", "Default", " default ", "\"\""] {
            assert_eq!(pipelines_override(None, Some(nothing)), None, "{nothing:?}");
        }
        assert_eq!(
            pipelines_override(env(r"D:\pso"), Some("default")),
            Some((PathBuf::from(r"D:\pso"), PipelinesFrom::Env))
        );
    }

    #[test]
    fn the_settings_file_value_is_trimmed_and_unquoted() {
        assert_eq!(
            pipelines_override(None, Some("  \"E:\\my cache\\pipelines\" ")),
            Some((PathBuf::from(r"E:\my cache\pipelines"), PipelinesFrom::Settings))
        );
    }

    /// cmd keeps the quotes of `set SUSPECT_PIPELINE_CACHE_DIR="D:\my pso"` and
    /// the space before `&&`; the variable is read as the file's value is.
    #[test]
    fn the_environment_value_is_trimmed_and_unquoted() {
        for value in ["\"D:\\my pso\"", "D:\\my pso ", " \"D:\\my pso\" "] {
            assert_eq!(
                pipelines_override(env(value), None),
                Some((PathBuf::from(r"D:\my pso"), PipelinesFrom::Env)),
                "{value:?}"
            );
        }
        // Quotes alone are as unset.
        assert_eq!(pipelines_override(env("\"\""), None), None);
    }

    /// A folder of this test's own under the system's temporary folder.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("suspect-core-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_cache_folder_elsewhere_is_created_and_absolute() {
        let root = scratch("made");
        let made = cache_dir_at(&root.join("a").join("pipelines")).expect("a folder under the temporary folder");
        assert!(made.is_absolute());
        assert!(made.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cache_folder_that_cannot_be_made_is_refused() {
        let root = scratch("refused");
        std::fs::create_dir_all(&root).expect("the scratch folder");
        let file = root.join("a-file");
        std::fs::write(&file, b"").expect("the scratch file");
        assert!(cache_dir_at(&file.join("pipelines")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cache_folder_inside_the_source_tree_is_refused() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("pipelines-never-made");
        assert!(cache_dir_at(&inside).is_err());
        assert!(!inside.exists());
    }

    fn default_cache(vars: &[(&str, &str)]) -> Option<PathBuf> {
        let var = |k: &str| vars.iter().find(|(name, _)| *name == k).map(|(_, v)| OsString::from(v));
        Some(home(var).ok()?.join("cache"))
    }

    #[test]
    fn the_default_directory_is_the_first_base_that_is_set() {
        let all = [("HOME", "/home/u"), ("XDG_CACHE_HOME", "/xdg"), ("LOCALAPPDATA", "/local")];
        let home = Path::new("/home/u").join(".cache").join("Suspect").join("cache");
        assert_eq!(default_cache(&all), Some(Path::new("/local").join("Suspect").join("cache")));
        assert_eq!(default_cache(&all[..2]), Some(Path::new("/xdg").join("Suspect").join("cache")));
        assert_eq!(default_cache(&all[..1]), Some(home));
        assert_eq!(default_cache(&[]), None);
    }

    #[test]
    fn an_empty_base_is_read_as_unset() {
        // Kept, it would make the directory relative to wherever the program was started.
        let home = Path::new("/home/u").join(".cache").join("Suspect").join("cache");
        assert_eq!(default_cache(&[("LOCALAPPDATA", ""), ("XDG_CACHE_HOME", ""), ("HOME", "/home/u")]), Some(home));
        assert_eq!(default_cache(&[("XDG_CACHE_HOME", "")]), None);
        assert_eq!(default_cache(&[("HOME", "")]), None);
    }

    #[test]
    fn a_variable_names_the_folder_alone_and_todays_wins() {
        let at = |name: &str| std::env::temp_dir().join(name);
        let (new, old) = (at("new-home"), at("old-home"));
        let (n, o) = (new.to_str().expect("a path"), old.to_str().expect("a path"));
        let homes_of = |vars: &[(&str, &str)]| homes(|k| vars.iter().find(|(name, _)| *name == k).map(|(_, v)| OsString::from(v)));
        assert_eq!(homes_of(&[("LOCALAPPDATA", "/local"), ("VICTORY_SUSPECT_HOME", o), ("SUSPECT_HOME", n)]).unwrap(), [new.clone()]);
        assert_eq!(homes_of(&[("LOCALAPPDATA", "/local"), ("VICTORY_SUSPECT_HOME", o), ("SUSPECT_HOME", "")]).unwrap(), [old]);
        assert_eq!(homes_of(&[("LOCALAPPDATA", "/local")]).unwrap(), ["Suspect", "VIctorySuspect"].map(|name| Path::new("/local").join(name)));
        assert!(homes_of(&[("LOCALAPPDATA", "/local"), ("SUSPECT_HOME", "relative")]).unwrap_err().to_string().starts_with("SUSPECT_HOME "));
    }

    #[test]
    fn the_players_data_is_found_under_either_name_and_nothing_is_made_or_moved() {
        let local = scratch("home");
        let (new, old) = (local.join("Suspect"), local.join("VIctorySuspect"));
        let used = || home(|k| (k == "LOCALAPPDATA").then(|| local.clone().into_os_string())).expect("a home");
        let make = |dir: PathBuf| std::fs::create_dir_all(dir).expect("the scratch folder");
        assert_eq!(used(), new, "none yet");
        assert!(!local.exists());
        make(old.join("data"));
        assert_eq!(used(), old, "the earlier one alone");
        make(new.clone());
        assert_eq!(used(), old, "an empty one of today's name does not hide the player's data");
        make(new.join("data"));
        assert_eq!(used(), old, "nor one that no launcher took");
        make(new.join("launcher"));
        std::fs::write(new.join("launcher").join("home.lock"), b"").expect("the scratch file");
        assert_eq!(used(), new, "a launcher took it");
        std::fs::remove_dir_all(old.join("data")).expect("the scratch folder");
        std::fs::remove_file(new.join("launcher").join("home.lock")).expect("the scratch file");
        assert_eq!(used(), new, "nothing was played in the earlier one");
        std::fs::remove_dir_all(&old).expect("the scratch folder");
        assert_eq!(used(), new, "today's alone");
        let _ = std::fs::remove_dir_all(&local);
    }

    #[test]
    fn an_earlier_folder_that_cannot_be_looked_at_is_not_taken_for_none() {
        // No path has a NUL: asking for it fails, and not because nothing is there.
        let base = PathBuf::from("unreadable\0");
        assert_ne!(base.symlink_metadata().unwrap_err().kind(), std::io::ErrorKind::NotFound);
        let used = home(|k| (k == "LOCALAPPDATA").then(|| base.clone().into_os_string())).expect("a home");
        assert_eq!(used, base.join("VIctorySuspect"));
    }

    #[test]
    fn a_folder_beside_the_executable_is_used_only_when_it_exists() {
        let install = scratch("portable");
        std::fs::create_dir_all(install.join("data")).expect("the scratch folder");
        std::fs::write(install.join("cache"), b"").expect("the scratch file");
        assert_eq!(portable_dir(&install, "data"), Some(install.join("data")));
        assert_eq!(portable_dir(&install, "cache"), None, "a file is no folder");
        assert_eq!(portable_dir(&install, "saves"), None, "a missing folder falls back to the default");
        let _ = std::fs::remove_dir_all(&install);
    }

    #[test]
    fn a_folder_inside_the_source_tree_is_never_the_portable_one() {
        // `crates` always exists in the workspace: it stands for a `data` folder next to a binary built in it.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        assert_eq!(portable_dir(&root, "crates"), None);
    }
}
