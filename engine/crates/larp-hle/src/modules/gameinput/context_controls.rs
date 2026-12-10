//! Optional Vi bindings that apply only in the relevant gameplay context.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Walk,
    LeftStickDrag,
    RightStickDrag,
    Horn,
    RadioWheel,
    FlightThrottleUp,
    FlightThrottleDown,
    FlightYawLeft,
    FlightYawRight,
    FlightPitchDown,
    FlightPitchUp,
    FlightRollLeft,
    FlightRollRight,
    FlightFire,
    FlightGear,
}

const ACTIONS: [(&str, Action); 15] = [
    ("Walk", Action::Walk),
    ("LeftStickDrag", Action::LeftStickDrag),
    ("RightStickDrag", Action::RightStickDrag),
    ("Horn", Action::Horn),
    ("RadioWheel", Action::RadioWheel),
    ("FlightThrottleUp", Action::FlightThrottleUp),
    ("FlightThrottleDown", Action::FlightThrottleDown),
    ("FlightYawLeft", Action::FlightYawLeft),
    ("FlightYawRight", Action::FlightYawRight),
    ("FlightPitchDown", Action::FlightPitchDown),
    ("FlightPitchUp", Action::FlightPitchUp),
    ("FlightRollLeft", Action::FlightRollLeft),
    ("FlightRollRight", Action::FlightRollRight),
    ("FlightFire", Action::FlightFire),
    ("FlightGear", Action::FlightGear),
];

impl Action {
    pub(super) fn from_key(key: &str) -> Option<Self> {
        let compact: String = key.chars().filter(|&ch| ch != '_').collect();
        ACTIONS.iter().find(|(name, _)| name.eq_ignore_ascii_case(&compact)).map(|(_, action)| *action)
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    bindings: [Option<Vec<u8>>; ACTIONS.len()],
    pub(super) walk_scale: Option<f32>,
}

impl Bindings {
    pub(super) fn get(&self, action: Action) -> Option<&[u8]> {
        self.bindings[action as usize].as_deref()
    }

    pub(super) fn set(&mut self, action: Action, keys: Vec<u8>) {
        self.bindings[action as usize] = Some(keys);
    }

    pub(super) fn reserves(&self, vk: u8, active: impl Fn(Action) -> bool) -> bool {
        self.bindings.iter().zip(ACTIONS).any(|(keys, (_, action))| {
            keys.as_ref().is_some_and(|keys| active(action) && keys.contains(&vk))
        })
    }

    pub(super) fn held(&self, action: Action, held: impl Fn(u8) -> bool) -> bool {
        self.get(action).is_some_and(|keys| keys.iter().copied().any(held))
    }
}
