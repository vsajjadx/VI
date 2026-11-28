//! Where the user's files live.
//!
//! Resolution order for each value: environment variable, then the config
//! file (`VI_CONFIG`, else `./vi.toml`), then the default.
//! See `vi.example.toml` at the repository root.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::policy::ensure_outside_repo;

/// A title's default cache directory, next to its executable.
pub const TITLE_CACHE_DIR: &str = "VI-Cache";

#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's dump of the title.
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data. Always outside the repository.
    pub cache_dir: PathBuf,
    /// What titles write and must keep (persistent local storage). Never
    /// inside the cache, which may be deleted at any time.
    pub data_dir: PathBuf,
    /// Other titles used to exercise platform-level code.
    pub test_titles: Vec<PathBuf>,
    /// The config file that was read, if any.
    pub source: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    #[serde(default)]
    paths: FilePaths,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePaths {
    game_dir: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    #[serde(default)]
    test_titles: Vec<PathBuf>,
}

impl Config {
    /// Loads configuration from the environment and the config file.
    pub fn load() -> Result<Self> {
        Self::load_with_title_dir(None)
    }

    /// Resolves the cache against the selected title rather than the configured
    /// game directory. Keep it absolute if the title later changes directory.
    pub fn load_for_title(title_dir: &Path) -> Result<Self> {
        let mut config = Self::load_with_title_dir(Some(title_dir))?;
        config.cache_dir = std::path::absolute(&config.cache_dir)
            .with_context(|| format!("resolving cache directory {}", config.cache_dir.display()))?;
        Ok(config)
    }

    fn load_with_title_dir(title_dir: Option<&Path>) -> Result<Self> {
        let explicit = explicit_config_path(|k| std::env::var_os(k));
        let path = explicit
            .clone()
            .unwrap_or_else(|| PathBuf::from("vi.toml"));
        let file = if path.is_file() {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            Some((path, text))
        } else if let Some(p) = explicit {
            anyhow::bail!(
                "VI_CONFIG points at {}, which does not exist",
                p.display()
            );
        } else {
            None
        };
        let (source, parsed) = match file {
            Some((path, text)) => {
                let parsed: FileConfig =
                    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
                (Some(path), parsed)
            }
            None => (None, FileConfig::default()),
        };
        Self::resolve(parsed.paths, source, title_dir, |k| std::env::var_os(k))
    }

    fn resolve(
        file: FilePaths,
        source: Option<PathBuf>,
        title_dir: Option<&Path>,
        env: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Result<Self> {
        let env_path = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let test_titles = match env("VI_TEST_TITLES") {
            Some(v) if !v.is_empty() => std::env::split_paths(&v)
                .filter(|p| !p.as_os_str().is_empty())
                .collect(),
            _ => file.test_titles,
        };
        let game_dir = env_path("VI_GAME_DIR").or(file.game_dir);
        let cache_dir = env_path("VI_CACHE_DIR")
            .or(file.cache_dir.filter(|path| !path.as_os_str().is_empty()))
            .or_else(|| title_dir.or(game_dir.as_deref()).map(|dir| dir.join(TITLE_CACHE_DIR)))
            .map_or_else(|| default_dir("cache"), Ok)?;
        let data_dir = env_path("VI_DATA_DIR")
            .or(file.data_dir)
            .map_or_else(|| default_dir("data"), Ok)?;
        Ok(Config {
            game_dir,
            cache_dir,
            data_dir,
            test_titles,
            source,
        })
    }

    /// The game directory, or a helpful error if it is not configured.
    pub fn require_game_dir(&self) -> Result<&Path> {
        self.game_dir.as_deref().context(
            "no game directory configured: set VI_GAME_DIR or [paths].game_dir in \
             vi.toml (see vi.example.toml)",
        )
    }

    /// Returns `<cache>/<sub>`, creating it, after checking the asset policy.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub)
    }

    /// Returns `<data>/<sub>`, creating it, after checking the asset policy.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub)
    }
}

/// The config file explicitly named by the environment, if any. An empty
/// `VI_CONFIG` means unset, like the other path variables.
fn explicit_config_path(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    env("VI_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn subdir(root: &Path, sub: &str) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// The folder for everything of ours (settings, logs, caches, saves,
/// downloads) when `VI_HOME` names one: for a full C: drive, e.g.
/// `setx VI_HOME D:\VI`. Else `%LOCALAPPDATA%\VI`.
pub fn home_override() -> Option<PathBuf> {
    std::env::var_os("VI_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `%LOCALAPPDATA%/VI/<name>` (elsewhere the XDG or home cache), or
/// `VI_HOME/<name>`.
fn default_dir(name: &str) -> Result<PathBuf> {
    if let Some(home) = home_override() {
        return Ok(home.join(name));
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .context("cannot determine a user directory; set VI_CACHE_DIR and VI_DATA_DIR")?;
    Ok(base.join("VI").join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn environment_overrides_file() {
        let file = FilePaths {
            game_dir: Some("from-file".into()),
            cache_dir: Some("cache-from-file".into()),
            ..Default::default()
        };
        let env = |k: &str| match k {
            "VI_GAME_DIR" => Some(OsString::from("from-env")),
            "VI_CACHE_DIR" => Some(OsString::from("cache-from-env")),
            _ => None,
        };
        let cfg = Config::resolve(file, None, Some(Path::new("selected-title")), env).unwrap();
        assert_eq!(cfg.game_dir.unwrap(), PathBuf::from("from-env"));
        assert_eq!(cfg.cache_dir, PathBuf::from("cache-from-env"));
    }

    #[test]
    fn empty_env_values_are_ignored() {
        let file = FilePaths {
            game_dir: Some("from-file".into()),
            ..Default::default()
        };
        let env = |k: &str| (k == "VI_GAME_DIR").then(OsString::new);
        let cfg = Config::resolve(file, None, None, env).unwrap();
        assert_eq!(cfg.game_dir.unwrap(), PathBuf::from("from-file"));
    }

    #[test]
    fn configured_title_keeps_default_cache_beside_it() {
        let title = PathBuf::from("configured-title");
        let file = FilePaths {
            game_dir: Some(title.clone()),
            ..Default::default()
        };
        let cfg = Config::resolve(file, None, None, |_| None).unwrap();
        assert_eq!(cfg.cache_dir, title.join("VI-Cache"));
    }

    #[test]
    fn selected_title_prefers_explicit_cache_then_its_own_directory() {
        let selected = Path::new("selected-title");
        for (explicit, expected) in [
            (Some("cache-from-file".into()), PathBuf::from("cache-from-file")),
            (Some(PathBuf::new()), selected.join("VI-Cache")),
        ] {
            let file = FilePaths {
                game_dir: Some("configured-title".into()),
                cache_dir: explicit,
                ..Default::default()
            };
            let env = |k: &str| (k == "VI_CACHE_DIR").then(OsString::new);
            let cfg = Config::resolve(file, None, Some(selected), env).unwrap();
            assert_eq!(cfg.cache_dir, expected);
        }
    }

    #[test]
    fn empty_test_titles_env_is_ignored() {
        let file = FilePaths {
            test_titles: vec!["from-file".into()],
            ..Default::default()
        };
        let env = |k: &str| (k == "VI_TEST_TITLES").then(OsString::new);
        let cfg = Config::resolve(file, None, None, env).unwrap();
        assert_eq!(cfg.test_titles, vec![PathBuf::from("from-file")]);
    }

    #[test]
    fn test_titles_env_splits_paths() {
        let value = std::env::join_paths(["first", "second"]).unwrap();
        let file = FilePaths::default();
        let env = |k: &str| (k == "VI_TEST_TITLES").then(|| value.clone());
        let cfg = Config::resolve(file, None, None, env).unwrap();
        assert_eq!(
            cfg.test_titles,
            vec![PathBuf::from("first"), PathBuf::from("second")]
        );
    }

    #[test]
    fn empty_config_env_is_ignored() {
        let empty = |k: &str| (k == "VI_CONFIG").then(OsString::new);
        assert_eq!(explicit_config_path(empty), None);
        let set = |k: &str| (k == "VI_CONFIG").then(|| OsString::from("custom.toml"));
        assert_eq!(
            explicit_config_path(set),
            Some(PathBuf::from("custom.toml"))
        );
    }

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../vi.example.toml");
        let parsed: FileConfig = toml::from_str(text).unwrap();
        assert!(parsed.paths.game_dir.is_some());
    }

    #[test]
    fn cache_inside_repo_is_refused() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("cache");
        let cfg = Config {
            cache_dir: inside,
            ..Default::default()
        };
        assert!(cfg.cache_subdir("x").is_err());
    }

    #[test]
    fn data_inside_repo_is_refused() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        let cfg = Config {
            data_dir: inside,
            ..Default::default()
        };
        assert!(cfg.data_subdir("x").is_err());
    }
}
