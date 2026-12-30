//! The phone taken out or put away leaves the scene's exposure easing as it does elsewhere
//! (`suspect_game::hooks::PhoneExposure`, `suspect_game::phone_exposure`): around the set of the phone's timecycle
//! modifier, and around the clear while it is the one set, the auto exposure's reset counter gets back what it held
//! before, where the call only wrote its own request. The modifier and its blur stay; every other set, clear and reset
//! (camera cuts) is the title's. `SUSPECT_PHONE_EXPOSURE=0` leaves the title its own.
//!
//! Ported from PengVIn (`crates/pengvin-game/src/phone_exposure.rs`, unstable `ca1766e`, GPL-3.0-or-later), as 808squigg
//! brought it to Fidelity (`9785735`, GPL-3.0-or-later).

use std::sync::OnceLock;
use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize};

use suspect_game::hooks::PhoneExposure;
use suspect_game::phone_exposure::{fnv1a, is_phone, keep_counter};

/// The set and the clear as they were.
static ORIG_SET: AtomicUsize = AtomicUsize::new(0);
static ORIG_CLEAR: AtomicUsize = AtomicUsize::new(0);
/// The image's base and its table entry, once both detours are in.
static AT: OnceLock<(usize, PhoneExposure)> = OnceLock::new();
/// The phone's modifier index, once its set has run (-1 before).
static PHONE_INDEX: AtomicI32 = AtomicI32::new(-1);

fn counter(base: usize, p: &PhoneExposure) -> &'static AtomicU32 {
    // SAFETY: the title's aligned u32 in its mapped data, for the process (the one its request and its reader use, whose
    // code was checked).
    unsafe { AtomicU32::from_ptr((base + p.counter) as *mut u32) }
}

fn script_modifier(base: usize, p: &PhoneExposure) -> i32 {
    // SAFETY: the title's i32 in its mapped data.
    unsafe { ((base + p.script_modifier) as *const i32).read_volatile() }
}

/// In place of `timecycle_set_script_modifier_by_hash(hash)`.
extern "system" fn set(hash: u32) -> u64 {
    // SAFETY: the function as it was, stored before its first bytes were changed.
    let title = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> u64>(ORIG_SET.load(Acquire)) };
    let Some((base, p)) = AT.get() else { return title(hash) };
    let phone = hash == p.phone;
    let mut made = 0;
    keep_counter(counter(*base, p), p.request, phone, || made = title(hash));
    if phone {
        PHONE_INDEX.store(script_modifier(*base, p), Relaxed);
    }
    made
}

/// In place of `timecycle_clear_script_modifier()`.
extern "system" fn clear() -> u64 {
    // SAFETY: the function as it was, stored before its first bytes were changed.
    let title = unsafe { std::mem::transmute::<usize, extern "system" fn() -> u64>(ORIG_CLEAR.load(Acquire)) };
    let Some((base, p)) = AT.get() else { return title() };
    let phone = is_phone(script_modifier(*base, p), PHONE_INDEX.load(Relaxed));
    let mut made = 0;
    keep_counter(counter(*base, p), p.request, phone, || made = title());
    made
}

/// Detours the set and the clear that `p` names, or neither: every stretch of code the fix reads is compared first, and an
/// error at the clear gives the set its own bytes back.
///
/// # Safety
/// `p`'s offsets are in an image mapped at `base` for the process, whose code no thread is executing.
unsafe fn place(base: usize, p: PhoneExposure) -> Result<(), String> {
    for (at, len, hash) in p.checked {
        // SAFETY: inside the image, by contract.
        if fnv1a(unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) }) != hash {
            return Err(format!("title+{at:#x} is not the code the table names"));
        }
    }
    let detour = |name: &str, f: &suspect_game::hooks::Function, hook: usize, original: &AtomicUsize| {
        // SAFETY: the function of this image, compared above; the rest by contract.
        unsafe { suspect_loader::detour(base + f.rva, f.entry, f.rip_relative, hook, original) }
            .map_err(|e| format!("{name} at title+{:#x} not placed: {e}", f.rva))
    };
    detour("the set", &p.set, set as *const () as usize, &ORIG_SET)?;
    detour("the clear", &p.clear, clear as *const () as usize, &ORIG_CLEAR).inspect_err(|_| {
        // SAFETY: the detour placed just now; nothing has run through it.
        unsafe { super::put_back(base + p.set.rva, p.set.entry) }
    })?;
    let _ = AT.set((base, p));
    Ok(())
}

/// Detours the set and the clear of the script's timecycle modifier in the image at `base`, if it is a build we have them
/// for. Call before the title runs.
pub fn phone_exposure(blake3_hex: &str, base: usize) {
    if super::switched_off(std::env::var("SUSPECT_PHONE_EXPOSURE").ok().as_deref()) {
        tracing::info!("hook: the phone keeps the title's step of the exposure (SUSPECT_PHONE_EXPOSURE=0)");
        return;
    }
    let Some(p) = suspect_game::hooks::hooks(blake3_hex).and_then(|h| h.phone_exposure) else {
        tracing::warn!("hook: none for this build (phone exposure): the phone may still step the scene's exposure");
        return;
    };
    // SAFETY: the table is for this exact image (its hash), mapped at `base`, and no title code runs yet.
    match unsafe { place(base, p) } {
        Ok(()) => {
            tracing::info!("hook: the phone leaves the exposure easing (title+{:#x}, title+{:#x})", p.set.rva, p.clear.rva);
        }
        Err(e) => tracing::warn!("hook: {e} (phone exposure): the phone may still step the scene's exposure"),
    }
}

#[cfg(test)]
mod tests {
    use suspect_game::hooks::Function;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

    use super::*;

    const SET: usize = 0x100;
    const CLEAR: usize = 0x200;
    const COUNTER: usize = 0x800;
    const MODIFIER: usize = 0x804;
    /// The test's modifiers are their own indexes.
    const PHONE: u32 = 3553;
    const OTHER: u32 = 63;

    /// The set and the clear as the title has them in little: each writes the script's modifier and a request of 3.
    fn image() -> (usize, PhoneExposure) {
        // SAFETY: a fresh page, never freed: the detours stay in it.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as *mut u8;
        assert!(!page.is_null());
        // The operand of an instruction that ends at `end`.
        let to = |data: usize, end: usize| ((data - end) as i32).to_le_bytes();
        // sub rsp, 28h; mov edx, ecx; mov [modifier], edx; mov dword [counter], 3; add rsp, 28h; mov eax, edx; ret.
        let set = [
            &[0x48, 0x83, 0xEC, 0x28, 0x89, 0xCA, 0x89, 0x15][..],
            &to(MODIFIER, SET + 12),
            &[0xC7, 0x05],
            &to(COUNTER, SET + 22),
            &[3, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0x89, 0xD0, 0xC3],
        ]
        .concat();
        // mov rax, 3F800000FFFFFFFFh; mov [modifier], eax; mov dword [counter], 3; ret.
        let clear = [
            &[0x48, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x80, 0x3F, 0x89, 0x05][..],
            &to(MODIFIER, CLEAR + 16),
            &[0xC7, 0x05],
            &to(COUNTER, CLEAR + 26),
            &[3, 0, 0, 0, 0xC3],
        ]
        .concat();
        for (at, code) in [(SET, &set), (CLEAR, &clear)] {
            // SAFETY: inside the page.
            unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page.add(at), code.len()) };
        }
        let whole = [(SET, set.len(), fnv1a(&set)), (CLEAR, clear.len(), fnv1a(&clear))];
        let table = PhoneExposure {
            set: Function { rva: SET, entry: &[0x48, 0x83, 0xEC, 0x28, 0x89, 0xCA], rip_relative: &[] },
            clear: Function { rva: CLEAR, entry: &[0x48, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x80, 0x3F], rip_relative: &[] },
            counter: COUNTER,
            script_modifier: MODIFIER,
            request: 3,
            phone: PHONE,
            checked: [whole[0], whole[1], whole[0], whole[1]],
        };
        (page as usize, table)
    }

    /// One test for all of it: the hooks' state is one for the program.
    #[test]
    fn both_are_detoured_or_neither_and_only_the_phone_keeps_the_counter() {
        let (base, p) = image();
        // SAFETY: the test's page.
        let page = || unsafe { std::slice::from_raw_parts(base as *const u8, 0x1000) }.to_vec();
        let before = page();
        let mut other_code = p;
        other_code.checked[3].2 ^= 1;
        // Found out only once the set's detour is in.
        let other_clear = PhoneExposure { clear: Function { entry: &[0x90; 5], ..p.clear }, ..p };
        for (name, wrong) in [("a stretch", other_code), ("the clear's first bytes", other_clear)] {
            // SAFETY: the page is the image the table is of, and nothing else runs it.
            assert!(unsafe { place(base, wrong) }.is_err(), "{name}");
            assert_eq!(page(), before, "{name}");
        }

        // SAFETY: the two functions of `image`.
        let (set, clear) = unsafe {
            (
                std::mem::transmute::<usize, extern "system" fn(u32) -> u64>(base + SET),
                std::mem::transmute::<usize, extern "system" fn() -> u64>(base + CLEAR),
            )
        };
        let pending = counter(base, &p);
        set(PHONE);
        assert_eq!(pending.load(Relaxed), 3, "as the title has it");
        clear();

        // SAFETY: as above.
        unsafe { place(base, p) }.expect("the table's own code");
        let after = |held: u32, call: &dyn Fn() -> u64| {
            pending.store(held, Relaxed);
            let answer = call();
            (pending.load(Relaxed), script_modifier(base, &p), answer)
        };
        let cleared = 0x3F80_0000_FFFF_FFFF;
        assert_eq!(after(0, &|| set(OTHER)), (3, OTHER as i32, OTHER.into()), "another modifier resets");
        assert_eq!(after(0, &|| clear()), (3, -1, cleared), "and so does its clear");
        assert_eq!(after(0, &|| set(PHONE)), (0, PHONE as i32, PHONE.into()), "the phone's does not");
        assert_eq!(after(2, &|| clear()), (2, -1, cleared), "nor its clear, which leaves a cut's reset pending");
        assert_eq!(after(0, &|| clear()), (3, -1, cleared), "a clear with none set is the title's");
    }
}
