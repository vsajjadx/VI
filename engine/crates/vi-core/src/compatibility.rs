//! Compatibility with settings, caches and callers from earlier releases.
//! These identifiers are persisted contracts. They are intentionally retained
//! here while current code and product interfaces use Vi names.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const LEGACY_ROOT_MARKER: &str = ".larp-root";
pub const LEGACY_FRAME_GENERATOR: &str = "skodar";
pub const VIRTUAL_GAMEPAD_PREFIX: &[u8; 4] = b"larp";

const LEGACY_PREFIXES: &[&str] = &[
    "LARP_VI_",
    "LARP_",
    "DARNER_",
    "VICTORY_",
    "GIMZZY_",
    "CNF_",
];

fn current_name(name: &str, prefix: &str) -> Option<String> {
    #[cfg(windows)]
    let normalized = name.to_ascii_uppercase();
    #[cfg(windows)]
    let name = normalized.as_str();
    if name == "LARP_SKODAR_PATH" {
        return (prefix == "LARP_").then(|| "VI_FG_PATH".to_owned());
    }
    if prefix == "LARP_" && name.starts_with("LARP_VI_") {
        return None;
    }
    name.strip_prefix(prefix).map(|suffix| format!("VI_{suffix}"))
}

/// Imports legacy environment input before any worker thread exists.
/// Explicit VI values, including empty values, retain priority.
///
/// # Safety
/// Call only at the start of main, before logging, library initialization,
/// or anything that may create a thread or inspect the process environment.
pub unsafe fn initialize_environment() {
    let inherited: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for prefix in LEGACY_PREFIXES {
        for (old, value) in &inherited {
            let Some(name) = old.to_str().and_then(|name| current_name(name, prefix)) else {
                continue;
            };
            if std::env::var_os(&name).is_none() {
                // SAFETY: the caller guarantees single-threaded initialization.
                unsafe { std::env::set_var(name, value) };
            }
        }
    }
    if std::env::var("VI_FRAME_GENERATOR")
        .is_ok_and(|value| value.eq_ignore_ascii_case(LEGACY_FRAME_GENERATOR))
    {
        // SAFETY: the caller guarantees single-threaded initialization.
        unsafe { std::env::set_var("VI_FRAME_GENERATOR", "streamline") };
    }
}

/// A new installation uses Vi. Existing default data remains discoverable.
pub fn default_data_dir(base: &Path, name: &str) -> PathBuf {
    let current = base.join("Vi").join(name);
    let legacy = base.join("larp").join(name);
    if !current.exists() && legacy.exists() {
        legacy
    } else {
        current
    }
}

/// Old crate filters still address the renamed tracing modules.
pub fn log_filter(filter: &str) -> String {
    filter.replace("larp_", "vi_").replace("larp=", "vi=")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_names_map_to_one_canonical_interface() {
        assert_eq!(current_name("LARP_VI_PRESTART", "LARP_VI_").as_deref(), Some("VI_PRESTART"));
        assert_eq!(current_name("LARP_VI_PRESTART", "LARP_"), None);
        assert_eq!(current_name("LARP_CACHE_DIR", "LARP_").as_deref(), Some("VI_CACHE_DIR"));
        assert_eq!(current_name("LARP_SKODAR_PATH", "LARP_").as_deref(), Some("VI_FG_PATH"));
        assert_eq!(current_name("DARNER_HDR", "DARNER_").as_deref(), Some("VI_HDR"));
        #[cfg(windows)]
        assert_eq!(current_name("larp_cache_dir", "LARP_").as_deref(), Some("VI_CACHE_DIR"));
        assert_eq!(log_filter("larp_loader=trace,larp=debug,info"), "vi_loader=trace,vi=debug,info");
    }
}
