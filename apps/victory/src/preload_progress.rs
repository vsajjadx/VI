//! Launcher progress messages. A zero total means the amount of work is unknown.

use std::sync::OnceLock;

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VICTORY_PRELOAD_PROGRESS").is_some_and(|value| value == "1"))
}

pub(crate) fn emit(stage: &str, done: usize, total: usize) {
    if enabled() {
        println!("VICTORY_PRELOAD_PROGRESS|{stage}|{done}|{total}");
    }
}
