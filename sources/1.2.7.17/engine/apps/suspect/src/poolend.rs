//! The end of the title's pool of 48-byte render records: no crash when every record is in use.
//!
//! `poolfix.rs` makes the pool larger. When all of it is in use even so (or when it was left as the title has it), the
//! title's allocator (title+0x4F3FAD0) looks once more under a lock, gets a null record and writes the record there: an
//! access violation writing 0x10 at title+0x4F3FC13, on every thread that wants a record at that moment.
//!
//! The two instructions before that write ([`RecordPools::record48_taken`]) go through a stub. With a record it does what
//! they do. Without one it gives the caller the index of the title's own record for none, which each set of resources is
//! created with and which the title never gives back, and scratch memory of the thread to write to. The draw may lack
//! textures until the title makes its record again.
//!
//! Whose work this is: @sanleesam's, in VODKA (pull request 3802, GPL-3.0-or-later), as VIctory Suspect 1.x and VODKA v0.9.2
//! have it (`record_room.rs`). Of that file only the end of the pool is here, with a switch and an installation of its own:
//! the size is `poolfix.rs`'s. Brought to this engine by Suspect on 2026-12-24.
//!
//! `SUSPECT_RECORD_POOL_CATCH=0` leaves the title's code as it is.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use suspect_game::hooks::{Function, RecordPools};

const SWITCH: &str = "SUSPECT_RECORD_POOL_CATCH";

/// The allocator lets go of its lock before it writes the 48 bytes, so each thread needs memory of its own for them. No
/// address of this ever enters the pool.
#[repr(align(64))]
struct Scratch {
    cell: UnsafeCell<[u8; 64]>,
}

thread_local! {
    static SCRATCH: Scratch = const { Scratch { cell: UnsafeCell::new([0; 64]) } };
}

/// Records asked for with none left: each would have ended the game.
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn wanted(value: Option<&str>) -> bool {
    !matches!(value.map(str::trim).map(str::to_ascii_lowercase).as_deref(), Some("0" | "off" | "false" | "no"))
}

/// The pool is empty: where this thread writes the record instead.
extern "system" fn full() -> *mut u8 {
    let refused = REFUSED.fetch_add(1, Relaxed) + 1;
    if refused.is_power_of_two() {
        tracing::warn!(
            "record pool: full; {refused} records so far went to memory of our own, each would have ended the game at \
             title+0x4f3fc13. Those draws may lack textures for a moment (said at 1, 2, 4, 8, ...)"
        );
    }
    SCRATCH.with(|scratch| scratch.cell.get().cast())
}

/// In place of the allocator's `mov [rsi], eax; mov rax, rdi`: the same, after a null record (rdi) is turned into the
/// memory `full` gives and its index (eax) into the one at `none`.
fn taken_stub(full: usize, none: usize) -> Vec<u8> {
    let mut stub = vec![0x48, 0x85, 0xFF, 0x75, 0]; // test rdi, rdi; jnz behind
    stub.extend([0x48, 0x83, 0xEC, 0x28]); // sub rsp, 28h
    stub.extend([0x48, 0xB8]); // mov rax, full
    stub.extend((full as u64).to_le_bytes());
    stub.extend([0xFF, 0xD0]); // call rax
    stub.extend([0x48, 0x83, 0xC4, 0x28]); // add rsp, 28h
    stub.extend([0x48, 0x89, 0xC7]); // mov rdi, rax
    stub.extend([0x48, 0xB9]); // mov rcx, none
    stub.extend((none as u64).to_le_bytes());
    stub.extend([0x8B, 0x01]); // mov eax, [rcx]
    stub[4] = (stub.len() - 5) as u8;
    stub.extend([0x89, 0x06, 0x48, 0x89, 0xF8, 0xC3]); // behind: mov [rsi], eax; mov rax, rdi; ret
    stub
}

/// Puts the stub at `taken`, if the bytes there are the ones the table names.
///
/// # Safety
/// `base` is a mapped image that reaches past `taken` and holds a u32 at `none`, and nothing runs that code yet.
unsafe fn place(base: usize, taken: &Function, none: usize) -> Result<(), String> {
    let stub = taken_stub(full as *const () as usize, base + none);
    // SAFETY: two whole instructions, whose bytes `call_stub` compares, entered by no branch but at the first. The stub
    // does the same with a record; without one it also uses the registers a call may use, which the allocator's last lines
    // set again or do not read. The stack is aligned there.
    unsafe { suspect_loader::call_stub(base + taken.rva, taken.entry, &stub) }.map_err(|e| e.to_string())
}

/// Catches the end of the pool in the image at `base`, if it is a build there is a table for. Call before the title runs.
/// It does not need the larger pool of `poolfix.rs`, nor its switch.
pub fn install(blake3_hex: &str, base: usize) {
    if !wanted(std::env::var(SWITCH).ok().as_deref()) {
        tracing::info!("record pool: its end is the title's own ({SWITCH}=0)");
        return;
    }
    let Some(pools) = suspect_game::hooks::hooks(blake3_hex).and_then(|h| h.record_pools) else {
        tracing::debug!("hook: none for this build (the record pool's end)");
        return;
    };
    let RecordPools { record48_taken: taken, record48_none: none, .. } = pools;
    // SAFETY: the mapped image the table is for, before any title thread runs.
    match unsafe { place(base, &taken, none) } {
        Ok(()) => tracing::info!("record pool: its end is caught at title+{:#x} ({SWITCH}=0: as the title has it)", taken.rva),
        Err(why) => tracing::warn!("record pool: its end is left as the title has it: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

    fn taken() -> Function {
        suspect_game::hooks::hooks(BUILD).unwrap().record_pools.unwrap().record48_taken
    }

    #[test]
    fn with_a_record_the_stub_does_what_the_title_does() {
        let stub = taken_stub(0x1122_3344_5566_7788, 0x99AA_BBCC_DDEE_FF00);
        assert_eq!(stub.len(), 46);
        // The jump over the part for no record lands on the title's two instructions, and the return ends the stub.
        assert_eq!(stub[..4], [0x48, 0x85, 0xFF, 0x75]);
        let behind = 5 + stub[4] as usize;
        assert_eq!(&stub[behind..behind + 5], taken().entry);
        assert_eq!(stub[behind + 5..], [0xC3]);
        assert_eq!(stub[11..19], 0x1122_3344_5566_7788u64.to_le_bytes());
        assert_eq!(stub[30..38], 0x99AA_BBCC_DDEE_FF00u64.to_le_bytes());
    }

    #[test]
    fn the_catch_is_on_unless_turned_off() {
        for on in [None, Some(""), Some("1"), Some("on"), Some("40000")] {
            assert!(wanted(on), "{on:?}");
        }
        for off in ["0", "off", " OFF ", "false", "no"] {
            assert!(!wanted(Some(off)), "{off}");
        }
    }

    /// The bytes in the retail image itself, up to the write that ended the game.
    #[test]
    #[ignore = "requires SUSPECT_TEST_SCARLETT_EXE pointing to the retail Scarlett PE binary"]
    fn the_bytes_are_those_of_the_retail_image() {
        let image = std::fs::read(std::env::var("SUSPECT_TEST_SCARLETT_EXE").expect("set SUSPECT_TEST_SCARLETT_EXE")).expect("read the PE image");
        assert_eq!(blake3::hash(&image).to_hex().as_str(), BUILD);
        let info = suspect_pe::ImageInfo::parse(&image).expect("parse the PE image");
        let taken = taken();
        let at = info.rva_to_file_offset(taken.rva as u32).expect("in the image") as usize;
        assert_eq!(&image[at..at + taken.entry.len()], taken.entry);
    }

    #[cfg(windows)]
    mod run {
        use super::*;
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };

        /// The end of an allocator like the title's: `take(&mut index, record or null, its index) -> record`, which writes
        /// the index 0x10 into the record, as the title's first write that failed does.
        type Take = extern "system" fn(&mut u32, *mut u8, u32) -> *mut u8;

        const NONE: u32 = 77;
        /// Where in the page the index of the record for none is.
        const NONE_AT: usize = 0x800;

        struct Allocator {
            page: *mut u8,
            taken: Function,
        }

        impl Allocator {
            fn new() -> Self {
                // push rsi; push rdi; sub rsp, 28h; mov rsi, rcx; mov rdi, rdx; mov eax, r8d
                let mut code = vec![0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0x48, 0x89, 0xD7, 0x44, 0x89, 0xC0];
                let taken = Function { rva: code.len(), ..taken() };
                code.extend(taken.entry);
                // mov ecx, [rsi]; mov [rax+10h], ecx; add rsp, 28h; pop rdi; pop rsi; ret
                code.extend([0x8B, 0x0E, 0x89, 0x48, 0x10, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3]);
                // SAFETY: a page of this test's own.
                unsafe {
                    let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE).cast::<u8>();
                    assert!(!page.is_null());
                    std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
                    page.add(NONE_AT).cast::<u32>().write(NONE);
                    Self { page, taken }
                }
            }

            fn catch(&self) -> Result<(), String> {
                // SAFETY: the page made above, which nothing runs now.
                unsafe { place(self.page as usize, &self.taken, NONE_AT) }
            }

            fn take(&self) -> Take {
                // SAFETY: the code written above, for this signature.
                unsafe { std::mem::transmute::<*mut u8, Take>(self.page) }
            }

            fn code(&self) -> Vec<u8> {
                // SAFETY: inside the page.
                unsafe { std::slice::from_raw_parts(self.page, 64) }.to_vec()
            }
        }

        impl Drop for Allocator {
            fn drop(&mut self) {
                // SAFETY: made in `new`, and nothing runs in it any more.
                unsafe { VirtualFree(self.page.cast(), 0, MEM_RELEASE) };
            }
        }

        fn mine() -> *mut u8 {
            SCRATCH.with(|scratch| scratch.cell.get().cast())
        }

        fn written(record: *const u8) -> u32 {
            // SAFETY: a record of at least 48 bytes, aligned for a u32.
            unsafe { record.add(0x10).cast::<u32>().read() }
        }

        #[test]
        fn a_record_is_taken_as_before_and_none_gives_the_record_for_none() {
            let allocator = Allocator::new();
            let mut record = [0u32; 12];
            for caught in [false, true] {
                if caught {
                    allocator.catch().unwrap();
                }
                for its_index in [5, 0, 39_999] {
                    let mut index = 0xDEAD;
                    let at = record.as_mut_ptr().cast::<u8>();
                    assert_eq!(allocator.take()(&mut index, at, its_index), at);
                    assert_eq!((index, written(at)), (its_index, its_index), "caught: {caught}");
                }
            }
            // Without the catch this is the write to 0x10 that ended the game.
            let refused = REFUSED.load(Relaxed);
            let mut index = 0xDEAD;
            assert_eq!(allocator.take()(&mut index, std::ptr::null_mut(), 0x1_FFFF), mine());
            assert_eq!((index, written(mine())), (NONE, NONE));
            assert!(REFUSED.load(Relaxed) > refused);
        }

        #[test]
        fn threads_that_find_the_pool_empty_together_write_to_memory_of_their_own() {
            const WORKERS: usize = 8;
            assert_eq!((size_of::<Scratch>(), align_of::<Scratch>()), (64, 64));
            let allocator = Allocator::new();
            allocator.catch().unwrap();
            let take = allocator.take();
            let ready = std::sync::Barrier::new(WORKERS);
            let places: std::collections::HashSet<usize> = std::thread::scope(|scope| {
                let workers: Vec<_> = (1..=WORKERS as u8)
                    .map(|pattern| {
                        let ready = &ready;
                        scope.spawn(move || {
                            let mut index = 0;
                            let place = take(&mut index, std::ptr::null_mut(), 0x1_FFFF);
                            assert_eq!((index, place), (NONE, mine()));
                            assert_eq!(place.addr() % 64, 0);
                            // SAFETY: this thread's own 64 bytes, compared above.
                            unsafe { place.write_bytes(pattern, 48) };
                            // Every thread has written before any reads, and none ends before all have their place.
                            ready.wait();
                            // SAFETY: as above.
                            assert_eq!(unsafe { place.cast::<[u8; 48]>().read() }, [pattern; 48]);
                            ready.wait();
                            place.addr()
                        })
                    })
                    .collect();
                workers.into_iter().map(|worker| worker.join().unwrap()).collect()
            });
            assert_eq!(places.len(), WORKERS);
        }

        #[test]
        fn other_code_there_is_left_as_it_is() {
            let allocator = Allocator::new();
            for at in [0, allocator.taken.entry.len() - 1] {
                // SAFETY: inside the page, whose code nothing runs now.
                let byte = unsafe { allocator.page.add(allocator.taken.rva + at) };
                // SAFETY: as above.
                unsafe { byte.write(byte.read() ^ 1) };
                let before = allocator.code();
                assert!(allocator.catch().is_err());
                assert_eq!(allocator.code(), before);
                // SAFETY: as above.
                unsafe { byte.write(byte.read() ^ 1) };
            }
            allocator.catch().unwrap();
            assert!(allocator.catch().is_err(), "not twice");
        }
    }
}
