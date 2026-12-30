//! The `[suspect]` options of the F9 monitor, handed to it at the start and at each change, and its key.

use std::sync::atomic::{AtomicU8, Ordering};

use suspect_core::i18n::own::{known, text};
use suspect_gpu::overlay::perf as key;
use suspect_gpu::overlay::suspect::{self, perf};

use super::own;
use crate::modules::gameinput::mouse::rebind;

const GROUPS: [(&str, u32); 6] = [
    ("monitor_gpu", perf::SHOW_GPU),
    ("monitor_cpu", perf::SHOW_CPU),
    ("monitor_memory", perf::SHOW_MEMORY),
    ("monitor_sensors", perf::SHOW_SENSORS),
    ("monitor_graph", perf::SHOW_GRAPH),
    ("monitor_modes", perf::SHOW_MODES),
];

/// Before the title runs, once the options are read.
pub(super) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        own::on_change("monitor_corner", |def, word| suspect::ask_monitor_corner(def.number(word).unwrap_or(0.0) as u32));
        own::on_change("monitor_opacity", |def, word| suspect::ask_monitor_opacity(percent(def.number(word))));
        own::on_change("monitor_scale", |def, word| suspect::ask_monitor_scale(percent(def.number(word))));
        for (option, _) in GROUPS {
            own::on_change(option, |def, word| {
                if let Some((_, group)) = GROUPS.iter().find(|(option, _)| *option == def.key) {
                    perf::ask_show(*group, word == "on");
                }
            });
        }
        for option in ["menu_key", "monitor_key"] {
            own::on_change(option, |_, _| key::ask_key(keys().1));
        }
        perf::on_modes(modes_in_words);
        suspect::on_monitor_key(pressed);
        own::on_change("monitor", |_, word| perf::ask(perf::Mode::parse(word)));
    });
}

fn percent(share: Option<f64>) -> u32 {
    (share.unwrap_or(1.0) * 100.0).round() as u32
}

/// A press goes to the next size, which is kept. One a variable fixed for this start changes all the same and is not.
fn pressed() {
    let mode = perf::toggle();
    own::set("monitor", mode.word());
}

/// The virtual keys of the menu and of the monitor.
pub fn keys() -> (u8, u8) {
    two_keys(own::number("menu_key") as u8, own::number("monitor_key") as u8)
}

/// The menu's wins: with both on one key the monitor gets its usual one back, or F10 where the menu has that.
fn two_keys(menu: u8, monitor: u8) -> (u8, u8) {
    const F9: u8 = 0x78;
    const F10: u8 = 0x79;
    if monitor != menu {
        (menu, monitor)
    } else {
        (menu, if menu == F9 { F10 } else { F9 })
    }
}

/// The key that swaps the two sides of a comparison, as a virtual key; 0 for none.
static COMPARE: AtomicU8 = AtomicU8::new(0);

pub fn compare_key() -> u8 {
    COMPARE.load(Ordering::Relaxed)
}

/// Follows the option of that key and the two that go before it.
pub(super) fn follow_compare_key() {
    for option in ["compare_key", "menu_key", "monitor_key"] {
        own::on_change(option, |_, _| settle_compare_key());
    }
}

/// None while one of the player's actions has it, which it may since before there was this option: the key is the
/// game's then. The actions change in the menu, which asks again.
pub(super) fn settle_compare_key() {
    let key = third_key(own::number("compare_key") as u8, keys());
    let is_bound = key != 0 && rebind::binds().iter().any(|action| rebind::keys_of(action).contains(&key));
    COMPARE.store(if is_bound { 0 } else { key }, Ordering::Relaxed);
}

/// None where the menu or the monitor has the same: a file of before this option may give them any of its keys.
fn third_key(compare: u8, (menu, monitor): (u8, u8)) -> u8 {
    if [menu, monitor].contains(&compare) { 0 } else { compare }
}

/// The title's own options in force that say most about a run, in the player's words. The layer's technologies
/// (upscaler, frame generation, Reflex and the rest) are said from what runs (`suspect_gpu::running`), not from these.
fn modes_in_words() -> Vec<String> {
    let choice = |word| known("menu.choice", word);
    let textures = ["full", "1 level down", "2 levels down"][suspect_gpu::cardmem::texture_drop().min(2) as usize];
    let mut said = vec![
        format!("{}: {}", text("perf.mode_rt"), choice(own::get("ray_tracing"))),
        format!("{}: {}", text("perf.mode_textures"), choice(textures)),
    ];
    said.extend(crate::speakers::status::words().map(|channels| format!("{}: {channels}", text("perf.mode_sound"))));
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_and_the_monitor_never_share_a_key() {
        assert_eq!(two_keys(0x79, 0x78), (0x79, 0x78));
        assert_eq!(two_keys(0x70, 0x2D), (0x70, 0x2D));
        assert_eq!(two_keys(0x70, 0x70), (0x70, 0x78));
        assert_eq!(two_keys(0x78, 0x78), (0x78, 0x79));
        assert_eq!((third_key(0x72, (0x79, 0x78)), third_key(0, (0x79, 0x78))), (0x72, 0));
        assert_eq!((third_key(0x72, (0x72, 0x78)), third_key(0x72, (0x79, 0x72))), (0, 0), "theirs go first");
    }

    /// Every option of the monitor reaches it, at the start and when it changes; F9 goes on from the one shown and the
    /// size is kept.
    #[test]
    fn the_options_reach_the_monitor_and_its_size_is_kept() {
        const CHILD: &str = "SUSPECT_TEST_MONITOR_OPTIONS";
        const NAME: &str = "settings::monitor::tests::the_options_reach_the_monitor_and_its_size_is_kept";
        let Some(dir) = std::env::var_os(CHILD).map(std::path::PathBuf::from) else {
            let dir = std::env::temp_dir().join(format!("suspect-monitor-options-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("a scratch folder");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env(CHILD, &dir)
                .output()
                .unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && stdout.contains("1 passed"), "{stdout}{}", String::from_utf8_lossy(&output.stderr));
            return;
        };
        use super::super::unified_config;
        use suspect_settings_core::toml::UnifiedDoc;
        let path = dir.join("suspect.toml");
        std::fs::write(&path, "[suspect]\nmonitor = \"compact\"\nmonitor_key = \"Insert\"\nmonitor_gpu = \"off\"\n").unwrap();
        unified_config::set_active_path(Some(path.clone()));
        let saved = || {
            unified_config::flush_unified_writes_sync().expect("flushed");
            let doc = UnifiedDoc::parse(&std::fs::read_to_string(&path).unwrap());
            suspect_settings_core::own::find("monitor").unwrap().read(&doc)
        };
        own::start(&UnifiedDoc::parse(&std::fs::read_to_string(&path).unwrap()));
        assert_eq!(perf::mode(), perf::Mode::Hidden);
        start();
        assert_eq!((perf::mode(), key::key_code()), (perf::Mode::Compact, 0x2D));
        assert_eq!(perf::shown(), perf::SHOW_ALL & !perf::SHOW_GPU);
        for (option, group) in GROUPS {
            assert!(own::set(option, "off"));
            assert_eq!(perf::shown() & group, 0, "{option}");
        }
        assert_eq!(perf::shown(), 0);

        key::key(true);
        assert_eq!((perf::mode(), own::get("monitor"), saved()), (perf::Mode::Advanced, "advanced", "advanced"));
        key::key(false);
        assert!(own::set("monitor", "developer"), "chosen in the menu");
        std::thread::sleep(std::time::Duration::from_millis(40));
        key::key(true);
        assert_eq!((perf::mode(), saved()), (perf::Mode::Hidden, "off"), "on from the one shown");

        assert!(own::set("menu_key", "Insert"));
        assert_eq!((keys(), key::key_code()), ((0x2D, 0x78), 0x78), "the menu's wins");

        follow_compare_key();
        assert_eq!(compare_key(), 0x72, "the usual one");
        assert!(own::set("menu_key", "F3"));
        assert_eq!(compare_key(), 0, "the menu's");
        assert!(own::set("compare_key", "Home"));
        assert_eq!(compare_key(), 0x24);
        assert!(own::set("monitor_key", "Home") && compare_key() == 0);
        assert!(own::set("monitor_key", "F9") && own::set("compare_key", "off") && compare_key() == 0);
    }

    #[test]
    fn the_modes_are_said_in_words() {
        let said = modes_in_words();
        assert_eq!(said.len(), 2);
        assert!(said.iter().all(|mode| !mode.contains("perf.") && !mode.contains("full")), "{said:?}");
    }
}
