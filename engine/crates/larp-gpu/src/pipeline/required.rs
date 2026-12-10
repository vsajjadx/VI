//! A bounded list learned from actual waits for required PSOs.
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const LIMIT: usize = 64;

struct Learned {
    path: PathBuf,
    scores: BTreeMap<String, u64>,
}

static LEARNED: Mutex<Option<Learned>> = Mutex::new(None);
static PREFETCH: OnceLock<HashSet<String>> = OnceLock::new();
static DIRTY: AtomicBool = AtomicBool::new(false);

/// Read the prior exact-key hints off the title thread after handoff.
pub(super) fn begin(path: PathBuf) -> Vec<String> {
    let scores = std::fs::symlink_metadata(&path).ok()
        .filter(|m| m.is_file() && m.len() <= (LIMIT * 64) as u64)
        .and_then(|_| std::fs::read_to_string(&path).ok())
        .map_or_else(BTreeMap::new, |text| {
            text.lines().take(LIMIT).filter_map(|line| {
                let (key, ms) = line.split_once(' ')?;
                let ms = ms.parse::<u64>().ok()?;
                (key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()) && ms >= 8)
                    .then(|| (key.to_owned(), ms))
            }).collect()
        });
    let mut ranked: Vec<_> = scores.iter().collect();
    ranked.sort_unstable_by_key(|(_, ms)| Reverse(**ms));
    let order: Vec<_> = ranked.into_iter().map(|(key, _)| key.clone()).collect();
    let _ = PREFETCH.set(order.iter().cloned().collect());
    *LEARNED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Learned { path, scores });
    order
}

pub(super) fn wanted(key: &str) -> bool {
    PREFETCH.get().is_some_and(|keys| keys.contains(key))
}

pub(super) fn note(key: &str, ms: u64) -> bool {
    let mut learned = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(learned) = learned.as_mut() else { return false };
    if let Some(recorded) = learned.scores.get_mut(key) {
        if *recorded < ms {
            *recorded = ms;
            DIRTY.store(true, Ordering::Release);
        }
        return false;
    }
    if learned.scores.len() >= LIMIT {
        let Some((weakest, &cost)) = learned.scores.iter().min_by_key(|(_, cost)| **cost) else { return false };
        if ms <= cost {
            return false;
        }
        let weakest = weakest.clone();
        learned.scores.remove(&weakest);
    }
    learned.scores.insert(key.to_owned(), ms);
    DIRTY.store(true, Ordering::Release);
    true
}

pub(super) fn dirty() -> bool {
    DIRTY.load(Ordering::Acquire)
}

/// Called from the existing catalog writer and normal exit.
pub(super) fn save() -> std::io::Result<()> {
    if !DIRTY.swap(false, Ordering::AcqRel) {
        return Ok(());
    }
    let (path, text) = {
        use std::fmt::Write as _;
        let learned = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(learned) = learned.as_ref() else { return Ok(()) };
        let mut text = String::new();
        for (key, ms) in &learned.scores {
            let _ = writeln!(text, "{key} {ms}");
        }
        (learned.path.clone(), text)
    };
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
        DIRTY.store(true, Ordering::Release);
    }
    result
}
