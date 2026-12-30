//! What the PC can still commit, looked at before NVIDIA's own DLSS 5 model is made. Its library ends the process when an
//! allocation of its own fails, and nothing of ours can catch that: with too little room the model waits, the frames are
//! shown as they are, and it is made once there is room.
//!
//! The wait and its measure are the Kelvaroq contributors' (Copyright (C) 2026, GPL-3.0-or-later: `room_to_make` in their
//! `dlss/nr.rs`, `growth` in `pipeline/pressure/paging.rs`). Changed: what Windows can still add to its page files counts as
//! room here, for with files that Windows manages the free part alone is often small and the model runs all the same.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The model's memory in the PC and what stands behind its memory on the card, and what the title takes meanwhile.
const FLOOR_MB: u64 = 4096;
/// How long a measure that was too small stands.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// `SUSPECT_DLSS_NR_COMMIT_MB`: the least room, in MB; 0: never waits.
fn parse_floor(value: Option<&str>) -> u64 {
    match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "off" | "false" | "no" => 0,
        other => other.parse::<u64>().map_or(FLOOR_MB, |mb| mb.min(64 * 1024)),
    }
}

fn floor_mb() -> u64 {
    static FLOOR: OnceLock<u64> = OnceLock::new();
    *FLOOR.get_or_init(|| parse_floor(std::env::var("SUSPECT_DLSS_NR_COMMIT_MB").ok().as_deref()))
}

/// In MB.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    free: u64,
    /// What the page files can still grow by.
    growth: u64,
}

/// What a test says is free, in MB.
#[cfg(test)]
pub(super) static SAYS: Mutex<Option<u64>> = Mutex::new(None);

impl Room {
    /// The page files are looked at only where the free part is not enough.
    fn sample(floor: u64) -> Option<Self> {
        #[cfg(test)]
        if let Some(free) = *SAYS.lock().unwrap() {
            return Some(Self { free, growth: 0 });
        }
        let free = crate::pipeline::make::commit_headroom()? >> 20;
        Some(Self { free, growth: if free < floor { growth_mb() } else { 0 } })
    }

    fn holds(self, floor: u64) -> bool {
        self.free.saturating_add(self.growth) >= floor
    }
}

/// The last look, while it was too small.
struct Wait(Option<Instant>);

#[derive(Debug, PartialEq)]
enum Turn {
    Same,
    Begins(Room),
    Ends(Room),
}

impl Wait {
    /// Whether the model waits, and what of that is new. Where nothing can be measured it does not.
    fn ask(&mut self, now: Instant, floor: u64, sample: impl FnOnce() -> Option<Room>) -> (bool, Turn) {
        if self.0.is_some_and(|at| now.saturating_duration_since(at) < LOOK_AGAIN) {
            return (true, Turn::Same);
        }
        let room = sample();
        let waited = self.0.is_some();
        match room {
            Some(room) if !room.holds(floor) => {
                self.0 = Some(now);
                (true, if waited { Turn::Same } else { Turn::Begins(room) })
            }
            room => {
                self.0 = None;
                (false, room.filter(|_| waited).map_or(Turn::Same, Turn::Ends))
            }
        }
    }
}

static WAITS: AtomicBool = AtomicBool::new(false);

/// Whether the model waits for room at the moment.
pub(super) fn waits() -> bool {
    WAITS.load(Relaxed)
}

/// Nothing has to be made any more.
pub(super) fn done() {
    if WAITS.load(Relaxed) {
        WAITS.store(false, Relaxed);
    }
}

/// Whether there is room for a second model beside the one that runs. Nothing waits for it, so nothing is said: without
/// it the one there is goes on. Looked at twice a second at most.
pub(super) fn enough() -> bool {
    static SHORT: Mutex<Wait> = Mutex::new(Wait(None));
    let floor = floor_mb();
    if floor == 0 || crate::host::on_wine() {
        return true;
    }
    !SHORT.lock().unwrap_or_else(|e| e.into_inner()).ask(Instant::now(), floor, || Room::sample(floor)).0
}

/// Whether there is too little room to make the model now. Under Wine nothing is held: what it says there is not what
/// Linux would refuse.
pub(super) fn too_small() -> bool {
    static WAIT: Mutex<Wait> = Mutex::new(Wait(None));
    let floor = floor_mb();
    if floor == 0 || crate::host::on_wine() {
        return false;
    }
    let (waits, turn) = WAIT.lock().unwrap_or_else(|e| e.into_inner()).ask(Instant::now(), floor, || Room::sample(floor));
    WAITS.store(waits, Relaxed);
    match turn {
        Turn::Same => {}
        Turn::Begins(Room { free, growth }) => tracing::warn!(
            free_mb = free,
            page_files_grow_mb = growth,
            floor_mb = floor,
            "DLSS 5 neural rendering: waits: Windows has too little memory left to give out, and the model's library would \
             end the game when it is refused; the frames are shown as they are until there is room (a larger page file \
             gives it; SUSPECT_DLSS_NR_COMMIT_MB)"
        ),
        Turn::Ends(Room { free, growth }) => tracing::info!(
            free_mb = free,
            page_files_grow_mb = growth,
            "DLSS 5 neural rendering: there is room again, the model is made"
        ),
    }
    waits
}

/// What Windows can still add to its page files, in MB: up to their largest size, and within what their disks have free.
fn growth_mb() -> u64 {
    page_files_grow().unwrap_or(0)
}

/// [`growth_mb`]; `None`: Windows does not answer, or not as known.
fn page_files_grow() -> Option<u64> {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, used: *mut u32) -> i32;
    }
    /// `SystemPageFileInformationEx`.
    const PAGE_FILES: u32 = 144;
    #[repr(align(8))]
    struct Buffer([u8; 4096]);
    let mut buffer = Buffer([0; 4096]);
    let mut used = 0;
    // SAFETY: a query into a buffer of the length given.
    let status = unsafe { NtQuerySystemInformation(PAGE_FILES, buffer.0.as_mut_ptr().cast(), buffer.0.len() as u32, &mut used) };
    if status < 0 {
        return None;
    }
    // (No page file at all: no record.)
    if used == 0 { Some(0) } else { growth(buffer.0.get(..used as usize)?, free_mb) }
}

/// What the disk has free, less the GB Windows leaves.
fn free_mb(letter: u8) -> u64 {
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(path: *const u16, free: *mut u64, total: *mut u64, all_free: *mut u64) -> i32;
    }
    let path = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    let mut bytes = 0u64;
    // SAFETY: a terminated path and room for the answer.
    let found = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut bytes, std::ptr::null_mut(), std::ptr::null_mut()) } != 0;
    if found { (bytes >> 20).saturating_sub(1024) } else { 0 }
}

/// The growth in `records`, a chain of `SYSTEM_PAGEFILE_INFORMATION_EX` as Windows fills it (the offset of the next, the
/// pages now, in use and at the peak, the file's name, the least and the most pages), `free` being the MB free of a disk.
/// `None`: not such a chain.
fn growth(records: &[u8], free: impl Fn(u8) -> u64) -> Option<u64> {
    const RECORD: usize = 40;
    let mut disks = [0u64; 26];
    let mut entry = records;
    loop {
        let head = entry.get(..RECORD)?;
        let word = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (next, now, most) = (word(0) as usize, word(4), word(36));
        let len = usize::from(word(16) as u16);
        let name = u64::from_le_bytes(head[24..32].try_into().ok()?) as usize;
        let name = name.checked_sub(records.as_ptr() as usize).and_then(|at| records.get(at..at.checked_add(len)?));
        let name: String = name.unwrap_or_default().chunks_exact(2).map(|c| char::from(c[0])).collect::<String>().to_ascii_uppercase();
        // (The swap file of the apps from the store is no part of what can be committed.)
        if let Some(&[letter @ b'A'..=b'Z', b':', b'\\', ..]) = name.strip_prefix(r"\??\").map(str::as_bytes)
            && !name.ends_with(r"\SWAPFILE.SYS")
        {
            disks[usize::from(letter - b'A')] += u64::from(most.saturating_sub(now));
        }
        if next == 0 {
            break;
        }
        if next < RECORD {
            return None;
        }
        entry = entry.get(next..)?;
    }
    let grown = disks.into_iter().zip(b'A'..=b'Z').filter(|(pages, _)| *pages != 0);
    Some(grown.map(|(pages, letter)| (pages / 256).min(free(letter))).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u32 = 256;

    /// As Windows answers: the records one after another, each with its name behind it.
    fn files(list: &[(&str, u32, u32)]) -> Vec<u8> {
        let mut out = vec![0u8; list.iter().map(|(name, ..)| (40 + name.len() * 2).next_multiple_of(8)).sum()];
        let base = out.as_ptr() as usize;
        let mut at = 0;
        for (i, (name, now, most)) in list.iter().enumerate() {
            let len = name.len() * 2;
            let next = if i + 1 == list.len() { 0 } else { (40 + len).next_multiple_of(8) };
            let mut word = |offset: usize, value: u32| out[at + offset..at + offset + 4].copy_from_slice(&value.to_le_bytes());
            word(0, next as u32);
            word(4, *now);
            word(16, (len as u32) << 16 | len as u32);
            word(36, *most);
            out[at + 24..at + 32].copy_from_slice(&((base + at + 40) as u64).to_le_bytes());
            for (k, c) in name.bytes().enumerate() {
                out[at + 40 + k * 2] = c;
            }
            at += next;
        }
        out
    }

    #[test]
    fn a_page_file_counts_by_what_it_can_still_grow_and_its_disk_holds() {
        let managed = files(&[(r"\??\C:\pagefile.sys", 4096 * MB, 24_576 * MB)]);
        assert_eq!(growth(&managed, |_| 100_000), Some(20_480));
        assert_eq!(growth(&managed, |letter| if letter == b'C' { 3000 } else { 0 }), Some(3000));
        let fixed = files(&[(r"\??\C:\pagefile.sys", 8192 * MB, 8192 * MB)]);
        assert_eq!(growth(&fixed, |_| unreachable!("a file of a fixed size does not grow")), Some(0));
        // Two on one disk share what it has free; the swap file is none.
        let several = files(&[
            (r"\??\C:\pagefile.sys", 1024 * MB, 4096 * MB),
            (r"\??\C:\second.sys", 0, 4096 * MB),
            (r"\??\C:\swapfile.sys", 16 * MB, 9000 * MB),
            (r"\??\d:\pagefile.sys", 0, 1000 * MB),
        ]);
        assert_eq!(growth(&several, |letter| if letter == b'C' { 5000 } else { 100_000 }), Some(6000));
        assert_eq!(growth(&several, |_| 100_000), Some(8168));
    }

    #[test]
    fn records_that_are_no_chain_are_no_room() {
        assert_eq!(growth(&[], |_| 1000), None);
        let mut cut = files(&[(r"\??\C:\pagefile.sys", 0, 1000 * MB), (r"\??\D:\pagefile.sys", 0, 1000 * MB)]);
        assert_eq!(growth(&cut, |_| 5000), Some(2000));
        assert_eq!(growth(&cut[..60], |_| 5000), None, "the second is beyond the end");
        cut[0] = 8;
        assert_eq!(growth(&cut, |_| 5000), None, "a record within the one before");
        // A name that is not in the answer names no disk.
        let mut elsewhere = files(&[(r"\??\C:\pagefile.sys", 0, 1000 * MB)]);
        elsewhere[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(growth(&elsewhere, |_| 5000), Some(0));
    }

    #[test]
    fn the_model_waits_under_the_floor_looks_twice_a_second_and_goes_on_when_there_is_room() {
        let mut wait = Wait(None);
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let little = Room { free: 207, growth: 0 };
        assert_eq!(wait.ask(at(0), 4096, || Some(little)), (true, Turn::Begins(little)));
        assert_eq!(wait.ask(at(499), 4096, || unreachable!("looked at half a second ago")), (true, Turn::Same));
        assert_eq!(wait.ask(at(500), 4096, || Some(Room { free: 4000, growth: 95 })), (true, Turn::Same));
        let enough = Room { free: 4096, growth: 0 };
        assert_eq!(wait.ask(at(1000), 4096, || Some(enough)), (false, Turn::Ends(enough)));
        // With room nothing is said and every making looks anew.
        assert_eq!(wait.ask(at(1001), 4096, || Some(enough)), (false, Turn::Same));
        assert_eq!(wait.ask(at(1002), 4096, || Some(little)), (true, Turn::Begins(little)));
        // Not measured: as before there was a wait.
        assert_eq!(wait.ask(at(1600), 4096, || None), (false, Turn::Same));
        // What a managed page file can still take in is room.
        assert_eq!(wait.ask(at(1700), 4096, || Some(Room { free: 300, growth: 9000 })), (false, Turn::Same));
    }

    #[test]
    fn the_floor_is_the_players_or_four_gigabytes() {
        assert_eq!(parse_floor(None), 4096);
        assert_eq!(parse_floor(Some("")), 4096);
        assert_eq!(parse_floor(Some("much")), 4096);
        assert_eq!(parse_floor(Some(" 2048 ")), 2048);
        assert_eq!(parse_floor(Some("0")), 0);
        assert_eq!(parse_floor(Some("Off")), 0);
        assert_eq!(parse_floor(Some("9999999")), 65_536);
    }

    #[test]
    fn this_pcs_page_files_can_be_read() {
        assert!(Room::sample(0).is_some_and(|room| room.growth == 0));
        if crate::host::on_wine() {
            return;
        }
        // No page file, or one of a fixed size, gives 0; what Windows says has to be read, and be what a disk can hold.
        assert!(page_files_grow().is_some_and(|mb| mb < 64 << 20), "{:?}", page_files_grow());
    }
}
