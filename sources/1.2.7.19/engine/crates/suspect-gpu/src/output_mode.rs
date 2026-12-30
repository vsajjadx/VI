//! The output mode and the sizes of the display planes composited into it
//! are independent. In particular a 1080p scene can carry a 4K UI plane.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

type Size = (u32, u32);
static SELECTED: Given = Given::none();
static MAX_IMPLICIT: Given = Given::none();

/// A size told at launch, the last one told: the `ultrawide` option puts another in place of the one the resolution
/// gave.
struct Given(AtomicU64);

impl Given {
    const fn none() -> Self {
        Self(AtomicU64::new(0))
    }

    fn set(&self, width: u32, height: u32) {
        if width != 0 && height != 0 {
            self.0.store(u64::from(width) << 32 | u64::from(height), Relaxed);
        }
    }

    fn get(&self) -> Option<Size> {
        match self.0.load(Relaxed) {
            0 => None,
            size => Some(((size >> 32) as u32, size as u32)),
        }
    }
}

/// Set at launch only; the title's resolution setting requires a restart.
pub fn set_present_size(width: u32, height: u32) {
    SELECTED.set(width, height);
}

/// Caps implicit swapchain sizing (used when no explicit resolution was requested)
/// so a high-res UI overlay plane does not inflate a default Series S swapchain to 4K.
pub fn set_default_present_cap(width: u32, height: u32) {
    MAX_IMPLICIT.set(width, height);
}

pub(crate) fn fits(width: u32, height: u32) -> bool {
    SELECTED.get().or(MAX_IMPLICIT.get()).is_some_and(|(w, h)| w <= width && h <= height)
}

pub(crate) fn for_planes(scene: Size, overlays: impl Iterator<Item = Size>) -> Size {
    resolve(SELECTED.get(), MAX_IMPLICIT.get(), scene, overlays)
}

fn resolve(selected: Option<Size>, cap: Option<Size>, scene: Size, overlays: impl Iterator<Item = Size>) -> Size {
    selected.unwrap_or_else(|| {
        let (w, h) = overlays.fold(scene, |(w, h), (x, y)| (w.max(x), h.max(y)));
        match cap {
            Some((cw, ch)) => (w.min(cw), h.min(ch)),
            None => (w, h),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_gameplay_and_hud_toggles_do_not_resize_an_explicit_output() {
        let hd = (1920, 1080);
        let uhd = (3840, 2160);
        for output in [hd, (2560, 1440), uhd] {
            for (scene, planes) in [(uhd, &[][..]), (hd, &[uhd][..]), (hd, &[][..])] {
                assert_eq!(resolve(Some(output), None, scene, planes.iter().copied()), output);
            }
        }
    }

    /// The resolution option tells its size first, then `ultrawide` the one the title gets.
    #[test]
    fn the_last_size_told_is_the_one_the_display_gets() {
        let selected = Given::none();
        assert_eq!(selected.get(), None);
        for (picked, shaped) in [((2560, 1440), (3440, 1440)), ((3440, 1440), (2560, 1440))] {
            selected.set(picked.0, picked.1);
            selected.set(shaped.0, shaped.1);
            assert_eq!(resolve(selected.get(), None, shaped, [].into_iter()), shaped);
        }
        selected.set(0, 1080);
        assert_eq!(selected.get(), Some((2560, 1440)), "no size takes none away");
    }

    #[test]
    fn without_a_mode_the_title_still_sizes_the_display_with_all_its_planes() {
        assert_eq!(resolve(None, None, (1280, 720), [].into_iter()), (1280, 720));
        assert_eq!(resolve(None, None, (1920, 1080), [(3840, 2160)].into_iter()), (3840, 2160));
        assert_eq!(resolve(None, None, (1920, 1200), [(2560, 1080)].into_iter()), (2560, 1200));
    }

    #[test]
    fn series_s_default_cap_prevents_4k_ui_overlay_from_inflating_swapchain_but_preserves_explicit_mode() {
        let cap = Some((1920, 1080));
        assert_eq!(resolve(None, cap, (1920, 1080), [(3840, 2160)].into_iter()), (1920, 1080));
        assert_eq!(resolve(None, cap, (1280, 720), [].into_iter()), (1280, 720));
        assert_eq!(resolve(Some((2560, 1440)), cap, (2560, 1440), [(3840, 2160)].into_iter()), (2560, 1440));
    }
}
