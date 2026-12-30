//! The title's own HDR settings, from the `[suspect]` options `game_hdr_peak`, `game_hdr_black_level` and
//! `game_hdr_brightness`: the hdrPeakBrightness, hdrBlackLevels and hdrIntensity of its settings.xml, in the graphics
//! part of its settings block beside gamma. Written into a live block they change nothing; the title takes them at its
//! settings manager's apply, so a change goes the way of the title's own menu ([`super::asking`]).
//!
//! What they do, measured on HDR10 captures of one scene for VIctory Suspect 2.0.0 (where this comes from): a peak of
//! 400, 1000 and 2000 took the brightest pixel to about 450, 1050 and 1950 nits; a black level of 0, 50 and 100 the
//! darkest to about 0.21, 0.34 and 1.1; a brightness of 0, 50 and 100 the median to about 9, 55 and 91. The engine's own
//! tone mappers work after them with their own peak and brightness.
//!
//! The settings manager is hooked on the builds the engine knows, so nothing of this reaches another one.

use std::sync::Mutex;
use std::sync::atomic::Ordering;

use suspect_game::settings::Kind;

use super::own;

/// An option and its field, a `u32`.
struct Field {
    option: &'static str,
    at: usize,
}

const FIELDS: [Field; 3] = [
    Field { option: "game_hdr_peak", at: 0x484 },
    Field { option: "game_hdr_black_level", at: 0x488 },
    Field { option: "game_hdr_brightness", at: 0x474 },
];

#[derive(Clone, Copy, Default)]
struct Value {
    /// The option's value; `None` at `default`.
    ours: Option<u32>,
    /// The title's own, as its blocks carried it where ours was not in them.
    title: Option<u32>,
    /// Changed in the menu and not given to the title yet.
    waits: bool,
}

static VALUES: Mutex<[Value; FIELDS.len()]> = Mutex::new([Value { ours: None, title: None, waits: false }; FIELDS.len()]);

fn values() -> std::sync::MutexGuard<'static, [Value; FIELDS.len()]> {
    VALUES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Takes the options, and from then on their changes. Before the title runs.
pub(super) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        for field in &FIELDS {
            own::on_change(field.option, |def, word| {
                let Some(i) = FIELDS.iter().position(|field| field.option == def.key) else { return };
                let changed = values()[i].choose(def.number(word));
                if changed {
                    super::QUEUED.store(true, Ordering::Release);
                }
            });
        }
    });
}

impl Value {
    /// The option's number (below 0: `default`); whether the title has to hear of it.
    fn choose(&mut self, number: Option<f64>) -> bool {
        let ours = number.filter(|n| *n >= 0.0).map(|n| n as u32);
        self.waits = self.ours != ours;
        self.ours = ours;
        self.waits
    }

    /// The title makes a block current: what goes into it, `was` being in it.
    fn applied(&mut self, was: u32) -> Option<u32> {
        match self.ours {
            Some(ours) => {
                self.title.get_or_insert(was);
                self.waits = false;
                Some(ours)
            }
            // Back at `default` and the title not told yet: what is in the block is still ours.
            None if self.waits && self.title.is_some() => self.given(),
            None => {
                self.title = Some(was);
                None
            }
        }
    }

    /// A change that waited: ours, or the title's own back.
    fn given(&mut self) -> Option<u32> {
        std::mem::take(&mut self.waits).then(|| self.ours.or(self.title)).flatten()
    }
}

/// At the title's apply ([`super::applying`]).
///
/// # Safety
/// `block` must be a writable settings block of the title's.
pub(super) unsafe fn applying(block: *mut u8) {
    let mut said = Vec::new();
    for (field, value) in FIELDS.iter().zip(values().iter_mut()) {
        // SAFETY: the caller's block; the field lies inside it.
        let was = unsafe { super::read(block, field.at, Kind::U32) } as u32;
        let first = value.title.is_none();
        if let Some(ours) = value.applied(was) {
            // SAFETY: as above, and writable.
            unsafe { super::write(block, field.at, Kind::U32, f64::from(ours)) };
            if first {
                said.push(format!("{} {ours} (the title's {was})", field.option));
            }
        }
    }
    if !said.is_empty() {
        println!("settings       the title's own HDR settings: {}", said.join(", "));
    }
}

/// Whether a change still waits, one that came after [`give`].
pub(super) fn waits() -> bool {
    any_waits(&values()[..])
}

fn any_waits(values: &[Value]) -> bool {
    values.iter().any(|value| value.waits)
}

/// Puts the changes that wait into a copy of the title's block ([`super::asking`]) and names them.
///
/// # Safety
/// As [`applying`].
pub(super) unsafe fn give(block: *mut u8) -> Vec<String> {
    let mut given = Vec::new();
    for (field, value) in FIELDS.iter().zip(values().iter_mut()) {
        if let Some(to) = value.given() {
            // SAFETY: the caller's block; the field lies inside it.
            unsafe { super::write(block, field.at, Kind::U32, f64::from(to)) };
            given.push(format!("{}={to}", field.option));
        }
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;
    use suspect_game::settings::{BLOCK_SIZE, SETTINGS, Target};

    #[test]
    fn a_change_goes_to_the_title_once_and_default_gives_its_own_back() {
        let mut value = Value::default();
        assert!(!value.choose(Some(-1.0)), "default from the start: nothing to say");
        assert_eq!((value.applied(1000), value.title), (None, Some(1000)));
        assert!(value.choose(Some(600.0)));
        assert_eq!((value.given(), value.given()), (Some(600), None));
        assert_eq!((value.applied(600), value.title), (Some(600), Some(1000)), "ours is never taken as the title's");
        assert!(value.choose(Some(-1.0)));
        assert_eq!(value.given(), Some(1000));
        assert_eq!((value.applied(1100), value.title), (None, Some(1100)), "the title's own change stands");
        assert!(value.choose(Some(700.0)) && value.choose(Some(-1.0)));
        assert_eq!((value.applied(700), value.title, value.given()), (Some(1100), Some(1100), None), "applied before it was told");
    }

    #[test]
    fn a_change_after_the_title_was_given_the_others_still_waits() {
        let mut values = [Value::default(); 2];
        assert!(!any_waits(&values));
        values[0].choose(Some(600.0));
        assert!(any_waits(&values));
        assert_eq!((values[0].given(), values[1].given()), (Some(600), None));
        assert!(!any_waits(&values), "given is done, so the title is not asked again every frame");
        values[0].choose(Some(700.0));
        assert!(any_waits(&values));
        assert_eq!(values[0].given(), Some(700));
    }

    #[test]
    fn a_value_from_the_file_is_in_the_first_block_the_title_makes_current() {
        let mut value = Value::default();
        value.choose(Some(40.0));
        assert_eq!((value.applied(50), value.title), (Some(40), Some(50)));
        value.choose(Some(-1.0));
        assert_eq!(value.given(), Some(50));
    }

    #[test]
    fn the_fields_are_inside_the_block_and_no_other_option_writes_them() {
        for field in &FIELDS {
            assert!(field.at + 4 <= BLOCK_SIZE);
            assert!(suspect_settings_core::own::find(field.option).is_some(), "{}", field.option);
            let taken = SETTINGS.iter().any(|s| matches!(s.target, Target::Field { at, .. } if at == field.at));
            assert!(!taken, "{} shares its field", field.option);
        }
    }
}