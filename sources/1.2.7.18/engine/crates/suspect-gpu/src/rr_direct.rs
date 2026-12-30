//! Raw reflections given straight to Ray Reconstruction (`SUSPECT_RR_RAW_DIRECT`).
//!
//! The title denoises its ray-traced reflections before the lighting reads them: a spatial filter gives each pixel a
//! mean of its own ray and of its neighbours', and a resolve mixes the earlier frames in. Ray Reconstruction is a
//! denoiser of its own and is given the finished frame: what the title's blurred is gone by then, and what it left
//! boiling cannot be told from the scene. Beer RR (`crate::rrraw`) answers that with passes and textures of its own,
//! which a card of 8 or 10 GB has no room for. Here the title's own programs are told to stand back, by one word, and
//! nothing is allocated.
//!
//! Each of [`PROGRAMS`] has rules in the translator's `emit/by_hash/code.rs` ("Raw reflections given straight to Ray
//! Reconstruction") that read a word at [`DWORD`] of its user data. By [`RAW`] a pixel with a ray of its own this frame
//! keeps that ray's colour and hit distance, and one the title traced no ray for is still filled from its neighbours'.
//! By 0 each program computes what the title's code computes.
//!
//! The dword is a root constant of the title's that none of the three programs reads, and which may hold anything. So
//! it is made the host's own as the program is loaded ([`take_word`]), whatever the switch says: the binds then ask
//! [`word`] for it and never send the title's. That is done once a program, and no bind compares a hash.
//!
//! The word is [`RAW`] only while Ray Reconstruction took the last frame (`crate::rr_sun`'s latch, which a frame of
//! Super Resolution's puts back to 0), Beer RR is not armed, and `SUSPECT_RR_RT_BLEND` is not set.
//!
//! That variable has builds of its own of the two filters, without the neighbours' samples, and those are given [`RAW`]
//! whatever [`SWITCH`] says ([`stripped`]): the rules give the count that a pixel with a ray of its own tests a value of
//! its own, which the pass that makes those builds does not empty. By 0 such a pixel would take no ray at all.
//!
//! What stays the title's, on either grid: the resolves, which mix the earlier frames in. Traced at half the screen's
//! resolution one ray stands for four pixels, and a resolve that kept only that ray would show squares of 2x2 pixels
//! that slide over the surface as the view moves. Not known, for the game was not run with it: how it looks.
//!
//! After `rr/raw.rs` of 808squigg/Fidelity (GPL-3.0-or-later), of whose eleven programs these are the three that run raw
//! on the half grid, and Kelvaroq-Resurrectum's form of it (GPL-3.0-or-later), which marks the dword at the translation.

use std::ffi::OsStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use suspect_shader::RootType;
use suspect_shader::emit::{RrRtBlend, UserData};

/// `half`: raw where the reflections are traced at half the screen's resolution; `all`: at the screen's too.
const SWITCH: &str = "SUSPECT_RR_RAW_DIRECT";

/// What a start does that [`SWITCH`] says nothing to: off, until it was compared in the game.
const BY_ITSELF: Grids = Grids::None;

/// `SpatialFilter_Std`, `BilateralBlur` and `SpatialFilter`.
const PROGRAMS: [(&str, &str); 3] = [
    ("63381c3250b287fa", "SpatialFilter_Std"),
    ("dce085c07b9414b6", "BilateralBlur"),
    ("ff6fdf23ce0b9048", "SpatialFilter"),
];

/// The user-data kind of the word of the first of [`PROGRAMS`]; the others' follow. Past the translator's own kinds and
/// the sun's (`sites::sun_shadows::USER_SUN_RR`).
const USER_RAW: u32 = 0x120;

/// The console's user-data dword the rules read, `s6` as a program is entered.
const DWORD: u32 = 6;

/// The word of a program that runs raw. The rules shift a count right by it, or `or` it in: by 31 no count is left, and
/// every bit tested is set.
const RAW: u32 = 31;

/// On which grids of the reflections the programs run raw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grids {
    None,
    Half,
    All,
}

impl Grids {
    fn parse(value: Option<&OsStr>) -> Self {
        const WORDS: [&str; 10] = ["1", "on", "true", "yes", "half", "all", "0", "off", "false", "no"];
        match suspect_core::switch::word_in(SWITCH, value, &WORDS) {
            Some("1" | "on" | "true" | "yes" | "half") => Self::Half,
            Some("all") => Self::All,
            Some(_) => Self::None,
            None => BY_ITSELF,
        }
    }

    fn holds(self, full_grid: bool) -> bool {
        match self {
            Self::None => false,
            Self::Half => !full_grid,
            Self::All => true,
        }
    }
}

fn asked() -> Grids {
    static ASKED: OnceLock<Grids> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let grids = Grids::parse(std::env::var_os(SWITCH).as_deref());
        if grids != Grids::None {
            tracing::info!(?grids, "{SWITCH}: Ray Reconstruction is given the reflections' rays unfiltered");
        }
        grids
    })
}

/// What the word goes by, apart from the switch.
#[derive(Clone, Copy, Debug)]
struct Now {
    /// Ray Reconstruction took the last upscaled frame.
    by_rr: bool,
    /// The reflections are traced at the screen's resolution.
    full_grid: bool,
    /// Beer RR is armed: it takes the same reflections raw by its own passes.
    beer: bool,
    /// `SUSPECT_RR_RT_BLEND` is set: it does this work its own way.
    blended: bool,
    /// The program bound is that variable's build of it ([`stripped`]).
    stripped: bool,
}

fn value(grids: Grids, now: Now) -> u32 {
    let raw = now.by_rr && !now.beer && !now.blended && grids.holds(now.full_grid);
    if now.stripped || raw { RAW } else { 0 }
}

/// Whether the bind puts `SUSPECT_RR_RT_BLEND`'s build of the program at `place` in its place, as
/// `HostPipeline::bound_pso` chooses it. (Where that build could not be made the title's stays bound, and runs raw.)
fn stripped(place: usize, blend: RrRtBlend, rr_denoising: bool, full_grid: bool) -> bool {
    u64::from_str_radix(PROGRAMS[place].0, 16)
        .ok()
        .and_then(|hash| suspect_shader::emit::rr_strip(hash, blend))
        .is_some_and(|strip| strip.engaged(blend, rr_denoising, full_grid))
}

/// The place in [`PROGRAMS`] of the program whose word `kind` is.
fn program(kind: u32) -> Option<usize> {
    let place = kind.checked_sub(USER_RAW)? as usize;
    (place < PROGRAMS.len()).then_some(place)
}

/// The word of user-data kind `kind`, or none where it is not one of ours. `by_rr`: whether Ray Reconstruction took the
/// last upscaled frame.
pub(crate) fn word(kind: u32, by_rr: bool) -> Option<u32> {
    let place = program(kind)?;
    let (grids, blend) = (asked(), crate::pipeline::rr_rt_blend());
    let blended = blend != RrRtBlend::Off;
    if grids == Grids::None && !blended {
        return Some(0);
    }
    let full_grid = crate::rrhit::full_res_reflections();
    let word = value(grids, Now {
        by_rr,
        full_grid,
        beer: crate::rrraw::armed(),
        blended,
        stripped: blended && stripped(place, blend, crate::dlss::rr_denoising(), full_grid),
    });
    if word == RAW && !blended {
        static SAID: [AtomicBool; PROGRAMS.len()] = [const { AtomicBool::new(false) }; PROGRAMS.len()];
        if !SAID[place].swap(true, Relaxed) {
            let (hash, name) = PROGRAMS[place];
            tracing::info!("{SWITCH}: {name} ({hash}) runs raw while Ray Reconstruction takes the frames");
        }
    }
    Some(word)
}

/// Makes the dword the rules of the program `hash` read the host's own in the user data its translation reads. Nothing
/// in any other program's.
///
/// Whatever the title's root signature has at the dword, for the program's own code does not read it: were it left the
/// title's, the rules would shift by the title's number.
pub(crate) fn take_word(hash: &str, user_data: &mut [UserData]) {
    let Some(place) = PROGRAMS.iter().position(|&(known, _)| known == hash) else { return };
    match user_data.iter_mut().find(|u| u.sparse == DWORD && !matches!(u.root, RootType::Other(_))) {
        Some(u) => u.root = RootType::Other(USER_RAW + place as u32),
        None if asked() != Grids::None => {
            tracing::warn!("{SWITCH}: {} ({hash}) reads no word, so its part of the title's denoising stays", PROGRAMS[place].1);
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::host::UserDataStep;

    /// What the root signature of the three gives: two tables' places, and four root constants at dwords 6 to 9.
    fn title() -> Vec<UserData> {
        let table = |index, slot| UserData { index, slot, root: RootType::Table, dword: 0, sparse: index };
        let constant = |index| UserData { index, slot: 2, root: RootType::Constants, dword: index - DWORD, sparse: index };
        vec![table(4, 0), table(5, 1), constant(6), constant(7)]
    }

    const RAW_NOW: Now = Now { by_rr: true, full_grid: false, beer: false, blended: false, stripped: false };

    #[test]
    fn the_word_is_raw_only_while_ray_reconstruction_has_the_frame_and_nothing_else_does_its_work() {
        for (grids, half, full) in [(Grids::None, 0, 0), (Grids::Half, RAW, 0), (Grids::All, RAW, RAW)] {
            assert_eq!(value(grids, RAW_NOW), half, "{grids:?} on the half grid");
            assert_eq!(value(grids, Now { full_grid: true, ..RAW_NOW }), full, "{grids:?} on the full grid");
            for full_grid in [false, true] {
                let now = Now { full_grid, ..RAW_NOW };
                assert_eq!(value(grids, Now { by_rr: false, ..now }), 0, "{grids:?}: a frame of Super Resolution's");
                assert_eq!(value(grids, Now { beer: true, ..now }), 0, "{grids:?}: beside Beer RR");
                assert_eq!(value(grids, Now { blended: true, ..now }), 0, "{grids:?}: beside SUSPECT_RR_RT_BLEND");
                for by_rr in [false, true] {
                    let bound = Now { by_rr, blended: true, stripped: true, ..now };
                    assert_eq!(value(grids, bound), RAW, "{grids:?}: SUSPECT_RR_RT_BLEND's build needs it, whatever the switch says");
                }
            }
        }
    }

    /// The builds without neighbours' samples are of the two filters alone, and bound as `HostPipeline::bound_pso` binds
    /// them: while Ray Reconstruction denoises, on the half grid only by `raw`.
    #[test]
    fn the_stripped_builds_are_the_two_filters_where_the_bind_takes_them() {
        for (place, (_, name)) in PROGRAMS.into_iter().enumerate() {
            let filter = name != "BilateralBlur";
            for (blend, half, full) in
                [(RrRtBlend::Off, false, false), (RrRtBlend::Strip(0.5), false, true), (RrRtBlend::Raw, true, true)]
            {
                assert_eq!(stripped(place, blend, true, false), filter && half, "{name}, {blend:?}, the half grid");
                assert_eq!(stripped(place, blend, true, true), filter && full, "{name}, {blend:?}, the full grid");
                assert!(!stripped(place, blend, false, true), "{name}, {blend:?}: Ray Reconstruction does not denoise");
            }
        }
    }

    #[test]
    fn it_is_off_unless_asked_for_and_a_word_it_does_not_know_leaves_it_off() {
        let parse = |value: &str| Grids::parse(Some(OsStr::new(value)));
        assert_eq!(Grids::parse(None), Grids::None);
        for off in ["", " ", "0", "off", "no", "FALSE", "full", "2"] {
            assert_eq!(parse(off), Grids::None, "{off:?}");
        }
        for half in ["1", "on", " half ", "Yes"] {
            assert_eq!(parse(half), Grids::Half, "{half:?}");
        }
        assert_eq!(parse("ALL"), Grids::All);
    }

    #[test]
    fn the_dword_is_the_hosts_in_these_three_programs_and_the_title_s_in_any_other() {
        for (place, (hash, name)) in PROGRAMS.into_iter().enumerate() {
            let mut taken = title();
            take_word(hash, &mut taken);
            for (now, was) in taken.iter().zip(title()) {
                if was.sparse != DWORD {
                    assert_eq!(*now, was, "{name}: dword {} is the title's still", was.sparse);
                    continue;
                }
                let kind = USER_RAW + place as u32;
                assert_eq!(*now, UserData { root: RootType::Other(kind), ..was }, "{name}");
                // The binds have no fixed way for it: they ask, by the kind.
                assert_eq!(UserDataStep::from_user_data(now), UserDataStep::UnknownHost { index: 6, kind, slot: 2 }, "{name}");
                assert_eq!(program(kind), Some(place), "{name}");
            }
            assert_eq!(taken.iter().filter(|u| u.root == RootType::Constants).count(), 1, "{name}: one constant less");
        }
        // The resolve, the resolve of the full grid, and a hash that only begins like one of the three.
        for other in ["71883e40620a567a", "4031c6c05fa7ec48", "63381c3250b287fb", ""] {
            let mut kept = title();
            take_word(other, &mut kept);
            assert_eq!(kept, title(), "{other}");
        }
    }

    #[test]
    fn the_dword_is_found_by_its_place_on_the_console_and_taken_whatever_the_title_has_there() {
        // Packed: the console's dword 6 is the buffer's 1.
        let packed = |root| UserData { index: 1, slot: 2, root, dword: 0, sparse: DWORD };
        let other = UserData { index: 6, slot: 2, root: RootType::Constants, dword: 3, sparse: 9 };
        for root in [RootType::Constants, RootType::Table] {
            let mut data = vec![other, packed(root)];
            take_word("ff6fdf23ce0b9048", &mut data);
            assert_eq!(data, [other, packed(RootType::Other(USER_RAW + 2))]);
        }
        // One the translator already gives a word of its own is not ours, nor is one that is not there.
        let mut hosts = vec![other, packed(RootType::Other(suspect_shader::emit::USER_GROUP_BASE))];
        let kept = hosts.clone();
        take_word("ff6fdf23ce0b9048", &mut hosts);
        assert_eq!(hosts, kept);
        let mut none = vec![other];
        take_word("ff6fdf23ce0b9048", &mut none);
        assert_eq!(none, [other]);
    }

    #[test]
    fn the_programs_words_are_answered_and_no_other_kind_is() {
        for place in 0..PROGRAMS.len() as u32 {
            // The test process runs with the switch unset: always an answer, and never the title's number.
            assert_eq!(word(USER_RAW + place, true), Some(0));
        }
        for kind in [0, USER_RAW - 1, USER_RAW + PROGRAMS.len() as u32, u32::MAX] {
            assert_eq!(word(kind, true), None, "{kind:#x}");
        }
        use suspect_shader::emit::sites::{RTAS_VIEWS, USER_RTAS, sun_shadows::{USER_SUN_RR, USER_SUN_SEED}};
        use suspect_shader::emit::{USER_GROUP_BASE, USER_MEMORY_BASE, USER_PROMO_DELTAS, USER_PROMO_DELTAS_WIDE};
        use suspect_shader::emit::{USER_QUAD_MASK, USER_VIEW_ADDRESS, USER_VIEW_BIAS, USER_ZERO};
        let taken = [
            USER_GROUP_BASE, USER_MEMORY_BASE, USER_PROMO_DELTAS, USER_PROMO_DELTAS_WIDE, USER_QUAD_MASK, USER_VIEW_ADDRESS,
            USER_VIEW_ADDRESS + 1, USER_VIEW_BIAS, USER_ZERO, USER_RTAS, USER_RTAS + u32::from(RTAS_VIEWS) - 1, USER_SUN_RR,
            USER_SUN_SEED,
        ];
        for kind in taken {
            assert_eq!(program(kind), None, "{kind:#x} is another word's");
        }
    }

    fn blended_case(case: &str) -> bool {
        case.starts_with("blended")
    }

    /// In a process of its own, for the variables: the word follows the latch and the grid, and yields to
    /// `SUSPECT_RR_RT_BLEND` but for that variable's own builds of the two filters, which need it with the switch off too.
    #[test]
    fn asked_for_the_word_follows_the_grid_and_yields_to_the_blend() {
        const CASE: &str = "SUSPECT_TEST_RR_DIRECT";
        let Ok(case) = std::env::var(CASE) else {
            for (case, switch, blend) in
                [("half", "1", "off"), ("all", "all", "off"), ("blended", "all", "raw"), ("blended, switch off", "0", "raw")]
            {
                let output = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap()])
                    .env(CASE, case)
                    .env(SWITCH, switch)
                    .env("SUSPECT_RR_RT_BLEND", blend)
                    .env_remove("SUSPECT_RR_RAW")
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{case}: {}", String::from_utf8_lossy(&output.stdout));
            }
            return;
        };
        let (half, full) = match case.as_str() {
            "half" => (RAW, 0),
            "all" => (RAW, RAW),
            _ => (0, 0),
        };
        if blended_case(&case) {
            // Ray Reconstruction denoises: the filters' builds of `raw` are bound, on either grid, and the blur's own.
            crate::gbuffer::watch(true);
            for full_grid in [false, true] {
                crate::rrhit::set_full_res_reflections(full_grid);
                for by_rr in [false, true] {
                    let words = [0, 1, 2].map(|place| word(USER_RAW + place, by_rr));
                    assert_eq!(words, [Some(RAW), Some(0), Some(RAW)], "{case}, full grid {full_grid}, by_rr {by_rr}");
                }
            }
            // It does not: the title's programs are bound.
            crate::gbuffer::watch(false);
        }
        for kind in USER_RAW..USER_RAW + PROGRAMS.len() as u32 {
            crate::rrhit::set_full_res_reflections(false);
            assert_eq!(word(kind, true), Some(half), "{case}");
            assert_eq!(word(kind, false), Some(0), "{case}: a frame of Super Resolution's");
            crate::rrhit::set_full_res_reflections(true);
            assert_eq!(word(kind, true), Some(full), "{case} on the full grid");
        }
    }
}
