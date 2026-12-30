//! What VIctory Suspect adds inside the title, driven by the `[suspect]` options: the crowd and traffic
//! densities, FPS mode, the ray tracing preset and the draw distance scale (`suspect_hle::population`,
//! `suspect_hle::settings::own_fields`), Discord's presence (`suspect_hle::discord`), and the rescue of the
//! sound when Windows refuses the title's spatial output (`suspect_hle::spatial_fallback`).
//!
//! The options reach the title through hooks of build 1.0.2.1 only; on another build they do nothing.

use std::sync::atomic::{AtomicU32, AtomicUsize};

use suspect_game::hooks::Function;

/// Takes the options and places the hooks. Call before the title runs, after the settings are loaded and
/// the edits that move the title's arrays are made.
pub fn install(blake3_hex: &str, base: usize) {
    suspect_hle::settings::own_fields::start();
    population(blake3_hex, base);
    spatial_audio_init(blake3_hex, base);
    suspect_hle::discord::start();
}

static ORIG_PED_DESIRED_SCALE: AtomicUsize = AtomicUsize::new(0);
static ORIG_PED_DENSITY: AtomicUsize = AtomicUsize::new(0);
static ORIG_PED_SCENARIO_DENSITY: AtomicUsize = AtomicUsize::new(0);
static ORIG_VEHICLE_DENSITY: AtomicUsize = AtomicUsize::new(0);
static ORIG_VEHICLE_PARKED_DENSITY: AtomicUsize = AtomicUsize::new(0);

static HOOK_CROWD_CAP: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
static HOOK_CROWD: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
static HOOK_TRAFFIC: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

macro_rules! pop_density_hook {
    ($name:ident, $orig:ident, $scale:ident) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            core::arch::naked_asm!(
                "pushfq",
                "sub rsp, 0x20",
                "call qword ptr [rip + {orig}]",
                "vmulss xmm0, xmm0, dword ptr [rip + {scale}]",
                "add rsp, 0x20",
                "popfq",
                "ret",
                orig = sym $orig,
                scale = sym $scale,
            )
        }
    };
}

pop_density_hook!(ped_desired_scale_hook, ORIG_PED_DESIRED_SCALE, HOOK_CROWD_CAP);
pop_density_hook!(ped_density_hook, ORIG_PED_DENSITY, HOOK_CROWD);
pop_density_hook!(ped_scenario_density_hook, ORIG_PED_SCENARIO_DENSITY, HOOK_CROWD);
pop_density_hook!(vehicle_density_hook, ORIG_VEHICLE_DENSITY, HOOK_TRAFFIC);
pop_density_hook!(vehicle_parked_density_hook, ORIG_VEHICLE_PARKED_DENSITY, HOOK_TRAFFIC);

fn install_population_group(
    specs: &[(&str, &Function, usize, &AtomicUsize)],
    mut place: impl FnMut(&str, &Function, usize, &AtomicUsize) -> bool,
) -> usize {
    specs
        .iter()
        .take_while(|&&(name, f, hook, slot)| place(name, f, hook, slot))
        .count()
}

/// Detours the title's population density getters in the image at `base` so
/// the crowd and traffic density options adjust ambient spawns live (upstream #2563).
fn population(blake3_hex: &str, base: usize) {
    suspect_hle::population::start();
    let Some(p) = suspect_game::population::population(blake3_hex) else {
        tracing::warn!("hook: none for this build (population): the crowd and traffic densities do nothing");
        suspect_hle::population::mark_hooked(false, false);
        return;
    };
    let mut place = |name: &str, f: &Function, hook: usize, slot: &AtomicUsize| -> bool {
        // SAFETY: exact verified prologues in mapped image `base` before title execution starts.
        match unsafe { suspect_loader::detour(base + f.rva, f.entry, f.rip_relative, hook, slot) } {
            Ok(()) => {
                tracing::debug!("hook: {name} at title+{:#x}", f.rva);
                true
            }
            Err(e) => {
                tracing::warn!("hook: {name} at title+{:#x} not placed: {e}", f.rva);
                false
            }
        }
    };
    let crowd_specs = [
        ("ped desired scale", &p.ped_desired_scale, ped_desired_scale_hook as *const () as usize, &ORIG_PED_DESIRED_SCALE),
        ("ped density", &p.ped_density, ped_density_hook as *const () as usize, &ORIG_PED_DENSITY),
        ("ped scenario density", &p.ped_scenario_density, ped_scenario_density_hook as *const () as usize, &ORIG_PED_SCENARIO_DENSITY),
    ];
    let traffic_specs = [
        ("vehicle density", &p.vehicle_density, vehicle_density_hook as *const () as usize, &ORIG_VEHICLE_DENSITY),
        ("vehicle parked density", &p.vehicle_parked_density, vehicle_parked_density_hook as *const () as usize, &ORIG_VEHICLE_PARKED_DENSITY),
    ];
    let crowd_placed = install_population_group(&crowd_specs, &mut place);
    let traffic_placed = install_population_group(&traffic_specs, &mut place);
    let (crowd_ok, traffic_ok) = (crowd_placed == crowd_specs.len(), traffic_placed == traffic_specs.len());
    if !crowd_ok {
        tracing::warn!(
            "hook: crowd population hooks incomplete ({crowd_placed} of {} placed); crowd_density stays at 100%",
            crowd_specs.len()
        );
    }
    if !traffic_ok {
        tracing::warn!(
            "hook: traffic population hooks incomplete ({traffic_placed} of {} placed); traffic_density stays at 100%",
            traffic_specs.len()
        );
    }
    suspect_hle::population::mark_hooked(crowd_ok, traffic_ok);
    suspect_hle::population::set_hook_targets(&HOOK_CROWD_CAP, &HOOK_CROWD, &HOOK_TRAFFIC);
}

/// Detours the title's spatial audio endpoint initializer
/// (`suspect_game::spatial_audio::SpatialAudioInit`) to diagnose COM failures on the
/// default endpoint and fall back to a working spatial render endpoint. The title's own
/// success is returned as it is. `SUSPECT_SPATIAL_FALLBACK=0` leaves the title alone.
/// Ported from upstream v1.3.0 (#3179).
fn spatial_audio_init(blake3_hex: &str, base: usize) {
    if !detour_spatial_audio_init(blake3_hex, base) {
        // `audio_output` acts only through it, and F10 says so.
        suspect_hle::speakers::status::leave_alone();
    }
}

fn detour_spatial_audio_init(blake3_hex: &str, base: usize) -> bool {
    if suspect_core::switch::word("SUSPECT_SPATIAL_FALLBACK", &["0", "off", "1", "on"]).is_some_and(|w| matches!(w, "0" | "off")) {
        tracing::info!("hook: the spatial audio fallback is off (SUSPECT_SPATIAL_FALLBACK=0)");
        return false;
    }
    let Some(spec) = suspect_game::spatial_audio::spatial_audio_init(blake3_hex) else {
        tracing::debug!("hook: none for this build (spatial audio fallback)");
        return false;
    };
    // SAFETY: `spec` is looked up by this image's BLAKE3 hash and no title
    // thread runs yet.
    let placed = unsafe { suspect_hle::spatial_fallback::install(base, spec) };
    match &placed {
        Ok(()) => tracing::info!(
            "hook: spatial audio initializer at title+{:#x} hooked for COM diagnostics and endpoint fallback",
            spec.init.rva
        ),
        Err(e) => tracing::warn!(
            "hook: spatial audio initializer at title+{:#x} not hooked: {e}",
            spec.init.rva
        ),
    }
    placed.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The option for the speakers acts through the detour alone: F10 is told where there is none.
    #[test]
    fn a_build_without_the_sound_hook_is_said_to_the_menu() {
        assert!(!suspect_hle::speakers::status::left_alone());
        spatial_audio_init("no build of the title", 0);
        assert!(suspect_hle::speakers::status::left_alone());
    }
    use std::sync::atomic::Ordering;

    #[test]
    fn a_group_stops_at_the_first_hook_that_cannot_be_placed() {
        let p = suspect_game::population::population(suspect_game::KNOWN_BUILDS[0].blake3).unwrap();
        let slot = AtomicUsize::new(0);
        let specs = [("a", &p.ped_desired_scale, 1, &slot), ("b", &p.ped_density, 2, &slot), ("c", &p.ped_scenario_density, 3, &slot)];
        let mut asked = Vec::new();
        assert_eq!(install_population_group(&specs, |name, _, _, _| { asked.push(name.to_owned()); name != "b" }), 1);
        assert_eq!(asked, ["a", "b"]);
        assert_eq!(install_population_group(&specs, |_, _, _, _| true), 3);
    }

    /// A getter as the title's: `vmovss xmm0, [rip+disp32]; ret`, detoured as in the title, asked before and
    /// after a change of the factor. At 1.0 its result is the same bits.
    #[test]
    fn a_detoured_getter_returns_its_value_times_the_factor() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        const ENTRY: [u8; 8] = [0xC5, 0xFA, 0x10, 0x05, 0xF8, 0, 0, 0];
        // SAFETY: a page of ours: the getter at its start, its value 0x100 in.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as *mut u8;
        assert!(!page.is_null());
        // SAFETY: as above.
        unsafe {
            std::ptr::copy_nonoverlapping(ENTRY.as_ptr(), page, ENTRY.len());
            page.add(ENTRY.len()).write(0xC3);
            page.add(0x100).cast::<f32>().write(0.7);
        }
        let getter = Function { rva: 0, entry: &[0xC5, 0xFA, 0x10, 0x05, 0xF8, 0, 0, 0], rip_relative: &[4] };
        // SAFETY: the page's whole first instruction, run by no other thread.
        unsafe {
            suspect_loader::detour(page as usize, getter.entry, getter.rip_relative, vehicle_density_hook as *const () as usize, &ORIG_VEHICLE_DENSITY)
        }
        .unwrap();
        // SAFETY: a function of no arguments that returns a float.
        let ask: extern "C" fn() -> f32 = unsafe { std::mem::transmute(page) };
        assert_eq!(ask().to_bits(), 0.7_f32.to_bits());
        HOOK_TRAFFIC.store(0.5_f32.to_bits(), Ordering::Release);
        assert_eq!(ask(), 0.35);
        HOOK_TRAFFIC.store(1.0_f32.to_bits(), Ordering::Release);
    }
}
