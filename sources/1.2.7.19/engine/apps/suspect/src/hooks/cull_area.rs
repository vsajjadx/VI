//! The far corners of the area in which nearby things are drawn at full detail, worked out again in double precision
//! (`suspect_game::hooks::CullArea`, `suspect_game::cull_area`): each of the cull view build's calls of the title's
//! corner function calls [`corner`], which lets the title work out both points as it does, then puts the far one it works
//! out from the same slot in f64 over the title's. Without it the far corners move by hundreds of units from one frame to
//! the next with the camera still, and objects at the area's edge, flowers beside the player, drop out for single frames.
//! `SUSPECT_CULL_AREA=0` leaves the title its own.
//!
//! Ported from PengVIn (`crates/pengvin-game/src/cull_area.rs`, unstable `ca1766e`, GPL-3.0-or-later), as 808squigg
//! brought it to Fidelity (`9785735`, GPL-3.0-or-later).

use std::sync::OnceLock;

use suspect_game::hooks::CullArea;

/// The title's `view_corner(slot, x, y, near, far)`.
type Corner = unsafe extern "system" fn(*const u8, f32, f32, *mut [f32; 4], *mut [f32; 4]);

/// The image's base and its table entry, set before the first call is changed.
static AT: OnceLock<(usize, CullArea)> = OnceLock::new();

/// In place of the title's `view_corner` at the cull view build's calls.
///
/// # Safety
/// Called only from the calls [`cull_area`] changed, with the title function's arguments: `slot` a view slot, `near` and
/// `far` its points.
unsafe extern "system" fn corner(slot: *const u8, x: f32, y: f32, near: *mut [f32; 4], far: *mut [f32; 4]) {
    let Some((base, c)) = AT.get() else { return };
    // SAFETY: the corner function of this image, checked before any call was changed; the arguments are its own.
    unsafe {
        let title = std::mem::transmute::<usize, Corner>(base + c.corner);
        precise(title, c, slot, x, y, near, far);
    }
}

/// The title's own points, then the far one again in f64 where the slot's three matrices have an inverse.
///
/// # Safety
/// `title` is the function `c` names, or one that writes `near` and `far` as it does; `slot` holds the matrices where `c`
/// says; the two points can be written.
unsafe fn precise(title: Corner, c: &CullArea, slot: *const u8, x: f32, y: f32, near: *mut [f32; 4], far: *mut [f32; 4]) {
    // SAFETY: by contract; the slot is the one the title has just read its matrices from.
    let [camera, projection, viewport] = unsafe {
        title(slot, x, y, near, far);
        [c.camera, c.projection, c.viewport].map(|at| slot.add(at).cast::<[f32; 16]>().read_unaligned())
    };
    if let Some(point) = suspect_game::cull_area::far_point(&camera, &projection, &viewport, x, y) {
        // SAFETY: the title's far point, which it has just written.
        unsafe { far.write_unaligned(point) };
    }
}

/// Makes all eight calls that `c` names call `hook`, or none: the corner function and every call are compared first, and
/// an error on the way gives the calls before it their own bytes back.
///
/// # Safety
/// `c`'s offsets are in an image mapped at `base` whose code no thread is executing; `hook` has the corner function's
/// signature and lives as long as the process.
unsafe fn place(base: usize, c: &CullArea, hook: usize) -> Result<(), String> {
    // SAFETY: inside the image, by contract.
    let read = |at: usize, len: usize| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) };
    if read(c.corner, c.corner_code.len()) != c.corner_code {
        return Err(format!("the corner function at title+{:#x} is not the code the table names", c.corner));
    }
    if let Some((at, _)) = c.calls.iter().find(|(at, call)| read(*at, call.len()) != call) {
        return Err(format!("the call at title+{at:#x} is not the code the table names"));
    }
    for (done, (at, call)) in c.calls.iter().enumerate() {
        // SAFETY: a direct call of the corner function, compared above; the rest by contract.
        if let Err(e) = unsafe { suspect_loader::call_site(base + at, call, hook) } {
            for (at, call) in &c.calls[..done] {
                // SAFETY: the calls changed just now.
                unsafe { super::put_back(base + at, call) };
            }
            return Err(format!("the call at title+{at:#x} not changed: {e}"));
        }
    }
    Ok(())
}

/// Points the cull view build's calls of the title's corner function at [`corner`] in the image at `base`, if it is a
/// build we have them for. Call before the title runs.
pub fn cull_area(blake3_hex: &str, base: usize) {
    if super::switched_off(std::env::var("SUSPECT_CULL_AREA").ok().as_deref()) {
        tracing::info!("hook: nearby detail keeps the title's far corners (SUSPECT_CULL_AREA=0)");
        return;
    }
    let Some(c) = suspect_game::hooks::hooks(blake3_hex).and_then(|h| h.cull_area) else {
        tracing::warn!("hook: none for this build (cull area): nearby detail keeps the title's far corners");
        return;
    };
    if AT.set((base, c)).is_err() {
        return;
    }
    // SAFETY: the table is for this exact image (its hash), mapped at `base`, and no title code runs yet.
    match unsafe { place(base, &c, corner as *const () as usize) } {
        Ok(()) => tracing::info!("hook: nearby detail's far corners in double precision (title+{:#x})", c.corner),
        Err(e) => tracing::warn!("hook: {e} (cull area): nearby detail keeps the title's far corners"),
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

    use super::*;

    const CORNER: usize = 0x800;
    /// `lea rax, [rcx+1]; ret`, with a trap after it.
    const CORNER_CODE: &[u8] = &[0x48, 0x8D, 0x41, 0x01, 0xC3, 0xCC];

    extern "system" fn ours(x: u64) -> u64 {
        x + 100
    }

    /// Eight functions `sub rsp, 28h; call corner; add rsp, 28h; ret` in a page of their own, and the table of them.
    fn image() -> (usize, CullArea) {
        // SAFETY: a fresh page, never freed: a relay near it may outlive the test.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as *mut u8;
        assert!(!page.is_null());
        let calls = std::array::from_fn(|i| {
            let at = i * 0x20 + 4;
            let mut call = [0xE8, 0, 0, 0, 0];
            call[1..].copy_from_slice(&((CORNER - (at + 5)) as i32).to_le_bytes());
            (at, call)
        });
        // SAFETY: inside the page.
        unsafe {
            std::ptr::copy_nonoverlapping(CORNER_CODE.as_ptr(), page.add(CORNER), CORNER_CODE.len());
            for (at, call) in calls {
                let code = [&[0x48, 0x83, 0xEC, 0x28][..], &call, &[0x48, 0x83, 0xC4, 0x28, 0xC3]].concat();
                std::ptr::copy_nonoverlapping(code.as_ptr(), page.add(at - 4), code.len());
            }
        }
        (page as usize, CullArea { corner: CORNER, corner_code: CORNER_CODE, calls, camera: 0x40, projection: 0x80, viewport: 0x200 })
    }

    fn page(base: usize) -> Vec<u8> {
        // SAFETY: the test's page.
        unsafe { std::slice::from_raw_parts(base as *const u8, 0x1000) }.to_vec()
    }

    fn answers(base: usize, c: &CullArea) -> [u64; 8] {
        // SAFETY: the eight functions of `image`, whose calls take one number and give one.
        c.calls.map(|(at, _)| unsafe { std::mem::transmute::<usize, extern "system" fn(u64) -> u64>(base + at - 4) }(7))
    }

    #[test]
    fn every_call_goes_to_the_hook_or_none() {
        let hook = ours as *const () as usize;
        let (base, c) = image();
        assert_eq!(answers(base, &c), [8; 8]);
        // SAFETY: the page is the image the table is of, and nothing else runs it.
        unsafe { place(base, &c, hook) }.expect("the table's own code");
        assert_eq!(answers(base, &c), [107; 8]);

        let (base, c) = image();
        let before = page(base);
        let another_function = CullArea { corner_code: &[0x90], ..c };
        let mut another_call = c;
        another_call.calls[7].1[1] ^= 1;
        // Its bytes are right until the first change: the fault comes with seven calls changed.
        let mut twice = c;
        twice.calls[7] = twice.calls[0];
        for (name, wrong) in [("the function", another_function), ("the last call", another_call), ("one call twice", twice)] {
            // SAFETY: as above.
            assert!(unsafe { place(base, &wrong, hook) }.is_err(), "{name}");
            assert_eq!(page(base), before, "{name}");
        }
        assert_eq!(answers(base, &c), [8; 8]);
    }

    const NEAR: [f32; 4] = [1.0, 2.0, 3.0, 1.0];
    const TITLES_FAR: [f32; 4] = [-500.0, 0.0, 0.0, 1.0];

    unsafe extern "system" fn titles(_: *const u8, _: f32, _: f32, near: *mut [f32; 4], far: *mut [f32; 4]) {
        // SAFETY: the two points of the test.
        unsafe {
            near.write(NEAR);
            far.write(TITLES_FAR);
        }
    }

    #[test]
    fn only_the_far_point_is_worked_out_again() {
        let (_, c) = image();
        let unit: [f32; 16] = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
        let mut viewport = unit;
        // Twice as wide, and 10 to the right.
        (viewport[0], viewport[12]) = (2.0, 10.0);
        let points = |camera: [f32; 16]| {
            let mut slot = [0u8; 0x240];
            for (at, matrix) in [(c.camera, camera), (c.projection, unit), (c.viewport, viewport)] {
                for (i, value) in matrix.into_iter().enumerate() {
                    slot[at + i * 4..at + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
            let (mut near, mut far) = ([0.0; 4], [0.0; 4]);
            // SAFETY: `titles` writes the two points; the slot holds the three matrices.
            unsafe { precise(titles, &c, slot.as_ptr(), 30.0, 4.0, &mut near, &mut far) };
            (near, far)
        };
        assert_eq!(points(unit), (NEAR, [10.0, 4.0, 1.0, 1.0]));
        assert_eq!(points([0.0; 16]), (NEAR, TITLES_FAR), "no inverse: the title's own stands");
    }

    #[test]
    fn the_switch_turns_it_off() {
        for on in [None, Some(""), Some("1"), Some("on")] {
            assert!(!crate::hooks::switched_off(on), "{on:?}");
        }
        for off in ["0", " Off ", "false", "no"] {
            assert!(crate::hooks::switched_off(Some(off)), "{off}");
        }
    }
}
