//! Our implementation of the Xbox system API surface.
//!
//! A title imports from three kinds of DLLs, and each gets its own policy:
//!
//! | kind | examples | handled by |
//! |------|----------|------------|
//! | Windows API sets the console shares with PC | `api-ms-win-core-synch-*`, `ws2_32.dll` | host pass-through, overridden here where console behaviour differs (paths, memory) |
//! | console-only system APIs | `xgameruntime.dll`, `xmem.dll`, `d3d12_xs.dll` | implemented here, in [`modules`] |
//! | anything else | | an unimplemented-import stub from the loader |
//!
//! Resolution order for every import: an implementation in [`modules`],
//! then the host if [`HostPolicy`] allows that DLL, then `Missing`.

pub mod benchfly;
pub mod graphnodes;
mod host;
pub mod hookguard;
mod joinwake;
pub mod vehicle;
pub mod modules;
pub mod mouselook;
mod registry;
pub mod rainrange;
/// `VI_RANGE_LOCK=report|1`: the range allocator's slot resize under its
/// own lock (a hang the title's watchdog ends).
pub mod rangelock;
pub mod recguard;
pub mod recset;
pub mod runtime;
pub mod settings;
pub mod stallfeed;

pub use host::HostPolicy;
pub use registry::{HleExport, HleModule, registry};
pub use vi_gpu::bvh;
pub use vi_gpu::cardmem;
pub use vi_gpu::cardzones;
pub use vi_gpu::dlss;
pub use vi_gpu::dlssfg;
pub use vi_gpu::ffx;
pub use vi_gpu::fsr;
pub use vi_gpu::sharpen;
pub use vi_gpu::console;
pub use vi_gpu::copyback;
pub use vi_gpu::descriptor::translate_as_host;
pub use vi_gpu::reflex;
pub use vi_gpu::nvprofile;
pub use vi_gpu::queue::ahead;
pub use modules::xmem::alias_pool_pages;
pub use vi_gpu::title_wc_heap;
pub use vi_gpu::wcdemand;
pub use vi_gpu::descriptor::view_slot_freed;
pub use vi_gpu::descriptor::view_slot_freeing;
pub use vi_gpu::heapfeed;
pub use vi_gpu::mips;
pub use vi_gpu::slotfree;
#[cfg(feature = "diagnostics")]
pub use vi_gpu::tableslots;
pub use vi_gpu::rootsize;
pub use vi_gpu::pager;
pub use vi_gpu::pieces;
pub use vi_gpu::streamed;
pub use vi_gpu::tablefill;
pub mod firstperson;
pub use vi_gpu::texevents;
pub use vi_gpu::wcheap;
pub use vi_gpu::titlewatch;
pub use vi_gpu::stallstacks;

use vi_loader::{ImportResolver, Provenance, Resolution};
use vi_pe::ImportSymbol;

/// Resolves a title's imports against our runtime and the host.
#[derive(Debug, Default)]
pub struct HleResolver {
    pub host: HostPolicy,
}

impl HleResolver {
    pub fn new(host: HostPolicy) -> Self {
        HleResolver { host }
    }

    /// Where an import would come from, without binding anything.
    pub fn classify(&self, dll: &str, symbol: &ImportSymbol) -> Option<Provenance> {
        match self.resolve(dll, symbol) {
            Resolution::Found { provenance, .. } => Some(provenance),
            Resolution::Missing => None,
        }
    }
}

impl ImportResolver for HleResolver {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        // Ordinal imports look up `#n`.
        if let Some(address) = registry::lookup(dll, &symbol.to_string()) {
            return Resolution::Found {
                address,
                provenance: Provenance::Hle,
            };
        }
        match self.host.resolve(dll, symbol) {
            Some(address) => Resolution::Found {
                address,
                provenance: Provenance::Host,
            },
            None => Resolution::Missing,
        }
    }
}
