//! Beer RR on a card whose alias pool shares memory (`crate::poolheap`).
//!
//! The raw chain reads and writes title textures between the title's own passes, where the title's records say nothing
//! of them: one whose memory is another member's too can hold that member's picture by then. So each must have memory
//! of its own, and [`super::require_own`] refuses any that has not. A card of 8 or 10 GB shares the pool, and there
//! every one of them was refused. Here the members the chain binds are kept out of the pool's heap, as every member is
//! on a card that does not share, and all the others go on sharing.
//!
//! The pool is laid out before the chain has seen one of them, so they are told **by description**: the formats the
//! chain's own checks take (`energy::check_texture`, `distance::depth_view`, `layers`, `guides::surfaces`), at the
//! render size the title was last told ([`crate::dlss::told_render`]). What those checks would take, this keeps out.
//! Two bindings are taken in any format, the material and the exposure: the material is named as 8-bit colour, the
//! exposure as anything tiny. Should a description miss one, its **shape is learnt** where the chain refuses it: what
//! the chain binds is noted for [`LEARN_FRAMES`] frames and the title is asked for one frame reset, which places the
//! pool again. Should the chain be refused one it did not bind in those frames, as the water's may be, that is done once
//! more, and never a third time in a run ([`MOST_ASKED`]).
//!
//! What is kept out has a ceiling in bytes ([`CEILING`]), over all of a placement's layouts, and a description takes
//! more than the chain binds: at a large render size all the targets of these formats can be more than fits. So the
//! surest are kept first ([`Need`]) and the others as far as they fit: what was seen bound where the title places it
//! again, then what is like it, then what is only described. The chain refuses what is left, as it always did.
//!
//! With this off ([`SWITCH`] at `0`) Beer RR is not armed beside a pool that shares from the start, as from 2.0.1 to
//! 2.3.0. A title in its raw state whose chain is refused is worse to look at than one never put in it. That is also what
//! a card of 12 or 16 GB came to without this: it starts with room, and its pool can share later, when memory is short
//! (`crate::cardmem::shares_by_need`).

use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
};
use windows::Win32::Graphics::Dxgi::Common::*;

/// `1` turns this on, `0` off: a shared pool refuses Beer RR at the start, as in 2.0.1. Read once; it has no part in
/// any cache's key.
const SWITCH: &str = "SUSPECT_RR_RAW_SHARED_POOL";

/// What a start does that [`SWITCH`] says nothing to, on every card that shares its pool.
const ON_BY_DEFAULT: bool = suspect_settings_core::pipeline::RAW_BESIDE_SHARED_ON;

/// The most memory kept out of the pool's heap in one placement.
pub(crate) const CEILING: u64 = 384 << 20;

/// The least budget Beer RR is armed with beside a shared pool. Cards of 8 GB report 6.7 to 7.0 GiB, those of 6 GB
/// about 5.
const LEAST_BUDGET: u64 = suspect_settings_core::pipeline::RAW_BESIDE_SHARED;

/// What the title textures one frame of the chain can bind come to, counted in textures of 32 bits a pixel at the
/// render size: depth and the water's (2), the ray words, the samples, the material and two opaque outputs (7); for
/// water and for glass the samples, the owners and two outputs (15); the trace's distance and owners (17); the guides'
/// water surface and hit (19), glass layer, of twice that size, and distance (22); and one for all that is small.
const TEXTURES: u64 = 23;

/// How far past the render size a side of a target made for it can reach.
const SLACK: u64 = 64;

/// A side of the largest texture taken for the exposure.
const TINY: u64 = 64;

const TOO_LARGE: &str = "the render size needs too much memory";

const LEARN_FRAMES: u64 = 90;
/// Each is a hitch, and for a moment the old pool's memory beside the new one's.
const MOST_ASKED: u32 = 2;
const MOST_SHAPES: usize = 64;

/// The formats of what every raw frame binds.
const NAMED: [DXGI_FORMAT; 12] = [
    DXGI_FORMAT_R32_FLOAT,
    DXGI_FORMAT_R32_TYPELESS,
    DXGI_FORMAT_R32_UINT,
    DXGI_FORMAT_R32G8X24_TYPELESS,
    DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS,
    DXGI_FORMAT_R11G11B10_FLOAT,
    DXGI_FORMAT_R8G8B8A8_TYPELESS,
    DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    DXGI_FORMAT_R8G8B8A8_UINT,
    DXGI_FORMAT_R16G16_FLOAT,
    DXGI_FORMAT_R16G16_TYPELESS,
];

/// Of those, the ones on the trace's grid, which can be half the render size.
const TRACED: [DXGI_FORMAT; 4] =
    [DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32_TYPELESS, DXGI_FORMAT_R16G16_FLOAT, DXGI_FORMAT_R16G16_TYPELESS];

/// The other formats the layers' samples are taken in, and the glass layer's.
const WIDE: [DXGI_FORMAT; 6] = [
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_TYPELESS,
    DXGI_FORMAT_R32G32B32A32_FLOAT,
    DXGI_FORMAT_R32G32B32A32_TYPELESS,
    DXGI_FORMAT_R32G32_UINT,
    DXGI_FORMAT_R32G32_TYPELESS,
];

fn switch(value: Option<&OsStr>) -> bool {
    suspect_core::switch::word_in(SWITCH, value, &["1", "on", "true", "yes", "0", "off", "false", "no"])
        .map_or(ON_BY_DEFAULT, |word| matches!(word, "1" | "on" | "true" | "yes"))
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| switch(std::env::var_os(SWITCH).as_deref()))
}

/// What the chain's textures come to at `render`, sides on the 128 pixels a 64 KiB tile of theirs has.
fn expected(render: [u32; 2]) -> u64 {
    let [w, h] = render.map(|side| u64::from(side).next_multiple_of(128));
    w * h * 4 * TEXTURES
}

/// Whether Beer RR can be armed beside a pool that shares: what its textures are expected to take, or why not. Once
/// armed there is no way back in that run, so what is not known is a no.
fn at_start(on: bool, budget: Option<u64>, render: Option<[u32; 2]>) -> Result<u64, &'static str> {
    if !on {
        return Err("switched off");
    }
    let budget = budget.ok_or("the card's budget is not known")?;
    if budget < LEAST_BUDGET {
        return Err("the card's budget is too small");
    }
    let bytes = expected(render.ok_or("the render size is not known")?);
    if bytes > CEILING { Err(TOO_LARGE) } else { Ok(bytes) }
}

/// Whether the title can go over to a render size of `scale` of its output while it runs. Beside a shared pool not to
/// one the start would refuse: the title is in its raw state by then, and its own filters are off.
pub fn takes(scale: f64) -> bool {
    let render = || crate::dlss::dispatched_sizes().and_then(|[_, _, w, h]| crate::dlss::render_at([w, h], scale));
    !super::state::boot_mode() || render().is_none_or(|render| expected(render) <= CEILING) || !crate::cardmem::share_pool()
}

/// Whether the title can be put in its raw state on this card, for an output of `output`: always where the alias pool
/// does not share, and where it does if what the chain needs can be kept out of it ([`at_start`]).
pub fn fits_the_pool(output: Option<(u32, u32)>) -> Result<(), &'static str> {
    if !crate::cardmem::share_pool() {
        return Ok(());
    }
    fits_beside(output.and_then(|(w, h)| crate::dlss::asked_render([w, h])))
}

fn fits_beside(render: Option<[u32; 2]>) -> Result<(), &'static str> {
    let budget = crate::cardmem::figures().map(|f| f.budget);
    let said = at_start(on(), budget, render);
    let [w, h] = render.unwrap_or_default();
    tracing::info!(
        "SUSPECT_RR_RAW_POOL start ok={} budget_mib={} render={w}x{h} expected_mib={} ceiling_mib={} reason=\"{}\"",
        u8::from(said.is_ok()),
        budget.unwrap_or(0) >> 20,
        said.unwrap_or(0) >> 20,
        CEILING >> 20,
        said.err().unwrap_or("kept out of the shared pool"),
    );
    // The menu has a word of its own for the size: a lower mode of the upscaler helps there.
    said.map(|_| ()).map_err(|why| if why == TOO_LARGE { "render_too_large" } else { "alias_pool_shared" })
}

/// Why a member is kept out, the surest first: it lies where the chain was seen to bind one like it, it is like one
/// seen bound, or it is described as what the chain binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Need {
    Bound,
    Seen,
    Named,
    Wide,
}

const NEEDS: [(Need, &str); 4] =
    [(Need::Bound, "bound"), (Need::Seen, "seen"), (Need::Named, "named"), (Need::Wide, "wide")];

/// What is known of a texture the chain bound, in this placement or an earlier one. The next one's objects are new;
/// a texture of the render size follows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    /// How far into the pool's reservation it lay, where the next placement of the same targets has it again; none: it
    /// was no texture of the pool's, and says nothing of those.
    at: Option<usize>,
    format: DXGI_FORMAT,
    /// Its flags, without the target flag the layer can add (`crate::resource` `host_texture`).
    flags: i32,
    size: [u64; 2],
    of_render: bool,
}

fn size_of(desc: &D3D12_RESOURCE_DESC) -> [u64; 2] {
    [desc.Width, u64::from(desc.Height)]
}

/// Whether `size` is that of a target made for `wanted`; not known: of any full view.
fn made_for(size: [u64; 2], wanted: Option<[u32; 2]>) -> bool {
    match wanted {
        Some(wanted) => (0..2).all(|i| (u64::from(wanted[i])..u64::from(wanted[i]) + SLACK).contains(&size[i])),
        None => size[0] >= 512 && size[1] >= 288,
    }
}

impl Shape {
    fn of(desc: &D3D12_RESOURCE_DESC, at: Option<usize>, render: Option<[u32; 2]>) -> Self {
        let size = size_of(desc);
        Self {
            at,
            format: desc.Format,
            flags: desc.Flags.0 & !D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET.0,
            size,
            of_render: render.is_some() && made_for(size, render),
        }
    }

    fn fits(&self, desc: &D3D12_RESOURCE_DESC, render: Option<[u32; 2]>) -> bool {
        let other = Self::of(desc, None, render);
        (self.format, self.flags) == (other.format, other.flags)
            && (self.size == other.size || (self.of_render && other.of_render))
    }
}

/// Whether the chain could bind a member of `desc` that lies `at` bytes into the pool's reservation, with the title
/// rendering at `render`, and how surely.
fn need(desc: &D3D12_RESOURCE_DESC, at: usize, render: Option<[u32; 2]>, seen: &[Shape]) -> Option<Need> {
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.DepthOrArraySize != 1 || desc.SampleDesc.Count > 1 {
        return None;
    }
    let like = seen.iter().filter(|shape| shape.at.is_some() && shape.fits(desc, render));
    if let Some(need) = like.map(|shape| if shape.at == Some(at) { Need::Bound } else { Need::Seen }).min() {
        return Some(need);
    }
    let size = size_of(desc);
    let full = made_for(size, render);
    let traced = TRACED.contains(&desc.Format) && made_for(size, render.map(|r| r.map(|side| side / 2)));
    if size.iter().all(|&side| side <= TINY) || NAMED.contains(&desc.Format) && full || traced {
        Some(Need::Named)
    } else {
        (WIDE.contains(&desc.Format) && full).then_some(Need::Wide)
    }
}

/// Which of `needs`, a member's each with its bytes, `room` bytes hold: the surest first, then of the others what still
/// fits. And what they come to.
fn choose(needs: &[(Option<Need>, u64)], room: u64) -> (Vec<bool>, u64) {
    let mut order: Vec<(Need, usize)> = needs.iter().enumerate().filter_map(|(i, &(need, _))| Some((need?, i))).collect();
    order.sort_unstable();
    let (mut kept, mut held) = (vec![false; needs.len()], 0);
    for (_, i) in order {
        if needs[i].1 <= room - held {
            kept[i] = true;
            held += needs[i].1;
        }
    }
    (kept, held)
}

/// Which of `members` (a description, how far into the reservation it lies, and its bytes) of a layout that shares are
/// kept out of its heap, `already` bytes being kept out in the placement's other layouts. Empty, or none: the layout is
/// what it is without Beer RR.
pub(crate) fn kept_out<'a>(members: impl Iterator<Item = (&'a D3D12_RESOURCE_DESC, usize, u64)>, already: u64) -> Vec<bool> {
    if !super::armed() || !on() {
        return Vec::new();
    }
    let render = crate::dlss::told_render();
    let (needs, formats): (Vec<_>, Vec<_>) = {
        let learnt = learnt();
        members.map(|(desc, at, bytes)| ((need(desc, at, render, &learnt.shapes), bytes), desc.Format.0)).unzip()
    };
    let (kept, kept_bytes) = choose(&needs, CEILING.saturating_sub(already));
    let [w, h] = render.unwrap_or_default();
    let all: u64 = needs.iter().filter(|(need, _)| need.is_some()).map(|(_, bytes)| bytes).sum();
    let mut by_format = std::collections::BTreeMap::<i32, usize>::new();
    for (format, _) in formats.iter().zip(&kept).filter(|(_, kept)| **kept) {
        *by_format.entry(*format).or_default() += 1;
    }
    // Of each need, how many are kept and how many there are.
    let of = |wanted: Need| {
        let its = || needs.iter().zip(&kept).filter(|((need, _), _)| *need == Some(wanted));
        [its().filter(|(_, kept)| **kept).count(), its().count()]
    };
    let by_need = NEEDS.map(|(need, name)| {
        let [kept, all] = of(need);
        format!(" {name}={kept}/{all}")
    });
    let by_need = by_need.concat();
    let line = format!(
        "SUSPECT_RR_RAW_POOL layout kept={} of={} kept_mib={} asked_mib={} ceiling_mib={} render={w}x{h}{by_need} formats={by_format:?}",
        kept.iter().filter(|&&kept| kept).count(),
        kept.len(),
        kept_bytes >> 20,
        all >> 20,
        CEILING >> 20,
    );
    // What the chain was seen to bind and still shares its memory is refused again.
    let [bound, all_bound] = of(Need::Bound);
    if bound != all_bound { tracing::warn!("{line}") } else { tracing::info!("{line}") }
    kept
}

/// The shapes seen bound, and how far one more placement is.
struct Learnt {
    shapes: Vec<Shape>,
    /// The frame of the refusal that is being learnt from.
    since: Option<u64>,
    /// The placements asked for.
    asked: u32,
}

impl Learnt {
    const fn new() -> Self {
        Self { shapes: Vec::new(), since: None, asked: 0 }
    }

    /// Whether it is new.
    fn note(&mut self, shape: Shape) -> bool {
        let new = !self.shapes.contains(&shape) && self.shapes.len() < MOST_SHAPES;
        if new {
            self.shapes.push(shape);
        }
        new
    }

    /// A binding was refused at frame `now`, its shape `new` or known: whether that starts the learning. What was
    /// known and is refused all the same would be again.
    fn refused(&mut self, new: bool, now: u64) -> bool {
        let starts = self.since.is_none() && self.asked < MOST_ASKED && (new || self.asked == 0);
        if starts {
            self.since = Some(now);
        }
        starts
    }

    /// Whether the frame reset is asked for now: [`LEARN_FRAMES`] after the refusal, which ends the learning.
    fn due(&mut self, now: u64) -> bool {
        let due = self.since.is_some_and(|since| now >= since + LEARN_FRAMES);
        if due {
            self.since = None;
            self.asked += 1;
        }
        due
    }
}

static LEARNT: Mutex<Learnt> = Mutex::new(Learnt::new());
/// Between a refusal learnt from and the frame reset asked for.
static LEARNING: AtomicBool = AtomicBool::new(false);

fn learnt() -> MutexGuard<'static, Learnt> {
    LEARNT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The chain refused `copy`: its memory is the pool's.
pub(super) fn refused(copy: &crate::resource::HostTexture) {
    if !super::armed() || !on() {
        return;
    }
    let new = noted(copy);
    let mut learnt = learnt();
    if learnt.refused(new, crate::queue::presented()) {
        LEARNING.store(true, Relaxed);
    }
}

pub(super) fn learning() -> bool {
    LEARNING.load(Relaxed)
}

/// The chain binds `copy`, while [`learning`].
pub(super) fn note(copy: &crate::resource::HostTexture) {
    noted(copy);
}

/// Whether that is new.
fn noted(copy: &crate::resource::HostTexture) -> bool {
    let desc = copy.desc();
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D {
        return false;
    }
    let shape = Shape::of(desc, copy.pool_at(), crate::dlss::told_render());
    let new = learnt().note(shape);
    if new {
        tracing::info!(
            "SUSPECT_RR_RAW_POOL bound format={} size={}x{} flags={:#x} at={:#x?} own={}",
            shape.format.0,
            shape.size[0],
            shape.size[1],
            shape.flags,
            shape.at,
            u8::from(!copy.pooled()),
        );
    }
    new
}

/// Once enough frames were seen since the refusal, the pool is placed again.
pub(super) fn learnt_enough() {
    let shapes = {
        let mut learnt = learnt();
        if !learnt.due(crate::queue::presented()) {
            return;
        }
        LEARNING.store(false, Relaxed);
        learnt.shapes.len()
    };
    let asked = crate::dlss::ask_frame_reset();
    tracing::info!("SUSPECT_RR_RAW_POOL again asked={} shapes={shapes}", u8::from(asked));
}

#[cfg(test)]
pub(super) fn shapes_for_test() -> usize {
    learnt().shapes.len()
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
