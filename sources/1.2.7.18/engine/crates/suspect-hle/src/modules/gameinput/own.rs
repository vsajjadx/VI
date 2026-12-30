//! The controller options only VIctory Suspect has (`[suspect]` in `suspect.toml`, `crate::settings::own`): what the
//! title gets when a pad's button is pressed ([`padmap`]), how each stick answers in play ([`sticks`]), each
//! DualSense trigger's strength ([`triggers`]) and the PC actions a pad has no button for ([`native`]). At their
//! defaults a reading passes through unchanged and nothing of the title is touched. Beside them, what the title's
//! minigames want of the mouse ([`minigame`]).

pub(super) mod minigame;
mod native;
mod padmap;
mod play;
mod sticks;
mod triggers;

pub(super) use native::take_wheel;
pub(super) use sticks::late;
pub(super) use triggers::strengths;

use super::{PadConnection, PadState};

/// Follows the options from the first time one is needed: by then `settings::own::start` has read them.
fn listen() {
    static LISTENING: std::sync::Once = std::sync::Once::new();
    LISTENING.call_once(|| {
        padmap::listen();
        sticks::listen();
        triggers::listen();
    });
}

/// A host pad's reading as the title gets it, after the menu and the pad's own chords have read it and before the
/// keyboard's presses are added. A script's pad is left as the script says.
pub(super) fn to_title(pad: PadState, connection: Option<PadConnection>) -> PadState {
    listen();
    if connection == Some(PadConnection::Synthetic) {
        return pad;
    }
    sticks::shaped(padmap::apply(pad), play::pad_gameplay)
}

/// Says which title image runs: the options that read or hook it act on build 1.0.2.1 only.
///
/// # Safety
/// `base` is the mapped title image with this hash and no title thread runs yet.
pub unsafe fn know_title(blake3_hex: &str, base: usize) {
    if play::know_title(blake3_hex, base) {
        // SAFETY: the caller's promise, for the build the hook was made for.
        unsafe { native::install(base) };
        return;
    }
    let idle: Vec<_> = asked_for_the_known_build(crate::settings::own::get).into_iter().filter(|name| *name == "native_actions").collect();
    if !idle.is_empty() {
        tracing::warn!(options = idle.join(", "), "controller options: for game version 1.0.2.1 only, without effect here");
    }
}

/// The options that act on build 1.0.2.1 only and are not at their default, by `word_of` each.
fn asked_for_the_known_build(word_of: impl Fn(&str) -> &'static str) -> Vec<&'static str> {
    let mut asked: Vec<_> = sticks::OPTIONS.into_iter().chain(["native_actions"]).collect();
    asked.retain(|key| suspect_settings_core::own::find(key).is_some_and(|def| word_of(key) != def.default));
    asked
}

#[cfg(test)]
mod tests {
    use super::super::{A, B, DOWN, Hub, LEFT_SHOULDER, NullHost, PADS, UP, VIEW, Value};
    use super::*;
    use crate::settings::own;

    const PUSHED: PadState = PadState {
        buttons: A | UP | VIEW,
        left_trigger: 0.0,
        right_trigger: 0.0,
        left_x: 1.0,
        left_y: 0.0,
        right_x: 0.0,
        right_y: -0.5,
    };

    #[test]
    fn options_that_do_nothing_on_another_build_are_named() {
        let default = |key: &str| suspect_settings_core::own::find(key).unwrap().default;
        assert!(asked_for_the_known_build(default).is_empty());
        let word = |key: &str| match key {
            "left_stick_sensitivity" => "50%",
            "native_actions" => "on",
            _ => default(key),
        };
        assert_eq!(asked_for_the_known_build(word), ["left_stick_sensitivity", "native_actions"]);
    }

    #[test]
    fn the_options_reach_the_readings_the_title_gets() {
        // The options and the play flag are the process's: give this one of its own.
        const CHILD: &str = "SUSPECT_TEST_OWN_PAD";
        const NAME: &str = "modules::gameinput::own::tests::the_options_reach_the_readings_the_title_gets";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env(CHILD, "1")
                .env("SUSPECT_CONTROLS", "pad")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let hub = Hub::new(Box::new(NullHost));
        let read = |connection, blocked| {
            let replaced =
                hub.state().disconnect_replaced(&hub.devices, [Some(connection), None, None, None]);
            hub.deliver(replaced);
            let pads: [_; PADS] = [Some(PUSHED), None, None, None];
            let events =
                hub.state().poll_with_controls(&hub.devices, pads, Vec::new(), blocked, false, false, true);
            hub.deliver(events);
            match &hub.state().slots[0].history.back().unwrap().value {
                Value::Pad(pad) => *pad,
                Value::Keys(_) => unreachable!(),
            }
        };
        let pad = PadConnection::XInput;
        assert_eq!(read(pad, false), PUSHED, "the defaults change nothing");
        play::set_playing(true);
        assert_eq!(read(pad, false), PUSHED, "in play either");

        assert!(own::set("pad_a", "B") && own::set("pad_up", "LB"));
        assert!(own::set("left_stick_sensitivity", "25%") && own::set("right_stick_curve", "quadratic"));
        let changed = read(pad, false);
        assert_eq!(changed, PadState { buttons: B | LEFT_SHOULDER | VIEW, left_x: changed.left_x, right_y: changed.right_y, ..PUSHED });
        assert!((changed.left_x - 0.43).abs() < 1e-5, "a quarter of the push past the title's dead zone: {}", changed.left_x);
        assert!(changed.right_y > -0.5 && changed.right_y < -0.24, "{}", changed.right_y);
        assert_eq!(late([0.0, -0.5]), [0.0, f64::from(changed.right_y)], "between polls as at the last one");
        // The title's menus select with the whole travel of the stick, and with the buttons as remapped.
        play::set_playing(false);
        assert_eq!(read(pad, false), PadState { buttons: changed.buttons, ..PUSHED });
        assert_eq!(late([0.0, -0.5]), [0.0, -0.5]);
        play::set_playing(true);
        // The F10 menu open takes all of it, a script's pad is the script's.
        assert_eq!(read(pad, true), PadState::default());
        assert_eq!(read(PadConnection::Synthetic, false), PUSHED);

        assert!(own::set("pad_a", "A") && own::set("pad_up", "Up"));
        assert!(own::set("left_stick_sensitivity", "100%") && own::set("right_stick_curve", "linear"));
        assert_eq!(read(pad, false), PUSHED, "back at the defaults");
        assert!(own::set("pad_up", "Down"));
        assert_eq!(read(pad, false).buttons, A | DOWN | VIEW);
    }
}
