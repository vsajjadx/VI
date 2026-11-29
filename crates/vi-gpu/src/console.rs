//! Which console the title runs on. Titles pick settings (resolution,
//! memory budgets) by it, so the user chooses; Series X unless told.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const GIB: usize = 1 << 30;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Console {
    #[default]
    SeriesX,
    SeriesS,
}

impl Console {
    /// Title memory in bytes: (GPU-optimal, standard). Series X in the
    /// advanced configuration; Series S has one range, counted as standard
    /// (7,776 MiB, the published console-mode figure).
    // shortcut: later system updates gave Series S titles more (amount not
    // published here); the title sizes nothing from this figure
    // (it goes by the device type), so update it if a title does.
    pub const fn title_memory(self) -> (usize, usize) {
        match self {
            Console::SeriesX => (10 * GIB, 7 * GIB / 2),
            Console::SeriesS => (0, 7_776 << 20),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Console::SeriesX => "Xbox Series X",
            Console::SeriesS => "Xbox Series S",
        }
    }
}

static SERIES_S: AtomicBool = AtomicBool::new(false);
static SCANOUT_SIZE: AtomicU64 = AtomicU64::new(0);

/// Set before the title starts.
pub fn set(console: Console) {
    SERIES_S.store(console == Console::SeriesS, Ordering::Relaxed);
}

/// The title's native scanout size, when established before it starts.
/// The mode merely reported to the title does not establish its scanout.
pub fn set_scanout_size(size: Option<(u32, u32)>) {
    let packed = size.map_or(0, |(width, height)| (u64::from(width) << 32) | u64::from(height));
    SCANOUT_SIZE.store(packed, Ordering::Relaxed);
}

pub(crate) fn scanout_size() -> Option<(u32, u32)> {
    let packed = SCANOUT_SIZE.load(Ordering::Relaxed);
    (packed != 0).then_some(((packed >> 32) as u32, packed as u32))
}

pub fn current() -> Console {
    if SERIES_S.load(Ordering::Relaxed) {
        Console::SeriesS
    } else {
        Console::SeriesX
    }
}
