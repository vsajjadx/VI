//! The loading screens' pictures shown whole on a screen wider than 16:9 (`SUSPECT_UW_LOADING_ART=fill` keeps the
//! title's own way).
//!
//! They are Scaleform movies of a 16:9 stage that the title sets to "NoBorder": the stage grows until it covers the
//! viewport, so on a wider one its top and bottom are cut off. Where the movie's view update reads that mode it reads
//! "ShowAll" here: the whole stage, in the middle, with black sides. Their layers reach past the stage (they were made
//! to be cut), so such a movie is also clipped to it, as the update begins. Every other movie of the title has another
//! mode and stays as it is, and so does this one on a viewport that is not wider than 16:9.
//!
//! The way is outcome's (VI-Ultrawide, MIT), as VODKA has it (`larp-ultrawide`), in the form of UnknownSafe's pull
//! request 721 of larp-more-better (commit 8ec180d, GPL-3.0-or-later). Here the code put in leaves every register but
//! the one it answers in as it was.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The retail build (1.0.2.1) all of this is of.
const RETAIL: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// `MovieImpl`'s view update (rcx: the movie) and, inside it, its read of the scale mode (`mov eax, [rsi+0xf0]`, a jump
/// table over the four modes next: the flags are dead).
const VIEW_UPDATE: usize = 0x013c_c090;
const VIEW_UPDATE_CODE: [u8; 11] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xc8, 0x00, 0x00, 0x00];
const SCALE_MODE: usize = 0x013c_c16f;
const SCALE_MODE_CODE: [u8; 6] = [0x8b, 0x86, 0xf0, 0x00, 0x00, 0x00];

/// In a movie: its viewport (left, top, width, height), its scissor (the same four), the viewport's flags and the scale
/// mode.
const VIEWPORT: usize = 0xb0;
const SCISSOR: usize = 0xc0;
const FLAGS: usize = 0xd0;
const MODE: usize = 0xf0;
/// In the flags: the scissor is used.
const USE_SCISSOR: i32 = 4;
const NO_BORDER: i32 = 3;

static VIEW_UPDATE_ORIG: AtomicUsize = AtomicUsize::new(0);
/// Both places are ours: clipped only where the movie is also shown whole.
static ON: AtomicBool = AtomicBool::new(false);

/// `fill`: the title's own way. Anything else, and nothing, shows them whole.
fn fills(switch: Option<&str>) -> bool {
    switch.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "fill" | "0" | "off"))
}

/// Puts it in for the title's image `hash` mapped at `base`. For a run whose output is wider than 16:9.
///
/// # Safety
/// The title's image is mapped at `base` and none of its code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if hash != RETAIL {
        return;
    }
    if fills(std::env::var("SUSPECT_UW_LOADING_ART").ok().as_deref()) {
        println!("loading art    cut to fill the screen, as the title does (SUSPECT_UW_LOADING_ART)");
        return;
    }
    // SAFETY: the caller's.
    match unsafe { place(base) } {
        Ok(()) => println!("loading art    shown whole, with black sides"),
        Err(e) => println!("loading art    left as it is: {e}"),
    }
}

/// # Safety
/// As [`install`]'s.
unsafe fn place(base: usize) -> Result<(), suspect_loader::DetourError> {
    // SAFETY: mapped code of the known build; whole instructions that no branch enters inside, compared with the image
    // before they are written over.
    unsafe {
        let there = std::slice::from_raw_parts((base + SCALE_MODE) as *const u8, SCALE_MODE_CODE.len());
        if there != SCALE_MODE_CODE {
            return Err(suspect_loader::DetourError::OtherCode(base + SCALE_MODE));
        }
        suspect_loader::detour(
            base + VIEW_UPDATE,
            &VIEW_UPDATE_CODE,
            &[],
            view_update as *const () as usize,
            &VIEW_UPDATE_ORIG,
        )?;
        suspect_loader::call_stub(base + SCALE_MODE, &SCALE_MODE_CODE, &scale_mode_stub())?;
    }
    ON.store(true, Ordering::Release);
    Ok(())
}

/// The code in place of [`SCALE_MODE_CODE`]: "NoBorder" (3) reads as "ShowAll" (1) on a viewport wider than 16:9.
fn scale_mode_stub() -> Vec<u8> {
    vec![
        0x8b, 0x86, 0xf0, 0x00, 0x00, 0x00, // mov eax, [rsi+0xf0]
        0x83, 0xf8, 0x03, // cmp eax, 3
        0x75, 0x1f, // jne out
        0x51, 0x52, // push rcx; push rdx
        0x8b, 0x8e, 0xb8, 0x00, 0x00, 0x00, // mov ecx, [rsi+0xb8] (width)
        0x6b, 0xc9, 0x09, // imul ecx, ecx, 9
        0x8b, 0x96, 0xbc, 0x00, 0x00, 0x00, // mov edx, [rsi+0xbc] (height)
        0xc1, 0xe2, 0x04, // shl edx, 4
        0x39, 0xd1, // cmp ecx, edx
        0x5a, 0x59, // pop rdx; pop rcx (the flags stay)
        0x7e, 0x05, // jle out
        0xb8, 0x01, 0x00, 0x00, 0x00, // mov eax, 1
        0xc3, // out: ret
    ]
}

/// The 16:9 middle (left, width) of a viewport wider than that.
fn middle(left: i32, width: i32, height: i32) -> Option<(i32, i32)> {
    let stage = i32::try_from(i64::from(height) * 16 / 9).ok()?;
    (height > 0 && stage < width).then(|| (left + (width - stage) / 2, stage))
}

/// Clips a movie that is shown whole to its stage. The title hands the viewport back unclipped each time it changes, and
/// this runs after.
///
/// # Safety
/// The title's own call: `movie` is a live movie, on the thread that updates it.
unsafe extern "system" fn view_update(movie: *mut u8, a: usize, b: usize, c: usize) -> usize {
    // SAFETY: the fields are those the view update itself reads, 32 bits each.
    unsafe {
        let field = |at: usize| movie.add(at).cast::<i32>();
        if ON.load(Ordering::Acquire) && field(MODE).read_unaligned() == NO_BORDER {
            let [left, top, width, height] = [0, 4, 8, 12].map(|at| field(VIEWPORT + at).read_unaligned());
            if let Some((at, stage)) = middle(left, width, height) {
                for (i, value) in [at, top, stage, height].into_iter().enumerate() {
                    field(SCISSOR + 4 * i).write_unaligned(value);
                }
                field(FLAGS).write_unaligned(field(FLAGS).read_unaligned() | USE_SCISSOR);
            }
        }
        let original: unsafe extern "system" fn(*mut u8, usize, usize, usize) -> usize =
            std::mem::transmute(VIEW_UPDATE_ORIG.load(Ordering::Acquire));
        original(movie, a, b, c)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use iced_x86::{Decoder, DecoderOptions, Mnemonic};

    fn movie(mode: i32, viewport: [i32; 4]) -> [i32; 64] {
        let mut movie = [0; 64];
        movie[VIEWPORT / 4..VIEWPORT / 4 + 4].copy_from_slice(&viewport);
        movie[FLAGS / 4] = 0x40;
        movie[MODE / 4] = mode;
        movie
    }

    /// The code runs as the title's would: the mode it answers, and every register it may not touch.
    #[test]
    fn the_stub_answers_the_mode_and_keeps_the_registers() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree};
        let stub = scale_mode_stub();
        let all: Vec<_> = Decoder::with_ip(64, &stub, 0, DecoderOptions::NONE).into_iter().collect();
        assert!(all.iter().all(|i| !i.is_invalid()) && all.last().unwrap().mnemonic() == Mnemonic::Ret);
        for branch in all.iter().filter(|i| i.is_jcc_short()) {
            assert_eq!(all.last().unwrap().ip(), branch.near_branch_target());
        }
        // SAFETY: a page of the test's, the stub in it, and a movie of its own.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
            assert!(!page.is_null());
            std::ptr::copy_nonoverlapping(stub.as_ptr(), page.cast::<u8>(), stub.len());
            for (mode, (width, height), answer) in [
                (3, (3440, 1440), 1),
                (3, (5120, 1440), 1),
                (3, (2560, 1440), 3),
                (3, (2560, 1600), 3),
                (3, (1366, 768), 1),
                (0, (3440, 1440), 0),
                (1, (3440, 1440), 1),
                (2, (3440, 1440), 2),
            ] {
                let movie = movie(mode, [0, 0, width, height]);
                let (mut rcx, mut rdx, got) = (0x1111_2222_3333_4444u64, 0x5555_6666_7777_8888u64, &mut 0u32);
                std::arch::asm!(
                    "call {stub}", stub = in(reg) page, in("rsi") movie.as_ptr(), inout("rcx") rcx, inout("rdx") rdx,
                    lateout("eax") *got,
                );
                assert_eq!((*got, rcx, rdx), (answer, 0x1111_2222_3333_4444, 0x5555_6666_7777_8888), "{mode} {width}x{height}");
            }
            assert_ne!(VirtualFree(page, 0, MEM_RELEASE), 0);
        }
    }

    #[test]
    fn only_a_movie_shown_whole_is_clipped_to_its_stage() {
        extern "system" fn original(movie: *mut u8, a: usize, b: usize, c: usize) -> usize {
            movie as usize ^ a ^ b ^ c
        }
        VIEW_UPDATE_ORIG.store(original as *const () as usize, Ordering::Release);
        let run = |mode, viewport| {
            let mut movie = movie(mode, viewport);
            let at = movie.as_mut_ptr().cast::<u8>();
            // SAFETY: a movie of the test's, as large as what is read.
            assert_eq!(unsafe { view_update(at, 1, 2, 4) }, at as usize ^ 7, "the title's own runs after");
            let clip: [i32; 4] = movie[SCISSOR / 4..SCISSOR / 4 + 4].try_into().unwrap();
            (clip, movie[FLAGS / 4])
        };
        assert_eq!(run(3, [0, 0, 5120, 1440]), ([0; 4], 0x40), "not while the mode is read as the title set it");
        ON.store(true, Ordering::Release);
        assert_eq!(run(3, [0, 0, 5120, 1440]), ([1280, 0, 2560, 1440], 0x44));
        assert_eq!(run(3, [100, 20, 3440, 1440]), ([540, 20, 2560, 1440], 0x44));
        assert_eq!(run(3, [0, 0, 2560, 1440]), ([0; 4], 0x40), "16:9");
        assert_eq!(run(1, [0, 0, 5120, 1440]), ([0; 4], 0x40), "another mode");
        assert_eq!(run(3, [0, 0, 0, 0]), ([0; 4], 0x40), "no viewport yet");
        ON.store(false, Ordering::Release);
    }

    #[test]
    fn only_the_switch_gives_the_titles_own_way() {
        for whole in [None, Some(""), Some("fit"), Some("1"), Some("junk")] {
            assert!(!fills(whole), "{whole:?}");
        }
        for fill in ["fill", " Fill ", "off", "0"] {
            assert!(fills(Some(fill)), "{fill}");
        }
    }

    /// Another image is left alone, byte for byte.
    #[test]
    fn other_code_at_either_place_is_not_written_over() {
        let mut image = vec![0u8; 0x1000];
        let update = 0x90;
        image[update..update + VIEW_UPDATE_CODE.len()].copy_from_slice(&VIEW_UPDATE_CODE);
        let base = image.as_ptr() as usize - (VIEW_UPDATE - update);
        let before = image.clone();
        // SAFETY: only read: the second place holds other bytes.
        assert!(matches!(unsafe { place(base) }, Err(suspect_loader::DetourError::OtherCode(at)) if at == base + SCALE_MODE));
        assert_eq!(image, before);
        // SAFETY: not the image it is for: nothing is read.
        unsafe { install("another", base) };
        assert_eq!(image, before);
        assert!(!ON.load(Ordering::Acquire));
    }
}
