//! Which of build 1.0.2.1's minigames has the right stick or both triggers now, so that the mouse serves it without the
//! `right_stick_mouse` key (`SUSPECT_MINIGAME_MOUSE`: `0` off, `known` without the guess below). Read only.
//!
//! In the title's input update ([`super::native`] has the hook), under the control system's own lock, the mappings of
//! the pad's sticks and triggers are read: a mapping is active (`+0x41`) and its control enabled (`+0x158`, bit 1; a
//! script's `DISABLE_CONTROL_ACTION` clears it).
//! - A control of [`MINIGAME_STICK`] on the right stick: a known minigame, which has the mouse in any seat.
//! - Another control there while none of the camera's ([`CAMERA_LOOK`]) is on: the title has taken the look away and
//!   given the stick to something else. A guess, so it only counts on foot, not while aiming, not under the cinematic
//!   camera, once the camera's controls have been seen on, and after it has lasted [`SETTLES_MS`].
//! - The radio wheel does that as well, and is not a minigame while the player is in a vehicle.
//! - `INPUT_SCRIPT_LT` and `INPUT_SCRIPT_RT` together: a workout, or a drill if one of the drill's controls is on too.
//!
//! In ordinary play the camera's controls are on, none of this holds, and the mouse is as it was.
//!
//! Ported from VIctory Suspect 1.2.0 (`native_actions.rs`, `mnk.rs`), whose scan and lists of controls are shared with
//! VODKA (GPL-3.0-or-later); the drill's controls were found by @Strykus.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use super::super::{lock, mouse};
use super::native::{self, SystemLock, joaat};
use super::play;
use crate::vehicle::Seat;

const LEFT_TRIGGER: u32 = 0x3009;
const RIGHT_TRIGGER: u32 = 0x300c;
const LEFT_X: u32 = 0x3010;
const LEFT_Y: u32 = 0x3011;
const RIGHT_X: u32 = 0x3012;
const RIGHT_Y: u32 = 0x3013;

/// A control's flags, and the one that says it is enabled.
const FLAGS: u64 = 0x158;
const ENABLED: u8 = 2;

const SCRIPT_LT: u32 = joaat("INPUT_SCRIPT_LT");
const SCRIPT_RT: u32 = joaat("INPUT_SCRIPT_RT");
const DRILL: [u32; 3] = [0x296a_fcea, 0xb291_5fe0, 0x597c_337f];
const RADIO_STICK: u32 = 0x69cf_4b1f;

/// The right stick's controls in minigames that want it held at an angle or turned round.
const MINIGAME_STICK: &[u32] = &[
    joaat("INPUT_LOCKPICK_RIGHT_LR"),
    joaat("INPUT_LOCKPICK_RIGHT_UD"),
    joaat("INPUT_LOCKPICK_LR"),
    joaat("INPUT_LOCKPICK_UD"),
    joaat("INPUT_LOCKPICK_X"),
    joaat("INPUT_LOCKPICK_Y"),
    joaat("INPUT_LOCKPICK_AXIS_X"),
    joaat("INPUT_LOCKPICK_AXIS_Y"),
    joaat("INPUT_LOCKPICK_ROTATE_X"),
    joaat("INPUT_LOCKPICK_ROTATE_Y"),
    joaat("INPUT_SLIMJIM_LR"),
    joaat("INPUT_SLIMJIM_UD"),
    joaat("INPUT_SLIMJIM_RIGHT_LR"),
    joaat("INPUT_SLIMJIM_RIGHT_UD"),
    joaat("INPUT_SLIMJIM_X"),
    joaat("INPUT_SLIMJIM_Y"),
    joaat("INPUT_VEH_LOCKPICK_LR"),
    joaat("INPUT_VEH_LOCKPICK_UD"),
    joaat("INPUT_VEH_LOCKPICK_RIGHT_LR"),
    joaat("INPUT_VEH_LOCKPICK_RIGHT_UD"),
    joaat("INPUT_VEH_SLIMJIM_LR"),
    joaat("INPUT_VEH_SLIMJIM_UD"),
    joaat("INPUT_VEH_HOTWIRE_LR"),
    joaat("INPUT_VEH_HOTWIRE_UD"),
    joaat("INPUT_VEH_HOTWIRE_RIGHT_LR"),
    joaat("INPUT_VEH_HOTWIRE_RIGHT_UD"),
    joaat("INPUT_VEHICLE_LOCKPICK_LR"),
    joaat("INPUT_VEHICLE_LOCKPICK_UD"),
    joaat("INPUT_CARJACK_LR"),
    joaat("INPUT_CARJACK_UD"),
    joaat("INPUT_HIJACK_LR"),
    joaat("INPUT_HIJACK_UD"),
    joaat("INPUT_DOOR_LOCKPICK_LR"),
    joaat("INPUT_DOOR_LOCKPICK_UD"),
    joaat("INPUT_HOTWIRE_RIGHT_LR"),
    joaat("INPUT_HOTWIRE_RIGHT_UD"),
    joaat("INPUT_HOTWIRE_LR"),
    joaat("INPUT_HOTWIRE_UD"),
    joaat("INPUT_SAFE_CRACK_LR"),
    joaat("INPUT_SAFE_CRACK_UD"),
    joaat("INPUT_SAFE_DIAL_LR"),
    joaat("INPUT_SAFE_DIAL_UD"),
    joaat("INPUT_MINIGAME_FISHING_RIGHT_AXIS_X"),
    joaat("INPUT_MINIGAME_FISHING_RIGHT_AXIS_Y"),
    joaat("INPUT_MINIGAME_ROTATE_RIGHT_STICK_X"),
    joaat("INPUT_MINIGAME_ROTATE_RIGHT_STICK_Y"),
    joaat("INPUT_MINIGAME_RIGHT_AXIS_X"),
    joaat("INPUT_MINIGAME_RIGHT_AXIS_Y"),
    joaat("INPUT_MINIGAME_RIGHT_LR"),
    joaat("INPUT_MINIGAME_RIGHT_UD"),
    joaat("INPUT_MINIGAME_RIGHT_STICK_X"),
    joaat("INPUT_MINIGAME_RIGHT_STICK_Y"),
    joaat("INPUT_MINIGAME_RIGHT_X"),
    joaat("INPUT_MINIGAME_RIGHT_Y"),
    joaat("INPUT_MINIGAME_STICK_LR"),
    joaat("INPUT_MINIGAME_STICK_UD"),
    // The van's slim jim (names unknown): it turns `INPUT_LOOK_LR` / `_UD` off and leaves `INPUT_LOOK_*_ONLY` on, so
    // the guess misses it.
    0x8ca2_e22a,
    0xbba2_a415,
];

/// What the right stick does while the camera, a gun or a turret is the player's.
const CAMERA_LOOK: &[u32] = &[
    joaat("INPUT_LOOK_LR"),
    joaat("INPUT_LOOK_UD"),
    joaat("INPUT_LOOK_UP_ONLY"),
    joaat("INPUT_LOOK_DOWN_ONLY"),
    joaat("INPUT_LOOK_LEFT_ONLY"),
    joaat("INPUT_LOOK_RIGHT_ONLY"),
    joaat("INPUT_VEH_LOOK_LR"),
    joaat("INPUT_VEH_LOOK_UD"),
    joaat("INPUT_VEH_GUN_LR"),
    joaat("INPUT_VEH_GUN_UD"),
    joaat("INPUT_VEH_TURRET_LR"),
    joaat("INPUT_VEH_TURRET_UD"),
    joaat("INPUT_VEH_SUB_TURN_LR"),
    joaat("INPUT_VEH_SUB_PITCH_UD"),
    joaat("INPUT_AIM_LOOK_LR"),
    joaat("INPUT_AIM_LOOK_UD"),
];

/// What has the right stick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
enum Stick {
    #[default]
    Camera,
    Guessed,
    Radio,
    Minigame,
}

/// What has both triggers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(in super::super) enum Triggers {
    #[default]
    Play,
    /// A workout: each press counts whole.
    Workout,
    /// A drill: how hard they are pressed counts.
    Drill,
}

/// How much of it is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    Off,
    Known,
    All,
}

fn asked(value: Option<&str>) -> Wanted {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Wanted::Off,
        Some("known") => Wanted::Known,
        _ => Wanted::All,
    }
}

static WANTED: LazyLock<Wanted> = LazyLock::new(|| asked(std::env::var("SUSPECT_MINIGAME_MOUSE").ok().as_deref()));

/// Whether the hook has to call [`watch`].
pub(super) fn wanted() -> bool {
    *WANTED != Wanted::Off
}

// ---------------------------------------------------------------------------
// The scan
// ---------------------------------------------------------------------------

/// One look at the mappings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Scan {
    stick: Stick,
    /// The control that says so.
    control: u32,
    /// One of the camera's controls is on.
    look: bool,
    pair: bool,
    drill: bool,
}

impl Scan {
    /// The drill's own control can go off during a press, so a drill lasts as long as both triggers stay the
    /// script's. With the title behind a menu (`waits`) it is not over yet.
    fn triggers(&self, on_foot: bool, waits: bool, previous: Triggers) -> Triggers {
        if waits {
            previous
        } else if !on_foot || !self.pair {
            Triggers::Play
        } else if self.drill || previous == Triggers::Drill {
            Triggers::Drill
        } else {
            Triggers::Workout
        }
    }
}

/// Reads the source map of `groups` groups at `gptr` against the `count` controls at `cptr`.
///
/// # Safety
/// The title's tables, held under its lock (or a test's).
unsafe fn scan(groups: usize, gptr: u64, count: usize, cptr: u64) -> Scan {
    let mut found = Scan::default();
    let (mut lt, mut rt) = (false, false);
    let (mut known, mut radio, mut other) = (None, None, None);
    // SAFETY: the caller's; every control is checked to be one of the table's.
    unsafe {
        native::visit_sources(groups, gptr, |key, mapping, ctl| {
            if !matches!(key, LEFT_TRIGGER | RIGHT_TRIGGER | LEFT_X | LEFT_Y | RIGHT_X | RIGHT_Y)
                || !native::mapping_active(mapping)
                || ctl >= count
                || (native::control_at(cptr, ctl, FLAGS) as *const u8).read() & ENABLED == 0
            {
                return false;
            }
            let hash = native::control_hash(cptr, ctl);
            if !matches!(key, RIGHT_X | RIGHT_Y) {
                lt |= key == LEFT_TRIGGER && hash == SCRIPT_LT;
                rt |= key == RIGHT_TRIGGER && hash == SCRIPT_RT;
                found.drill |= DRILL.contains(&hash);
            } else if MINIGAME_STICK.contains(&hash) {
                known.get_or_insert(hash);
            } else if CAMERA_LOOK.contains(&hash) {
                found.look = true;
            } else if hash == RADIO_STICK {
                radio = Some(hash);
            } else {
                other.get_or_insert(hash);
            }
            false
        });
    }
    found.pair = lt && rt;
    (found.stick, found.control) = match (known, radio, other) {
        (Some(hash), _, _) => (Stick::Minigame, hash),
        _ if found.look => (Stick::Camera, 0),
        (_, Some(hash), _) => (Stick::Radio, hash),
        (_, _, Some(hash)) => (Stick::Guessed, hash),
        _ => (Stick::Camera, 0),
    };
    found
}

// ---------------------------------------------------------------------------
// What the last scans say
// ---------------------------------------------------------------------------

/// A guess counts once it has lasted this long: a wheel or a menu that opens and closes takes the look for a moment.
const SETTLES_MS: u64 = 150;
/// What is known is not used once it is older than this: the title no longer updates its input.
const STALE_MS: u64 = 500;

#[derive(Default)]
struct Watch {
    look_seen: bool,
    guessed_since: Option<u64>,
    triggers: Triggers,
    /// What the log has already said.
    told: Vec<(Stick, u32)>,
}

impl Watch {
    /// The stick's holder after `scan`, a guess only when it may count.
    fn stick(&mut self, scan: &Scan, wanted: Wanted, now: u64) -> Stick {
        self.look_seen |= scan.look;
        // On foot the radio's control is some minigames' as well, and is taken for one: it has to last too.
        let guess = matches!(scan.stick, Stick::Guessed | Stick::Radio);
        if !guess {
            self.guessed_since = None;
            return scan.stick;
        }
        let since = *self.guessed_since.get_or_insert(now);
        if wanted == Wanted::All && self.look_seen && now.saturating_sub(since) >= SETTLES_MS {
            scan.stick
        } else {
            Stick::Camera
        }
    }
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

/// What [`watch`] found last: when (in milliseconds, from bit 8), the triggers' holder (from bit 4) and the stick's.
static NOW: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64 + 1
}

fn pack(stick: Stick, triggers: Triggers, at: u64) -> u64 {
    at << 8 | (triggers as u64) << 4 | stick as u64
}

fn unpack(packed: u64, now: u64) -> (Stick, Triggers) {
    if packed == 0 || now.saturating_sub(packed >> 8) > STALE_MS {
        return Default::default();
    }
    let stick = [Stick::Camera, Stick::Guessed, Stick::Radio, Stick::Minigame][(packed & 3) as usize];
    let triggers = match packed >> 4 & 3 {
        1 => Triggers::Workout,
        2 => Triggers::Drill,
        _ => Triggers::Play,
    };
    (stick, triggers)
}

fn current() -> (Stick, Triggers) {
    unpack(NOW.load(Ordering::Acquire), now_ms())
}

/// Looks at the title's mappings and keeps what they say, in each of its input updates.
///
/// # Safety
/// `base` is the image of build 1.0.2.1, on its input update's thread, without the control system's lock.
pub(super) unsafe fn watch(base: usize) {
    let mut state = lock(&WATCH);
    let state = state.get_or_insert_default();
    let now = now_ms();
    let waits = !mouse::mouse_captured() || crate::settings::is_open() || !play::in_world();
    let scan = if waits {
        state.guessed_since = None;
        Scan::default()
    } else {
        // SAFETY: the caller's; read under the title's own lock.
        unsafe {
            let _held = SystemLock::hold(base);
            match (native::sources_header(base as u64), native::controls_header(base as u64)) {
                (Some((groups, gptr)), Some((count, cptr))) => scan(groups, gptr, count, cptr),
                _ => Scan::default(),
            }
        }
    };
    let on_foot = crate::vehicle::seat() == Seat::None;
    let stick = state.stick(&scan, *WANTED, now);
    let triggers = scan.triggers(on_foot, waits, state.triggers);
    state.triggers = triggers;
    NOW.store(pack(stick, triggers, now), Ordering::Release);
    if stick != Stick::Camera && state.told.len() < 64 && !state.told.contains(&(stick, scan.control)) {
        state.told.push((stick, scan.control));
        tracing::info!(?stick, on_foot, control = format_args!("{:#010x}", scan.control), "minigames: the right stick is not the camera's");
    }
}

// ---------------------------------------------------------------------------
// What the mouse does with it
// ---------------------------------------------------------------------------

/// Whether the mouse goes to the right stick by itself.
fn steers(stick: Stick, seat: Seat, aiming: bool, cinematic: impl FnOnce() -> bool) -> bool {
    match stick {
        Stick::Minigame => true,
        Stick::Radio => seat == Seat::None,
        Stick::Guessed => seat == Seat::None && !aiming && !cinematic(),
        Stick::Camera => false,
    }
}

/// A minigame has the right stick now: the mouse places it. `aiming`: the left trigger is pressed.
pub(in super::super) fn takes_mouse(aiming: bool) -> bool {
    let (stick, _) = current();
    stick != Stick::Camera
        && steers(stick, crate::vehicle::seat(), aiming, crate::vehicle::is_true_cinematic_camera_active)
}

/// A known minigame has the right stick: the keys are as on foot in any seat.
pub(in super::super) fn known() -> bool {
    current().0 == Stick::Minigame
}

pub(in super::super) fn triggers() -> Triggers {
    current().1
}

/// The triggers of the mouse buttons and keys in a drill: they are squeezed while held and eased off after, which a
/// press alone cannot do.
pub(in super::super) struct Squeeze {
    mode: Triggers,
    level: [f32; 2],
    last: Option<u64>,
    /// Pressed since before the minigame ended: not a shot.
    held_over: [bool; 2],
}

impl Squeeze {
    pub(in super::super) const fn new() -> Self {
        Self { mode: Triggers::Play, level: [0.0; 2], last: None, held_over: [false; 2] }
    }

    /// The triggers (left, right) for the title, `pressed` as the keys have them at `now` (microseconds).
    pub(in super::super) fn step(&mut self, mode: Triggers, pressed: [f32; 2], now: u64) -> [f32; 2] {
        /// Whole in 1.25 s, and off again in 1.7 s.
        const PRESSES: f32 = 0.8;
        const EASES: f32 = -0.6;
        if self.mode != mode {
            self.mode = mode;
            self.level = [0.0; 2];
            self.last = None;
        }
        let held = pressed.map(|level| level > 0.0);
        if mode == Triggers::Play {
            for (over, held) in self.held_over.iter_mut().zip(held) {
                *over &= held;
            }
            return std::array::from_fn(|i| if self.held_over[i] { 0.0 } else { pressed[i] });
        }
        self.held_over = held;
        if mode == Triggers::Workout {
            return pressed;
        }
        let dt = self.last.replace(now).map_or(0.0, |last| (now.saturating_sub(last) as f32 / 1e6).min(0.1));
        for (level, held) in self.level.iter_mut().zip(held) {
            *level = (*level + if held { PRESSES } else { EASES } * dt).clamp(0.0, 1.0);
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: u32 = joaat("INPUT_LOOK_LR");
    const PICK: u32 = joaat("INPUT_LOCKPICK_RIGHT_LR");
    const UNKNOWN: u32 = 0x1234_5678;

    /// The scan of a made map: each entry is (source, control, the control enabled, the mapping active).
    fn scanned(sources: &[(u32, u32, bool, bool)]) -> Scan {
        #[repr(align(8))]
        #[derive(Clone)]
        struct Aligned<const N: usize>([u8; N]);
        const GROUP: usize = 0x790;
        let mut controls = vec![0u64; sources.len() * native::CONTROL_SIZE / 8 + 1];
        let mut mappings = vec![Aligned([0u8; 0x60]); sources.len()];
        let mut lists = vec![0u64; sources.len()];
        let groups = sources.len().div_ceil(16);
        let mut map = vec![Aligned([0xffu8; GROUP]); groups];
        let cptr = controls.as_mut_ptr().cast::<u8>();
        for (i, &(source, hash, enabled, active)) in sources.iter().enumerate() {
            // SAFETY: inside the control's own bytes.
            unsafe {
                let control = cptr.add(i * native::CONTROL_SIZE);
                control.add(0x128).cast::<u32>().write_unaligned(hash);
                control.add(FLAGS as usize).write(if enabled { ENABLED } else { 0xfd });
            }
            mappings[i].0[0x18..0x1a].copy_from_slice(&(i as u16).to_le_bytes());
            mappings[i].0[0x41] = u8::from(active);
            lists[i] = mappings[i].0.as_ptr() as u64;
            let group = &mut map[i / 16].0;
            group[i % 16] = 1;
            let record = 0x10 + (i % 16) * 0x78;
            group[record..record + 4].copy_from_slice(&source.to_le_bytes());
            // The first of a record's two lists for one, the second for the next.
            let list = record + if i % 2 == 0 { 0x0c } else { 0x1c };
            group[record + 0x0c..record + 0x10].fill(0);
            group[record + 0x1c..record + 0x20].fill(0);
            group[list..list + 4].copy_from_slice(&1u32.to_le_bytes());
            group[list + 4..list + 12].copy_from_slice(&(std::ptr::from_ref(&lists[i]) as u64).to_le_bytes());
        }
        // SAFETY: the map, the lists, the mappings and the controls above are live.
        unsafe { scan(groups, map.as_ptr() as u64, sources.len(), cptr as u64) }
    }

    #[test]
    fn the_known_names_are_the_titles_controls() {
        for hash in [
            0xbd20_44f6, 0x1aaa_e62a, 0x4fd4_e558, 0x95f2_f193, 0x39ce_21f8, 0x4b91_c57f, 0x8ca2_e22a, 0xbba2_a415,
        ] {
            assert!(MINIGAME_STICK.contains(&hash), "{hash:#x}");
        }
        assert_eq!((SCRIPT_LT, SCRIPT_RT), (0x2b31_4a1e, 0x26e9_cd17));
        assert!(!CAMERA_LOOK.iter().any(|look| MINIGAME_STICK.contains(look)));
    }

    #[test]
    fn a_known_minigame_is_found_and_the_camera_is_not_one() {
        let stick = |sources: &[_]| (scanned(sources).stick, scanned(sources).control);
        let camera = (Stick::Camera, 0);
        assert_eq!(stick(&[]), camera);
        assert_eq!(stick(&[(RIGHT_X, LOOK, true, true)]), camera);
        assert_eq!(stick(&[(RIGHT_X, PICK, true, true)]), (Stick::Minigame, PICK));
        assert_eq!(stick(&[(RIGHT_X, LOOK, true, true), (RIGHT_Y, PICK, true, true)]), (Stick::Minigame, PICK));
        // Not active, not enabled, or on another stick.
        assert_eq!(stick(&[(RIGHT_X, PICK, true, false)]), camera);
        assert_eq!(stick(&[(RIGHT_X, PICK, false, true)]), camera);
        assert_eq!(stick(&[(LEFT_X, PICK, true, true)]), camera);
        // Past the first sixteen sources.
        let mut many = vec![(RIGHT_X, LOOK, true, true); 20];
        many.push((RIGHT_Y, PICK, true, true));
        assert_eq!(stick(&many), (Stick::Minigame, PICK));
    }

    #[test]
    fn the_stick_is_a_guess_only_while_no_control_of_the_camera_is_on() {
        let with = |look, other| scanned(&[(RIGHT_X, LOOK, look, true), (RIGHT_X, other, true, true)]).stick;
        assert_eq!(with(true, UNKNOWN), Stick::Camera);
        assert_eq!(with(false, UNKNOWN), Stick::Guessed);
        assert_eq!(with(true, RADIO_STICK), Stick::Camera);
        assert_eq!(with(false, RADIO_STICK), Stick::Radio);
        // Another control beside the radio's does not hide it, whichever comes first.
        for pair in [[UNKNOWN, RADIO_STICK], [RADIO_STICK, UNKNOWN]] {
            assert_eq!(scanned(&pair.map(|hash| (RIGHT_X, hash, true, true))).stick, Stick::Radio);
        }
    }

    #[test]
    fn controls_out_of_the_table_are_not_read() {
        let mut mapping = [0u64; 12];
        mapping[3] = 7;
        mapping[8] = 1 << 8;
        let list = [mapping.as_ptr() as u64];
        let mut group = [u64::MAX; 0x790 / 8];
        group[0] = 0xffff_ffff_ffff_ff01;
        group[2] = u64::from(RIGHT_X);
        group[3] = 1 << 32;
        group[4] = list.as_ptr() as u64;
        group[5] = 0;
        // SAFETY: the map above; no control is read, as the table has none.
        let found = |count| unsafe { scan(1, group.as_ptr() as u64, count, 0x1_0000) };
        assert_eq!(found(0), Scan::default());
        assert_eq!(found(7), Scan::default());
    }

    #[test]
    fn a_guess_counts_after_the_camera_was_seen_and_once_it_has_lasted() {
        let guess = scanned(&[(RIGHT_X, UNKNOWN, true, true)]);
        let camera = scanned(&[(RIGHT_X, LOOK, true, true)]);
        let known = scanned(&[(RIGHT_X, PICK, true, true)]);
        let mut fresh = Watch::default();
        assert_eq!(fresh.stick(&guess, Wanted::All, 0), Stick::Camera);
        assert_eq!(fresh.stick(&guess, Wanted::All, 10_000), Stick::Camera, "the camera's controls never seen");

        let mut watch = Watch::default();
        assert_eq!(watch.stick(&camera, Wanted::All, 0), Stick::Camera);
        assert_eq!(watch.stick(&guess, Wanted::All, 1000), Stick::Camera);
        assert_eq!(watch.stick(&guess, Wanted::All, 1000 + SETTLES_MS - 1), Stick::Camera);
        assert_eq!(watch.stick(&guess, Wanted::All, 1000 + SETTLES_MS), Stick::Guessed);
        assert_eq!(watch.stick(&guess, Wanted::Known, 5000), Stick::Camera, "not asked for");
        assert_eq!(watch.stick(&camera, Wanted::All, 6000), Stick::Camera);
        assert_eq!(watch.stick(&guess, Wanted::All, 6001), Stick::Camera, "from the start again");
        // A known one needs none of that.
        assert_eq!(Watch::default().stick(&known, Wanted::Known, 0), Stick::Minigame);
    }

    #[test]
    fn only_a_known_minigame_takes_the_mouse_off_the_ground() {
        let away = || -> bool { unreachable!() };
        for seat in [Seat::None, Seat::Driver, Seat::Passenger, Seat::AircraftPilot] {
            for aiming in [false, true] {
                assert!(steers(Stick::Minigame, seat, aiming, away));
                assert!(!steers(Stick::Camera, seat, aiming, away));
                assert_eq!(steers(Stick::Radio, seat, aiming, away), seat == Seat::None);
                assert_eq!(steers(Stick::Guessed, seat, aiming, || false), seat == Seat::None && !aiming);
                assert!(!steers(Stick::Guessed, seat, aiming, || true));
            }
        }
    }

    #[test]
    fn what_was_found_goes_out_of_date() {
        for stick in [Stick::Camera, Stick::Guessed, Stick::Radio, Stick::Minigame] {
            for triggers in [Triggers::Play, Triggers::Workout, Triggers::Drill] {
                let packed = pack(stick, triggers, 7000);
                assert_eq!(unpack(packed, 7000 + STALE_MS), (stick, triggers));
                assert_eq!(unpack(packed, 7001 + STALE_MS), Default::default());
            }
        }
        assert_eq!(unpack(0, 1), Default::default());
        // Nothing was found in this process: the mouse is the camera's.
        assert!(!takes_mouse(false) && !known() && triggers() == Triggers::Play);
    }

    #[test]
    fn both_script_triggers_are_a_workout_and_a_drill_with_its_own_control() {
        use Triggers::*;
        let lt = (LEFT_TRIGGER, SCRIPT_LT, true, true);
        let rt = (RIGHT_TRIGGER, SCRIPT_RT, true, true);
        let gym = scanned(&[lt, rt]);
        assert_eq!((gym.stick, gym.triggers(true, false, Play)), (Stick::Camera, Workout));
        for spoilt in [
            [(LEFT_TRIGGER, SCRIPT_LT, false, true), rt],
            [lt, (RIGHT_TRIGGER, SCRIPT_RT, true, false)],
            [lt, (RIGHT_TRIGGER, SCRIPT_LT, true, true)],
            [(RIGHT_TRIGGER, SCRIPT_LT, true, true), (LEFT_TRIGGER, SCRIPT_RT, true, true)],
        ] {
            assert_eq!(scanned(&spoilt).triggers(true, false, Drill), Play);
        }
        for hash in DRILL {
            for source in [LEFT_TRIGGER, RIGHT_TRIGGER, LEFT_X, LEFT_Y] {
                assert_eq!(scanned(&[lt, rt, (source, hash, true, true)]).triggers(true, false, Play), Drill);
                assert_eq!(scanned(&[lt, rt, (source, hash, false, true)]).triggers(true, false, Play), Workout);
            }
            assert_eq!(scanned(&[lt, rt, (RIGHT_X, hash, true, true)]).triggers(true, false, Play), Workout);
        }
        // The drill's control goes off during a press; a menu does not end it, the end of the pair or a seat does.
        assert_eq!(gym.triggers(true, false, Drill), Drill);
        assert_eq!(Scan::default().triggers(true, true, Drill), Drill);
        assert_eq!(Scan::default().triggers(true, false, Drill), Play);
        assert_eq!(gym.triggers(false, false, Drill), Play);
    }

    #[test]
    fn a_drill_is_squeezed_and_a_press_that_outlasts_it_is_not_a_shot() {
        use Triggers::*;
        let near = |[a, b]: [f32; 2], [c, d]: [f32; 2]| (a - c).abs() < 0.01 && (b - d).abs() < 0.01;
        let mut squeeze = Squeeze::new();
        assert_eq!(squeeze.step(Play, [1.0, 0.4], 0), [1.0, 0.4], "in play they are as pressed");
        let mut now = 0;
        let mut run = |mode, pressed, ms: u64| {
            let mut last = [0.0; 2];
            for _ in 0..=ms / 10 {
                last = squeeze.step(mode, pressed, now);
                now += 10_000;
            }
            last
        };
        assert!(near(run(Drill, [0.0, 1.0], 500), [0.0, 0.4]));
        assert!(near(run(Drill, [0.0, 0.0], 500), [0.0, 0.1]));
        assert!(near(run(Drill, [1.0, 1.0], 3000), [1.0, 1.0]));
        assert_eq!(run(Play, [1.0, 1.0], 500), [0.0; 2], "held since the drill");
        assert_eq!(run(Play, [0.0, 1.0], 0), [0.0; 2]);
        assert_eq!(run(Play, [1.0, 1.0], 0), [1.0, 0.0], "let go and pressed again");
        assert_eq!(run(Workout, [1.0, 0.0], 0), [1.0, 0.0]);
        // A gap between two looks is not a squeeze.
        assert!(near(run(Drill, [1.0, 0.0], 0), [0.0; 2]));
        assert!(squeeze.step(Drill, [1.0, 0.0], u64::MAX / 2)[0] < 0.1);
    }

    #[test]
    fn the_switch_has_three_positions() {
        for all in [None, Some(""), Some("1"), Some("all"), Some("on")] {
            assert_eq!(asked(all), Wanted::All, "{all:?}");
        }
        assert_eq!(asked(Some(" Known ")), Wanted::Known);
        for off in ["0", "off", "FALSE", "no"] {
            assert_eq!(asked(Some(off)), Wanted::Off, "{off}");
        }
    }
}
