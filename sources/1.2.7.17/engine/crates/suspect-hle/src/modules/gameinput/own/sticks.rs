//! Radial response for each physical stick during gameplay. Scaling the
//! magnitude preserves direction, including diagonals beyond the unit circle.
//! Menus and wheels need full travel for selection. Keyboard and mouse
//! emulation is merged after shaping.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use suspect_settings_core::own::OwnDef;

use super::super::PadState;

/// What the title leaves out of a stick's push, about: the right stick's as `mouse::smooth_mouse_stick` clears it. A
/// response works on what is past it, or the lowest sensitivity would leave a full push inside it.
const DEAD_ZONE: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Response {
    sensitivity: f32,
    quadratic: bool,
}

impl Response {
    /// The stick as it comes.
    const PLAIN: Self = Self { sensitivity: 1.0, quadratic: false };

    /// A stick at (`x`, `y`) through this response. Most pads reach past a
    /// distance of 1 on the diagonals: that distance is then the full push, so
    /// the plain curve and the quadratic one agree there too.
    fn shape(self, x: f32, y: f32) -> (f32, f32) {
        if self == Self::PLAIN {
            return (x, y);
        }
        let reach = x.hypot(y);
        if reach == 0.0 || !reach.is_finite() {
            return (x, y);
        }
        let pushed = reach.min(1.0);
        if pushed <= DEAD_ZONE {
            return (x, y);
        }
        let past = (pushed - DEAD_ZONE) / (1.0 - DEAD_ZONE);
        let eased = if self.quadratic { past * past } else { past };
        let scale = (DEAD_ZONE + (1.0 - DEAD_ZONE) * (eased * self.sensitivity).min(1.0)) / pushed;
        (x * scale, y * scale)
    }
}

/// One stick's settings as the menu leaves them.
struct Setting {
    percent: AtomicU32,
    quadratic: AtomicBool,
}

impl Setting {
    const fn new() -> Self {
        Self { percent: AtomicU32::new(100), quadratic: AtomicBool::new(false) }
    }

    fn set_sensitivity(&self, factor: f64) {
        self.percent.store((factor * 100.0).round() as u32, Relaxed);
    }

    fn response(&self) -> Response {
        Response {
            sensitivity: self.percent.load(Relaxed) as f32 / 100.0,
            quadratic: self.quadratic.load(Relaxed),
        }
    }
}

static LEFT: Setting = Setting::new();
static RIGHT: Setting = Setting::new();
/// Whether the last reading was shaped: what [`late`] goes by.
static SHAPING: AtomicBool = AtomicBool::new(false);

fn changed(def: &'static OwnDef, word: &'static str) {
    let Some(value) = def.number(word) else { return };
    match def.key {
        "left_stick_sensitivity" => LEFT.set_sensitivity(value),
        "right_stick_sensitivity" => RIGHT.set_sensitivity(value),
        "left_stick_curve" => LEFT.quadratic.store(value == 1.0, Relaxed),
        "right_stick_curve" => RIGHT.quadratic.store(value == 1.0, Relaxed),
        _ => {}
    }
}

/// The options of both sticks.
pub(super) const OPTIONS: [&str; 4] =
    ["left_stick_sensitivity", "left_stick_curve", "right_stick_sensitivity", "right_stick_curve"];

pub(super) fn listen() {
    for key in OPTIONS {
        crate::settings::own::on_change(key, changed);
    }
}

/// The pad with both sticks through their responses, while `gameplay` says the title is in play.
pub(super) fn shaped(pad: PadState, gameplay: impl FnOnce() -> bool) -> PadState {
    let (pad, shaping) = with(pad, LEFT.response(), RIGHT.response(), gameplay);
    SHAPING.store(shaping, Relaxed);
    pad
}

/// The right stick as Frame Warp reads it between two polls, through the same response as the last poll's: the
/// title turns the camera with that one.
pub(in super::super) fn late([x, y]: [f64; 2]) -> [f64; 2] {
    let right = RIGHT.response();
    if right == Response::PLAIN || !SHAPING.load(Relaxed) {
        return [x, y];
    }
    let (x, y) = right.shape(x as f32, y as f32);
    [f64::from(x), f64::from(y)]
}

fn with(
    mut pad: PadState,
    left: Response,
    right: Response,
    gameplay: impl FnOnce() -> bool,
) -> (PadState, bool) {
    if (left, right) == (Response::PLAIN, Response::PLAIN) || !gameplay() {
        return (pad, false);
    }
    (pad.left_x, pad.left_y) = left.shape(pad.left_x, pad.left_y);
    (pad.right_x, pad.right_y) = right.shape(pad.right_x, pad.right_y);
    (pad, true)
}

#[cfg(test)]
mod tests {
    use suspect_settings_core::own::find;
    use suspect_settings_core::registry::{Choice, Kind};

    use super::*;

    const QUADRATIC: Response = Response { quadratic: true, ..Response::PLAIN };

    fn strong(sensitivity: f32) -> Response {
        Response { sensitivity, ..Response::PLAIN }
    }

    /// A push of which the title takes `part` (0 to 1), and back.
    fn push(part: f32) -> f32 {
        DEAD_ZONE + (1.0 - DEAD_ZONE) * part
    }

    fn part(push: f32) -> f32 {
        (push - DEAD_ZONE) / (1.0 - DEAD_ZONE)
    }

    fn near(a: (f32, f32), b: (f32, f32)) {
        assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5, "{a:?} {b:?}");
    }

    fn offered(key: &str) -> &'static [Choice] {
        match find(key).unwrap().kind {
            Kind::Enum(choices) => choices,
            _ => panic!("{key} is no list"),
        }
    }

    #[test]
    fn the_defaults_pass_every_reading_through_unchanged() {
        assert_eq!(Setting::new().response(), Response::PLAIN);
        for (x, y) in [(0.0, 0.0), (0.013, -0.2), (1.0, 1.0), (-0.7071, 0.7072), (f32::NAN, 0.1)] {
            let (a, b) = Response::PLAIN.shape(x, y);
            assert_eq!((a.to_bits(), b.to_bits()), (x.to_bits(), y.to_bits()));
        }
    }

    #[test]
    fn the_quadratic_curve_eases_small_moves_and_keeps_the_full_push() {
        near(QUADRATIC.shape(push(0.5), 0.0), (push(0.25), 0.0));
        near(QUADRATIC.shape(0.0, -push(0.1)), (0.0, -push(0.01)));
        near(QUADRATIC.shape(0.0, -0.1), (0.0, -0.1));
        near(QUADRATIC.shape(-1.0, 0.0), (-1.0, 0.0));
        // A pad whose diagonals reach past 1 still gets there.
        near(QUADRATIC.shape(0.9, 0.9), (0.9, 0.9));
        assert_eq!(QUADRATIC.shape(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn sensitivity_scales_the_push_and_stops_at_the_sticks_own_reach() {
        near(strong(0.5).shape(1.0, 0.0), (push(0.5), 0.0));
        let (x, y) = strong(1.5).shape(push(0.4) * 0.8, push(0.4) * 0.6);
        near((x, y), (push(0.6) * 0.8, push(0.6) * 0.6));
        near(strong(2.0).shape(push(0.6), 0.0), (1.0, 0.0));
        near(strong(2.0).shape(0.9, -0.9), (0.9, -0.9));
        near(Response { sensitivity: 2.0, quadratic: true }.shape(push(0.5), 0.0), (push(0.5), 0.0));
    }

    #[test]
    fn a_full_push_at_every_sensitivity_offered_is_that_part_of_the_titles_travel() {
        for choice in offered("right_stick_sensitivity") {
            let (x, _) = strong(choice.value as f32).shape(1.0, 0.0);
            assert!((part(x) - (choice.value as f32).min(1.0)).abs() < 1e-5, "{}: {x}", choice.text);
        }
    }

    #[test]
    fn every_response_keeps_direction_order_and_range() {
        for quadratic in [false, true] {
            for sensitivity in offered("left_stick_sensitivity").iter().map(|c| c.value as f32) {
                let r = Response { sensitivity, quadratic };
                for degrees in (0..360).step_by(15) {
                    let (sin, cos) = (degrees as f32).to_radians().sin_cos();
                    // As far as the square gate lets the stick go.
                    let most = 1.0 / sin.abs().max(cos.abs());
                    let mut last = 0.0;
                    for step in 0..=100 {
                        let reach = most * step as f32 / 100.0;
                        let (x, y) = r.shape(cos * reach, sin * reach);
                        assert!(x.abs() <= 1.0001 && y.abs() <= 1.0001, "{r:?} {degrees} {reach}: {x} {y}");
                        assert!((x * sin - y * cos).abs() < 1e-4, "{r:?} turned at {degrees}");
                        let out = x * cos + y * sin;
                        assert!(out + 1e-5 >= last, "{r:?} fell back at {degrees} {reach}");
                        last = out;
                    }
                }
            }
        }
    }

    #[test]
    fn every_offered_sensitivity_is_kept_to_the_percent() {
        // The other tests read the live settings: this one keeps its own.
        let s = Setting::new();
        for choice in offered("right_stick_sensitivity") {
            s.set_sensitivity(choice.value);
            assert_eq!(format!("{}%", s.percent.load(Relaxed)), choice.text);
        }
        s.set_sensitivity(1.0);
        assert_eq!(s.response(), Response::PLAIN);
        assert!(!std::ptr::eq(&LEFT, &RIGHT));
    }

    #[test]
    fn each_stick_has_its_own_response_and_the_rest_of_the_pad_is_left_alone() {
        let pad = PadState {
            buttons: 0x1234,
            left_trigger: 0.3,
            right_trigger: 0.6,
            left_x: 0.5,
            left_y: 0.0,
            right_x: 0.0,
            right_y: 0.5,
        };
        let (right_y, left_x) = (QUADRATIC.shape(0.0, 0.5).1, strong(0.5).shape(0.5, 0.0).0);
        assert!(right_y < 0.5 && left_x < 0.5 && right_y != left_x);
        assert_eq!(with(pad, Response::PLAIN, QUADRATIC, || true).0, PadState { right_y, ..pad });
        assert_eq!(with(pad, strong(0.5), Response::PLAIN, || true).0, PadState { left_x, ..pad });
    }

    #[test]
    fn the_titles_menus_get_the_stick_as_it_comes() {
        let pad = PadState { left_y: 1.0, right_x: 0.5, ..Default::default() };
        assert_eq!(with(pad, strong(0.25), QUADRATIC, || false), (pad, false));
        let (left_y, right_x) = (strong(0.25).shape(0.0, 1.0).1, QUADRATIC.shape(0.5, 0.0).0);
        assert!(left_y < 1.0 && right_x < 0.5);
        assert_eq!(with(pad, strong(0.25), QUADRATIC, || true), (PadState { left_y, right_x, ..pad }, true));
        // Nothing is looked up for players who leave the defaults.
        with(pad, Response::PLAIN, Response::PLAIN, || unreachable!());
    }
}
