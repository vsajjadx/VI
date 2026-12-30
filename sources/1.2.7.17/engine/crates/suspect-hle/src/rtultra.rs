//! RT Ultra: native tuning and correctness guards for the title's ray-traced reflections,
//! global illumination, and local shadows (RT Ultra quality preset overrides, GPL-3.0-or-later,
//! verified against retail build b99f876b).
//!
//! Three independent layers:
//! - **Always-on Q3 guards (bug fixes, never disabled):** patches the 5 degenerate `[1, 1, 1, 1]`
//!   roughness/remap vectors (`1 / (e1 - e0) = NaN`), keeps `+0x6B4DF58` (`SR_UPSCALE`) synchronized
//!   with active GI tier (eliminates the 8x8 blue/purple dot grid on cars/metal), and clears
//!   aliased tile-list pointers before `SR_DESTROY` (`+0x358D170`) to prevent double-free crashes.
//! - **Experimental RT (`SUSPECT_RT_EXPERIMENTAL=default|on|off`):** strictly opt-in; off when unset
//!   or `default`/`auto` (always-on Q3/NaN/SR_DESTROY guards remain active); only `on`/`1`/`true`
//!   enables Q2+/Q3 experimental RT.
//! - **Live denoiser preset (`SUSPECT_RT_ULTRA=auto|crisp|max|raw|rr|off`):** off when unset (always-on
//!   Q3/SR_DESTROY crash guards remain active); `auto`/`crisp`/`max`/`raw`/`rr` opt into tuning.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::{Acquire, Relaxed, Release, SeqCst}};

// Retail build ray-tracing quality table (stride 0x100): High (Q2) and Ultra (Q3) rows.
const Q2: usize = 0x06B4_D960;
const Q3: usize = 0x06B4_DA60;
const Q3_PROBE_SPACING: usize = Q3;
const Q3_PROBE_MULT: usize = Q3 + 0x04;
const Q3_PROBE_SCALE: usize = Q3 + 0x0C;
const Q3_CAPS: [usize; 3] = [Q3 + 0x2C, Q3 + 0x30, Q3 + 0x38];
const Q3_ROUGH: [usize; 2] = [Q3 + 0x60, Q3 + 0x70];
const Q3_REMAP: [usize; 3] = [Q3 + 0x80, Q3 + 0x90, Q3 + 0xA0];
const LIVE_ROUGH: [usize; 3] = [0x06B4_DF70, 0x06B4_DF80, 0x06B4_DF90];
const LIVE_REMAP: [usize; 3] = [0x0876_E160, 0x0876_E170, 0x0876_E180];
const GI_TIER: usize = 0x06B4_DEF4;
const SR_UPSCALE: usize = 0x06B4_DF58;
// The spacing the title aims its screen probes at (32 as shipped), and the one of the probes whose maps it has made.
const PROBE_CLAMP: usize = 0x06B4_DC88;
const PROBE_SPACING_NOW: usize = 0x06B4_DC84;
const STOCK_PROBE_CLAMP: i32 = 32;
// `SR_RESET` goes on only while this byte is 1, and then takes the level of global illumination from its first
// argument at `RESET_GI_TIER`; it keeps it in `GI_TIER` at its end.
const SR_RESET_RUNS: usize = 0x0876_E10C;
const RESET_GI_TIER: usize = 0x58;
const TILE_BUF_A: usize = 0x0876_E640;
const TILE_VIEW_A: usize = 0x0876_E660;
const TILE_BUF_B: usize = 0x0876_E680;
const TILE_VIEW_B: usize = 0x0876_E6A0;
const SR_RESET: usize = 0x01EE_A9E0;
const SR_RESET_ENTRY: [u8; 7] = [0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
const SR_FRAME_UPDATE: usize = 0x0022_AEE0;
const SR_FRAME_UPDATE_ENTRY: [u8; 6] = [0x56, 0x53, 0x48, 0x83, 0xEC, 0x28];
const SR_DESTROY: usize = 0x0358_D170;
const SR_DESTROY_ENTRY: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28,
];
// Stochastic reflections.
const SR_MIN_ALPHA2: usize = 0x06B4_DF00;
const SR_CAP1: usize = 0x06B4_DF18;
const SR_CAP2: usize = 0x06B4_DF1C;
const SR_DENOISE: usize = 0x06B4_DF28;
const SR_MIN_BLEND: usize = 0x06B4_DF40;
const SR_RAMP: usize = 0x06B4_DF48;
const SR_TRACE4: usize = 0x06B4_E010;
const SR_SPATIAL: usize = 0x06B4_E030;
// RT global illumination.
const GI_SCREEN_WEIGHT: usize = 0x06B4_DC94;
const GI_SCREEN_HYST: usize = 0x06B4_DC98;
const GI_HYST1: usize = 0x06B4_DD94;
const GI_HYST2: usize = 0x06B4_DD9C;
const GI_ITERS: usize = 0x06B4_DE20;
const GI_BATCH: usize = 0x06B4_DE24;
const GI_HYST3: usize = 0x06B4_DE28;
// RT local shadows.
const LS_BLEND: usize = 0x06B5_31DC;
const LS_BASE1: usize = 0x06B5_321C;
const LS_BASE2: usize = 0x06B5_3224;

const STOCK_MIN_ALPHA2: [f32; 2] = [0.025, 0.05];
const STOCK_TRACE4: [f32; 4] = [75.0, 150.0, 75.0, 75.0];
const STOCK_LS: [f32; 3] = [1.0, 0.25, 0.75];
const SAFE_ROUGH: [f32; 4] = [1.0, 2.0, 1.0, 1.0];
const SAFE_REMAP: [f32; 4] = [0.0, 0.25, 0.0, 0.0];

#[cfg(test)]
const NVIDIA_VENDOR_ID: u32 = 0x10DE;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tune {
    denoise: bool,
    spatial: i32,
    cap: i32,
    ramp: f32,
    min_blend: f32,
    min_alpha_scale: f32,
    trace_scale: f32,
    screen_hyst: f32,
    screen_weight: f32,
    hyst: [f32; 3],
    iters: i32,
    batch: u32,
    ls: [f32; 3],
}

/// 2.0 default: 2-pass reflection denoiser, 1.5x trace distance, faster GI response.
const CRISP: Tune = Tune {
    denoise: true,
    spatial: 2,
    cap: 2,
    ramp: 3.0,
    min_blend: 0.15,
    min_alpha_scale: 2.0,
    trace_scale: 1.5,
    screen_hyst: 0.94,
    screen_weight: 5.0,
    hyst: [0.94, 0.90, 0.90],
    iters: 1,
    batch: 12,
    ls: STOCK_LS,
};

/// 1.x aggressive tuning preset.
const MAX: Tune = Tune {
    denoise: true,
    spatial: 1,
    cap: 1,
    ramp: 2.0,
    min_blend: 0.25,
    min_alpha_scale: 3.0,
    trace_scale: 3.0,
    screen_hyst: 0.86,
    screen_weight: 3.5,
    hyst: [0.90, 0.82, 0.85],
    iters: 3,
    batch: 24,
    ls: [0.88, 0.35, 0.82],
};

/// 2.0 raw bypass: reflection denoisers disabled, 1 sample straight to upscaler/RR.
const RAW: Tune = Tune {
    denoise: false,
    spatial: 0,
    cap: 1,
    ramp: 1.5,
    min_blend: 0.30,
    min_alpha_scale: 4.0,
    trace_scale: 1.5,
    screen_hyst: 0.94,
    screen_weight: 5.0,
    hyst: [0.94, 0.90, 0.90],
    iters: 1,
    batch: 12,
    ls: STOCK_LS,
};

const RR_LIGHT: Tune = Tune {
    denoise: true,
    spatial: 1,
    cap: 1,
    ramp: 2.0,
    min_blend: 0.25,
    min_alpha_scale: 3.0,
    trace_scale: 1.0,
    screen_hyst: 0.995,
    screen_weight: 8.0,
    hyst: [0.995, 0.95, 0.95],
    iters: 1,
    batch: 8,
    ls: STOCK_LS,
};

const NAMES: [&str; 5] = ["off", "crisp", "max", "raw", "auto"];

/// Parses `SUSPECT_RT_ULTRA`: 0 off/stock/keep (default when unset), 1 crisp, 2 max, 3 raw/rr, 4 auto (Crisp).
pub(crate) fn parse_mode(value: Option<&str>) -> u32 {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("off" | "0" | "false" | "stock" | "keep") => 0,
        Some("auto") => 4,
        Some("crisp") => 1,
        Some("max") => 2,
        Some("raw" | "rr") => 3,
        Some(other) => {
            tracing::warn!("SUSPECT_RT_ULTRA={other}: expected auto, crisp, max, raw, rr, stock, keep, or off; leaving off");
            0
        }
    }
}

pub(crate) fn explicit_env_set(value: Option<&str>) -> bool {
    value
        .map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| !v.is_empty() && !matches!(v.as_str(), "off" | "0" | "false"))
}

fn explicit_mode_configured() -> bool {
    static EXPLICIT: OnceLock<bool> = OnceLock::new();
    *EXPLICIT.get_or_init(|| explicit_env_set(std::env::var("SUSPECT_RT_ULTRA").ok().as_deref()))
}

fn mode() -> u32 {
    static MODE: OnceLock<u32> = OnceLock::new();
    *MODE.get_or_init(|| parse_mode(std::env::var("SUSPECT_RT_ULTRA").ok().as_deref()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RrDenoiser {
    Stock,
    Light,
    Raw,
}

fn parse_rr_denoiser(value: Option<&str>) -> RrDenoiser {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("light") => RrDenoiser::Light,
        Some("raw") => RrDenoiser::Raw,
        _ => RrDenoiser::Stock,
    }
}

fn rr_denoiser() -> RrDenoiser {
    static ASKED: OnceLock<RrDenoiser> = OnceLock::new();
    *ASKED.get_or_init(|| parse_rr_denoiser(std::env::var("SUSPECT_RR_DENOISER").ok().as_deref()))
}

/// The screen probes Ultra can have, narrowest first: the side of one in pixels, and the multiplier and scale that go
/// with it in the row. The title's own is the first, and the last is the row it has for High.
const PROBE_ROWS: [(i32, i32, f32); 3] = [(8, 1, 4.0), (16, 2, 2.0), (32, 4, 2.0)];

/// The side Ultra has unless the player asks for another. It is no row of the title's table, which has 32 pixels and a
/// multiplier of 4 for High and 8 and 1 for Ultra: it is the one of Fidelity, finer than High's, with four times the
/// cells. 2.2.0 took it for High's own; 32, Ultra's side up to 2.1.0, is that.
const DEFAULT_SIDE: i32 = 16;

/// The screen probes the title can tell apart. Its ray-binning record names a probe by 16 bits
/// (`CS_ScreenProbes_GenerateRayBins` writes `ray << 16 | probe`, and the programs that trace the bins read
/// `record & 0xffff`). Past that count those of the lower part of the picture are filed under those of the top, and it
/// goes dark: 8-pixel probes at 3840x2160 are 129,600.
const MOST_PROBES: u64 = 1 << 16;

fn parse_q3_side(value: Option<&str>) -> i32 {
    match value.map(str::trim) {
        None | Some("") => DEFAULT_SIDE,
        Some(asked) => match asked.parse() {
            Ok(side) if PROBE_ROWS.iter().any(|&(row, ..)| row == side) => side,
            _ => {
                tracing::warn!("SUSPECT_RT_Q3_PROBES={asked}: expected 32, 16, or 8; defaulting to {DEFAULT_SIDE}");
                DEFAULT_SIDE
            }
        },
    }
}

/// The probes of `side` pixels that a picture of the render size holds, counted by rows as the title counts them.
fn probe_count(side: i32, [width, height]: [u32; 2]) -> u64 {
    let side = side.max(1) as u32;
    u64::from(width.div_ceil(side)) * u64::from(height.div_ceil(side))
}

/// The narrowest probes from `asked` up of which the picture holds [`MOST_PROBES`] at most. No size is known before the
/// title's first frame reset: then never narrower than the default, and the reset writes the row again.
fn side_within(asked: i32, render: Option<[u32; 2]>) -> i32 {
    let Some(render) = render else { return asked.max(DEFAULT_SIDE) };
    let sides = PROBE_ROWS.iter().map(|&(side, ..)| side);
    sides.clone().filter(|&side| side >= asked).find(|&side| probe_count(side, render) <= MOST_PROBES).or(sides.max()).unwrap_or(asked)
}

/// Ultra's row of screen probes at the render size the title's next frames have.
fn q3_probes() -> (i32, i32, f32) {
    static ASKED: OnceLock<i32> = OnceLock::new();
    static GUARDED: OnceLock<bool> = OnceLock::new();
    static SAID: AtomicI32 = AtomicI32::new(0);
    let asked = *ASKED.get_or_init(|| parse_q3_side(std::env::var("SUSPECT_RT_Q3_PROBES").ok().as_deref()));
    let guarded = *GUARDED.get_or_init(|| !crate::settings::env_flag_off(std::env::var("SUSPECT_RT_PROBES_GUARD").ok().as_deref()));
    let render = suspect_gpu::dlss::reset_render_size();
    let side = if guarded { side_within(asked, render) } else { asked };
    if let Some([width, height]) = render
        && SAID.swap(side, Relaxed) != side
    {
        let probes = probe_count(side, [width, height]);
        if side != asked {
            tracing::info!(
                "RT Ultra: the row of Ultra has screen probes of {side} pixels instead of {asked} at {width}x{height}: the title tells \
                 {MOST_PROBES} apart, and past them the lower part of the picture goes dark (SUSPECT_RT_PROBES_GUARD=0 leaves them as asked)"
            );
        } else {
            // The row's, whatever the level the title is at: `say_probes` says that at each frame reset.
            tracing::info!("RT Ultra: the row of Ultra has {probes} screen probes of {side} pixels at {width}x{height}");
        }
    }
    PROBE_ROWS.into_iter().find(|&(row, ..)| row == side).unwrap_or(PROBE_ROWS[1])
}

/// Resolves `SUSPECT_RT_EXPERIMENTAL` (`off` | `default` | `on`; strictly opt-in).
/// Only explicit `1`/`on`/`true` enables Q2+/Q3 experimental RT; unset, `default`,
/// and `auto` all keep experimental RT off while Layer 1 Q3/NaN/SR_DESTROY guards stay active.
pub(crate) fn experimental_for(env: Option<&str>, _adapter: Option<(u32, u64)>) -> bool {
    match env.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("0" | "off" | "false" | "default" | "auto") => false,
        Some("1" | "on" | "true") => true,
        Some(other) => {
            tracing::warn!("SUSPECT_RT_EXPERIMENTAL={other}: expected on, off, or default; leaving off");
            false
        }
    }
}

fn experimental_asked() -> bool {
    let env = std::env::var("SUSPECT_RT_EXPERIMENTAL").ok();
    let adapter = suspect_gpu::adapter_info();
    let on = experimental_for(env.as_deref(), adapter);
    if let Some((vendor, vram)) = adapter {
        tracing::info!(
            vendor_id = format_args!("{vendor:#06x}"),
            vram_mb = vram >> 20,
            experimental_rt = on,
            "RT Ultra: native GPU adapter detection for SUSPECT_RT_EXPERIMENTAL"
        );
    }
    on
}

static EXPERIMENTAL: AtomicBool = AtomicBool::new(false);
static Q3_READY: AtomicBool = AtomicBool::new(false);
static UPSCALE_OK: AtomicBool = AtomicBool::new(false);

/// Whether experimental ray tracing (Q2+) is active.
pub fn experimental() -> bool {
    EXPERIMENTAL.load(Relaxed)
}

/// Whether global illumination Ultra runs as full-res Q3 (otherwise clamped to High).
pub fn q3_ready() -> bool {
    Q3_READY.load(Acquire)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct StockGlobals {
    denoise: u8,
    spatial: i32,
    cap1: i32,
    cap2: i32,
    ramp: f32,
    min_blend: f32,
    min_alpha2: [f32; 2],
    trace4: [f32; 4],
    screen_hyst: f32,
    screen_weight: f32,
    hyst: [f32; 3],
    iters: i32,
    batch: u32,
    ls: [f32; 3],
}

static STOCK_GLOBALS: OnceLock<StockGlobals> = OnceLock::new();
static STOCK_OK: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static TUNING: AtomicBool = AtomicBool::new(false);
static WROTE: AtomicU32 = AtomicU32::new(0);
static LIVE_FIXES: AtomicU32 = AtomicU32::new(0);
static DOUBLE_FREES: AtomicU32 = AtomicU32::new(0);

fn at<T: Copy>(base: usize, rva: usize) -> *mut T {
    (base + rva) as *mut T
}

/// # Safety
/// `base` is the mapped title image and `rva` points to writable data of type `T`.
unsafe fn read<T: Copy>(base: usize, rva: usize) -> T {
    unsafe { at::<T>(base, rva).read_volatile() }
}

/// # Safety
/// As [`read`].
unsafe fn write<T: Copy + PartialEq>(base: usize, rva: usize, v: T) {
    unsafe {
        if at::<T>(base, rva).read_volatile() != v {
            at::<T>(base, rva).write_volatile(v);
        }
    }
}

fn degenerate(v: [f32; 4]) -> bool {
    v.iter().any(|value| !value.is_finite()) || ((v[1] - v[0]).abs() < 1e-4 && v[0] > 0.5)
}

unsafe fn stock_mismatches(base: usize) -> Vec<&'static str> {
    let mut bad = Vec::new();
    let f = |rva| unsafe { read::<f32>(base, rva) };
    let i = |rva| unsafe { read::<i32>(base, rva) };
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    if i(Q2 + 0x40) != 24 { bad.push("Q2 SSR steps") }
    if i(Q2 + 0xF0) != 16 { bad.push("Q2 probe atlas") }
    if !near(f(Q2 + 0x70), 0.5) || !near(f(Q2 + 0x74), 0.75) { bad.push("Q2 roughness") }
    if !near(f(SR_RAMP), 8.0) { bad.push("SR ramp") }
    if !near(f(SR_MIN_BLEND), 0.05) { bad.push("SR min blend") }
    if !near(f(SR_MIN_ALPHA2), 0.025) || !near(f(SR_MIN_ALPHA2 + 4), 0.05) { bad.push("SR min alpha") }
    if !near(f(SR_TRACE4), 75.0) || !near(f(SR_TRACE4 + 4), 150.0) { bad.push("SR trace distance") }
    if !near(f(GI_SCREEN_HYST), 0.995) || !near(f(GI_SCREEN_WEIGHT), 8.0) { bad.push("screen probes") }
    if !near(f(GI_HYST1), 0.995) || !near(f(GI_HYST2), 0.95) || !near(f(GI_HYST3), 0.95) { bad.push("radiance cache") }
    if i(GI_ITERS) != 1 || i(GI_BATCH) != 8 { bad.push("radiance cache rate") }
    if !near(f(LS_BLEND), 1.0) || !near(f(LS_BASE1), 0.25) || !near(f(LS_BASE2), 0.75) { bad.push("local shadows") }
    bad
}

unsafe fn q3_mismatches(base: usize) -> Vec<&'static str> {
    let mut bad = Vec::new();
    let i = |rva| unsafe { read::<i32>(base, rva) };
    let scale = unsafe { read::<f32>(base, Q3_PROBE_SCALE) };
    if i(Q3_PROBE_SPACING) != 8
        || i(Q3_PROBE_MULT) != 1
        || !scale.is_finite()
        || (scale - 4.0).abs() > 1e-4
    {
        bad.push("Q3 screen probes");
    }
    if Q3_CAPS.iter().any(|&c| i(c) != 16) {
        bad.push("Q3 reflection passes");
    }
    if i(PROBE_CLAMP) != STOCK_PROBE_CLAMP {
        bad.push("probe spacing clamp");
    }
    bad
}

unsafe fn guard_q3(base: usize) -> u32 {
    let mut n = 0;
    unsafe {
        for (rvas, safe) in [
            (&Q3_ROUGH[..], SAFE_ROUGH),
            (&Q3_REMAP[..], SAFE_REMAP),
            (&LIVE_ROUGH[..], SAFE_ROUGH),
            (&LIVE_REMAP[..], SAFE_REMAP),
        ] {
            for &rva in rvas {
                if degenerate(read(base, rva)) {
                    write(base, rva, safe);
                    n += 1;
                }
            }
        }
    }
    n
}

unsafe fn sync_upscale(base: usize) {
    if crate::rrtitle::armed() {
        suspect_gpu::rrhit::set_full_res_reflections(true);
        return;
    }
    if UPSCALE_OK.load(Relaxed) {
        unsafe {
            let tier: i32 = read(base, GI_TIER);
            let full_res = tier == 3 && q3_ready();
            write(base, SR_UPSCALE, u8::from(!full_res));
            suspect_gpu::rrhit::set_full_res_reflections(full_res);
        }
    }
}

#[repr(C)]
pub(crate) struct SpatialCells {
    pub(crate) lock: AtomicU8,
    pub(crate) fresh: AtomicI32,
    pub(crate) resets: AtomicU32,
    #[cfg(test)]
    pub(crate) taken: AtomicU32,
}

impl SpatialCells {
    pub(crate) const fn new() -> Self {
        SpatialCells {
            lock: AtomicU8::new(0),
            fresh: AtomicI32::new(0),
            resets: AtomicU32::new(0),
            #[cfg(test)]
            taken: AtomicU32::new(0),
        }
    }

    fn locked<R>(&self, f: impl FnOnce() -> R) -> R {
        #[cfg(test)]
        self.taken.fetch_add(1, Relaxed);
        while self.lock.swap(1, Acquire) != 0 {
            std::hint::spin_loop();
        }
        let r = f();
        self.lock.store(0, Release);
        r
    }
}

pub(crate) static SPATIAL: SpatialCells = SpatialCells::new();

pub(crate) unsafe fn title_switches_armed(cells: &SpatialCells, base: usize) {
    cells.fresh.store(unsafe { read(base, SR_SPATIAL) }, Relaxed);
}

pub(crate) unsafe fn title_decision(cells: &SpatialCells, base: usize, flag: &AtomicU8, asked: bool) {
    cells.locked(|| {
        let was_asked = flag.swap(u8::from(asked), SeqCst) != 0;
        if asked || was_asked {
            unsafe { write(base, SR_SPATIAL, if asked { 0 } else { cells.fresh.load(Relaxed) }) };
        }
    })
}

pub(crate) fn spatial_stub(base: usize, cells: &SpatialCells, asked: usize) -> Vec<u8> {
    let imm = |code: &mut Vec<u8>, op: [u8; 2], v: usize| {
        code.extend(op);
        code.extend((v as u64).to_le_bytes());
    };
    let mut code = vec![0x9c, 0x50, 0x52];
    imm(&mut code, [0x48, 0xba], cells.lock.as_ptr() as usize);
    code.extend([0xb0, 0x01, 0x86, 0x02, 0x84, 0xc0, 0x74, 0x04, 0xf3, 0x90, 0xeb, 0xf4]);
    imm(&mut code, [0x48, 0xb8], cells.fresh.as_ptr() as usize);
    code.extend([0x89, 0x08]);
    imm(&mut code, [0x48, 0xb8], cells.resets.as_ptr() as usize);
    code.extend([0xff, 0x00]);
    imm(&mut code, [0x48, 0xb8], asked);
    code.extend([0x80, 0x38, 0x00]);
    imm(&mut code, [0x48, 0xb8], base + SR_SPATIAL);
    code.extend([0x75, 0x09, 0x89, 0x08, 0xc6, 0x02, 0x00, 0x5a, 0x58, 0x9d, 0xc3]);
    code.extend([0xc7, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc6, 0x02, 0x00, 0x5a, 0x58, 0x9d, 0x31, 0xc9, 0xc3]);
    code
}

/// Opt-in override (`SUSPECT_RT_PROBE_ATLAS_32=1`) for raising the radiance cache
/// probe atlas from stock 16 to 32. Off by default because 32 breaks interior
/// mirror reflections (render phase 43 neon pink/blue blowout).
fn parse_probe_atlas_32(raw: Option<&str>) -> bool {
    raw.map(str::trim)
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("on") || v.eq_ignore_ascii_case("true"))
}

fn probe_atlas_32_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| parse_probe_atlas_32(std::env::var("SUSPECT_RT_PROBE_ATLAS_32").ok().as_deref()))
}

/// Patches the Q2+ experimental RT row (`Q2 + 0x40` SSR steps -> 32; leaves `Q2 + 0xF0`
/// radiance probe atlas at stock 16 unless `atlas_32` is explicitly opted in).
unsafe fn apply_q2_plus_row(q2_row: *mut u8, atlas_32: bool) {
    unsafe {
        q2_row.add(0x40).cast::<i32>().write_unaligned(32i32);
        if atlas_32 {
            q2_row.add(0xF0).cast::<i32>().write_unaligned(32i32);
        }
    }
}

/// Clamps Q3 radiance probe atlas (`Q3 + 0xF0`, natively 32) back to stock 16 unless
/// `atlas_32` is explicitly opted in so interior mirror reflections never blow out neon.
unsafe fn apply_q3_probe_atlas(q3_row: *mut u8, atlas_32: bool) {
    if !atlas_32 {
        unsafe { q3_row.add(0xF0).cast::<i32>().write_unaligned(16i32) };
    }
}

/// Writes Ultra's row and gives the spacing of its screen probes.
unsafe fn write_q3_row(base: usize) -> i32 {
    let (spacing, mult, scale) = q3_probes();
    let (cap, passes) = if denoise_active_now() { (2, 2) } else { (1, 0) };
    unsafe {
        write(base, Q3_PROBE_SPACING, spacing);
        write(base, Q3_PROBE_MULT, mult);
        write(base, Q3_PROBE_SCALE, scale);
        write(base, Q3_CAPS[0], cap);
        write(base, Q3_CAPS[1], cap);
        write(base, Q3_CAPS[2], passes);
        apply_q3_probe_atlas((base + Q3) as *mut u8, probe_atlas_32_enabled());
    }
    spacing
}

/// The spacing the title is told to aim its screen probes at (`PROBE_CLAMP`). Its routine at `+0x1EE7BC0` makes the
/// probes' maps for the lesser of this and the spacing in the row of the level, keeps that lesser one here, and the
/// title runs its `Upscale` passes for as long as it is under the spacing in use (`+0x53C8F10`). Ultra has the spacing
/// of its own row (`follows_row`). Under Ultra the title's own stays: with Ultra's there, as up to 2.2.0, High and the
/// levels under it were upscaled to Ultra's probes all the time, which they are not with `rt_gi_ultra` off.
fn probe_clamp(spacing: i32, follows_row: bool) -> i32 {
    if follows_row { spacing.max(8) } else { STOCK_PROBE_CLAMP.max(spacing) }
}

/// `SUSPECT_RT_PROBE_CLAMP_STOCK`: `0` aims every level at the spacing of Ultra's probes, as 2.2.0 did.
fn probe_clamp_stock() -> bool {
    static STOCK: OnceLock<bool> = OnceLock::new();
    *STOCK.get_or_init(|| !crate::settings::env_flag_off(std::env::var("SUSPECT_RT_PROBE_CLAMP_STOCK").ok().as_deref()))
}

/// The level of global illumination a frame reset goes to: the one in the settings the title's routine is given where
/// it goes on to read them, and otherwise the one it has kept.
unsafe fn reset_level(base: usize, regs: *const suspect_loader::callhook::Regs) -> i32 {
    unsafe {
        let settings = regs.as_ref().map_or(0, |regs| regs.rcx as usize);
        if settings != 0 && read::<u8>(base, SR_RESET_RUNS) == 1 {
            ((settings + RESET_GI_TIER) as *const i32).read_unaligned()
        } else {
            read(base, GI_TIER)
        }
    }
}

/// Aims the title's screen probes (see [`probe_clamp`]) for the row whose probes have `spacing`: at launch, when no
/// level is known, or at a frame reset that goes to `level`.
unsafe fn aim_probes(base: usize, spacing: i32, level: Option<i32>) {
    static SAID: AtomicBool = AtomicBool::new(false);
    let follows_row = level.is_some_and(|level| level >= 3) || !probe_clamp_stock();
    unsafe {
        let (target, in_use): (i32, i32) = (read(base, PROBE_CLAMP), read(base, PROBE_SPACING_NOW));
        // Nothing says whether the title makes the maps before this hook or after it. Where it has already made them
        // for a target under their spacing, on the way down from Ultra, they stay as it made them, with its passes:
        // the title on its own keeps the least target it has had too.
        if !follows_row && target < in_use {
            if !SAID.swap(true, Relaxed) {
                tracing::info!(
                    "RT Ultra: the title keeps the probes of global illumination it made on the way down from Ultra \
                     (aimed at {target} pixels, {in_use} apart) until it is started again"
                );
            }
            return;
        }
        write(base, PROBE_CLAMP, probe_clamp(spacing, follows_row));
    }
}

/// The row of the table the title's getter at `+0x5451E10` takes for a level, which it holds between 0 and 3.
fn level_row(level: i32) -> usize {
    Q3 - (3 - level.clamp(0, 3) as usize) * (Q3 - Q2)
}

/// Where a frame reset leaves the title's screen probes, for the log: the level of global illumination it goes to, the
/// spacing in the row of that level, and the spacing the title aims them at. Ultra's row says nothing of the levels
/// under it, and with `rt_gi_ultra` on the title may be at any of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LevelProbes {
    level: i32,
    apart: i32,
    aimed_at: i32,
}

impl LevelProbes {
    /// Whether the title runs its `Upscale` passes: it does while the target is under the spacing in use (`+0x53C8F10`).
    fn upscaled(self) -> bool {
        self.aimed_at < self.apart
    }

    fn line(self) -> String {
        let LevelProbes { level, apart, aimed_at } = self;
        let name = if level >= 3 { "Ultra" } else { "under Ultra" };
        let upscaled = if self.upscaled() { format!(", upscaled by the title to {aimed_at}") } else { String::new() };
        format!("RT Ultra: global illumination at level {level} of the title ({name}): screen probes {apart} pixels apart{upscaled}")
    }
}

/// The title's screen probes at a frame reset that goes to `level`, read once the hook has aimed them. The title's
/// routine makes the maps for the lesser of `PROBE_CLAMP` and the spacing in the row of the level and keeps it, so the
/// lesser of the two is the target whichever of the reset's callbacks runs first.
unsafe fn level_probes(base: usize, level: i32) -> LevelProbes {
    unsafe {
        let apart: i32 = read(base, level_row(level));
        LevelProbes { level, apart, aimed_at: read::<i32>(base, PROBE_CLAMP).min(apart) }
    }
}

/// Says in the log where a frame reset leaves the title's screen probes, once for each change.
fn say_probes(now: LevelProbes) {
    static SAID: AtomicU64 = AtomicU64::new(u64::MAX);
    let key = u64::from(now.level as u32) << 32 | u64::from(now.apart as u16) << 16 | u64::from(now.aimed_at as u16);
    if SAID.swap(key, Relaxed) != key {
        tracing::info!("{}", now.line());
    }
}

/// What a frame reset does where Ultra's row is in.
unsafe fn reset_q3(base: usize, regs: *const suspect_loader::callhook::Regs) {
    if q3_ready() {
        unsafe {
            let spacing = write_q3_row(base);
            let level = reset_level(base, regs);
            aim_probes(base, spacing, Some(level));
            say_probes(level_probes(base, level));
        }
    }
}

unsafe extern "C" fn on_sr_reset(regs: *mut suspect_loader::callhook::Regs) {
    let base = BASE.load(Relaxed);
    if crate::rrtitle::armed() {
        return unsafe { on_sr_reset_armed(base, regs) };
    }
    unsafe {
        guard_q3(base);
        reset_q3(base, regs);
        sync_upscale(base);
    }
}

unsafe fn on_sr_reset_armed(base: usize, regs: *const suspect_loader::callhook::Regs) {
    unsafe {
        guard_q3(base);
        reset_q3(base, regs);
        crate::rrtitle::on_reset(base);
        sync_upscale(base);
    }
}

unsafe extern "C" fn on_sr_frame_update(_regs: *mut suspect_loader::callhook::Regs) {
    let base = BASE.load(Relaxed);
    if base != 0 {
        unsafe { sync_upscale(base) };
    }
}

unsafe extern "C" fn on_sr_destroy(_regs: *mut suspect_loader::callhook::Regs) {
    let base = BASE.load(Relaxed);
    let mut cleared = 0;
    unsafe {
        for (a, b) in [(TILE_BUF_A, TILE_BUF_B), (TILE_VIEW_A, TILE_VIEW_B)] {
            for k in 0..3 {
                let x: u64 = read(base, a + k * 8);
                if x != 0 && x == read::<u64>(base, b + k * 8) {
                    at::<u64>(base, a + k * 8).write_volatile(0);
                    cleared += 1;
                }
            }
        }
    }
    if cleared > 0 && DOUBLE_FREES.fetch_add(1, Relaxed) < 4 {
        tracing::info!(
            cleared,
            "RT Ultra: cleared aliased reflection tile pointers before SR_DESTROY to prevent double-free"
        );
    }
}

/// Installs always-on Q3 guards, SR_RESET/SR_DESTROY hooks, and optional Experimental RT / live preset.
pub fn install(base: usize) -> bool {
    BASE.store(base, Relaxed);
    let guarded = unsafe { guard_q3(base) };
    let upscale = unsafe { read::<u8>(base, SR_UPSCALE) };
    UPSCALE_OK.store(upscale == 1, Relaxed);
    if upscale != 1 {
        tracing::warn!(upscale, "RT Ultra: SR_UPSCALE is not retail 1; leaving upscale switch alone");
    }
    let reset = unsafe { suspect_loader::callhook::hook_entry(base + SR_RESET, &SR_RESET_ENTRY, on_sr_reset) };
    let destroy = unsafe { suspect_loader::callhook::hook_entry(base + SR_DESTROY, &SR_DESTROY_ENTRY, on_sr_destroy) };
    let frame_update =
        unsafe { suspect_loader::callhook::hook_entry(base + SR_FRAME_UPDATE, &SR_FRAME_UPDATE_ENTRY, on_sr_frame_update) };
    if let Err(e) = &frame_update {
        tracing::warn!("RT Ultra: sr_frame_update hook not placed ({e}); SR_UPSCALE is kept per-frame by the settings thread only");
    }
    if let Err(e) = &reset {
        tracing::warn!("RT Ultra: SR_RESET hook not placed ({e}); guards apply per-frame only");
    }
    if let Err(e) = &destroy {
        tracing::warn!("RT Ultra: SR_DESTROY hook not placed ({e}); GI Ultra stays held at High");
    }
    install_tuning(base, guarded, reset.is_ok() && destroy.is_ok());
    reset.is_ok()
}

fn install_q3(base: usize, hooks_in: bool) {
    if !hooks_in || !UPSCALE_OK.load(Relaxed) {
        tracing::warn!("RT Ultra: Q3 requires the reset and destroy hooks and a verified SR_UPSCALE switch");
        return;
    }
    let mismatch = unsafe { q3_mismatches(base) };
    if !mismatch.is_empty() {
        tracing::warn!("RT Ultra: Q3 safety clamps skipped because stock values differ ({})", mismatch.join(", "));
        return;
    }
    unsafe {
        let spacing = write_q3_row(base);
        aim_probes(base, spacing, None);
    }
    Q3_READY.store(true, Release);
    unsafe { sync_upscale(base) };
    tracing::info!(probes = q3_probes().0, "RT Ultra: full-res Q3 safety clamps installed");
}

fn install_tuning(base: usize, guarded: u32, hooks_in: bool) {
    let m = mode();
    let explicit_set = explicit_mode_configured();
    let q2plus = experimental_asked();
    if q2plus || crate::settings::gi_ultra_requested() {
        install_q3(base, hooks_in);
    }
    if m == 0 && (explicit_set || rr_denoiser() == RrDenoiser::Stock) && !q2plus {
        tracing::info!(guarded, "RT Ultra: always-on Q3 guards active; experimental RT and live denoiser preset off");
        return;
    }
    let bad = unsafe { stock_mismatches(base) };
    if !bad.is_empty() {
        tracing::warn!("RT Ultra: stock globals mismatch ({}); leaving tuning off", bad.join(", "));
        return;
    }
    let _ = STOCK_GLOBALS.set(unsafe { read_stock_globals(base) });
    STOCK_OK.store(true, Relaxed);
    if m == 0 && !q2plus {
        tracing::info!(
            guarded,
            rr_denoiser = ?rr_denoiser(),
            "RT Ultra: always-on Q3 guards active; SUSPECT_RR_DENOISER override armed for DLSS Ray Reconstruction"
        );
        return;
    }
    if q2plus {
        let atlas_32 = probe_atlas_32_enabled();
        unsafe { apply_q2_plus_row((base + Q2) as *mut u8, atlas_32) };
        EXPERIMENTAL.store(true, Relaxed);
        let (spacing, ..) = q3_probes();
        tracing::info!(
            guarded,
            full_res_q3 = q3_ready(),
            q3_probes = spacing,
            probe_atlas = if atlas_32 { 32 } else { 16 },
            "RT Ultra: experimental RT enabled (Q2+ 32 SSR steps, probe atlas at {} + full-res Q3)",
            if atlas_32 { "32 (opt-in)" } else { "stock 16" }
        );
    }
    if m != 0 {
        TUNING.store(true, Relaxed);
        tracing::info!(preset = NAMES[m as usize], "RT Ultra: live denoiser preset enabled (SUSPECT_RT_ULTRA)");
    }
}

fn tune_for_mode(m: u32) -> (u32, Tune) {
    match m {
        2 => (2, MAX),
        3 => (3, RAW),
        _ => (1, CRISP),
    }
}

/// Resolves the active per-frame denoiser preset:
/// - Explicit `SUSPECT_RT_ULTRA` (`crisp`/`max`/`raw`/`rr`/`auto`, or explicit `stock`/`keep`) always wins.
fn effective_tune(
    explicit_mode: u32,
    explicit_set: bool,
    rr: RrDenoiser,
    rr_active: bool,
) -> Option<(u32, Tune)> {
    if explicit_mode != 0 {
        return Some(tune_for_mode(explicit_mode));
    }
    if explicit_set || !rr_active {
        return None;
    }
    match rr {
        RrDenoiser::Stock => None,
        RrDenoiser::Light => Some((4, RR_LIGHT)),
        RrDenoiser::Raw => Some((3, RAW)),
    }
}

fn denoise_active_now() -> bool {
    if crate::rrtitle::armed() {
        return crate::rrtitle::asked() || denoise_tuned();
    }
    denoise_tuned()
}

fn denoise_tuned() -> bool {
    effective_tune(mode(), explicit_mode_configured(), rr_denoiser(), suspect_gpu::dlss::rr_denoising())
        .is_none_or(|(_, t)| t.denoise)
}

unsafe fn read_stock_globals(base: usize) -> StockGlobals {
    unsafe {
        StockGlobals {
            denoise: read(base, SR_DENOISE),
            spatial: read(base, SR_SPATIAL),
            cap1: read(base, SR_CAP1),
            cap2: read(base, SR_CAP2),
            ramp: read(base, SR_RAMP),
            min_blend: read(base, SR_MIN_BLEND),
            min_alpha2: read(base, SR_MIN_ALPHA2),
            trace4: read(base, SR_TRACE4),
            screen_hyst: read(base, GI_SCREEN_HYST),
            screen_weight: read(base, GI_SCREEN_WEIGHT),
            hyst: [read(base, GI_HYST1), read(base, GI_HYST2), read(base, GI_HYST3)],
            iters: read(base, GI_ITERS),
            batch: read(base, GI_BATCH),
            ls: [read(base, LS_BLEND), read(base, LS_BASE1), read(base, LS_BASE2)],
        }
    }
}

unsafe fn apply_tune(base: usize, t: Tune) {
    if crate::rrtitle::armed() {
        return unsafe { apply_tune_armed(base, t, crate::rrtitle::asked) };
    }
    unsafe {
        tune_reflections(base, t, |v| write(base, SR_SPATIAL, v));
        tune_gi(base, t);
    }
}

unsafe fn apply_tune_armed(base: usize, t: Tune, asked: impl FnOnce() -> bool) {
    SPATIAL.locked(|| {
        if !asked() {
            unsafe { tune_reflections(base, t, |v| write(base, SR_SPATIAL, v)) };
        }
    });
    unsafe { tune_gi(base, t) };
}

unsafe fn tune_reflections(base: usize, t: Tune, spatial: impl FnOnce(i32)) {
    unsafe {
        write(base, SR_DENOISE, u8::from(t.denoise));
        spatial(if t.denoise { t.spatial } else { 0 });
        write(base, SR_CAP1, t.cap);
        write(base, SR_CAP2, t.cap);
        write(base, SR_RAMP, t.ramp);
        write(base, SR_MIN_BLEND, t.min_blend);
        let alpha = STOCK_MIN_ALPHA2.map(|a| (a * t.min_alpha_scale).clamp(0.005, 0.5));
        write(base, SR_MIN_ALPHA2, alpha);
        write(base, SR_TRACE4, STOCK_TRACE4.map(|d| (d * t.trace_scale).clamp(50.0, 600.0)));
    }
}

unsafe fn tune_gi(base: usize, t: Tune) {
    unsafe {
        write(base, GI_SCREEN_HYST, t.screen_hyst);
        write(base, GI_SCREEN_WEIGHT, t.screen_weight);
        write(base, GI_HYST1, t.hyst[0]);
        write(base, GI_HYST2, t.hyst[1]);
        write(base, GI_HYST3, t.hyst[2]);
        write(base, GI_ITERS, t.iters);
        write(base, GI_BATCH, t.batch);
        write(base, LS_BLEND, t.ls[0]);
        write(base, LS_BASE1, t.ls[1]);
        write(base, LS_BASE2, t.ls[2]);
    }
}

unsafe fn restore_stock_globals(base: usize, s: &StockGlobals) {
    if crate::rrtitle::armed() {
        return unsafe { restore_stock_armed(base, s, crate::rrtitle::asked) };
    }
    unsafe {
        restore_reflections(base, s, |v| write(base, SR_SPATIAL, v));
        restore_gi(base, s);
    }
}

unsafe fn restore_stock_armed(base: usize, s: &StockGlobals, asked: impl FnOnce() -> bool) {
    SPATIAL.locked(|| {
        let held = asked();
        unsafe {
            restore_reflections(base, s, |v| {
                if !held {
                    write(base, SR_SPATIAL, v);
                }
            })
        };
    });
    unsafe { restore_gi(base, s) };
}

unsafe fn restore_reflections(base: usize, s: &StockGlobals, spatial: impl FnOnce(i32)) {
    unsafe {
        write(base, SR_DENOISE, s.denoise);
        spatial(s.spatial);
        write(base, SR_CAP1, s.cap1);
        write(base, SR_CAP2, s.cap2);
        write(base, SR_RAMP, s.ramp);
        write(base, SR_MIN_BLEND, s.min_blend);
        write(base, SR_MIN_ALPHA2, s.min_alpha2);
        write(base, SR_TRACE4, s.trace4);
    }
}

unsafe fn restore_gi(base: usize, s: &StockGlobals) {
    unsafe {
        write(base, GI_SCREEN_HYST, s.screen_hyst);
        write(base, GI_SCREEN_WEIGHT, s.screen_weight);
        write(base, GI_HYST1, s.hyst[0]);
        write(base, GI_HYST2, s.hyst[1]);
        write(base, GI_HYST3, s.hyst[2]);
        write(base, GI_ITERS, s.iters);
        write(base, GI_BATCH, s.batch);
        write(base, LS_BLEND, s.ls[0]);
        write(base, LS_BASE1, s.ls[1]);
        write(base, LS_BASE2, s.ls[2]);
    }
}

#[cfg(test)]
pub(crate) mod live_tune {
    use super::*;

    const REFLECTION: [(usize, usize); 7] =
        [(SR_DENOISE, 1), (SR_CAP1, 4), (SR_CAP2, 4), (SR_RAMP, 4), (SR_MIN_BLEND, 4), (SR_MIN_ALPHA2, 8), (SR_TRACE4, 16)];

    pub(crate) struct Stock(StockGlobals);

    pub(crate) unsafe fn stock(base: usize) -> Stock {
        Stock(unsafe { read_stock_globals(base) })
    }

    pub(crate) unsafe fn tune(base: usize) {
        unsafe { apply_tune(base, CRISP) }
    }

    pub(crate) unsafe fn restore(base: usize, stock: &Stock) {
        unsafe { restore_stock_globals(base, &stock.0) }
    }

    pub(crate) fn reflection(base: usize) -> Vec<u8> {
        REFLECTION
            .iter()
            .flat_map(|&(rva, len)| (0..len).map(move |i| unsafe { ((base + rva + i) as *const u8).read_volatile() }))
            .collect()
    }

    pub(crate) fn seed_reflection(base: usize) {
        for (n, &(rva, len)) in REFLECTION.iter().enumerate() {
            unsafe { std::ptr::write_bytes((base + rva) as *mut u8, 0x11 * (n as u8 + 1), len) };
        }
    }
}

/// Per-frame RT guard and live denoiser update (invoked from `settings::asking` or fallback thread).
pub fn frame() {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    unsafe {
        let n = guard_q3(base);
        if n > 0 && LIVE_FIXES.fetch_add(1, Relaxed) < 4 {
            tracing::info!(n, "RT Ultra: patched degenerate ultra reflection vector to finite range");
        }
        sync_upscale(base);
    }
    if !TUNING.load(Relaxed) && !STOCK_OK.load(Relaxed) {
        return;
    }
    match effective_tune(mode(), explicit_mode_configured(), rr_denoiser(), suspect_gpu::dlss::rr_denoising()) {
        Some((which, t)) => {
            unsafe { apply_tune(base, t) };
            if WROTE.swap(which, Relaxed) != which {
                if q3_ready() {
                    unsafe { write_q3_row(base) };
                }
                tracing::info!(
                    preset = [
                        "",
                        "crisp",
                        "max",
                        "raw (reflection denoisers off)",
                        "rr light (stock GI, short reflection history)",
                    ][which as usize],
                    auto_rr = (mode() == 0),
                    "RT Ultra: live denoiser preset applied"
                );
            }
        }
        None => {
            if WROTE.swap(0, Relaxed) != 0 {
                if let Some(stock) = STOCK_GLOBALS.get() {
                    unsafe { restore_stock_globals(base, stock) };
                }
                if q3_ready() {
                    unsafe { write_q3_row(base) };
                }
                tracing::info!("RT Ultra: restored stock reflection denoiser while DLSS Ray Reconstruction is not denoising");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_presets_keep_the_values_in_range() {
        for t in [CRISP, MAX, RAW] {
            assert!(t.ramp >= 1.0 && t.min_blend <= 0.5 && t.trace_scale <= 3.0);
            assert!(t.hyst.iter().all(|h| (0.5..1.0).contains(h)));
        }
        assert!(!RAW.denoise && RAW.spatial == 0);
        assert_eq!(CRISP.spatial, 2);
        assert_eq!(CRISP.trace_scale, 1.5);
        assert_eq!(CRISP.screen_hyst, 0.94);
    }

    #[test]
    fn the_safe_vectors_are_finite_and_the_stock_one_is_not() {
        assert!(degenerate([1.0; 4]));
        for v in [SAFE_ROUGH, SAFE_REMAP] {
            assert!(!degenerate(v));
            assert!((1.0 / (v[1] - v[0])).is_finite());
        }
    }

    #[test]
    fn writes_only_what_differs_and_reads_back() {
        let mut mem = vec![0u128; 4];
        let base = mem.as_mut_ptr() as usize;
        unsafe {
            write(base, 16, [1.0f32; 4]);
            assert_eq!(read::<[f32; 4]>(base, 16), [1.0; 4]);
            write(base, 16, SAFE_ROUGH);
            assert_eq!(read::<[f32; 4]>(base, 16), SAFE_ROUGH);
        }
    }

    #[test]
    fn mode_selection_defaults_off_and_supports_all_modes() {
        assert_eq!(parse_mode(None), 0);
        assert_eq!(parse_mode(Some("")), 0);
        assert_eq!(parse_mode(Some("off")), 0);
        assert_eq!(parse_mode(Some("0")), 0);
        assert_eq!(parse_mode(Some("unknown")), 0);
        assert_eq!(parse_mode(Some("auto")), 4);
        assert_eq!(tune_for_mode(4), (1, CRISP));
        assert_eq!(parse_mode(Some("crisp")), 1);
        assert_eq!(parse_mode(Some("max")), 2);
        assert_eq!(tune_for_mode(2), (2, MAX));
        assert_eq!(parse_mode(Some("raw")), 3);
        assert_eq!(parse_mode(Some("rr")), 3);
        assert_eq!(tune_for_mode(3), (3, RAW));
    }

    #[test]
    fn ultra_has_its_default_probes_unless_the_player_asks() {
        // Finer than High's, which are 32 pixels in the title's table.
        assert_eq!(DEFAULT_SIDE, 16);
        for unset in [None, Some(""), Some(" "), Some("12"), Some("64"), Some("-8"), Some("fine")] {
            assert_eq!(parse_q3_side(unset), DEFAULT_SIDE, "{unset:?}");
        }
        for (word, side) in [("32", 32), (" 16 ", 16), ("8", 8)] {
            assert_eq!(parse_q3_side(Some(word)), side);
        }
        for render in [None, Some([1280, 720]), Some([1920, 1080]), Some([2560, 1440]), Some([3840, 2160]), Some([4096, 4096])] {
            assert!(side_within(parse_q3_side(None), render) <= DEFAULT_SIDE, "{render:?}");
        }
    }

    #[test]
    fn the_probes_stay_within_what_the_titles_record_names() {
        // 8-pixel probes at 3840x2160 are 480x270, twice what 16 bits name.
        assert_eq!(probe_count(8, [3840, 2160]), 129_600);
        assert_eq!(side_within(8, Some([3840, 2160])), 16);
        assert_eq!(probe_count(16, [3840, 2160]), 32_400);
        // DLSS Quality at that output.
        assert_eq!(probe_count(8, [2560, 1440]), 57_600);
        assert_eq!(side_within(8, Some([2560, 1440])), 8);
        assert_eq!(probe_count(8, [2048, 2048]), MOST_PROBES);
        assert_eq!(side_within(8, Some([2048, 2048])), 8);
        assert_eq!(side_within(8, Some([2048, 2056])), 16);
        // A side that is not a multiple of the probe's counts the last, partial probe.
        assert_eq!(probe_count(8, [3440, 1441]), 430 * 181);
        assert_eq!(side_within(8, Some([3440, 1440])), 16);
        assert_eq!(side_within(8, Some([7680, 4320])), 32);
        assert_eq!(side_within(16, Some([1920, 1080])), 16);
        assert_eq!(side_within(32, Some([3840, 2160])), 32, "wider ones than asked, never narrower");
        assert_eq!(side_within(8, Some([30720, 17280])), 32, "the widest there is");
        // Before the first frame reset nobody knows the size.
        assert_eq!([8, 16, 32].map(|asked| side_within(asked, None)), [16, 16, 32]);
        for (side, ..) in PROBE_ROWS {
            assert!(u32::try_from(side).is_ok_and(|side| side.is_power_of_two()));
            for render in [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160], [5120, 2160], [5120, 2880]] {
                let given = side_within(side, Some(render));
                assert!(given >= side && probe_count(given, render) <= MOST_PROBES, "{side} at {render:?}: {given}");
            }
        }
    }

    #[test]
    fn ultra_gi_opt_in_installs_q3_safety_clamps_without_experimental_rt() {
        const CHILD: &str = "SUSPECT_TEST_ULTRA_GI_GUARDS";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap()])
                .env(CHILD, "1")
                .env("SUSPECT_RT_GI_ULTRA", "1")
                .env_remove("SUSPECT_RT_EXPERIMENTAL")
                .env("SUSPECT_RT_ULTRA", "off")
                .env("SUSPECT_RR_DENOISER", "stock")
                .env_remove("SUSPECT_RT_Q3_PROBES")
                .env_remove("SUSPECT_RT_PROBE_ATLAS_32")
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            return;
        }

        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        unsafe {
            write(base, Q2 + 0x40, 24i32);
            write(base, Q3_PROBE_SPACING, 8i32);
            write(base, Q3_PROBE_MULT, 1i32);
            write(base, Q3_PROBE_SCALE, f32::NAN);
            for cap in Q3_CAPS {
                write(base, cap, 16i32);
            }
            write(base, PROBE_CLAMP, 32i32);
            write(base, Q3 + 0xF0, 32i32);
            write(base, Q3_ROUGH[0], [1.0f32; 4]);
            write(base, LIVE_REMAP[0], [f32::NAN, 1.0, 1.0, 1.0]);
            write(base, GI_TIER, 3i32);
            write(base, SR_UPSCALE, 1u8);
        }
        UPSCALE_OK.store(true, Relaxed);
        let guarded = unsafe { guard_q3(base) };
        assert_eq!(guarded, 2);

        install_tuning(base, guarded, true);
        assert!(!q3_ready(), "a nonfinite stock probe scale fails the Q3 identity check");
        unsafe { write(base, Q3_PROBE_SCALE, 4.0f32) };
        install_tuning(base, guarded, false);
        assert!(!q3_ready(), "missing hooks hold Q3 off");
        assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, 1);

        install_tuning(base, guarded, true);
        assert!(q3_ready());
        assert!(!experimental());
        assert_eq!(unsafe { read::<i32>(base, Q2 + 0x40) }, 24);
        assert_eq!(unsafe { read::<i32>(base, Q3_PROBE_SPACING) }, 16);
        assert_eq!(unsafe { read::<i32>(base, Q3_PROBE_MULT) }, 2);
        assert_eq!(unsafe { read::<f32>(base, Q3_PROBE_SCALE) }, 2.0);
        assert_eq!(Q3_CAPS.map(|rva| unsafe { read::<i32>(base, rva) }), [2, 2, 2]);
        assert_eq!(unsafe { read::<i32>(base, PROBE_CLAMP) }, STOCK_PROBE_CLAMP, "Ultra's row narrows it only at Ultra");
        assert_eq!(unsafe { read::<i32>(base, Q3 + 0xF0) }, 16);
        assert_eq!(unsafe { read::<[f32; 4]>(base, Q3_ROUGH[0]) }, SAFE_ROUGH);
        assert_eq!(unsafe { read::<[f32; 4]>(base, LIVE_REMAP[0]) }, SAFE_REMAP);
        assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, 0);
    }

    #[test]
    fn the_titles_own_probe_clamp_stays_unless_the_row_is_followed() {
        assert_eq!(STOCK_PROBE_CLAMP, 32);
        for (spacing, ..) in PROBE_ROWS {
            assert_eq!(probe_clamp(spacing, false), STOCK_PROBE_CLAMP, "{spacing}");
            assert_eq!(probe_clamp(spacing, true), spacing, "{spacing}");
        }
    }

    /// What the title's routine at `+0x1EE7BC0` does with the two spacings when it makes the probes' maps for a level:
    /// the target is the lesser of `PROBE_CLAMP` and the row's, and it keeps both.
    unsafe fn title_makes_the_probe_maps(base: usize, tier: i32) {
        let row = Q3 - (3 - tier.clamp(0, 3) as usize) * (Q3 - Q2);
        unsafe {
            let spacing: i32 = read(base, row);
            let target = read::<i32>(base, PROBE_CLAMP).min(spacing);
            write(base, PROBE_SPACING_NOW, spacing);
            write(base, PROBE_CLAMP, target);
        }
    }

    /// Which of the title's two reset callbacks runs first: the one that makes the probes' maps (`+0x5C830F0`) or the
    /// one this module hooks (`+0x5C83120`). Both get the same settings and nothing here says their order.
    #[derive(Clone, Copy, Debug)]
    enum First {
        Hook,
        Maps,
    }

    /// Runs the calling test again in a process of its own with `rt_gi_ultra` on and `SUSPECT_RT_PROBE_CLAMP_STOCK` as
    /// given, and says whether this is that process.
    fn in_a_process_with_ultra_gi(child: &str, probe_clamp_stock: Option<&str>) -> bool {
        if std::env::var_os(child).is_some() {
            return true;
        }
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(child, "1")
            .env("SUSPECT_RT_GI_ULTRA", "1")
            .env_remove("SUSPECT_RT_EXPERIMENTAL")
            .env("SUSPECT_RT_ULTRA", "off")
            .env("SUSPECT_RR_DENOISER", "stock")
            .env_remove("SUSPECT_RT_Q3_PROBES")
            .env_remove("SUSPECT_RT_PROBE_ATLAS_32")
            .env_remove("SUSPECT_RT_PROBE_CLAMP_STOCK");
        if let Some(value) = probe_clamp_stock {
            again.env("SUSPECT_RT_PROBE_CLAMP_STOCK", value);
        }
        let output = again.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        false
    }

    /// The title's table as a launch finds it, with its maps made for a level under Ultra, and this option's row put in.
    fn launch_with_ultra_gi(base: usize) {
        unsafe {
            for below_ultra in 1..=3 {
                write(base, Q3 - below_ultra * (Q3 - Q2), 32i32);
            }
            write(base, Q3_PROBE_SPACING, 8i32);
            write(base, Q3_PROBE_MULT, 1i32);
            write(base, Q3_PROBE_SCALE, 4.0f32);
            for cap in Q3_CAPS {
                write(base, cap, 16i32);
            }
            write(base, Q3 + 0xF0, 32i32);
            write(base, PROBE_CLAMP, STOCK_PROBE_CLAMP);
            write(base, PROBE_SPACING_NOW, 32i32);
            write(base, GI_TIER, 1i32);
            write(base, SR_UPSCALE, 1u8);
            write(base, SR_RESET_RUNS, 1u8);
        }
        install_tuning(base, 0, true);
        assert!(q3_ready());
        assert_eq!(unsafe { read::<i32>(base, Q3_PROBE_SPACING) }, 16);
    }

    /// The hooked half of a frame reset of the title that goes to a level of global illumination.
    fn title_resets_to(base: usize, tier: i32) {
        let mut settings = [0i32; 0x20];
        settings[RESET_GI_TIER / 4] = tier;
        let mut regs: suspect_loader::callhook::Regs = unsafe { std::mem::zeroed() };
        regs.rcx = settings.as_ptr() as u64;
        unsafe {
            on_sr_reset(&mut regs);
            // The hooked routine goes on to keep the level.
            write(base, GI_TIER, tier);
        }
    }

    fn frame_reset(base: usize, first: First, tier: i32) {
        match first {
            First::Hook => {
                title_resets_to(base, tier);
                unsafe { title_makes_the_probe_maps(base, tier) };
            }
            First::Maps => {
                unsafe { title_makes_the_probe_maps(base, tier) };
                title_resets_to(base, tier);
            }
        }
    }

    /// The target spacing and the one in use: the title runs its `Upscale` passes while the first is under the second
    /// (`+0x53C8F10`), and another reader (`+0x525E830`) takes the first with the maps' size.
    fn spacings(base: usize) -> (i32, i32) {
        unsafe { (read(base, PROBE_CLAMP), read(base, PROBE_SPACING_NOW)) }
    }

    #[test]
    fn ultra_gi_opt_in_leaves_the_titles_probe_upscale_off_below_ultra() {
        if !in_a_process_with_ultra_gi("SUSPECT_TEST_ULTRA_GI_PROBE_CLAMP", None) {
            return;
        }
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        BASE.store(base, Relaxed);
        UPSCALE_OK.store(true, Relaxed);

        for first in [First::Hook, First::Maps] {
            // The player turns the option on and leaves the title's own setting at High or under: that is High.
            for tier in [2, 1, 0] {
                launch_with_ultra_gi(base);
                assert_eq!(spacings(base), (32, 32), "{first:?}, level {tier}, before any reset");
                for reset in 0..3 {
                    frame_reset(base, first, tier);
                    assert_eq!(spacings(base), (32, 32), "{first:?}, level {tier}, reset {reset}");
                }
            }
            // At Ultra the target is the row's own, as it was.
            launch_with_ultra_gi(base);
            for reset in 0..3 {
                frame_reset(base, first, 3);
                assert_eq!(spacings(base), (16, 16), "{first:?}, Ultra, reset {reset}");
            }
            // From Ultra down to High without leaving the title.
            for reset in 0..3 {
                frame_reset(base, first, 2);
                match first {
                    First::Hook => assert_eq!(spacings(base), (32, 32), "{first:?}, High after Ultra, reset {reset}"),
                    // The title has made its maps for Ultra's target before the hook hears of the level: what it
                    // made them for stays, as it does in the title alone, until the title is started again.
                    First::Maps => assert_eq!(spacings(base), (16, 32), "{first:?}, High after Ultra, reset {reset}"),
                }
            }
            // And up from High.
            launch_with_ultra_gi(base);
            frame_reset(base, first, 2);
            for reset in 0..3 {
                frame_reset(base, first, 3);
                assert_eq!(spacings(base), (16, 16), "{first:?}, Ultra after High, reset {reset}");
            }
        }

        // A reset the title does not go on with: it leaves its argument unread, and so does the hook. The level is the
        // one the title has kept.
        launch_with_ultra_gi(base);
        let mut regs: suspect_loader::callhook::Regs = unsafe { std::mem::zeroed() };
        regs.rcx = 8;
        unsafe {
            write(base, SR_RESET_RUNS, 0u8);
            write(base, GI_TIER, 2i32);
            on_sr_reset(&mut regs);
            assert_eq!(spacings(base), (32, 32), "a reset that does not run, at High");
            write(base, GI_TIER, 3i32);
            on_sr_reset(&mut regs);
            assert_eq!(read::<i32>(base, PROBE_CLAMP), 16, "a reset that does not run, at Ultra");
        }
        BASE.store(0, Relaxed);
        UPSCALE_OK.store(false, Relaxed);
    }

    #[test]
    fn the_probe_clamp_switch_aims_every_level_at_ultras_probes_as_2_2_0_did() {
        if !in_a_process_with_ultra_gi("SUSPECT_TEST_ULTRA_GI_PROBE_CLAMP_ROW", Some("0")) {
            return;
        }
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        BASE.store(base, Relaxed);
        UPSCALE_OK.store(true, Relaxed);
        for first in [First::Hook, First::Maps] {
            launch_with_ultra_gi(base);
            assert_eq!(spacings(base), (16, 32), "{first:?}, before any reset");
            for (tier, there) in [(2, (16, 32)), (3, (16, 16)), (2, (16, 32))] {
                for reset in 0..2 {
                    frame_reset(base, first, tier);
                    assert_eq!(spacings(base), there, "{first:?}, level {tier}, reset {reset}");
                }
            }
        }
        BASE.store(0, Relaxed);
        UPSCALE_OK.store(false, Relaxed);
    }

    #[test]
    fn the_line_of_a_level_names_it_and_says_when_the_title_upscales_its_probes() {
        // The getter's rows: the table starts at `+0x6B4D760`, and a level outside 0 to 3 has the nearest one.
        assert_eq!([-1, 0, 1, 2, 3, 4].map(level_row), [0x06B4_D760, 0x06B4_D760, 0x06B4_D860, Q2, Q3, Q3]);

        let high = LevelProbes { level: 2, apart: 32, aimed_at: 32 };
        assert!(!high.upscaled());
        assert_eq!(high.line(), "RT Ultra: global illumination at level 2 of the title (under Ultra): screen probes 32 pixels apart");
        let ultra = LevelProbes { level: 3, apart: 16, aimed_at: 16 };
        assert!(!ultra.upscaled());
        assert_eq!(ultra.line(), "RT Ultra: global illumination at level 3 of the title (Ultra): screen probes 16 pixels apart");
        // What 2.2.0 left High at with the option on.
        let high_of_2_2_0 = LevelProbes { level: 2, apart: 32, aimed_at: 16 };
        assert!(high_of_2_2_0.upscaled());
        assert_eq!(
            high_of_2_2_0.line(),
            "RT Ultra: global illumination at level 2 of the title (under Ultra): screen probes 32 pixels apart, upscaled by the title to 16"
        );
    }

    /// The messages that say the level of global illumination among those the log is given while `f` runs.
    fn levels_said(f: impl FnOnce()) -> Vec<String> {
        use std::sync::{Arc, Mutex};

        struct Lines(Arc<Mutex<Vec<String>>>);

        impl tracing::Subscriber for Lines {
            fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
                true
            }

            fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
                tracing::span::Id::from_u64(1)
            }

            fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

            fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

            fn event(&self, event: &tracing::Event<'_>) {
                struct Text(String);
                impl tracing::field::Visit for Text {
                    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                        if field.name() == "message" {
                            self.0 = format!("{value:?}");
                        }
                    }
                }
                let mut text = Text(String::new());
                event.record(&mut text);
                self.0.lock().unwrap_or_else(|e| e.into_inner()).push(text.0);
            }

            fn enter(&self, _: &tracing::span::Id) {}

            fn exit(&self, _: &tracing::span::Id) {}
        }

        let lines = Arc::new(Mutex::new(Vec::new()));
        tracing::subscriber::with_default(Lines(lines.clone()), f);
        let lines = lines.lock().unwrap_or_else(|e| e.into_inner());
        lines.iter().filter(|line| line.starts_with("RT Ultra: global illumination at level")).cloned().collect()
    }

    #[test]
    fn the_log_says_the_level_a_frame_reset_goes_to_and_the_probes_the_title_is_left_with() {
        if !in_a_process_with_ultra_gi("SUSPECT_TEST_ULTRA_GI_LEVEL_SAID", None) {
            return;
        }
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        BASE.store(base, Relaxed);
        UPSCALE_OK.store(true, Relaxed);

        // The option on and the title's own setting at High, as in the log of the player with the dark trails, whose
        // only word of the probes was that of Ultra's row.
        launch_with_ultra_gi(base);
        assert_eq!(
            levels_said(|| frame_reset(base, First::Hook, 2)),
            ["RT Ultra: global illumination at level 2 of the title (under Ultra): screen probes 32 pixels apart"]
        );

        // Whichever callback runs first, what a reset says is what the title has when the whole reset is over, and it
        // is said once for each change: High, Ultra, and down to High again without leaving the title.
        let mut said_last = Some(LevelProbes { level: 2, apart: 32, aimed_at: 32 });
        let mut all = Vec::new();
        for first in [First::Hook, First::Maps] {
            launch_with_ultra_gi(base);
            for tier in [2, 2, 3, 3, 2, 2] {
                let said = levels_said(|| frame_reset(base, first, tier));
                let (aimed_at, apart) = spacings(base);
                let left = LevelProbes { level: tier, apart, aimed_at };
                let news = if said_last == Some(left) { Vec::new() } else { vec![left.line()] };
                assert_eq!(said, news, "{first:?}, level {tier}");
                said_last = Some(left);
                all.extend(said);
            }
        }
        assert_eq!(
            all,
            [
                "RT Ultra: global illumination at level 3 of the title (Ultra): screen probes 16 pixels apart",
                "RT Ultra: global illumination at level 2 of the title (under Ultra): screen probes 32 pixels apart",
                "RT Ultra: global illumination at level 3 of the title (Ultra): screen probes 16 pixels apart",
                "RT Ultra: global illumination at level 2 of the title (under Ultra): screen probes 32 pixels apart, upscaled by the title to 16",
            ]
        );
        BASE.store(0, Relaxed);
        UPSCALE_OK.store(false, Relaxed);
    }

    #[test]
    fn experimental_rt_defaults_off_unless_explicitly_opted_in() {
        let gb = 1024u64 * 1024 * 1024;
        for off in [None, Some(""), Some("default"), Some("auto"), Some("off"), Some("0"), Some("false"), Some("typo")] {
            assert!(!experimental_for(off, Some((NVIDIA_VENDOR_ID, 32 * gb))));
            assert!(!experimental_for(off, Some((NVIDIA_VENDOR_ID, 16 * gb))));
            assert!(!experimental_for(off, Some((NVIDIA_VENDOR_ID, 12 * gb))));
            assert!(!experimental_for(off, Some((NVIDIA_VENDOR_ID, 8 * gb))));
            assert!(!experimental_for(off, Some((0x1002, 24 * gb))));
            assert!(!experimental_for(off, None));
        }
        assert!(experimental_for(Some("on"), Some((NVIDIA_VENDOR_ID, 32 * gb))));
        assert!(experimental_for(Some("on"), Some((NVIDIA_VENDOR_ID, 8 * gb))));
        assert!(experimental_for(Some("1"), Some((0x1002, 8 * gb))));
        assert!(experimental_for(Some("true"), None));
        assert!(experimental_for(Some(" ON "), Some((NVIDIA_VENDOR_ID, 16 * gb))));
    }

    #[test]
    fn probe_atlas_32_defaults_off_to_protect_interior_mirrors() {
        for off in [None, Some(""), Some("0"), Some("off"), Some("false"), Some("16")] {
            assert!(!parse_probe_atlas_32(off), "{off:?}");
        }
        for on in [Some("1"), Some("on"), Some("ON"), Some("true"), Some(" 1 ")] {
            assert!(parse_probe_atlas_32(on), "{on:?}");
        }
    }

    #[test]
    fn experimental_q2_and_q3_keep_probe_atlas_16_by_default_and_preserve_32_ssr_steps() {
        const ROW_STRIDE: usize = Q3 - Q2;
        assert_eq!(ROW_STRIDE, 0x100);

        let mut table = [0u8; ROW_STRIDE * 2];
        let q2 = table.as_mut_ptr();
        let q3 = unsafe { q2.add(ROW_STRIDE) };
        let read_i32 = |ptr: *const u8, off: usize| unsafe { ptr.add(off).cast::<i32>().read_unaligned() };
        let write_i32 = |ptr: *mut u8, off: usize, v: i32| unsafe { ptr.add(off).cast::<i32>().write_unaligned(v) };

        // Stock console table values: Q2 has 16 SSR steps and probe atlas 16; Q3 natively has probe atlas 32.
        write_i32(q2, 0x40, 16);
        write_i32(q2, 0xF0, 16);
        write_i32(q3, 0xF0, 32);

        // Default (`atlas_32 = false`): Q2+ raises SSR steps to 32, leaves Q2 probe atlas at 16,
        // and clamps Q3 probe atlas back to 16 so interior mirrors never blow out neon.
        unsafe {
            apply_q2_plus_row(q2, false);
            apply_q3_probe_atlas(q3, false);
        }
        assert_eq!(read_i32(q2, 0x40), 32);
        assert_eq!(read_i32(q2, 0xF0), 16);
        assert_eq!(read_i32(q3, 0xF0), 16);

        // Opt-in (`SUSPECT_RT_PROBE_ATLAS_32=1` -> `atlas_32 = true`): both rows allow 32.
        write_i32(q3, 0xF0, 32);
        unsafe {
            apply_q2_plus_row(q2, true);
            apply_q3_probe_atlas(q3, true);
        }
        assert_eq!(read_i32(q2, 0x40), 32);
        assert_eq!(read_i32(q2, 0xF0), 32);
        assert_eq!(read_i32(q3, 0xF0), 32);
    }

    #[test]
    fn rr_keeps_the_stock_reflection_denoiser_unless_an_rr_denoiser_or_preset_is_asked() {
        for unset_or_off in [None, Some(""), Some("   "), Some("off"), Some("OFF"), Some("0"), Some("false")] {
            let (m, set) = (parse_mode(unset_or_off), explicit_env_set(unset_or_off));
            assert!(!set, "{unset_or_off:?}");
            assert_eq!(effective_tune(m, set, RrDenoiser::Stock, false), None);
            assert_eq!(effective_tune(m, set, RrDenoiser::Stock, true), None);
            assert_eq!(effective_tune(m, set, RrDenoiser::Light, false), None);
            assert_eq!(effective_tune(m, set, RrDenoiser::Light, true), Some((4, RR_LIGHT)));
            assert_eq!(effective_tune(m, set, RrDenoiser::Raw, false), None);
            assert_eq!(effective_tune(m, set, RrDenoiser::Raw, true), Some((3, RAW)));
        }

        for keep_stock in [Some("stock"), Some("STOCK"), Some("keep")] {
            let (m, set) = (parse_mode(keep_stock), explicit_env_set(keep_stock));
            assert!(set, "{keep_stock:?}");
            assert_eq!(m, 0);
            for rr in [RrDenoiser::Stock, RrDenoiser::Light, RrDenoiser::Raw] {
                assert_eq!(effective_tune(m, set, rr, true), None, "{keep_stock:?} {rr:?}");
            }
        }

        let explicit = |v: &str| (parse_mode(Some(v)), explicit_env_set(Some(v)));
        let (crisp, crisp_set) = explicit("crisp");
        let (max, max_set) = explicit("max");
        let (raw, raw_set) = explicit("raw");
        assert_eq!(effective_tune(crisp, crisp_set, RrDenoiser::Raw, true), Some((1, CRISP)));
        assert_eq!(effective_tune(max, max_set, RrDenoiser::Stock, false), Some((2, MAX)));
        assert_eq!(effective_tune(raw, raw_set, RrDenoiser::Stock, false), Some((3, RAW)));
    }

    #[test]
    fn an_asked_frame_skips_the_reflection_tune_and_a_stood_down_one_tunes_and_restores_them() {
        let _serial = crate::rrtitle::title_guard::serial();
        const LO: usize = 0x06B4_0000;
        let mut mem = vec![0u8; 0x2_0000];
        let base = (mem.as_mut_ptr() as usize).wrapping_sub(LO);
        let reflection = [SR_DENOISE, SR_SPATIAL, SR_CAP1, SR_CAP2, SR_RAMP, SR_MIN_BLEND, SR_MIN_ALPHA2, SR_TRACE4];
        let sentinel = |m: &mut Vec<u8>| {
            for rva in reflection {
                m[rva - LO..rva - LO + 4].copy_from_slice(&[0xab; 4]);
            }
        };
        let untouched = |m: &Vec<u8>| reflection.iter().all(|&rva| m[rva - LO..rva - LO + 4] == [0xab; 4]);
        sentinel(&mut mem);
        unsafe { apply_tune_armed(base, RAW, || true) };
        assert!(untouched(&mem));
        assert_eq!(unsafe { read::<f32>(base, GI_SCREEN_HYST) }, RAW.screen_hyst);
        let stock = unsafe { read_stock_globals(base) };
        unsafe { apply_tune_armed(base, RAW, || false) };
        assert!(!untouched(&mem));
        assert_eq!(unsafe { read::<u8>(base, SR_DENOISE) }, 0);
        unsafe { restore_stock_armed(base, &StockGlobals { denoise: 7, spatial: 7, ..stock }, || false) };
        assert_eq!(unsafe { (read::<u8>(base, SR_DENOISE), read::<i32>(base, SR_SPATIAL)) }, (7, 7));
    }

    #[test]
    fn the_tune_and_the_restore_each_act_on_one_reading_of_the_decision_under_the_spatial_lock() {
        let _serial = crate::rrtitle::title_guard::serial();
        const LO: usize = 0x06B4_0000;
        let mut mem = vec![0u8; 0x2_0000];
        let base = (mem.as_mut_ptr() as usize).wrapping_sub(LO);
        let stock = StockGlobals { spatial: 9, ..unsafe { read_stock_globals(base) } };
        let reads = std::cell::Cell::new(0u32);
        let flipping = || {
            assert_eq!(SPATIAL.lock.load(Relaxed), 1, "read {}", reads.get());
            reads.set(reads.get() + 1);
            reads.get() % 2 == 0
        };
        let fields = || unsafe { (read::<u8>(base, SR_DENOISE), read::<i32>(base, SR_SPATIAL), read::<i32>(base, SR_CAP1)) };
        unsafe { apply_tune_armed(base, CRISP, &flipping) };
        assert_eq!((reads.get(), fields()), (1, (1, CRISP.spatial, CRISP.cap)));
        unsafe { restore_stock_armed(base, &stock, &flipping) };
        assert_eq!((reads.get(), fields().1), (2, CRISP.spatial));
        unsafe { restore_stock_armed(base, &stock, &flipping) };
        assert_eq!((reads.get(), fields().1), (3, 9));
        unsafe { apply_tune_armed(base, CRISP, &flipping) };
        assert_eq!((reads.get(), fields()), (4, (0, 9, 0)));
        assert_eq!(SPATIAL.lock.load(Relaxed), 0);
        drop(mem);
    }

    #[test]
    fn install_on_an_unset_boot_touches_nothing_on_the_raw_switch_page() {
        let _serial = crate::rrtitle::title_guard::serial();
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let page = SR_SPATIAL & !0xfff;
        mock.guard(page, page + 0x1000);
        assert!(!install(mock.base));
        frame();
        unsafe { on_sr_reset(std::ptr::null_mut()) };
        BASE.store(0, Relaxed);
        UPSCALE_OK.store(false, Relaxed);
        assert_eq!(mock.hits(), 0);
        let _ = unsafe { read::<i32>(mock.base, SR_SPATIAL) };
        assert_eq!(mock.hits(), 1);
    }

    #[test]
    fn an_unset_boot_with_a_tune_live_takes_no_lock_publishes_nothing_and_runs_the_release_writes() {
        let _serial = crate::rrtitle::title_guard::serial();
        assert!(!crate::rrtitle::armed());
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        unsafe {
            write(base, SR_UPSCALE, 1u8);
            write(base, GI_TIER, 3i32);
            write(base, SR_SPATIAL, 4i32);
        }
        let state = crate::rrtitle::title_guard::raw_state();
        let taken = SPATIAL.taken.load(Relaxed);
        assert!(!install(base));
        assert!(!q3_ready());
        unsafe { on_sr_reset(std::ptr::null_mut()) };
        assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, 1);
        frame();
        let stock = unsafe { read_stock_globals(base) };
        let _ = STOCK_GLOBALS.set(stock);
        TUNING.store(true, Relaxed);
        STOCK_OK.store(true, Relaxed);
        unsafe { apply_tune(base, RAW) };
        assert_eq!(unsafe { read::<i32>(base, SR_SPATIAL) }, 0);
        WROTE.store(3, Relaxed);
        frame();
        assert_eq!((WROTE.load(Relaxed), unsafe { read::<i32>(base, SR_SPATIAL) }), (0, 4));
        unsafe {
            apply_tune(base, RAW);
            restore_stock_globals(base, &stock);
            write(base, SR_UPSCALE, 1u8);
            sync_upscale(base);
        }
        assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, 1);
        BASE.store(0, Relaxed);
        TUNING.store(false, Relaxed);
        STOCK_OK.store(false, Relaxed);
        UPSCALE_OK.store(false, Relaxed);
        assert_eq!(SPATIAL.taken.load(Relaxed), taken);
        assert_eq!(crate::rrtitle::title_guard::raw_state(), state);
    }

    #[test]
    fn an_armed_boot_leaves_the_upscale_switch_to_the_title() {
        let _serial = crate::rrtitle::title_guard::serial();
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        unsafe { write(base, SR_UPSCALE, 1u8) };
        UPSCALE_OK.store(true, Relaxed);
        let grids = &crate::rrtitle::BEER_SITES[3..6];
        for mode in [crate::rrtitle::TitleMode::Hooks, crate::rrtitle::TitleMode::Beer] {
            let armed = crate::rrtitle::title_guard::ArmedAs::new(mode);
            for tier in [0i32, 3] {
                for s in grids {
                    unsafe { std::ptr::copy_nonoverlapping(s.expect.as_ptr(), (base + s.rva) as *mut u8, s.expect.len()) };
                }
                suspect_gpu::rrhit::set_full_res_reflections(false);
                unsafe {
                    write(base, GI_TIER, tier);
                    sync_upscale(base);
                    assert!(suspect_gpu::rrhit::full_res_reflections(), "{mode:?} {tier}");
                    suspect_gpu::rrhit::set_full_res_reflections(false);
                    on_sr_reset_armed(base, std::ptr::null());
                }
                assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, 1, "{mode:?} {tier}");
                assert!(suspect_gpu::rrhit::full_res_reflections(), "{mode:?} {tier}: a reset publishes the full grid");
                let full = crate::rrtitle::hooked_mode(mode);
                for s in grids {
                    let now = unsafe { std::slice::from_raw_parts((base + s.rva) as *const u8, s.expect.len()) };
                    assert_eq!(now.iter().all(|&b| b == 0), full, "{mode:?} {tier} {}", s.name);
                }
            }
            drop(armed);
        }
        suspect_gpu::rrhit::set_full_res_reflections(false);
        UPSCALE_OK.store(false, Relaxed);
    }

    #[test]
    fn the_frame_update_hook_puts_the_resolve_back_after_the_time_of_day_update_flips_it() {
        let _serial = crate::rrtitle::title_guard::serial();
        assert!(!crate::rrtitle::armed());
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let base = mock.base;
        BASE.store(base, Relaxed);
        UPSCALE_OK.store(true, Relaxed);
        Q3_READY.store(true, Release);
        for (tier, expected) in [(3i32, 0u8), (2, 1), (0, 1)] {
            unsafe {
                write(base, GI_TIER, tier);
                write(base, SR_UPSCALE, 1u8);
                on_sr_frame_update(std::ptr::null_mut());
            }
            assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, expected, "tier {tier}");
        }
        unsafe {
            write(base, GI_TIER, 3i32);
            write(base, SR_UPSCALE, 1u8);
        }
        UPSCALE_OK.store(false, Relaxed);
        unsafe { on_sr_frame_update(std::ptr::null_mut()) };
        assert_eq!(unsafe { read::<u8>(base, SR_UPSCALE) }, 1);
        Q3_READY.store(false, Release);
        BASE.store(0, Relaxed);
        unsafe { on_sr_frame_update(std::ptr::null_mut()) };
        suspect_gpu::rrhit::set_full_res_reflections(false);
    }

    #[test]
    fn the_frame_update_entry_is_three_whole_instructions_of_the_retail_build() {
        assert_eq!(SR_FRAME_UPDATE, 0x22_AEE0);
        assert_eq!(SR_FRAME_UPDATE_ENTRY, [0x56, 0x53, 0x48, 0x83, 0xEC, 0x28]);
        assert!(SR_FRAME_UPDATE_ENTRY.len() >= 5);
        assert_eq!(SR_FRAME_UPDATE_ENTRY[..2], [0x56, 0x53]);
        assert_eq!(SR_FRAME_UPDATE_ENTRY[2..], [0x48, 0x83, 0xEC, 0x28]);
    }

    #[test]
    fn the_frame_update_hook_is_refused_on_code_that_is_not_the_retail_entry() {
        let _serial = crate::rrtitle::title_guard::serial();
        let mock = crate::rrtitle::title_guard::Guarded::new(0x0880_0000);
        let refused = unsafe {
            suspect_loader::callhook::hook_entry(mock.base + SR_FRAME_UPDATE, &SR_FRAME_UPDATE_ENTRY, on_sr_frame_update)
        };
        assert!(refused.is_err());
    }

    #[test]
    fn rr_denoiser_defaults_to_stock_and_parses_light_and_raw() {
        for stock in [None, Some(""), Some("stock"), Some("off"), Some("1"), Some("bogus")] {
            assert_eq!(parse_rr_denoiser(stock), RrDenoiser::Stock, "{stock:?}");
        }
        assert_eq!(parse_rr_denoiser(Some(" Light ")), RrDenoiser::Light);
        assert_eq!(parse_rr_denoiser(Some("RAW")), RrDenoiser::Raw);
    }

    #[test]
    fn rr_light_keeps_the_reflection_resolve_running_over_stock_gi_and_local_shadows() {
        assert!(RR_LIGHT.denoise);
        assert!(RR_LIGHT.spatial > 0);
        assert_eq!((RR_LIGHT.screen_hyst, RR_LIGHT.screen_weight), (0.995, 8.0));
        assert_eq!(RR_LIGHT.hyst, [0.995, 0.95, 0.95]);
        assert_eq!((RR_LIGHT.iters, RR_LIGHT.batch, RR_LIGHT.trace_scale), (1, 8, 1.0));
        assert_eq!(RR_LIGHT.ls, STOCK_LS);
    }
}
