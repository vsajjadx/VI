//! The water's surface for the guides of the ordinary Ray Reconstruction.
//!
//! The title draws water after its G-buffer, so the guides of a pixel of water are those of the ground below
//! or of nothing, and the network takes what the water mirrors for the ground's own noise. The raw
//! reflections (`crate::rrraw`) put the water in with passes of their own ([`super::water`]); this is for the
//! route everybody else is on.
//!
//! The title's textures are read right behind the dispatch that reads them itself, its water ray prepass:
//! they are readable there, and later in the frame their memory may be another texture's. What it read is
//! kept in two textures of ours, for one decode ([`crate::rrdecode`]):
//! - The lists are recorded on several threads, a decode as likely before its frame's prepass or behind the
//!   next one's; the card runs them in the title's order. So the card says which water is of a frame. A
//!   prepass marks what it leaves with 1, or with 2 where nobody took the one before; a decode shows water
//!   marked 1 and has the marks wiped behind it ([`wipe`]). A frame without water, or one in which two views
//!   have some, shows none.
//! - Only the size that Ray Reconstruction last had is kept.
//! - The decode is on the graphics queue. Water is taken only once a list that kept some was seen to run
//!   there, and never again once one ran on the other queue, whose writes could meet the decode's reads.
//!
//! What is kept and the rule of what counts as water are VODKA v0.9.2's (crates/larp-gpu/src/rr/water.rs and
//! rr/convert.rs, skuzadev, after larp-more-better's water guide), GPL-3.0-or-later, adapted by hand on
//! 2026-12-24. That the card is the one to say which copy is of a frame is Kelvaroq's (build 19,
//! rr/captures.rs, GPL-3.0-or-later); the marks are our own way to it.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::descriptor::View;
use crate::host::HostList;
use crate::object::This;
use crate::resource::HostTexture;

use super::super::distance::depth_view;
use super::super::energy::{
    ComputePass, OutputState, Prepared, ReadView, WriteView, cached_pass, check_extent, groups, texture_desc,
};
use super::surfaces::{Lookup, SURFACE_FORMATS, WATER_DEPTH, WATER_SURFACE};
use super::{ROOM, texture};

/// The title's packed colour: the normal in 24 bits, and the roughness in the low 6 of alpha. Ours has the
/// mark in the two above.
pub(crate) const SURFACE: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
pub(crate) const DEPTH: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;

/// Frames after the last decode for which something is still kept, and after the last that was kept for which
/// a decode still looks.
const FRESH_FRAMES: u64 = 4;

/// The mark of what is about to be written over `kept`: how many passes wrote since the last decode, 2 for more.
/// In the two high bits of an alpha of 8.
pub(super) const MARK: &str = r#"
uint mark_over(float4 kept) {
    uint before = uint(round(saturate(kept.a) * 255.0)) >> 6u;
    return (before == 0u ? 1u : 2u) << 6u;
}
"#;

const ROOT: &str = "RootConstants(num32BitConstants=2, b0), DescriptorTable(SRV(t0, numDescriptors=2), UAV(u0, numDescriptors=2))";
static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();

const SOURCE: &str = r#"
cbuffer Constants : register(b0) {
    uint2 size;
};
Texture2D<float4> water_in : register(t0);
Texture2D<float> depth_in : register(t1);
RWTexture2D<unorm float4> water_out : register(u0);
RWTexture2D<float> depth_out : register(u1);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    float4 water = water_in[id.xy];
    uint roughness = uint(round(saturate(water.a) * 255.0)) & 63u;
    water_out[id.xy] = float4(water.rgb, float(mark_over(water_out[id.xy]) | roughness) / 255.0);
    depth_out[id.xy] = depth_in[id.xy];
}
"#;

const WIPE_ROOT: &str = "RootConstants(num32BitConstants=2, b0), DescriptorTable(UAV(u0))";
static WIPE: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();

const WIPE_SOURCE: &str = r#"
cbuffer Constants : register(b0) {
    uint2 size;
};
RWTexture2D<unorm float4> kept : register(u0);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    kept[id.xy] = 0.0;
}
"#;

/// `SUSPECT_RR_WATER_GUIDE=0` leaves the ground below in the guides. The raw reflections have their own.
pub(crate) fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| {
        let on = crate::rrdecode::parse_on(std::env::var("SUSPECT_RR_WATER_GUIDE").ok().as_deref());
        tracing::info!(on, "DLSS Ray Reconstruction: the water's surface in the guides (SUSPECT_RR_WATER_GUIDE)");
        on
    }) && !crate::rrraw::armed()
}

/// Makes the pass, on the thread that made the guides' own: no frame waits for the compiler.
pub(crate) fn prepare() {
    if wanted()
        && let Err(why) = wiping().and_then(|_| cached_pass(&PASS, ROOT, MARK, SOURCE))
    {
        tracing::warn!(why, "DLSS Ray Reconstruction: the pass that keeps the water's surface was not made");
    }
}

/// The pass that [`wipe`] records. Whoever keeps something makes it before their own, and keeps nothing without it.
pub(super) fn wiping() -> Result<&'static ComputePass, &'static str> {
    cached_pass(&WIPE, WIPE_ROOT, "", WIPE_SOURCE)
}

/// What a decode of a view of `size` records behind itself: the marks of the `surface` it showed go, so that no
/// later decode shows it.
pub(crate) fn wipe(surface: &ID3D12Resource, size: [u32; 2]) -> Result<Prepared<'_, 0, 1, 2>, &'static str> {
    let pass = WIPE.get().ok_or("the marks cannot be wiped yet")?.as_ref().map_err(|why| *why)?;
    pass.plan([], [WriteView::texture(surface, size, SURFACE)?], size, groups(size, 8), OutputState::Read)
}

/// The view of the last decode, and when something was last kept for it.
pub(super) struct Views {
    /// Its size and its frame.
    view: Option<([u32; 2], u64)>,
    kept: Option<u64>,
}

impl Views {
    pub(super) const fn new() -> Self {
        Self { view: None, kept: None }
    }

    /// The size to keep of a prepass whose textures are `size` in frame `now`: that of the view Ray
    /// Reconstruction has, where it fits in them.
    pub(super) fn wanted(&self, size: [u32; 2], now: u64) -> Option<[u32; 2]> {
        let (view, frame) = self.view?;
        (view[0] <= size[0] && view[1] <= size[1] && now.saturating_sub(frame) <= FRESH_FRAMES).then_some(view)
    }

    /// A decode of a view of `size` in frame `now`: whether it is to look at what is kept. Which frame's that will
    /// be when it runs is not known here: its own may be recorded only later.
    pub(super) fn take(&mut self, size: [u32; 2], now: u64) -> bool {
        let same = self.view.replace((size, now)).is_some_and(|(view, _)| view == size);
        same && self.kept.is_some_and(|kept| now.saturating_sub(kept) <= FRESH_FRAMES)
    }

    /// Something was recorded for the view in frame `now`.
    pub(super) fn leave(&mut self, now: u64) {
        self.kept = Some(now);
    }

    /// The view is gone, and what was kept for it.
    pub(super) fn forget(&mut self) {
        *self = Self::new();
    }
}

/// Ours, of the view's size and at rest readable by shaders.
struct Kept {
    size: [u32; 2],
    surface: ID3D12Resource,
    depth: ID3D12Resource,
}

struct Water {
    views: Views,
    kept: Option<Kept>,
}
// SAFETY: D3D12 resources are free-threaded; reached under `WATER`'s lock.
unsafe impl Send for Water {}

static WATER: Mutex<Water> = Mutex::new(Water { views: Views::new(), kept: None });

fn water() -> MutexGuard<'static, Water> {
    WATER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets the textures go: each list that names them has its share. Water is kept again once Ray
/// Reconstruction has another view.
pub(crate) fn clear() {
    let mut water = water();
    water.views.forget();
    let kept = water.kept.take();
    drop(water);
    drop(kept);
}

/// Where the lists that kept something ran, as far as it was seen.
pub(super) struct RanOn(AtomicU8);

const UNSEEN: u8 = 0;
const GRAPHICS: u8 = 1;
const OTHER: u8 = 2;

impl RanOn {
    pub(super) const fn new() -> Self {
        Self(AtomicU8::new(UNSEEN))
    }

    /// One of them ran on `queue`.
    fn seen(&self, queue: usize) {
        let _ = self.0.fetch_update(Relaxed, Relaxed, |known| Some(seen_on(known, queue)));
    }

    /// `list` keeps something: where it runs is noted once it does.
    pub(super) fn watch(&'static self, list: &HostList) {
        list.after_signal(|fence| self.seen(fence.queue));
    }

    /// All that were seen ran where the decode does.
    pub(super) fn graphics(&self) -> bool {
        self.0.load(Relaxed) == GRAPHICS
    }

    /// One ran elsewhere: nothing is to be kept any more.
    pub(super) fn elsewhere(&self) -> bool {
        self.0.load(Relaxed) == OTHER
    }
}

/// What is known after such a list ran on `queue`.
fn seen_on(known: u8, queue: usize) -> u8 {
    if known != OTHER && queue == crate::queues::GRAPHICS { GRAPHICS } else { OTHER }
}

static RAN_ON: RanOn = RanOn::new();

/// Whether the view `words` (as [`View::Shader`]'s) is of a 2D texture's first mip and plane.
fn whole(words: &[u32; 10]) -> bool {
    words[1] == D3D12_SRV_DIMENSION_TEXTURE2D.0 as u32 && words[4] == 0 && words[6] == 0
}

/// The host's copy of a texture as the title's prepass has it bound.
fn bound(view: Option<View>) -> Result<Arc<HostTexture>, &'static str> {
    let Some(View::Shader(resource, words)) = view else {
        return Err("one of its textures is not bound");
    };
    if words.as_deref().is_some_and(|words| !whole(words)) {
        return Err("one of its textures is bound in part");
    }
    let this = resource as This;
    if crate::resource::alias_of(this).is_some() {
        return Err("one of its textures is another's memory");
    }
    crate::resource::host_copy(this).ok_or("one of its textures has no host copy")
}

/// Right behind the title's water ray prepass on `list`: records the copy of what it read, found with
/// `lookup`. Whether it did, and so left the list in a state of its own.
pub(crate) fn dispatched(list: &HostList, lookup: Lookup<'_>) -> bool {
    if !wanted() || !crate::dlss::rr_active() || RAN_ON.elsewhere() {
        return false;
    }
    let Some(Ok(pass)) = PASS.get() else {
        return false;
    };
    match keep(list, pass, lookup) {
        Ok(kept) => kept,
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::info!(why, "DLSS Ray Reconstruction: a view's water is left out of the guides (said once)");
            }
            false
        }
    }
}

fn keep(list: &HostList, pass: &'static ComputePass, lookup: Lookup<'_>) -> Result<bool, &'static str> {
    let of = |slot: super::surfaces::Slot| bound(lookup(slot.0, slot.1));
    let (surface, depth) = (of(WATER_SURFACE)?, of(WATER_DEPTH)?);
    // SAFETY: a live texture's description.
    let desc = unsafe { surface.texture.GetDesc() };
    let now = crate::frame::current();
    let mut water = water();
    let Some(size) = water.views.wanted([u32::try_from(desc.Width).unwrap_or(0), desc.Height], now) else {
        return Ok(false);
    };
    let reads = reads(&surface.texture, &depth.texture, size)?;
    if water.kept.as_ref().is_none_or(|kept| kept.size != size) {
        water.kept = None;
        // New ones are zero, which is no mark.
        water.kept = Some(ROOM.ask(now, || Ok(Kept { size, surface: texture(size, SURFACE)?, depth: texture(size, DEPTH)? }))?);
        tracing::info!(view = ?size, title = ?[desc.Width, u64::from(desc.Height)], "DLSS Ray Reconstruction: the water's surface joins the guides");
    }
    let kept = water.kept.as_ref().ok_or("no texture to keep it in")?;
    pass.plan(reads, writes(kept, size)?, size, groups(size, 8), OutputState::Read)?.record(list);
    water.views.leave(now);
    drop(water);
    list.hold(Box::new((surface, depth)));
    RAN_ON.watch(list);
    Ok(true)
}

fn reads<'a>(surface: &'a ID3D12Resource, depth: &'a ID3D12Resource, size: [u32; 2]) -> Result<[ReadView<'a>; 2], &'static str> {
    check_extent(size)?;
    let desc = texture_desc(surface, size)?;
    if !SURFACE_FORMATS.contains(&desc.Format) || desc.Flags.contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE) {
        return Err("its surface has an unexpected format");
    }
    Ok([ReadView::texture(surface, SURFACE), depth_view(depth, size)?])
}

fn writes(kept: &Kept, size: [u32; 2]) -> Result<[WriteView<'_>; 2], &'static str> {
    Ok([WriteView::texture(&kept.surface, size, SURFACE)?, WriteView::texture(&kept.depth, size, DEPTH)?])
}

/// Where a frame's water is when its decode runs.
pub(crate) struct Taken {
    pub surface: ID3D12Resource,
    pub depth: ID3D12Resource,
}

/// To be asked by every upscaling of a view of `size` that Ray Reconstruction is wanted for: water is kept for the
/// size that asked last. Whoever shows it records its [`wipe`] too.
pub(crate) fn take(size: [u32; 2]) -> Option<Taken> {
    if !wanted() {
        return None;
    }
    let mut water = water();
    if !water.views.take(size, crate::frame::current()) || !RAN_ON.graphics() {
        return None;
    }
    let kept = water.kept.as_ref().filter(|kept| kept.size == size)?;
    Some(Taken { surface: kept.surface.clone(), depth: kept.depth.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rrraw::energy::{
        GUIDES_READ,
        tests::{Fixture, READ, bytes_u32},
    };

    const VIEW: [u32; 2] = [1712, 960];

    /// A prepass in frame `now`: whether its water is recorded.
    fn prepass(views: &mut Views, now: u64) -> bool {
        let kept = views.wanted(VIEW, now).is_some();
        if kept {
            views.leave(now);
        }
        kept
    }

    #[test]
    fn a_decode_looks_for_water_whichever_of_the_two_is_recorded_first() {
        let mut views = Views::new();
        // Nothing is kept before Ray Reconstruction had a view, nor long after it.
        assert!(!prepass(&mut views, 1));
        assert!(!views.take(VIEW, 1));
        assert_eq!(views.wanted(VIEW, 1 + FRESH_FRAMES), Some(VIEW));
        assert_eq!(views.wanted(VIEW, 2 + FRESH_FRAMES), None);
        // Of larger textures the view's part, of a smaller view's nothing.
        assert_eq!(views.wanted([1920, 1080], 2), Some(VIEW));
        assert_eq!(views.wanted([1920, 540], 2), None);
        // Behind its own frame's prepass, before it, and behind the next one's.
        assert!(prepass(&mut views, 2) && views.take(VIEW, 2));
        assert!(views.take(VIEW, 3) && prepass(&mut views, 3));
        assert!(prepass(&mut views, 4) && prepass(&mut views, 4));
        assert!(views.take(VIEW, 4) && views.take(VIEW, 5));
        // A while after the last water there is nothing to look for.
        assert!(views.take(VIEW, 4 + FRESH_FRAMES));
        assert!(!views.take(VIEW, 5 + FRESH_FRAMES));
        // Another size of view takes none of this one's.
        assert!(prepass(&mut views, 10));
        assert!(!views.take([856, 480], 10));
        assert!(!views.take(VIEW, 11), "water is kept anew for the size that is back");
        assert!(prepass(&mut views, 12) && views.take(VIEW, 12));
        views.forget();
        assert!(!prepass(&mut views, 12) && !views.take(VIEW, 12));
    }

    #[test]
    fn water_is_shown_only_while_its_lists_run_where_the_decode_does() {
        use crate::queues::{COMPUTE, GRAPHICS as GRAPHICS_QUEUE};
        assert_eq!(seen_on(UNSEEN, GRAPHICS_QUEUE), GRAPHICS);
        assert_eq!(seen_on(GRAPHICS, GRAPHICS_QUEUE), GRAPHICS);
        for known in [UNSEEN, GRAPHICS, OTHER] {
            assert_eq!(seen_on(known, COMPUTE), OTHER);
        }
        assert_eq!(seen_on(OTHER, GRAPHICS_QUEUE), OTHER, "one time is enough");
        let ran = RanOn::new();
        assert!(!ran.graphics() && !ran.elsewhere(), "unknown until a list ran");
        ran.seen(GRAPHICS_QUEUE);
        assert!(ran.graphics() && !ran.elsewhere());
        ran.seen(COMPUTE);
        ran.seen(GRAPHICS_QUEUE);
        assert!(!ran.graphics() && ran.elsewhere());
    }

    #[test]
    fn only_a_whole_texture_of_a_known_kind_is_read() {
        // Format, dimension, mapping, padding, then the first mip, the mips, the plane and the least mip.
        let view = [28, 4, 0x1688, 0, 0, 1, 0, 0, 0, 0];
        assert!(whole(&view));
        for (at, value) in [(1, 5), (4, 1), (6, 1)] {
            let mut other = view;
            other[at] = value;
            assert!(!whole(&other), "word {at}");
        }
        assert!(bound(None).is_err());
        let mut f = Fixture::new();
        let mut made = |format, size: [u32; 2]| f.texture(size, format, 4, &vec![0; (size[0] * size[1] * 4) as usize], READ, false);
        let surface = made(SURFACE, [8, 4]);
        let depth = made(DEPTH, [8, 4]);
        let small = made(DEPTH, [4, 4]);
        assert!(reads(&surface, &depth, [8, 4]).is_ok());
        assert!(reads(&surface, &depth, [7, 3]).is_ok(), "a view may be smaller than the title's textures");
        assert!(reads(&surface, &small, [8, 4]).is_err());
        assert!(reads(&depth, &depth, [8, 4]).is_err(), "a surface that is no packed colour");
    }

    #[test]
    fn the_card_marks_the_views_part_once_and_a_decode_leaves_it_wiped() {
        let mut f = Fixture::new();
        let (keeping, wiping) = (f.pass(ROOT, MARK, SOURCE), f.pass(WIPE_ROOT, "", WIPE_SOURCE));
        let (title, view) = ([12, 10], [9, 9]);
        let texel = |x: u32, y: u32| [x as u8 * 3, y as u8 * 5, 7, (x * 16 + y) as u8];
        let depth_at = |x: u32, y: u32| (1.0 / (1 + x + y * 12) as f32).to_bits();
        let every = |size: [u32; 2]| (0..size[1]).flat_map(move |y| (0..size[0]).map(move |x| (x, y)));
        let surface: Vec<u8> = every(title).flat_map(|(x, y)| texel(x, y)).collect();
        let surface = f.texture(title, SURFACE, 4, &surface, READ, false);
        let depth = f.texture(title, DEPTH, 4, &bytes_u32(every(title).map(|(x, y)| depth_at(x, y))), READ, false);
        let blank = vec![0; (view[0] * view[1] * 4) as usize];
        let kept = Kept {
            size: view,
            surface: f.texture(view, SURFACE, 4, &blank, GUIDES_READ, true),
            depth: f.texture(view, DEPTH, 4, &blank, GUIDES_READ, true),
        };
        // In the card's order: prepasses, and what a decode leaves behind.
        let steps = [(true, 1), (true, 2), (true, 2), (false, 0), (true, 1), (false, 0), (false, 0), (true, 1)];
        let read: Vec<_> = steps
            .iter()
            .map(|&(prepass, _)| {
                if prepass {
                    let (reads, writes) = (reads(&surface, &depth, view).unwrap(), writes(&kept, view).unwrap());
                    f.dispatch(&keeping, &reads, &writes, &view, groups(view, 8), OutputState::Read);
                } else {
                    let writes = [WriteView::texture(&kept.surface, view, SURFACE).unwrap()];
                    f.dispatch(&wiping, &[], &writes, &view, groups(view, 8), OutputState::Read);
                }
                [f.read(&kept.surface, 4, GUIDES_READ), f.read(&kept.depth, 4, GUIDES_READ)]
            })
            .collect();
        f.run();
        for (step, (&(_, mark), got)) in steps.iter().zip(&read).enumerate() {
            let [got_surface, got_depth] = got.each_ref().map(|read| read.u32_words());
            for (at, (x, y)) in every(view).enumerate() {
                let [r, g, b, a] = texel(x, y);
                let expected = if mark == 0 { [0; 4] } else { [r, g, b, a & 63 | mark << 6] };
                assert_eq!(got_surface[at].to_le_bytes(), expected, "step {step} at {x}, {y}");
                assert_eq!(got_depth[at], depth_at(x, y), "step {step} at {x}, {y}");
            }
        }
    }
}
