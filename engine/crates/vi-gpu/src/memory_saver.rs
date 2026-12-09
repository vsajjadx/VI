//! Controls how quickly idle CPU-side graphics allocations are returned.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;

#[derive(Clone, Copy)]
struct RamPolicy {
    saver: bool,
    warn: bool,
}

impl RamPolicy {
    fn from_installed_kib(kib: u64) -> Self {
        const LIMIT: u64 = 32 * 1024 * 1024;
        Self {
            saver: (1..=LIMIT).contains(&kib),
            warn: (1..LIMIT).contains(&kib),
        }
    }
}

fn installed_policy() -> RamPolicy {
    static POLICY: OnceLock<RamPolicy> = OnceLock::new();
    *POLICY.get_or_init(|| {
        let mut kib = 0;
        // SAFETY: the API writes one u64 to our local variable.
        let ok = unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) };
        RamPolicy::from_installed_kib(if ok != 0 { kib } else { 0 })
    })
}

pub fn automatic() -> bool {
    installed_policy().saver
}

pub fn warn_low_ram() -> bool {
    installed_policy().warn
}

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set(choice: Option<bool>) {
    ENABLED.store(choice.unwrap_or_else(automatic), Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_saver_uses_installed_ram_through_32_gib() {
        for (gib, saver, warn) in [(0, false, false), (16, true, true), (24, true, true),
            (32, true, false), (48, false, false), (64, false, false)] {
            let policy = RamPolicy::from_installed_kib(gib * 1024 * 1024);
            assert_eq!((policy.saver, policy.warn), (saver, warn), "{gib} GiB");
        }
        let below = RamPolicy::from_installed_kib(32 * 1024 * 1024 - 1);
        let above = RamPolicy::from_installed_kib(32 * 1024 * 1024 + 1);
        assert!(below.saver && below.warn);
        assert!(!above.saver && !above.warn);
    }
}
