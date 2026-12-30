//! A frame pool of the title asked for memory before its set-up wrote it (build 1.0.2.1): the thread waits for the
//! set-up instead of ending the start. On by default, as the alternative is a certain stop; `SUSPECT_POOL_WAIT=0`
//! leaves the stop.
//!
//! The title's six frame pools hand out memory between a low and a high mark held in one word a pool
//! (`+0x77ae340`), which its set-up (`+0xcc8570`) writes first and each frame's start again. An allocation reads
//! the word once (`+0x31ee0`); with no room it logs, breaks (`+0x31f50`), waits and compares the same two numbers
//! again. At the start a thread can allocate there before the set-up on another thread has written the word: it
//! reads 0, no pool at all, and the start ends at the break. For exactly that, the word read as 0 at that break,
//! this waits until the word is written and has the function go on from behind its read with the word as it is
//! now. A pool that is set up and full is left to the title as before.
//!
//! The engine's own allocation (`hooks::frameheap_alloc_hook`) sends a pool that is not set up to the title's
//! code, which holds the break.
//!
//! From trustno1-coder's Darner (94172d25, `crates/darner-loader/src/crash.rs`), GPL-3.0-or-later, whose count is
//! one start in 22 on their PC. The switch, the image's base in place of its name and this file are ours.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::EXCEPTION_BREAKPOINT;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD};

use crate::parachute_guard::{TITLE_HASH, read_into};

/// The break of the pools' "no room", and the bytes there.
const BREAK: (usize, [u8; 5]) = (0x31f50, [0xcc, 0x48, 0x89, 0xe9, 0xe8]);
/// The place the function reads a pool's word at, and its bytes.
const STATE_READ: (usize, [u8; 11]) = (0x31ee0, [0x48, 0x8d, 0x05, 0x59, 0xc4, 0x77, 0x07, 0x4e, 0x8b, 0x34, 0xe0]);
/// Where the function goes on with the word in `r14`: behind the read and the test of its flag, which was set on
/// the way to the break.
const GOES_ON: usize = 0x31ef4;
/// The pools' words, and how many there are.
const STATES: usize = 0x77a_e340;
const POOLS: u64 = 6;
/// How long the set-up is waited for.
const MOST: Duration = Duration::from_secs(10);

/// The mapped image, or 0 if it is not the known one or this is off.
static BASE: AtomicUsize = AtomicUsize::new(0);

/// `SUSPECT_POOL_WAIT`, on unless it is `0`: arms the wait for the known image. Call before running title code,
/// with the original title hash and mapped base.
pub fn pool_wait_unless_off(hash: &str, base: usize) {
    if !crate::crash::default_on(std::env::var("SUSPECT_POOL_WAIT").ok().as_deref()) {
        tracing::info!("frame pools: a start that is too early is not waited for (SUSPECT_POOL_WAIT)");
        return;
    }
    let known = hash == TITLE_HASH;
    let on = known && is_the_code(base, read_into);
    BASE.store(if on { base } else { 0 }, Ordering::Relaxed);
    if known && !on {
        tracing::warn!("frame pools: not the code expected, a start that is too early is not waited for");
    }
}

/// Whether the image at `base` has the break and the read where the constants say.
fn is_the_code(base: usize, read: impl Fn(usize, &mut [u8]) -> bool) -> bool {
    let (mut at_break, mut at_read) = ([0; BREAK.1.len()], [0; STATE_READ.1.len()]);
    base != 0
        && read(base + BREAK.0, &mut at_break)
        && at_break == BREAK.1
        && read(base + STATE_READ.0, &mut at_read)
        && at_read == STATE_READ.1
}

/// For the exception handler: `true` if `ctx` now goes on past the break. `false` leaves everything as it was.
pub(crate) fn recover(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 || fault.ExceptionCode != EXCEPTION_BREAKPOINT || fault.ExceptionAddress as usize != base + BREAK.0 {
        return false;
    }
    let started = Instant::now();
    match goes_on(base, ctx.R12, ctx.R14, read_into, MOST) {
        Found::Other => false,
        Found::NeverSetUp => {
            tracing::warn!(pool = ctx.R12, "the title asked a frame pool that was never set up, and it still is not: its stop stands");
            false
        }
        Found::Written(state) => {
            tracing::warn!(
                pool = ctx.R12,
                waited_ms = started.elapsed().as_millis() as u64,
                "the title asked a frame pool before its set-up had written it: waited for the set-up, and the start goes on"
            );
            (ctx.R14, ctx.Rip) = (state, (base + GOES_ON) as u64);
            true
        }
    }
}

/// What a stop at the break was.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// Not a pool that was never set up: nothing is done.
    Other,
    /// The pool's word stayed 0 for the whole wait.
    NeverSetUp,
    /// The word is written now.
    Written(u64),
}

/// [`recover`] with the title's `r12` (the pool) and `r14` (its word as the function read it). `read` reads
/// memory, `most` is how long the word is waited for.
fn goes_on(base: usize, r12: u64, r14: u64, read: impl Fn(usize, &mut [u8]) -> bool, most: Duration) -> Found {
    // A word that was read as written is a pool with no room: the title's own matter.
    if r14 != 0 || r12 >= POOLS || !is_the_code(base, &read) {
        return Found::Other;
    }
    let state = || {
        let mut bytes = [0; 8];
        read(base + STATES + r12 as usize * 8, &mut bytes).then(|| u64::from_le_bytes(bytes))
    };
    written(state, most).map_or(Found::NeverSetUp, Found::Written)
}

/// A pool's word once it is written (not 0), read a millisecond apart for at most `most`: `None` when it stays 0
/// that long or cannot be read.
fn written(state: impl Fn() -> Option<u64>, most: Duration) -> Option<u64> {
    let started = Instant::now();
    loop {
        match state()? {
            0 if started.elapsed() < most => std::thread::sleep(Duration::from_millis(1)),
            0 => return None,
            now => return Some(now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: usize = 0x7ff8_0000_0000;
    const SIZE: u64 = 0x0040_0000_0000_0000;
    const SHORT: Duration = Duration::from_millis(5);

    #[test]
    fn a_pool_asked_before_its_set_up_waits_for_the_word_and_no_longer_than_told() {
        use std::sync::atomic::AtomicU64;
        // Written already: at once.
        assert_eq!(written(|| Some(SIZE), Duration::ZERO), Some(SIZE));
        // Written by another thread some milliseconds on: the word as it is then.
        let word = AtomicU64::new(0);
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(20));
                word.store(SIZE, Ordering::Release);
            });
            assert_eq!(written(|| Some(word.load(Ordering::Acquire)), Duration::from_secs(5)), Some(SIZE));
        });
        // Never written: given up after the time told, not before.
        let started = Instant::now();
        assert_eq!(written(|| Some(0), Duration::from_millis(30)), None);
        assert!(started.elapsed() >= Duration::from_millis(30));
        // Not readable: given up at once.
        assert_eq!(written(|| None, Duration::from_secs(5)), None);
    }

    /// An image at [`AT`] as the handler reads it, with `at_break` at the break and `word` as pool 1's word.
    fn image(at_break: [u8; 5], word: u64) -> impl Fn(usize, &mut [u8]) -> bool {
        move |at, to: &mut [u8]| {
            let word = word.to_le_bytes();
            let from: &[u8] = match at - AT {
                rva if rva == BREAK.0 => &at_break,
                rva if rva == STATE_READ.0 => &STATE_READ.1,
                rva if rva == STATES + 8 => &word,
                _ => return false,
            };
            to.copy_from_slice(from);
            true
        }
    }

    #[test]
    fn it_goes_on_only_for_a_pool_never_set_up_in_that_code() {
        assert_eq!(goes_on(AT, 1, 0, image(BREAK.1, SIZE), SHORT), Found::Written(SIZE));
        assert_eq!(goes_on(AT, 1, 0, image(BREAK.1, 0), SHORT), Found::NeverSetUp);
        // Set up and full, a pool number there is none of, other code there, nothing readable.
        assert_eq!(goes_on(AT, 1, SIZE, image(BREAK.1, SIZE), SHORT), Found::Other);
        assert_eq!(goes_on(AT, POOLS, 0, image(BREAK.1, SIZE), SHORT), Found::Other);
        assert_eq!(goes_on(AT, 1, 0, image([0x90; 5], SIZE), SHORT), Found::Other);
        assert_eq!(goes_on(AT, 1, 0, |_, _: &mut [u8]| false, SHORT), Found::Other);
        // Pool 2's word cannot be read here: the stop stands.
        assert_eq!(goes_on(AT, 2, 0, image(BREAK.1, SIZE), SHORT), Found::NeverSetUp);
    }

    #[test]
    fn the_break_and_the_place_it_goes_on_from_are_one_function() {
        // The read of the word, 11 bytes; the test of the flag and its jump, 9; then on.
        assert_eq!(STATE_READ.0 + STATE_READ.1.len() + 9, GOES_ON);
        const { assert!(GOES_ON < BREAK.0 && BREAK.0 - GOES_ON < 0x80) };
    }

    #[test]
    fn a_break_of_another_image_is_left_alone() {
        // SAFETY: plain numbers, pointers and byte arrays.
        let (mut ctx, mut fault): (CONTEXT, EXCEPTION_RECORD) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        fault.ExceptionCode = EXCEPTION_BREAKPOINT;
        fault.ExceptionAddress = BREAK.0 as *mut _;
        pool_wait_unless_off("another image", AT);
        assert!(!recover(&fault, &mut ctx), "off: the base is 0");
        pool_wait_unless_off(TITLE_HASH, 0);
        assert!(!recover(&fault, &mut ctx));
        assert_eq!((ctx.Rip, ctx.R14), (0, 0));
    }
}
