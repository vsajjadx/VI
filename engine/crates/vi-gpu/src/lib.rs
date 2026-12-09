//! D3D12.X on host D3D12.
//!
//! D3D12.X records commands from code inlined into the title, which writes
//! packets into the command list while its put pointer is below a limit and
//! calls the list's method otherwise. Our lists keep the limits at zero, so
//! every command arrives here as a call, to be run on host D3D12. The
//! title's GPU addresses are CPU addresses (console memory is unified).
//!
//! [`device`] is the device object titles create, [`dxgi`] its adapter side,
//! [`resource`] heaps and resources, [`fence`] fences, [`queue`] command
//! queues, [`list`] command allocators and lists, [`descriptor`]
//! descriptor heaps, [`root`] root signatures, [`query`] query heaps,
//! [`signature`] command signatures, [`pipeline`] pipeline states,
//! [`frame`] frame pacing, [`object`] what all console graphics objects
//! share, [`console`] which console model the title sees. Planned:
//! `present` (swap chain).

mod submitzones;
pub mod memory_saver;
pub mod mfg_unlock;
pub mod mfg_unlocker;
pub mod framewaits;
#[cfg(feature = "aftermath")]
mod aftermath;
mod allocators;
mod askwhy;
mod texheap;
mod barriers;
mod byteviews;
pub mod nvprofile;
mod pix;
mod made;
mod heaps;
mod sparse;
pub mod cardmem;
mod hostmem;
// `VI_RAM_ACCOUNT=report|walk`, `VI_DRIVER_CACHE_TRIM=report|1`,
// `VI_RAM_KEEP_FREE_MB=report`, `VI_RAM_TRIM=report|1` (off when unset).
mod ramacct;
mod drivercache;
mod ramkeep;
// `VI_MEM=report|verify|1` (+ `VI_MEM_LINES`, `VI_MEM_SPILL`): the RAM manager (B2).
mod memman;
// `VI_HEAP_TRACK=report`: the release build's global allocator, counted when on.
mod heaptrack;
mod poolheap;
mod residency;
pub mod heapfeed;
/// What ends the host's render passes, counted.
#[cfg(feature = "diagnostics")]
mod passes;
pub mod pager;
pub mod pieces;
/// Streamed mip levels on the card, under handles (in the title's memory's place).
pub mod mips;
mod bufobj;
/// The title's freed view slots, held back from its pool while lists in flight can name them.
pub mod slotfree;
/// Diagnostics: what each host descriptor shows, and those that show a destroyed object.
mod shows;
/// Diagnostics: the slots a material's texture-index table names, by what each names.
#[cfg(feature = "diagnostics")]
pub mod tableslots;
pub mod bvh;
pub mod dlss;
pub mod dlssfg;
mod vi_fg;
mod gbuffer;
mod rrdecode;
pub mod ffx;
pub mod fsr;
mod fsrfg;
pub mod capture;
pub mod console;
pub mod copyback;
#[cfg(feature = "diagnostics")]
mod constcheck;
#[cfg(feature = "diagnostics")]
pub mod passrec;
#[cfg(feature = "diagnostics")]
mod copystat;
pub mod descriptor;
pub mod device;
mod draw;
/// Set when the first slow descriptor pass ran: the heavy scene began (read by dstorage's
/// prefetch list, larpcity/larp#2582).
pub static HEAVY_SCENE_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub mod dxgi;
pub mod fence;
pub mod frame;
mod finals;
pub mod cardzones;
mod busacct;
/// `VI_AUDIO_REPORT=gaps` (`vi-hle` audio): audio gap columns at the end of frames.csv.
pub mod audiocsv;
// `VI_HOST_STALL=report`: host create and release calls timed.
mod hoststall;
// `VI_COPY_SLABS=report|verify|1`, `VI_ONE_MAKER=report|1`: small host
// copies from standing heaps; one maker per new copy.
mod copyslab;
mod fillclose;
mod formatviews;
mod halves;
pub mod hdr;
mod host;
mod indirect;
pub mod list;
#[cfg(feature = "diagnostics")]
mod loopreport;
mod meshreport;
pub mod object;
pub mod overlay;
pub mod vi_window;
pub mod pipeline;
mod postfx;
mod vi_streamline;
mod hostcaps;
mod tdr;
pub mod vendor;
mod primitive;
pub mod query;
pub mod queue;
mod queues;
/// `VI_COMPUTE_LIST_GATE`: the gate and classifier of compute-type host lists.
mod computegate;
pub mod reflex;
pub mod streamline;
pub mod regions;
/// `VI_RENDER_LOCKS=report`: copy-queue runs, the view table's lock, the release lock.
mod renderlocks;
/// `VI_VIEW_STRIPES`, `VI_OPT_VIEW_MIRROR`, `VI_OPT_RELEASE_HELD` (ported; off when unset).
mod renderopt;
/// `VI_VIEW_HOLD=report`, `VI_TEX_BEFORE_LOCK=report|1`: the view lock's holds, textures made before it (off when unset).
mod viewhold;
/// `VI_BUFFER_AHEAD=report|1`: buffer host copies made by a worker at the title's view write (off when unset).
mod bufahead;
/// `VI_FAST_HEAP_TABLES`, `VI_RT_FAST_TRACE`: small render-side fast paths (ported).
mod renderfast;
pub mod resource;
pub mod root;
pub mod rootsize;
mod rt;
mod sampler;
pub mod shader_cache;
pub mod shader_replace;
pub mod sharpen;
mod memory;
mod shadow;
mod safecopy;
mod staging;
#[cfg(feature = "diagnostics")]
mod nullviews;
#[cfg(feature = "diagnostics")]
mod skinstat;
pub mod signature;
pub mod texevents;
#[cfg(feature = "diagnostics")]
mod pickwatch;
#[cfg(feature = "diagnostics")]
mod texlevels;
mod texture;
mod titleviews;
pub mod titlewatch;
pub mod planes;
/// The title's culling chain waits for its pipelines (`VI_CULL_FIRST`, DILIH's port).
mod cullfirst;
mod stall;
mod submitphases;
pub mod stallstacks;
pub mod streamed;
pub mod tablefill;
mod vmcalls;
mod watch;
pub mod wcheap;
pub mod wcdemand;
#[cfg(feature = "diagnostics")]
mod writers;

pub use host::{alt_enter, ask_fullscreen, cursor_free, on_every_report, on_failure, on_frame_thread, on_report, on_window_input, window_input};
pub use hostmem::title_wc_heap;
pub use titleviews::title_memory_view;
pub use ramacct::title_default as ram_title_default;
pub use stall::{exit_summaries, exit_summary_from, our_wait_open};
/// Draws run on the host so far (the moving benchmark's "world reached" test).
pub fn draws_so_far() -> u64 {
    draw::drawn()
}
/// For the runtime's changes of mapping (`vi-hle` xmem): `f`, a call
/// that maps (`unmap` false) or takes away (true) a view of title memory,
/// timed with our own memory-map calls in diagnostics builds.
pub fn mapping_call<T>(unmap: bool, f: impl FnOnce() -> T) -> T {
    let _zone = if unmap {
        vi_tracy::zone!("title memory: unmap a view")
    } else {
        vi_tracy::zone!("title memory: map a view")
    };
    vmcalls::timed(f, |_| if unmap { vmcalls::Vm::Unmap } else { vmcalls::Vm::Map })
}
/// The runtime's memory-map calls other than mapping a view into a
/// placeholder and taking one away ([`mapping_call`]).
#[derive(Clone, Copy)]
pub enum MappingCall {
    /// Splitting a placeholder around a range before mapping a view there,
    /// or joining the placeholders a range lies over.
    Split,
}
/// For the runtime's other memory-map calls: `f`, a call of kind `kind`,
/// timed with our own memory-map calls in diagnostics builds; `ok` says
/// whether it did what it was asked (a split that failed is counted apart).
pub fn mapping_call_of<T>(kind: MappingCall, f: impl FnOnce() -> T, ok: impl FnOnce(&T) -> bool) -> T {
    let _zone = match kind {
        MappingCall::Split => vi_tracy::zone!("title memory: split a placeholder"),
    };
    vmcalls::timed(f, |r| match kind {
        MappingCall::Split if ok(r) => vmcalls::Vm::Split,
        MappingCall::Split => vmcalls::Vm::SplitFailed,
    })
}
/// Diagnostics, for the runtime's changes of mapping: counts `n` under
/// `what` (0 scattered mappings, 1 their pages, 2 their runs of addresses
/// that follow one another, 3 pages mapped where they are shown already,
/// 4 placeholder splits not made as the range was known to be one
/// placeholder, 5 of those mappings failing all the same).
pub fn mapping_note(what: usize, n: u64) {
    #[cfg(feature = "diagnostics")]
    vmcalls::mapping_note(what, n);
    #[cfg(not(feature = "diagnostics"))]
    let _ = (what, n);
}
/// Where a change of title memory's mapping comes from ([`mapping_change`]).
#[derive(Clone, Copy)]
pub enum MappingOrigin {
    /// `XMemMapPhysicalPages` called by `XMemMapPhysicalPagesScatter`, page
    /// by page.
    Scatter,
    /// `XMemMapPhysicalPages` called by the title, returning to `at`; the
    /// title's image is at `image` (0 unknown).
    Title { at: usize, image: usize },
}
/// Diagnostics: one change of title memory's mapping from `origin`, mapping
/// (`map`) or clearing `pages` pages.
pub fn mapping_change(origin: MappingOrigin, map: bool, pages: u64) {
    #[cfg(feature = "diagnostics")]
    vmcalls::mapping_change(origin, map, pages);
    #[cfg(not(feature = "diagnostics"))]
    let _ = (origin, map, pages);
}
pub use watch::{
    ViewShort, kernel_write_begins, kernel_wrote, title_memory_reading, title_memory_remapped,
    title_memory_remapping,
    title_memory_view_again, title_memory_view_call, title_memory_view_cut, title_memory_view_short,
};

/// A switch that is on unless its variable is `0` (the DILIH ports' `VI_*`
/// switches, on by default).
pub(crate) fn switch_on(name: &str) -> bool {
    std::env::var(name).map_or(true, |v| v.trim() != "0")
}
