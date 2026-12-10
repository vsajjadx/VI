//! Public VI process settings for the native compatibility runtime.

use std::ffi::{OsStr, OsString};

fn engine_key(key: &OsStr) -> Option<String> {
    let name = key.to_str()?;
    let suffix = name.strip_prefix("VI_")?;
    (!suffix.is_empty()).then(|| format!("LARP_{suffix}"))
}

// This runs before logging, argument dispatch or any worker initialization.
pub(crate) fn apply_vi_environment() {
    let aliases: Vec<(String, OsString)> = std::env::vars_os()
        .filter_map(|(key, value)| engine_key(&key).map(|name| (name, value)))
        .collect();
    for (name, value) in aliases {
        // SAFETY: this is program startup, before creating other threads.
        unsafe { std::env::set_var(name, value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwards_public_vi_keys_to_the_engine() {
        assert_eq!(engine_key(OsStr::new("VI_DATA_DIR")).as_deref(), Some("LARP_DATA_DIR"));
        assert_eq!(engine_key(OsStr::new("VI_START_ACK")).as_deref(), Some("LARP_START_ACK"));
        assert_eq!(engine_key(OsStr::new("LARP_START_ACK")), None);
        assert_eq!(engine_key(OsStr::new("VI_")), None);
    }
}
