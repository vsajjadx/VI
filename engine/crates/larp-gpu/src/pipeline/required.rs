//! A bounded list learned from actual waits and late gameplay PSO completions.
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const LIMIT: usize = 64;
// Keep a rolling window even when every historical maximum is a much
// longer driver stall. The existing top-64 file stays backward compatible.
// Several districts can cover hundreds of short stalls even when they
// share the same top 64. These are exact keys, never unverified recipes.
const RECENT_LIMIT: usize = 1024;
// Protect the first wave of observed graphics stalls from being pushed
// out by a long play session. Other hints keep ranking and rotating.
const ENTRY_LIMIT: usize = 64;
const MESH_SEED_COST_MS: u64 = 500;
const MESH_FAMILIES: usize = 8;
const SIBLINGS_PER_FAMILY: usize = 12;
const MESH_SIBLINGS: usize = 64;

pub(super) type Scores = BTreeMap<String, u64>;

struct Learned {
    path: PathBuf,
    scores: Scores,
    recent: VecDeque<(String, u64)>,
    entry: Scores,
}

static LEARNED: Mutex<Option<Learned>> = Mutex::new(None);
static PREFETCH: OnceLock<HashSet<String>> = OnceLock::new();
static MESH_PREFETCH: OnceLock<HashSet<String>> = OnceLock::new();
static SAVE: Mutex<()> = Mutex::new(());
static DIRTY: AtomicBool = AtomicBool::new(false);

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read(path: &Path, limit: usize) -> Vec<(String, u64)> {
    std::fs::symlink_metadata(path).ok()
        .filter(|m| m.is_file() && m.len() <= (limit * 64) as u64)
        .and_then(|_| std::fs::read_to_string(path).ok())
        .map_or_else(Vec::new, |text| {
            text.lines().take(limit).filter_map(|line| {
                let (key, ms) = line.split_once(' ')?;
                let ms = ms.parse::<u64>().ok()?;
                (valid_key(key) && ms >= 8).then(|| (key.to_ascii_lowercase(), ms))
            }).collect()
        })
}

fn read_with_previous(path: &Path, previous: Option<&Path>) -> (Learned, bool) {
    let mut scores: Scores = read(path, LIMIT).into_iter().collect();
    let mut changed = false;
    if let Some(previous) = previous {
        for (key, ms) in read(previous, LIMIT) {
            changed |= update_ranked(&mut scores, &key, ms).0 != Update::Unchanged;
        }
    }
    let entry = read(&path.with_extension("entry"), ENTRY_LIMIT).into_iter().collect();
    let mut learned = Learned { path: path.to_owned(), scores, recent: VecDeque::new(), entry };
    for (key, ms) in read(&path.with_extension("recent"), RECENT_LIMIT) {
        if !learned.scores.contains_key(&key) {
            learned.touch_recent(&key, ms);
        }
    }
    (learned, changed)
}

impl Learned {
    fn selected(&self) -> Scores {
        let mut selected = self.entry.clone();
        for (key, ms) in self.scores.iter().map(|(k, &ms)| (k, ms)).chain(self.recent.iter().map(|(k, ms)| (k, *ms))) {
            let cost = selected.entry(key.clone()).or_default();
            *cost = (*cost).max(ms);
        }
        selected
    }

    fn observe(&mut self, key: &str, ms: u64) -> Update {
        let change = self.record(key, ms);
        // Only a new, real gameplay completion can earn an entry slot.
        // Never seed this reserve when reading a cache or importing scores.
        if change == Update::Added && self.entry.len() < ENTRY_LIMIT {
            self.entry.entry(key.to_owned()).or_insert(ms);
        }
        change
    }

    fn touch_recent(&mut self, key: &str, ms: u64) -> Update {
        if self.recent.back().is_some_and(|(k, old)| k == key && *old >= ms) {
            return Update::Unchanged;
        }
        let prior = self.recent.iter().position(|(k, _)| k == key);
        let old = prior.and_then(|i| self.recent.remove(i));
        if self.recent.len() >= RECENT_LIMIT {
            self.recent.pop_front();
        }
        let cost = old.as_ref().map_or(ms, |(_, previous)| ms.max(*previous));
        self.recent.push_back((key.to_owned(), cost));
        if old.is_some() { Update::Raised } else { Update::Added }
    }

    fn record(&mut self, key: &str, ms: u64) -> Update {
        let (change, displaced) = update_ranked(&mut self.scores, key, ms);
        if change == Update::Added {
            self.recent.retain(|(k, _)| k != key);
            if let Some((former, cost)) = displaced {
                self.touch_recent(&former, cost);
            }
        } else if change == Update::Unchanged && !self.scores.contains_key(key) {
            return self.touch_recent(key, ms);
        }
        change
    }

    fn forget(&mut self, key: &str) -> bool {
        let before = self.recent.len();
        self.recent.retain(|(k, _)| k != key);
        let entry = self.entry.remove(key).is_some();
        self.scores.remove(key).is_some() || entry || self.recent.len() != before
    }
}

/// Read which exact recipes and costs to match against the validated catalog.
pub(super) fn catalog_scores(path: &Path, previous: Option<&Path>) -> Scores {
    read_with_previous(path, previous).0.selected()
}

// Fill unused recent slots for this launch only. A hint can only select a
// recipe from the independently validated catalog. It never grants residency
// to an unvalidated binary or changes either profile's learned scores.
pub(super) fn supplement(local: &Scores, peer: &Scores, room: usize) -> Scores {
    let mut wanted = local.clone();
    for key in ranked(peer).into_iter().filter(|k| !local.contains_key(*k)).take(room) {
        wanted.insert(key.to_owned(), peer[key]);
    }
    wanted
}

pub(super) fn warm_scores(path: &Path, previous: Option<&Path>, peer: Option<&Path>) -> (Scores, Scores, usize) {
    let learned = read_with_previous(path, previous).0;
    let local = learned.selected();
    let room = RECENT_LIMIT.saturating_sub(learned.recent.len());
    let hints = peer.filter(|_| room > 0).map_or_else(Scores::new, |p| catalog_scores(p, None));
    (local, hints, room)
}

pub(super) fn select_prefetch(scores: &Scores) {
    let _ = PREFETCH.set(scores.keys().cloned().collect());
}

/// Start learning and select the prior exact-key hints for this startup.
pub(super) fn begin(path: PathBuf, previous: Option<&Path>) -> Scores {
    let (learned, migrated) = read_with_previous(&path, previous);
    let scores = learned.selected();
    *LEARNED.lock().unwrap_or_else(|e| e.into_inner()) = Some(learned);
    if migrated {
        DIRTY.store(true, Ordering::Release);
    }
    scores
}

/// Both managed startup modes already keep this exact catalog recipe.
/// Free its slots only after confirming the dedicated residency policy.
pub(super) fn forget_resident(key: &str) {
    let mut learned = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
    if learned.as_mut().is_some_and(|learned| learned.forget(key)) {
        DIRTY.store(true, Ordering::Release);
    }
}

pub(super) fn ranked(scores: &Scores) -> Vec<&str> {
    let mut ranked: Vec<_> = scores.iter().collect();
    ranked.sort_unstable_by_key(|(key, ms)| (Reverse(**ms), *key));
    ranked.into_iter().map(|(key, _)| key.as_str()).collect()
}

pub(super) fn wanted(key: &str) -> bool {
    PREFETCH.get().is_some_and(|keys| keys.contains(key)) || MESH_PREFETCH.get().is_some_and(|keys| keys.contains(key))
}

pub(super) fn set_mesh_hints(hints: &MeshHints) {
    let _ = MESH_PREFETCH.set(hints.all_keys().cloned().collect());
}

/// A checked catalog recipe with one mesh shader and at most one pixel shader.
pub(super) struct MeshRecipe<'a> {
    pub key: String,
    pub mesh: &'a str,
    pub pixel: Option<&'a str>,
}

#[derive(Default)]
pub(super) struct MeshHints {
    pub keys: Vec<String>,
    pub families: usize,
    pub srgb_d16: Vec<String>,
}

impl MeshHints {
    pub(super) fn all_keys(&self) -> impl Iterator<Item = &String> {
        self.srgb_d16.iter().chain(&self.keys)
    }
}

pub(super) fn has_expensive_seed(scores: &Scores) -> bool {
    scores.values().any(|&cost| cost >= MESH_SEED_COST_MS)
}

/// Expand slow exact seeds only through records present in this checked catalog.
/// Prefer newer records with different pixel shaders, then other exact states.
/// Take one from each family per round so the fastest selection remains broad.
pub(super) fn mesh_siblings<'a>(scores: &Scores, recipes: impl Iterator<Item = MeshRecipe<'a>>) -> MeshHints {
    let recipes: Vec<_> = recipes.collect();
    let mut seeds = HashMap::<&str, u64>::new();
    for recipe in &recipes {
        if let Some(&cost) = scores.get(&recipe.key).filter(|&&ms| ms >= MESH_SEED_COST_MS) {
            let best = seeds.entry(recipe.mesh).or_default();
            *best = (*best).max(cost);
        }
    }
    let mut families: Vec<_> = seeds.into_iter().collect();
    families.sort_unstable_by_key(|&(mesh, cost)| (Reverse(cost), mesh));

    let mut sibling_sets = Vec::new();
    for (mesh, _) in families {
        let family = || recipes.iter().filter(|recipe| recipe.mesh == mesh);
        let mut pixels: HashSet<_> = family().filter(|recipe| scores.contains_key(&recipe.key)).map(|recipe| recipe.pixel).collect();
        let mut keys = HashSet::new();
        let mut distinct_pixels = Vec::new();
        let mut other_states = Vec::new();
        for recipe in family().rev() {
            if scores.contains_key(&recipe.key) || keys.contains(&recipe.key) {
                continue;
            }
            if pixels.insert(recipe.pixel) {
                keys.insert(&recipe.key);
                distinct_pixels.push(&recipe.key);
                if distinct_pixels.len() == SIBLINGS_PER_FAMILY {
                    break;
                }
            } else if other_states.len() < SIBLINGS_PER_FAMILY {
                keys.insert(&recipe.key);
                other_states.push(&recipe.key);
            }
        }
        distinct_pixels.extend(other_states.into_iter().take(SIBLINGS_PER_FAMILY - distinct_pixels.len()));
        if !distinct_pixels.is_empty() {
            sibling_sets.push(distinct_pixels);
            if sibling_sets.len() == MESH_FAMILIES {
                break;
            }
        }
    }
    let keys = (0..SIBLINGS_PER_FAMILY).flat_map(|round| sibling_sets.iter().filter_map(move |set| set.get(round)))
        .take(MESH_SIBLINGS).map(|key| (*key).clone()).collect();
    MeshHints { keys, families: sibling_sets.len(), ..MeshHints::default() }
}

pub(super) fn note(key: &str, ms: u64) -> bool {
    if !valid_key(key) || ms < 8 {
        return false;
    }
    let mut learned = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(learned) = learned.as_mut() else { return false };
    let update = learned.observe(key, ms);
    if update != Update::Unchanged {
        DIRTY.store(true, Ordering::Release);
    }
    update == Update::Added
}

#[derive(PartialEq, Eq)]
enum Update {
    Unchanged,
    Raised,
    Added,
}

fn update_ranked(scores: &mut Scores, key: &str, ms: u64) -> (Update, Option<(String, u64)>) {
    if let Some(recorded) = scores.get_mut(key) {
        if *recorded < ms {
            *recorded = ms;
            return (Update::Raised, None);
        }
        return (Update::Unchanged, None);
    }
    let displaced = if scores.len() >= LIMIT {
        let Some((weakest, &cost)) = scores.iter().min_by_key(|(_, cost)| **cost) else {
            return (Update::Unchanged, None);
        };
        if ms <= cost {
            return (Update::Unchanged, None);
        }
        let weakest = weakest.clone();
        scores.remove_entry(&weakest)
    } else {
        None
    };
    scores.insert(key.to_owned(), ms);
    (Update::Added, displaced)
}

pub(super) fn dirty() -> bool {
    DIRTY.load(Ordering::Acquire)
}

/// Called from the existing catalog writer and normal exit.
pub(super) fn save() -> std::io::Result<()> {
    let _save = SAVE.lock().unwrap_or_else(|e| e.into_inner());
    if !DIRTY.swap(false, Ordering::AcqRel) {
        return Ok(());
    }
    let (path, text, recent, entry) = {
        use std::fmt::Write as _;
        let learned = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(learned) = learned.as_ref() else { return Ok(()) };
        let mut text = String::new();
        for (key, ms) in &learned.scores {
            let _ = writeln!(text, "{key} {ms}");
        }
        let mut recent = String::new();
        for (key, ms) in &learned.recent {
            let _ = writeln!(recent, "{key} {ms}");
        }
        let mut entry = String::new();
        for (key, ms) in &learned.entry {
            let _ = writeln!(entry, "{key} {ms}");
        }
        (learned.path.clone(), text, recent, entry)
    };
    let result = write_hints(&path, text)
        .and_then(|()| write_hints(&path.with_extension("recent"), recent))
        .and_then(|()| write_hints(&path.with_extension("entry"), entry));
    if result.is_err() {
        DIRTY.store(true, Ordering::Release);
    }
    result
}

fn write_hints(path: &Path, text: String) -> std::io::Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplemental_hints_preserve_local_costs_capacity_and_order() {
        let local = Scores::from([("a".into(), 9)]);
        let peer = Scores::from([("a".into(), 900), ("b".into(), 8), ("c".into(), 8), ("d".into(), 20)]);
        assert_eq!(supplement(&local, &peer, 0), local);
        assert_eq!(supplement(&local, &peer, 2), Scores::from([("a".into(), 9), ("b".into(), 8), ("d".into(), 20)]));
        assert_eq!(local.len(), 1);
    }

    #[test]
    fn warm_peer_is_read_only_bounded_and_never_promoted_to_a_local_score() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let base = std::env::temp_dir().join(format!("vi-warm-peer-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let path = base.join("local.txt");
        let peer = base.join("peer.txt");
        let own = format!("{:032x}", 10);
        let other = format!("{:032x}", 20);
        let local = Scores::from([(own.clone(), 9)]);
        let original = format!("{own} 9\n");
        let hints = format!("{own} 200\n{other} 12\ninvalid 600\n{:032x} 7\n", 21);
        std::fs::write(&path, &original).unwrap();
        assert_eq!(warm_scores(&path, None, Some(&peer)), (local.clone(), Scores::new(), RECENT_LIMIT));
        std::fs::write(&peer, &hints).unwrap();
        assert_eq!(warm_scores(&path, None, None), (local.clone(), Scores::new(), RECENT_LIMIT));
        let (seen, other_scores, room) = warm_scores(&path, None, Some(&peer));
        let selected = supplement(&seen, &other_scores, room);
        assert_eq!(seen, local);
        assert_eq!(selected, Scores::from([(own, 9), (other, 12)]));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert_eq!(std::fs::read_to_string(&peer).unwrap(), hints);
        std::fs::write(&peer, "0".repeat(64 * LIMIT + 1)).unwrap();
        assert_eq!(warm_scores(&path, None, Some(&peer)), (local, Scores::new(), RECENT_LIMIT));
        std::fs::remove_file(peer).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(base).unwrap();
    }

    #[test]
    fn learning_keeps_only_exact_slow_keys_and_displaces_the_cheapest() {
        begin(PathBuf::from("unused-required-psos"), None);
        assert!(!note("not-a-pipeline-key", 100));
        assert!(!note("ffffffffffffffffffffffffffffffff", 7));
        for index in 0..64 {
            assert!(note(&format!("{index:032x}"), 8 + index));
        }
        assert!(note("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", 8));
        assert!(note("dddddddddddddddddddddddddddddddd", 500));
        let learned = LEARNED.lock().unwrap();
        let scores = &learned.as_ref().unwrap().scores;
        assert_eq!(scores.len(), 64);
        assert!(!scores.contains_key("00000000000000000000000000000000"));
        assert_eq!(scores.get("dddddddddddddddddddddddddddddddd"), Some(&500));
        assert_eq!(learned.as_ref().unwrap().selected().get("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"), Some(&8));
    }

    #[test]
    fn short_waits_rotate_without_displacing_expensive_hints_or_relearning_compute() {
        let mut learned = Learned {
            path: PathBuf::new(),
            scores: (0..LIMIT).map(|i| (format!("{i:032x}"), 590 + i as u64)).collect(),
            recent: VecDeque::new(),
            entry: Scores::new(),
        };
        let recent = |i: usize| format!("{:032x}", LIMIT + i);
        for i in 0..RECENT_LIMIT {
            assert!(learned.record(&recent(i), 8 + (i % 128) as u64) == Update::Added);
        }
        learned.record(&recent(0), 72);
        learned.record(&recent(RECENT_LIMIT), 18);
        let selected = learned.selected();
        assert_eq!(selected.len(), LIMIT + RECENT_LIMIT);
        assert_eq!(selected[&recent(0)], 72);
        assert!(!selected.contains_key(&recent(1)));
        assert!(learned.record(&recent(0), 1_000) == Update::Added);
        assert_eq!(learned.scores[&recent(0)], 1_000);
        assert_eq!(learned.selected()[&format!("{:032x}", 0)], 590);
        assert!(!learned.recent.iter().any(|(k, _)| k == &recent(0)));
        assert!(learned.forget(&format!("{:032x}", 2)));
        assert!(learned.forget(&recent(3)));
        assert!(!learned.forget(&recent(3)));
        assert!(learned.record(&recent(RECENT_LIMIT + 1), 8) == Update::Added);
        assert_eq!(learned.scores.len(), LIMIT);
    }

    #[test]
    fn earliest_observed_graphics_survive_a_full_rotation_with_bounded_residency() {
        let mut learned = Learned {
            path: PathBuf::new(),
            scores: (0..LIMIT).map(|i| (format!("{i:032x}"), 590 + i as u64)).collect(),
            recent: VecDeque::new(),
            entry: Scores::new(),
        };
        let key = |n: usize| format!("{:032x}", LIMIT + n);
        for n in 0..(ENTRY_LIMIT + RECENT_LIMIT + 10) {
            learned.observe(&key(n), 8);
        }
        assert_eq!(learned.entry.len(), ENTRY_LIMIT);
        assert_eq!(learned.recent.len(), RECENT_LIMIT);
        let selected = learned.selected();
        assert_eq!(selected.len(), LIMIT + ENTRY_LIMIT + RECENT_LIMIT);
        assert_eq!(selected.get(&key(0)), Some(&8));
        assert!(!selected.contains_key(&key(ENTRY_LIMIT)));
        assert!(learned.forget(&key(0)));
        assert!(!learned.selected().contains_key(&key(0)));
        learned.observe(&key(ENTRY_LIMIT + RECENT_LIMIT + 10), 12);
        assert!(learned.entry.contains_key(&key(ENTRY_LIMIT + RECENT_LIMIT + 10)));
        assert_eq!(learned.selected().len(), LIMIT + ENTRY_LIMIT + RECENT_LIMIT - 1);
    }

    #[test]
    fn old_scores_and_recent_sidecar_select_the_same_recipes_for_both_startup_paths() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("vi-required-{}-{stamp}.txt", std::process::id()));
        let recent = path.with_extension("recent");
        let entry = path.with_extension("entry");
        let top = format!("{:032x}", 1);
        let short = format!("{:032x}", 2);
        write_hints(&path, format!("{top} 590\n")).unwrap();
        assert_eq!(catalog_scores(&path, None), Scores::from([(top.clone(), 590)]));
        write_hints(&recent, format!("{short} 8\ninvalid 25\n{top} 9\n{short} 43\n")).unwrap();
        let first = format!("{:032x}", 3);
        write_hints(&entry, format!("{short} 9\n{first} 12\n")).unwrap();
        let warm = catalog_scores(&path, None);
        let (full, _) = read_with_previous(&path, None);
        std::fs::remove_file(recent).unwrap();
        std::fs::remove_file(entry).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(warm, Scores::from([(top, 590), (short, 43), (first, 12)]));
        assert_eq!(full.selected(), warm);
        assert_eq!(full.recent.len(), 1);
    }

    #[test]
    fn mesh_siblings_use_only_checked_slow_families_and_latest_distinct_pixels() {
        let scores = ["a-seed", "orphan"].into_iter().map(|key| (key.to_owned(), 14000))
            .chain(std::iter::once(("b-seed".to_owned(), 499))).collect();
        let specs = [
            ("a-seed", "mesh-a", "seed-pixel"), ("b-seed", "mesh-b", "seed-pixel"),
            ("a-old", "mesh-a", "new-pixel"), ("a-different", "mesh-a", "other-pixel"),
            ("a-new", "mesh-a", "new-pixel"), ("a-same", "mesh-a", "seed-pixel"),
            ("b-neighbor", "mesh-b", "other-pixel"), ("orphan-neighbor", "mesh-c", "other-pixel"),
        ];
        let hints = mesh_siblings(&scores, specs.into_iter().map(|(key, mesh, pixel)| MeshRecipe {
            key: key.to_owned(), mesh, pixel: Some(pixel),
        }));
        assert_eq!(hints.keys, ["a-new", "a-different", "a-same", "a-old"]);
        assert_eq!(hints.families, 1);
    }

    #[test]
    fn mesh_siblings_are_bounded_by_family_cost_and_per_family_limit() {
        let meshes = ["slowest", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth"];
        let scores = meshes.iter().enumerate().map(|(i, mesh)| (mesh.to_string(), 16000 - i as u64)).collect();
        let recipes = meshes.into_iter().flat_map(|mesh| {
            std::iter::once(MeshRecipe { key: mesh.to_owned(), mesh, pixel: None }).chain(
                ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M"].into_iter().map(move |pixel| MeshRecipe {
                    key: format!("{mesh}-{pixel}"), mesh, pixel: Some(pixel),
                })
            )
        });
        let hints = mesh_siblings(&scores, recipes);
        assert_eq!(hints.families, 8);
        assert_eq!(hints.keys.len(), 64);
        assert_eq!(&hints.keys[..2], ["slowest-M", "second-M"]);
        assert_eq!(&hints.keys[8..10], ["slowest-L", "second-L"]);
        assert_eq!(hints.keys.iter().filter(|key| key.starts_with("slowest-")).count(), 8);
        assert!(!hints.keys.iter().any(|key| key.starts_with("ninth-")));

        let one_family = std::iter::once(MeshRecipe { key: "slowest".to_owned(), mesh: "slowest", pixel: None })
            .chain((0..40).map(|n| MeshRecipe { key: format!("state-{n}"), mesh: "slowest", pixel: Some("shared-pixel") }));
        let hints = mesh_siblings(&scores, one_family);
        assert_eq!(hints.families, 1);
        assert_eq!(hints.keys.len(), 12);
        assert_eq!(hints.keys[0], "state-39");
    }
}
