use super::{LEFT_SHOULDER, PadState, RIGHT, RIGHT_SHOULDER};

const DETENT: i64 = 120;
const OPEN_US: u64 = 220_000;
const SELECT_US: u64 = 100_000;
const PULSE_US: u64 = 80_000;
pub(super) const CONFIRM_CLICK: u32 = 0x1;
pub(super) const CYCLE_CLICK: u32 = 0x2;
const SHOULDER_CLICK: u32 = 0x4;
const SELECTION_CLICKS: u32 = CONFIRM_CLICK | CYCLE_CLICK;
const CLICKS: u32 = SELECTION_CLICKS | SHOULDER_CLICK;
const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;
const SECTORS: [(f32, f32); 8] = [
    (0.0, 1.0), (DIAGONAL, DIAGONAL), (1.0, 0.0), (DIAGONAL, -DIAGONAL),
    (0.0, -1.0), (-DIAGONAL, -DIAGONAL), (-1.0, 0.0), (-DIAGONAL, DIAGONAL),
];

#[derive(Default)]
struct ButtonPulse {
    queued: u8,
    at: Option<u64>,
    next: u64,
}

impl ButtonPulse {
    fn press(&mut self) {
        self.queued = self.queued.saturating_add(1).min(8);
    }

    fn clear(&mut self, now: u64) {
        self.queued = 0;
        if self.at.take().is_some() {
            self.next = now.saturating_add(PULSE_US);
        }
    }

    fn idle(&self) -> bool {
        self.at.is_none() && self.queued == 0
    }

    fn advance(&mut self, settled: bool, now: u64) -> bool {
        if self.at.is_some_and(|at| now.saturating_sub(at) >= PULSE_US) {
            self.at = None;
            self.next = now.saturating_add(PULSE_US);
        }
        if settled && self.at.is_none() && self.queued != 0 && now >= self.next {
            self.at = Some(now);
            self.queued -= 1;
            return true;
        }
        false
    }
}

struct Gesture {
    opened_at: u64,
    slot: usize,
    selection_at: Option<u64>,
    confirm: bool,
    cycle: ButtonPulse,
    shoulder: ButtonPulse,
}

#[derive(Default)]
pub(super) struct WeaponWheel {
    last: Option<i64>,
    remainder: i64,
    buttons: u32,
    consumed: u32,
    slot: usize,
    active: Option<Gesture>,
}

impl WeaponWheel {
    pub(super) const fn new()->Self{
        Self{last:None,remainder:0,buttons:0,consumed:0,slot:0,active:None}
    }
    pub(super) fn is_open(&self) -> bool {
        self.active.is_some()
    }

    /// the mouse buttons belong to the wheel until it closes and the player
    /// releases the buttons that the wheel consumed.
    pub(super) fn captured_buttons(&self) -> u32 {
        if self.active.is_some() { CLICKS } else { self.consumed }
    }

    /// on the input poll thread: while L1 is held, the stick chooses a sector
    /// and right click pulses D-pad right. middle click pulses RB after
    /// the wheel opens. left click releases L1 to commit the selection.
    pub(super) fn pad(&mut self, scroll: Option<i64>, buttons: u32, cancel: bool, now: u64) -> Option<PadState> {
        let last = std::mem::replace(&mut self.last, scroll);
        let pressed = buttons & !std::mem::replace(&mut self.buttons, buttons);
        self.consumed &= buttons;
        let was_open = self.active.is_some();
        if was_open {
            self.consumed |= buttons & CLICKS;
        }
        if scroll.is_none() || cancel {
            self.remainder = 0;
            self.active = None;
            return None;
        }
        let steps = last.zip(scroll).map_or(0, |(before, after)| {
            let moved = self.remainder + after.saturating_sub(before).clamp(-7 * DETENT, 7 * DETENT);
            self.remainder = moved % DETENT;
            moved / DETENT
        });
        let advance = |slot: usize, steps: i64| (slot as i64 + steps).rem_euclid(SECTORS.len() as i64) as usize;
        if !was_open && steps != 0 && buttons & SELECTION_CLICKS == 0 {
            self.active = Some(Gesture {
                opened_at: now,
                slot: self.slot,
                selection_at: None,
                confirm: false,
                cycle: ButtonPulse::default(),
                shoulder: ButtonPulse::default(),
            });
            tracing::debug!("weapon wheel holds L1");
        }
        let active = self.active.as_mut()?;
        if !active.confirm {
            if steps != 0 {
                active.slot = advance(active.slot, steps);
                active.selection_at = None;
                active.cycle.clear(now);
            }
            if pressed & CYCLE_CLICK != 0 {
                active.cycle.press();
            }
            // a click carried into the opening gesture is not a request for RB.
            if was_open && pressed & SHOULDER_CLICK != 0 {
                active.shoulder.press();
            }
            active.confirm = pressed & CONFIRM_CLICK != 0;
        }
        if now.saturating_sub(active.opened_at) < OPEN_US {
            return Some(PadState { buttons: LEFT_SHOULDER, ..PadState::default() });
        }
        let selected_at = *active.selection_at.get_or_insert_with(|| {
            tracing::debug!(sector = active.slot, "weapon wheel sends the direction while L1 is held");
            now
        });
        let settled = now.saturating_sub(selected_at) >= SELECT_US;
        if active.cycle.advance(settled, now) {
            tracing::debug!(sector = active.slot, "weapon wheel cycles the current sector with D-pad right");
        }
        if active.shoulder.advance(settled, now) {
            tracing::debug!("weapon wheel pulses RB");
        }
        if active.confirm && settled && active.cycle.idle() && active.shoulder.idle() {
            self.slot = active.slot;
            self.active = None;
            tracing::debug!(sector = self.slot, "weapon wheel releases L1 to confirm");
            return None;
        }
        let (right_x, right_y) = SECTORS[active.slot];
        let mut buttons = LEFT_SHOULDER;
        if active.cycle.at.is_some() {
            buttons |= RIGHT;
        }
        if active.shoulder.at.is_some() {
            buttons |= RIGHT_SHOULDER;
        }
        Some(PadState { buttons, right_x, right_y, ..PadState::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_opens_and_rotates_but_idle_time_does_not_confirm() {
        let mut wheel = WeaponWheel::default();
        assert_eq!(wheel.pad(Some(0), 0, false, 0), None);
        assert_eq!(wheel.pad(Some(60), 0, false, 8_000), None);
        let opening = wheel.pad(Some(120), 0, false, 16_000).unwrap();
        assert_eq!(opening, PadState { buttons: LEFT_SHOULDER, ..PadState::default() });
        assert!(wheel.pad(Some(240), 0, false, 101_000).is_some());
        let selecting = wheel.pad(Some(240), 0, false, 236_000).unwrap();
        assert_eq!((selecting.right_x, selecting.right_y), (1.0, 0.0));
        assert_eq!(wheel.pad(Some(240), 0, false, 936_000), Some(selecting));
        assert_eq!(wheel.pad(Some(240), CONFIRM_CLICK, false, 937_000), None);
        assert_eq!(wheel.captured_buttons(), CONFIRM_CLICK);
        assert_eq!(wheel.pad(Some(240), 0, false, 950_000), None);
        assert_eq!(wheel.captured_buttons(), 0);
    }

    #[test]
    fn a_slow_poll_sends_direction_even_if_confirm_was_pressed_early() {
        let mut wheel = WeaponWheel::default();
        assert_eq!(wheel.pad(Some(0), 0, false, 0), None);
        assert!(wheel.pad(Some(120), 0, false, 1_000).is_some());
        let selecting = wheel.pad(Some(120), CONFIRM_CLICK, false, 501_000).unwrap();
        assert_eq!(selecting.buttons, LEFT_SHOULDER);
        assert_eq!((selecting.right_x, selecting.right_y), (DIAGONAL, DIAGONAL));
        assert_eq!(wheel.pad(Some(120), CONFIRM_CLICK, false, 601_000), None);
    }

    #[test]
    fn right_click_cycles_the_current_sector_once_and_never_aims() {
        let mut wheel = WeaponWheel::default();
        assert_eq!(wheel.pad(Some(0), 0, false, 0), None);
        assert!(wheel.pad(Some(120), 0, false, 1_000).is_some());
        let direction = wheel.pad(Some(120), 0, false, 221_000).unwrap();
        let cycling = wheel.pad(Some(120), CYCLE_CLICK, false, 321_000).unwrap();
        assert_eq!(cycling.buttons, LEFT_SHOULDER | RIGHT);
        assert_eq!((cycling.right_x, cycling.right_y), (direction.right_x, direction.right_y));
        assert_eq!((cycling.left_trigger, cycling.right_trigger), (0.0, 0.0));
        assert_eq!(wheel.captured_buttons(), CLICKS);
        assert_eq!(wheel.pad(Some(120), CYCLE_CLICK, false, 520_000), Some(direction));
        assert_eq!(wheel.pad(Some(120), SELECTION_CLICKS, false, 600_000), None);
        assert_eq!(wheel.captured_buttons(), SELECTION_CLICKS);
    }

    #[test]
    fn middle_click_pulses_rb_only_after_a_fresh_press_in_the_open_wheel() {
        let middle = SHOULDER_CLICK;
        let mut wheel = WeaponWheel::default();
        assert_eq!(wheel.pad(Some(0), middle, false, 0), None);
        assert_eq!(wheel.captured_buttons(), 0);
        let opening = wheel.pad(Some(120), middle, false, 1_000).unwrap();
        assert_eq!(opening.buttons, LEFT_SHOULDER);
        let selecting = wheel.pad(Some(120), middle, false, 221_000).unwrap();
        assert_eq!(wheel.pad(Some(120), middle, false, 321_000), Some(selecting));
        assert_eq!(wheel.pad(Some(120), 0, false, 329_000), Some(selecting));

        let pulsed = wheel.pad(Some(120), middle, false, 337_000).unwrap();
        assert_eq!(pulsed.buttons, LEFT_SHOULDER | RIGHT_SHOULDER);
        assert_eq!((pulsed.right_x, pulsed.right_y), (selecting.right_x, selecting.right_y));
        assert_ne!(wheel.captured_buttons() & middle, 0);
        assert_eq!(wheel.pad(Some(120), middle, false, 416_000), Some(pulsed));
        assert_eq!(wheel.pad(Some(120), middle, false, 417_000), Some(selecting));
        assert_eq!(wheel.pad(Some(120), middle, false, 540_000), Some(selecting));

        assert_eq!(wheel.pad(Some(120), middle | CONFIRM_CLICK, false, 550_000), None);
        assert_eq!(wheel.captured_buttons(), middle | CONFIRM_CLICK);
        assert_eq!(wheel.pad(Some(120), 0, false, 560_000), None);
        assert_eq!(wheel.captured_buttons(), 0);
    }

    #[test]
    fn a_middle_click_during_the_opening_delay_waits_for_the_wheel() {
        let middle = SHOULDER_CLICK;
        let mut wheel = WeaponWheel::default();
        assert_eq!(wheel.pad(Some(0), 0, false, 0), None);
        assert_eq!(wheel.pad(Some(120), 0, false, 1_000).unwrap().buttons, LEFT_SHOULDER);
        assert_eq!(wheel.pad(Some(120), middle, false, 90_000).unwrap().buttons, LEFT_SHOULDER);
        assert_eq!(wheel.pad(Some(120), 0, false, 110_000).unwrap().buttons, LEFT_SHOULDER);
        assert_eq!(wheel.pad(Some(120), 0, false, 221_000).unwrap().buttons, LEFT_SHOULDER);

        let pulsed = wheel.pad(Some(120), 0, false, 321_000).unwrap();
        assert_eq!(pulsed.buttons, LEFT_SHOULDER | RIGHT_SHOULDER);
        assert_eq!(wheel.pad(Some(120), CONFIRM_CLICK, false, 330_000), Some(pulsed));
        assert_eq!(wheel.pad(Some(120), CONFIRM_CLICK, false, 401_000), None);
    }

    #[test]
    fn focus_and_manual_input_cancel_without_leaking_held_clicks() {
        let mut wheel = WeaponWheel::default();
        assert_eq!(wheel.pad(Some(0), 0, false, 0), None);
        assert!(wheel.pad(Some(-120), 0, false, 8_000).is_some());
        assert_eq!(wheel.pad(Some(-240), CYCLE_CLICK, true, 24_000), None);
        assert_eq!(wheel.captured_buttons(), CYCLE_CLICK);
        assert_eq!(wheel.pad(Some(-240), 0, false, 432_000), None);
        assert!(wheel.pad(Some(-360), 0, false, 440_000).is_some());
        assert_eq!(wheel.pad(None, 0, false, 450_000), None);
        assert_eq!(wheel.pad(Some(-960), 0, false, 730_000), None);
    }
}
