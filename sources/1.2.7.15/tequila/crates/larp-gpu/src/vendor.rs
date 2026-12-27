// NR adapter policy adapted from VODKA v0.7.7, GPL-3.0-or-later. Wine/Proton
// view-age and RTAS copy barrier policy adapted from VODKA v0.8.0 #2424,
// GPL-3.0-or-later.
use std::sync::OnceLock;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Card {
    Legacy,
    Blackwell,
}

// Keep in sync with neuralRenderingGpu in launcher/src/render.ts. Workstation
// numbers overlap across architectures, so require the full family branding.
fn workstation_card(model: &[&str]) -> Option<Card> {
    match model {
        ["PRO", "6000", "BLACKWELL", "WORKSTATION", "EDITION"]
        | [
            "PRO",
            "6000",
            "BLACKWELL",
            "MAX-Q",
            "WORKSTATION",
            "EDITION",
        ]
        | ["PRO", "4000", "BLACKWELL", "SFF", "EDITION"] => return Some(Card::Blackwell),
        _ => {}
    }
    let model = match model {
        [base @ .., "LAPTOP" | "MOBILE", "GPU"] | [base @ .., "LAPTOP" | "MOBILE"] => base,
        _ => model,
    };
    match model {
        [
            "A400" | "A500" | "A1000" | "A2000" | "A3000" | "A4000" | "A4500" | "A5000" | "A5500"
            | "A6000",
        ]
        | ["A1000", "6GB"]
        | ["A2000", "8GB" | "12GB"]
        | ["A3000", "12GB"] => Some(Card::Legacy),
        [
            "2000" | "3000" | "3500" | "4000" | "5000" | "6000",
            "ADA",
            tail @ ..,
        ]
        | ["4000", "SFF", "ADA", tail @ ..]
            if matches!(tail, [] | ["GENERATION"]) =>
        {
            Some(Card::Legacy)
        }
        [
            "PRO",
            "500" | "1000" | "2000" | "3000" | "4000" | "4500" | "5000" | "6000",
            "BLACKWELL",
            tail @ ..,
        ] if matches!(tail, [] | ["GENERATION"]) => Some(Card::Blackwell),
        _ => None,
    }
}

pub(super) fn card(vendor: u32, wine: bool, name: &str) -> Option<Card> {
    if vendor != 0x10de || wine {
        return None;
    }
    let name = name.to_ascii_uppercase();
    let mut parts = name.trim_end_matches('\0').split_ascii_whitespace();
    let mut workstation = parts.clone();
    let first = workstation.next()?;
    if first == "RTX" || (first == "NVIDIA" && workstation.next() == Some("RTX")) {
        return workstation_card(&workstation.collect::<Vec<_>>());
    }
    if !parts.any(|word| word == "GEFORCE") || parts.next() != Some("RTX") {
        return None;
    }
    let model = parts.next()?;
    let digits = model
        .strip_suffix("TI")
        .or_else(|| model.strip_suffix('D'))
        .unwrap_or(model);
    match digits.as_bytes() {
        [b'2'..=b'4', b'0', b'1'..=b'9', b'0'..=b'9'] => Some(Card::Legacy),
        [b'5', b'0', b'1'..=b'9', b'0'..=b'9'] => Some(Card::Blackwell),
        _ => None,
    }
}

// TODO(post-merge): #2424's consumers are outside this file's owner: the
// texture registry's view-age hold (`texevents.rs`: a slot waits until every
// submission older than its host view finished, so vkd3d-proton never reads
// a view made after the submission: NVIDIA Xid 31/109 on Linux) and the RTAS
// copy barrier around acceleration-structure copies (`rt.rs`
// `structure_copies`). Wire them to `view_age_mode()` / `rtas_copy_barrier()`
// (from `crate::vendor` once lib.rs declares it) and register
// LARP_VIEW_AGE / LARP_RTAS_COPY_BARRIER in manifest RUNTIME_ONLY.

/// How title slots made of a registry texture treat its host view's age.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewAge {
    Unwatched,
    /// Explicitly disabling LARP_VIEW_AGE counts young views without holding slots.
    Counted,
    /// Prepare views ahead of time and hold slots until older submissions finish.
    Held,
}

/// A recording-time switch: `Some` for a recognized word, `None` (the
/// platform default) for unset, empty or unknown.
#[allow(dead_code)]
fn recording_switch(name: &str, value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => Some(false),
        "1" | "on" | "true" | "yes" => Some(true),
        "" => None,
        word => {
            tracing::warn!(name, value = word, "unknown switch word, using the platform default");
            None
        }
    }
}

#[allow(dead_code)]
fn view_age_mode_of(value: Option<&str>, wine: bool) -> ViewAge {
    match recording_switch("LARP_VIEW_AGE", value) {
        Some(false) => ViewAge::Counted,
        Some(true) => ViewAge::Held,
        None if wine => ViewAge::Held,
        None => ViewAge::Unwatched,
    }
}

/// `LARP_VIEW_AGE`: held under Wine/Proton by default, unwatched on Windows.
/// Recording neither starts a Wine probe nor caches a pre-device fallback.
#[allow(dead_code)]
pub(crate) fn view_age_mode() -> ViewAge {
    static MODE: OnceLock<ViewAge> = OnceLock::new();
    if let Some(mode) = MODE.get() {
        return *mode;
    }
    let Some(wine) = crate::host::cached_wine() else { return ViewAge::Unwatched };
    *MODE.get_or_init(|| view_age_mode_of(std::env::var("LARP_VIEW_AGE").ok().as_deref(), wine))
}

#[allow(dead_code)]
fn rtas_copy_barrier_for(wine: bool, value: Option<&str>) -> bool {
    recording_switch("LARP_RTAS_COPY_BARRIER", value).unwrap_or(wine)
}

/// `LARP_RTAS_COPY_BARRIER`: on under Wine/Proton by default.
#[allow(dead_code)]
pub(crate) fn rtas_copy_barrier() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    let Some(wine) = crate::host::cached_wine() else { return false };
    *ENABLED.get_or_init(|| rtas_copy_barrier_for(wine, std::env::var("LARP_RTAS_COPY_BARRIER").ok().as_deref()))
}

#[cfg(test)]
mod tests {
    use super::{ViewAge, rtas_copy_barrier_for, view_age_mode_of};

    #[test]
    fn recording_switches_default_to_wine_and_accept_overrides_on_both_platforms() {
        for wine in [false, true] {
            for value in [None, Some(""), Some("unknown")] {
                assert_eq!(rtas_copy_barrier_for(wine, value), wine);
                assert_eq!(view_age_mode_of(value, wine), if wine { ViewAge::Held } else { ViewAge::Unwatched });
            }
            for off in ["0", "off", "false", "no", " OFF ", "0 "] {
                assert!(!rtas_copy_barrier_for(wine, Some(off)));
                assert_eq!(view_age_mode_of(Some(off), wine), ViewAge::Counted);
            }
            for on in ["1", "on", "true", "yes", " Yes ", " on"] {
                assert!(rtas_copy_barrier_for(wine, Some(on)));
                assert_eq!(view_age_mode_of(Some(on), wine), ViewAge::Held);
            }
        }
    }
}
