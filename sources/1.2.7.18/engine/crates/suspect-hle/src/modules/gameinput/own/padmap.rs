//! VIctory Suspect's gamepad button remaps (`[suspect] pad_a` to `pad_right`; first in VIctory V2.1): what the
//! title gets when a host pad's button is pressed. A change takes effect at the next poll.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use suspect_settings_core::own::{OwnDef, PAD_BUTTONS, PAD_KEYS};

use super::super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER, RIGHT_STICK,
    UP, VIEW, X, Y,
};

const COUNT: usize = PAD_KEYS.len();
/// The buttons in [`PAD_BUTTONS`]' order.
const BITS: [u32; COUNT] = [
    A, B, X, Y, LEFT_SHOULDER, RIGHT_SHOULDER, LEFT_STICK, RIGHT_STICK, VIEW, MENU, UP, DOWN, LEFT, RIGHT,
];
const ALL: u32 = {
    let (mut all, mut i) = (0, 0);
    while i < COUNT {
        all |= BITS[i];
        i += 1;
    }
    all
};

const _: () = assert!(PAD_BUTTONS.len() == COUNT);

/// Per button the one the title gets, four bits each: the target's index XOR the button's own, so that zero is
/// no remap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PadMap(u64);

impl PadMap {
    const IDENTITY: PadMap = PadMap(0);

    /// The map with button `from` giving button `to`.
    fn with(self, from: usize, to: usize) -> PadMap {
        if from >= COUNT || to >= COUNT {
            return self;
        }
        let at = from * 4;
        PadMap((self.0 & !(0xF << at)) | (((from ^ to) as u64) << at))
    }

    fn target(self, from: usize) -> usize {
        ((self.0 >> (from * 4)) as usize & 0xF) ^ from
    }

    /// `buttons` as the title gets them: each pressed button of the map sets its target's bit, other bits stay.
    fn apply(self, buttons: u32) -> u32 {
        if self == PadMap::IDENTITY {
            return buttons;
        }
        (0..COUNT)
            .filter(|&from| buttons & BITS[from] != 0)
            .fold(buttons & !ALL, |out, from| out | BITS[self.target(from)])
    }
}

static MAP: AtomicU64 = AtomicU64::new(PadMap::IDENTITY.0);

fn changed(def: &'static OwnDef, word: &'static str) {
    let from = PAD_KEYS.iter().position(|key| *key == def.key);
    let to = PAD_BUTTONS.iter().position(|button| button.text == word);
    let (Some(from), Some(to)) = (from, to) else { return };
    let next = |map| PadMap(map).with(from, to).0;
    let before = MAP.fetch_update(Relaxed, Relaxed, |map| Some(next(map))).unwrap_or_default();
    if next(before) != before {
        tracing::info!("gamepad remap: {} gives {word}", PAD_BUTTONS[from].text);
    }
}

pub(super) fn listen() {
    for key in PAD_KEYS {
        crate::settings::own::on_change(key, changed);
    }
}

/// The pad's buttons as the title gets them.
pub(super) fn apply(mut pad: PadState) -> PadState {
    pad.buttons = PadMap(MAP.load(Relaxed)).apply(pad.buttons);
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_leave_every_button_alone_when_identity() {
        let all = ALL | 0x8000_0000;
        assert_eq!(PadMap::IDENTITY.apply(all), all);
        assert_eq!(PadMap::IDENTITY.apply(0), 0);
        for bit in BITS {
            assert_eq!(PadMap::IDENTITY.apply(bit), bit);
        }
        // Remapped to itself is no remap.
        assert_eq!((0..COUNT).fold(PadMap::IDENTITY, |m, i| m.with(i, i)), PadMap::IDENTITY);
    }

    #[test]
    fn should_swap_a_and_b_when_both_are_remapped() {
        let map = PadMap::IDENTITY.with(0, 1).with(1, 0);
        assert_eq!(map.apply(A), B);
        assert_eq!(map.apply(B), A);
        assert_eq!(map.apply(A | B | MENU), A | B | MENU);
        assert_eq!(map.apply(A | UP), B | UP);
    }

    #[test]
    fn should_match_beta22_face_button_cases() {
        // beta.22's remap_face_buttons tests, targets per A, B, X, Y.
        let face = |t: [usize; 4]| (0..4).fold(PadMap::IDENTITY, |m, i| m.with(i, t[i]));
        assert_eq!(face([1, 0, 2, 3]).apply(A | B | MENU), A | B | MENU);
        assert_eq!(face([3, 1, 2, 0]).apply(A | MENU), Y | MENU);
        assert_eq!(face([0, 1, 0, 0]).apply(X | Y), A);
    }

    #[test]
    fn should_drop_the_source_bit_when_moved_to_an_unpressed_button() {
        let map = PadMap::IDENTITY.with(4, 5); // LB gives RB
        assert_eq!(map.apply(LEFT_SHOULDER), RIGHT_SHOULDER);
        assert_eq!(map.apply(LEFT_SHOULDER | RIGHT_SHOULDER), RIGHT_SHOULDER);
        assert_eq!(map.apply(UP | LEFT_SHOULDER), UP | RIGHT_SHOULDER);
    }

    #[test]
    fn should_keep_bits_the_map_does_not_know() {
        let map = PadMap::IDENTITY.with(10, 11);
        assert_eq!(map.apply(0x4000 | UP), 0x4000 | DOWN);
    }

    #[test]
    fn should_keep_every_target() {
        let map = (0..COUNT).fold(PadMap::IDENTITY, |m, i| m.with(i, COUNT - 1 - i));
        assert!((0..COUNT).all(|i| map.target(i) == COUNT - 1 - i));
        assert_eq!(map.with(0, 0).target(0), 0);
        assert_eq!(map.with(COUNT, 0), map);
        assert_eq!(map.with(0, COUNT), map);
    }

    #[test]
    fn should_give_each_option_the_button_it_names() {
        let named = [
            ("A", A), ("B", B), ("X", X), ("Y", Y), ("LB", LEFT_SHOULDER), ("RB", RIGHT_SHOULDER),
            ("LS", LEFT_STICK), ("RS", RIGHT_STICK), ("View", VIEW), ("Menu", MENU), ("Up", UP),
            ("Down", DOWN), ("Left", LEFT), ("Right", RIGHT),
        ];
        for ((button, bit), (name, named)) in PAD_BUTTONS.iter().zip(BITS).zip(named) {
            assert_eq!((button.text, bit), (name, named));
        }
    }
}
