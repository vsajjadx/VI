//! What `[suspect]`'s FPS mode, ray tracing preset and draw distance scale put into the title's settings
//! block. Ported from VIctory Suspect 1.2.0 (`apply_fps_mode`, `apply_rt_preset`, `apply_draw_scale`).
//!
//! The settings' own pass over the block asks [`unset`] for the fields nobody set and writes the answer:
//! nothing here writes to the block, so each field has one writer. Which value a field gets, the first
//! that applies:
//!
//! 1. its own row, its `[raw_block]` key or its variable (a graphics preset writes those too; choosing 2 or 3
//!    afterwards takes them out of the file, `suspect_settings_core::presets::clear_governed`);
//! 2. FPS mode;
//! 3. the ray tracing preset (it shares no field with FPS mode);
//! 4. the draw distance scale, over the title's value, or over `[graphics] view_distance` where that
//!    stands in for it. Of the small objects left out by it and by FPS mode, the larger size counts;
//! 5. `[graphics] view_distance`, then the title's own value.
//!
//! The engine's holds (`super::floor`: the sun's ray-traced shadows at Low, reflections at Ultra with raw
//! reflections; and local shadows that booted without their pool) come after all of them. So with
//! `ray_tracing = "lite"` the sun's ray-traced shadows stay at Low unless `SUSPECT_RT_SUN_ABOVE_LOW=1`.
//!
//! Lite never asks for more than the title's own value: a Series S has its structures at Low, and Medium there
//! means more detail in the same 250 MiB of structure memory (title+0x325e740).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use super::own;

/// One strength of FPS mode: the part of the people and of the cars kept, and the title's fields it sets.
struct FpsPreset {
    people: f32,
    cars: f32,
    sets: &'static [(&'static str, f64)],
}

const FPS_FIELDS: &[(&str, f64)] =
    &[("local_shadow_quality", 0.0), ("reflection_quality", 0.0), ("mirror_quality", 0.0), (SMALL_CULL, 1.0)];
/// `fps_mode` on, then max.
const FPS_MODES: [FpsPreset; 2] = [
    FpsPreset { people: 0.6, cars: 0.6, sets: FPS_FIELDS },
    FpsPreset { people: 0.35, cars: 0.4, sets: FPS_FIELDS },
];

/// The title's ray-tracing fields a preset below full sets: the key, the value for off, the value for lite.
const RT_FIELDS: [(&str, f64, f64); 5] = [
    ("rt_directional_shadows", 0.0, 1.0),
    ("rt_local_shadows", 0.0, 0.0),
    ("rt_lod_light_shadows", 0.0, 0.0),
    ("rt_dynamic_shadows", 0.0, 1.0),
    ("bvh_quality", 0.0, 1.0),
];

const LOD: &str = "lod_scale";
const GRASS: &str = "grass_lod";
const SMALL_CULL: &str = "small_cull_threshold";
/// The fields the draw distance scale governs.
pub(super) const DRAW_FIELDS: [&str; 3] = [LOD, GRASS, SMALL_CULL];

/// The options' values for the block.
#[derive(Clone, Copy, Default)]
struct Wants {
    /// 0 off, else the index in [`FPS_MODES`] and one.
    fps: usize,
    /// 0 full, 1 off, 2 lite.
    rt: usize,
    /// `None` at 100%.
    scale: Option<f64>,
}

impl Wants {
    fn unset(&self, key: &str, title: Option<f64>, view_distance: Option<f64>) -> Option<f64> {
        let fps = self.fps.checked_sub(1).and_then(|i| FPS_MODES.get(i)).and_then(|p| field(p.sets, key));
        let scaled = self.scale.and_then(|scale| {
            let base = if key == LOD { view_distance.or(title) } else { title };
            scaled(key, base?, scale)
        });
        if key == SMALL_CULL {
            return fps.into_iter().chain(scaled).reduce(f64::max);
        }
        let rt = RT_FIELDS.iter().find(|f| f.0 == key).and_then(|f| match self.rt {
            1 => Some(f.1),
            2 => Some(title.map_or(f.2, |own| f.2.min(own))),
            _ => None,
        });
        fps.or(rt).or(scaled)
    }
}

fn field(sets: &[(&str, f64)], key: &str) -> Option<f64> {
    sets.iter().find(|(name, _)| *name == key).map(|&(_, value)| value)
}

/// `base` for `key` with the draw distance `scale` in it: the object and grass distances and, inversely
/// and below 100% only, the size under which small objects are left out.
fn scaled(key: &str, base: f64, scale: f64) -> Option<f64> {
    match key {
        LOD if base > 0.0 => Some((base * scale).clamp(base.min(0.5), 4.0)),
        GRASS if base > 0.0 => Some((base * scale).clamp(0.10, 4.0)),
        SMALL_CULL if scale < 1.0 && base > 0.0 => Some((base / scale).min(4.0)),
        SMALL_CULL if scale < 1.0 => Some(((1.0 - scale) * 2.5).clamp(0.0, 4.0)),
        _ => None,
    }
}

static FPS: AtomicUsize = AtomicUsize::new(0);
static RT: AtomicUsize = AtomicUsize::new(0);
/// The draw distance scale's bits (0: none).
static SCALE: AtomicU64 = AtomicU64::new(0);
/// The draw distance tried now in place of the option's, its bits (0: none).
static TRIAL: AtomicU64 = AtomicU64::new(0);
/// The scale changed while the title runs: [`super::asking`] gives the title its fields again.
static CHANGED: AtomicBool = AtomicBool::new(false);
/// Every value given to a field, so that one read back from the title's block is not taken for the title's.
static GIVEN: Mutex<Vec<(&'static str, f32)>> = Mutex::new(Vec::new());

fn wants() -> Wants {
    let scale = match TRIAL.load(Ordering::Acquire) {
        0 => SCALE.load(Ordering::Acquire),
        trial => trial,
    };
    Wants {
        fps: FPS.load(Ordering::Relaxed),
        rt: RT.load(Ordering::Relaxed),
        // (100% tried is no scale, and not no trial.)
        scale: (scale != 0).then(|| f64::from_bits(scale)).filter(|&scale| scale != 1.0),
    }
}

/// Takes the options at the start, before the title runs, and follows the live one from then on.
pub fn start() {
    let mode = own::number("fps_mode") as usize;
    FPS.store(mode, Ordering::Relaxed);
    if let Some(preset) = mode.checked_sub(1).and_then(|i| FPS_MODES.get(i)) {
        crate::population::set_fps_mode(Some((preset.people, preset.cars)));
    }
    RT.store(match own::get("ray_tracing") { "off" => 1, "lite" => 2, _ => 0 }, Ordering::Relaxed);
    own::on_change("draw_scale", |def, word| {
        let scale = def.number(word).filter(|&scale| scale != 1.0);
        SCALE.store(scale.map_or(0, f64::to_bits), Ordering::Release);
        CHANGED.store(true, Ordering::Release);
    });
    // The title has no block yet: its first apply takes the scale.
    CHANGED.store(false, Ordering::Release);
}

/// What these options put in the field `key`, whose title value is `title`, when nobody set it.
/// `view_distance` is what `[graphics] view_distance` asks for the object distance.
pub(super) fn unset(key: &str, title: Option<f64>, view_distance: Option<f64>) -> Option<f64> {
    wants().unset(key, title, view_distance)
}

/// The title's own value of `key`, whose block now holds `was`: `known`, the one read before, while the
/// block holds one of ours.
pub(super) fn title_value(key: &str, was: f64, known: Option<f64>) -> f64 {
    let given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    title_value_of(&given, key, was, known)
}

fn title_value_of(given: &[(&'static str, f32)], key: &str, was: f64, known: Option<f64>) -> f64 {
    known.filter(|_| given.iter().any(|&(name, value)| name == key && value == was as f32)).unwrap_or(was)
}

/// `value` of these options goes into the block for `key`.
pub(super) fn give(key: &'static str, value: f64) {
    let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    if !given.contains(&(key, value as f32)) {
        given.push((key, value as f32));
    }
}

/// Tries a draw distance over the option's, which stays as it is; `None` gives it back. The title has it from its
/// next frame, when [`changed`] is false again.
pub(crate) fn try_draw_scale(scale: Option<f64>) {
    let bits = scale.map_or(0, f64::to_bits);
    if TRIAL.swap(bits, Ordering::AcqRel) != bits {
        CHANGED.store(true, Ordering::Release);
    }
}

#[cfg(test)]
pub(crate) fn tried() -> Option<f64> {
    Some(TRIAL.load(Ordering::Acquire)).filter(|&bits| bits != 0).map(f64::from_bits)
}

/// Whether the title has yet to take the scale.
pub(crate) fn changed() -> bool {
    CHANGED.load(Ordering::Acquire)
}

/// Whether the scale changed since the last call.
pub(super) fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::AcqRel)
}

/// The options in force, for the log's line of the first apply.
pub(super) fn in_force() -> Vec<String> {
    let w = wants();
    let mut all = Vec::new();
    if let Some(p) = w.fps.checked_sub(1).and_then(|i| FPS_MODES.get(i)) {
        all.push(format!("FPS mode (people {}%, cars {}%)", (p.people * 100.0).round(), (p.cars * 100.0).round()));
    }
    if w.rt != 0 {
        all.push(format!("ray tracing preset {}", if w.rt == 1 { "off" } else { "lite" }));
    }
    all.extend(w.scale.map(|_| scale_text()));
    all
}

/// The scale as the log says it.
pub(super) fn scale_text() -> String {
    format!("draw distance scale {}%", (wants().scale.unwrap_or(1.0) * 100.0).round())
}

#[cfg(test)]
pub(super) mod tests {
    use suspect_game::settings::{BLOCK_SIZE, SETTINGS, Target};

    use super::super::{Opt, State, applying, asking, file, get, put, state, store};
    use super::*;

    const NONE: Wants = Wants { fps: 0, rt: 0, scale: None };

    #[test]
    fn every_field_is_one_of_the_titles_and_none_is_touched_at_the_defaults() {
        let keys = FPS_FIELDS.iter().map(|f| f.0).chain(RT_FIELDS.iter().map(|f| f.0)).chain(DRAW_FIELDS);
        for key in keys {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("no field {key}"));
            assert!(matches!(def.target, Target::Field { .. }), "{key}");
            assert_eq!(NONE.unset(key, Some(1.0), None), None, "{key}");
        }
        for (option, words) in [("fps_mode", ["off", "on", "max"]), ("ray_tracing", ["full", "off", "lite"])] {
            let def = suspect_settings_core::own::find(option).unwrap();
            assert_eq!(def.default, words[0]);
            assert!(words.iter().all(|word| def.word(word).is_some()), "{option}");
        }
        assert_eq!(suspect_settings_core::own::find("draw_scale").unwrap().number("100%"), Some(1.0));
    }

    #[test]
    fn low_draw_scale_floors_objects_but_keeps_scaling_grass_and_culling() {
        for scale in [0.2, 0.3, 0.4, 0.5, 0.7] {
            let w = Wants { scale: Some(scale), ..NONE };
            for (key, title, expected) in
                [(LOD, 1.0, scale.max(0.5)), (GRASS, 1.0, scale), (SMALL_CULL, 0.5, 0.5 / scale)]
            {
                assert!((w.unset(key, Some(title), None).unwrap() - expected).abs() < 1e-6, "{key} at {scale}");
            }
        }
        let far = Wants { scale: Some(1.5), ..NONE };
        assert_eq!(far.unset(LOD, Some(1.0), None), Some(1.5));
        assert_eq!(far.unset(SMALL_CULL, Some(0.5), None), None, "a longer distance leaves the small objects alone");
        assert_eq!(far.unset(LOD, None, None), None, "the title's value is not known yet");
    }

    #[test]
    fn the_draw_scale_multiplies_the_view_distance_that_stands_in_for_the_titles() {
        let w = Wants { scale: Some(0.8), ..NONE };
        assert!((w.unset(LOD, Some(1.0), Some(1.25)).unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(w.unset(GRASS, Some(1.0), Some(1.25)), Some(0.8), "the view distance is the objects' alone");
        assert_eq!(NONE.unset(LOD, Some(1.0), Some(1.25)), None, "left to the view distance");
    }

    #[test]
    fn fps_mode_and_the_draw_scale_leave_out_the_larger_of_their_small_objects() {
        let both = |scale| Wants { fps: 1, rt: 0, scale };
        assert_eq!(both(None).unset(SMALL_CULL, Some(0.5), None), Some(1.0));
        assert_eq!(both(Some(0.2)).unset(SMALL_CULL, Some(0.5), None), Some(2.5));
        assert_eq!(both(Some(0.8)).unset(SMALL_CULL, Some(0.5), None), Some(1.0));
    }

    #[test]
    fn the_ray_tracing_preset_sets_its_five_fields_below_full_only() {
        for (key, off, lite) in RT_FIELDS {
            let at = |rt| Wants { rt, ..NONE }.unset(key, Some(2.0), None);
            assert_eq!((at(0), at(1), at(2)), (None, Some(off), Some(lite)), "{key}");
        }
    }

    #[test]
    fn lite_never_asks_for_more_ray_tracing_than_the_title_does() {
        let lite = |key, title| Wants { rt: 2, ..NONE }.unset(key, title, None);
        // The values of a Series S (packaging/runtime/bin/presets/series-s-own.txt).
        for (key, own) in [("rt_directional_shadows", 0.0), ("rt_local_shadows", 0.0), ("rt_lod_light_shadows", 0.0), ("rt_dynamic_shadows", 1.0), ("bvh_quality", 0.0)] {
            assert_eq!(lite(key, Some(own)), Some(own), "{key}");
        }
        assert_eq!(lite("bvh_quality", Some(3.0)), Some(1.0));
        assert_eq!(lite("bvh_quality", None), Some(1.0), "the title's value is not known yet");
    }

    #[test]
    fn a_value_of_ours_read_back_is_not_the_titles_and_another_is() {
        let given = [(GRASS, 0.8f32), (GRASS, 0.5)];
        assert_eq!(title_value_of(&given, GRASS, f64::from(0.8f32), Some(1.0)), 1.0);
        assert_eq!(title_value_of(&given, GRASS, 0.5, Some(1.0)), 1.0, "a copy the title kept from before");
        assert_eq!(title_value_of(&given, GRASS, 0.7, Some(1.0)), 0.7, "the title changed it");
        assert_eq!(title_value_of(&given, LOD, 0.5, Some(1.0)), 0.5, "another field");
        assert_eq!(title_value_of(&given, GRASS, 0.5, None), 0.5, "the first reading");
    }

    /// The whole way of a player's options through the title's block, in a process of its own (the
    /// settings and the options are one for the process).
    #[test]
    fn the_options_reach_the_titles_block_and_fields_set_by_hand_stay() {
        const CHILD: &str = "SUSPECT_TEST_OWN_FIELDS";
        const NAME: &str = "settings::own_fields::tests::the_options_reach_the_titles_block_and_fields_set_by_hand_stay";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let doc = suspect_settings_core::toml::UnifiedDoc::parse(
            "[suspect]\nfps_mode = \"max\"\nray_tracing = \"lite\"\ndraw_scale = \"50%\"\n",
        );
        own::start(&doc);
        start();
        let mine = |def: &suspect_game::settings::Setting| (def.key == "mirror_quality").then_some(2);
        *state() = Some(State {
            path: std::path::PathBuf::new(),
            file: file::File::parse(""),
            opts: SETTINGS
                .iter()
                .map(|def| Opt { def, wanted: mine(def), running: mine(def), launch_value: None, queued: None, title: None, env: None })
                .collect(),
            store: store::Store::default(),
            manager: Some(&TEST_MANAGER),
            live: true,
            applied: false,
        });
        let target = |key: &str| SETTINGS.iter().find(|s| s.key == key).unwrap().target;
        let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
        let block = copy.as_mut_ptr().cast::<u8>();
        // SAFETY: our block, BLOCK_SIZE bytes, on this thread only.
        let read = |key: &str| unsafe { get(block, target(key)) }.unwrap();
        for (key, title) in [
            (LOD, 1.0), (GRASS, 1.0), (SMALL_CULL, 0.5), ("local_shadow_quality", 2.0), ("reflection_quality", 2.0),
            ("mirror_quality", 1.0), ("rt_directional_shadows", 2.0), ("rt_local_shadows", 1.0),
            ("rt_dynamic_shadows", 1.0), ("bvh_quality", 2.0),
        ] {
            // SAFETY: as above.
            unsafe { put(block, target(key), title) };
        }
        // A second apply of the block with our values in it does not scale them again.
        for _ in 0..2 {
            // SAFETY: as above.
            unsafe { applying(block) };
            assert_eq!((read(LOD), read(GRASS), read(SMALL_CULL)), (0.5, 0.5, 1.0));
            assert_eq!((read("local_shadow_quality"), read("reflection_quality")), (0.0, 0.0));
            assert_eq!(read("mirror_quality"), 2.0, "set by hand");
            assert_eq!(read("rt_directional_shadows"), 0.0, "held at Low by the engine");
            assert_eq!((read("rt_local_shadows"), read("rt_dynamic_shadows"), read("bvh_quality")), (0.0, 1.0, 1.0));
        }

        // The scale changed while the title runs: the title's manager is given the fields again, from
        // the title's own values.
        let mut manager = vec![0u128; 1024];
        let at = manager.as_mut_ptr() as usize;
        let vtable = [taken as *const () as usize; 1];
        // SAFETY: our stand-in for the manager, with its table and its current block.
        unsafe {
            (at as *mut usize).write(vtable.as_ptr() as usize);
            std::ptr::copy_nonoverlapping(block, (at + TEST_MANAGER.current_at) as *mut u8, BLOCK_SIZE);
        }
        for (word, lod, grass, cull) in [("20%", 0.5, 0.2, 2.5), ("100%", 1.0, 1.0, 1.0), ("150%", 1.5, 1.5, 1.0)] {
            assert!(own::set("draw_scale", word));
            // SAFETY: as above.
            unsafe { asking(at) };
            let taken = TAKEN.lock().unwrap().take().unwrap_or_else(|| panic!("{word} was not given"));
            // SAFETY: the copy the manager took, BLOCK_SIZE bytes.
            let given = |key: &str| unsafe { get(taken.as_ptr(), target(key)) }.unwrap();
            for (key, expected) in [(LOD, lod), (GRASS, grass), (SMALL_CULL, cull)] {
                assert!((given(key) - expected).abs() < 1e-6, "{key} at {word}: {}", given(key));
            }
            // SAFETY: as above.
            unsafe { asking(at) };
            assert!(TAKEN.lock().unwrap().is_none(), "given once");
            // The title then applies the block it was given.
            let mut next = taken;
            // SAFETY: as above.
            unsafe { applying(next.as_mut_ptr()) };
            // SAFETY: as above.
            assert!((unsafe { get(next.as_ptr(), target(GRASS)) }.unwrap() - grass).abs() < 1e-6, "{word}");
        }

        // A distance tried over the option's, which never changes; then the option's again.
        let given = || {
            // SAFETY: as above.
            unsafe { asking(at) };
            assert!(!changed(), "the title has it");
            // SAFETY: the copy the manager took, BLOCK_SIZE bytes.
            TAKEN.lock().unwrap().take().map(|taken| [LOD, GRASS].map(|key| unsafe { get(taken.as_ptr(), target(key)) }.unwrap() as f32))
        };
        assert!(own::set("draw_scale", "60%"));
        assert_eq!(given(), Some([0.6, 0.6]));
        for (tried, expected) in [(Some(0.5), [0.5, 0.5]), (Some(1.0), [1.0, 1.0]), (None, [0.6, 0.6])] {
            try_draw_scale(tried);
            assert!(changed());
            assert_eq!((given(), own::get("draw_scale")), (Some(expected), "60%"), "{tried:?}");
            try_draw_scale(tried);
            assert_eq!(given(), None, "tried once");
        }
        assert!(super::super::draw_scale_counts());
        for key in DRAW_FIELDS {
            let mut state = state();
            let o = state.as_mut().unwrap().opts.iter_mut().find(|o| o.def.key == key).unwrap();
            (o.wanted, o.running) = (Some(0), Some(0));
            drop(state);
            assert_eq!(super::super::draw_scale_counts(), key != SMALL_CULL, "with {key} set by hand too");
        }
    }

    /// The title's Series S sharpness through its block, in a process of its own as well: out while an upscaler of
    /// ours is in use, back with the title's, and the player's own value stays.
    #[test]
    fn the_titles_sharpness_is_left_out_under_our_upscalers_and_the_players_stays() {
        const CHILD: &str = "SUSPECT_TEST_MIP_BIAS";
        const NAME: &str = "settings::own_fields::tests::the_titles_sharpness_is_left_out_under_our_upscalers_and_the_players_stays";
        if std::env::var_os(CHILD).is_none() {
            let status =
                std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", NAME]).env(CHILD, "1").status().unwrap();
            assert!(status.success());
            return;
        }
        use super::super::{MIP_BIAS, UPSCALED};
        *state() = Some(State {
            path: std::path::PathBuf::new(),
            file: file::File::parse(""),
            opts: SETTINGS
                .iter()
                .map(|def| Opt { def, wanted: None, running: None, launch_value: None, queued: None, title: None, env: None })
                .collect(),
            store: store::Store::default(),
            manager: Some(&TEST_MANAGER),
            live: true,
            applied: false,
        });
        let at = SETTINGS.iter().position(|s| s.key == MIP_BIAS).unwrap();
        let target = SETTINGS[at].target;
        // What the title's block holds after an apply of `block`.
        let applied = |block: &mut Vec<u128>| {
            let block = block.as_mut_ptr().cast::<u8>();
            // SAFETY: our block, BLOCK_SIZE bytes, on this thread only.
            unsafe {
                applying(block);
                get(block, target).unwrap()
            }
        };
        let series_s = || {
            let mut block = vec![0u128; BLOCK_SIZE.div_ceil(16)];
            // SAFETY: as above.
            unsafe { put(block.as_mut_ptr().cast(), target, -1.5) };
            block
        };
        UPSCALED.set(Some(true));
        let mut block = series_s();
        for _ in 0..3 {
            assert_eq!(applied(&mut block), 0.0);
            assert_eq!(state().as_ref().unwrap().opts[at].title, Some(-1.5), "our 0 read back is not the title's");
        }

        // The upscaler is changed in play, to the title's and back.
        let mut manager = vec![0u128; 1024];
        let address = manager.as_mut_ptr() as usize;
        let vtable = [taken as *const () as usize; 1];
        // SAFETY: our stand-in for the manager, with its table and its current block.
        unsafe {
            (address as *mut usize).write(vtable.as_ptr() as usize);
            std::ptr::copy_nonoverlapping(
                block.as_ptr().cast::<u8>(),
                (address + TEST_MANAGER.current_at) as *mut u8,
                BLOCK_SIZE,
            );
        }
        for (upscaled, expected) in [(false, -1.5), (true, 0.0)] {
            UPSCALED.set(Some(upscaled));
            // Whoever changed it, the title's next frame sees it.
            // SAFETY: as above.
            unsafe { asking(address) };
            let given = TAKEN.lock().unwrap().take().expect("given to the title");
            // SAFETY: the copy the manager took, BLOCK_SIZE bytes.
            assert_eq!(unsafe { get(given.as_ptr(), target) }, Some(expected), "{upscaled}");
            // SAFETY: as above.
            unsafe { asking(address) };
            assert!(TAKEN.lock().unwrap().is_none(), "given once");
        }

        // The player's own value stays, and a change of the upscaler does not touch it.
        let (pick, own) = SETTINGS[at].choices.iter().enumerate().find(|(_, c)| c.value < 0.0).map(|(i, c)| (i, c.value)).unwrap();
        {
            let mut state = state();
            let o = &mut state.as_mut().unwrap().opts[at];
            (o.wanted, o.running) = (Some(pick), Some(pick));
        }
        assert!((applied(&mut series_s()) - own).abs() < 1e-6);
        UPSCALED.set(Some(false));
        // SAFETY: as above.
        unsafe { asking(address) };
        assert!(TAKEN.lock().unwrap().is_none());
    }

    static TAKEN: Mutex<Option<Vec<u8>>> = Mutex::new(None);

    extern "system" fn taken(_manager: usize, block: usize) -> u8 {
        // SAFETY: the copy of a block the settings hand over.
        let bytes = unsafe { std::slice::from_raw_parts(block as *const u8, BLOCK_SIZE) }.to_vec();
        *TAKEN.lock().unwrap() = Some(bytes);
        1
    }

    pub(in crate::settings) static TEST_MANAGER: suspect_game::hooks::SettingsManager = {
        const NEVER: suspect_game::hooks::Function = suspect_game::hooks::Function { rva: 0, entry: &[], rip_relative: &[] };
        suspect_game::hooks::SettingsManager {
            apply: NEVER,
            update: NEVER,
            needs_update: NEVER,
            current_at: 0x100,
            pending_flag_at: 0x40,
            restart_flag_at: 0x41,
            set_slot: 0,
        }
    };
}
