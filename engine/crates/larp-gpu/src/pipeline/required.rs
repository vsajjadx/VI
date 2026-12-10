//! A bounded list learned from actual waits and late gameplay PSO completions.
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const LIMIT: usize = 64;
const MESH_SEED_COST_MS: u64 = 500;
const MESH_FAMILIES: usize = 8;
const SIBLINGS_PER_FAMILY: usize = 12;
const MESH_SIBLINGS: usize = 64;

pub(super) type Scores = BTreeMap<String, u64>;

struct Learned {
    path: PathBuf,
    scores: Scores,
}

static LEARNED: Mutex<Option<Learned>> = Mutex::new(None);
static PREFETCH: OnceLock<HashSet<String>> = OnceLock::new();
static MESH_PREFETCH: OnceLock<HashSet<String>> = OnceLock::new();
static SAVE: Mutex<()> = Mutex::new(());
static DIRTY: AtomicBool = AtomicBool::new(false);

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read(path: &Path) -> Scores {
    std::fs::symlink_metadata(path).ok()
        .filter(|m| m.is_file() && m.len() <= (LIMIT * 64) as u64)
        .and_then(|_| std::fs::read_to_string(path).ok())
        .map_or_else(BTreeMap::new, |text| {
            text.lines().take(LIMIT).filter_map(|line| {
                let (key, ms) = line.split_once(' ')?;
                let ms = ms.parse::<u64>().ok()?;
                (valid_key(key) && ms >= 8).then(|| (key.to_ascii_lowercase(), ms))
            }).collect()
        })
}

fn read_with_previous(path: &Path, previous: Option<&Path>) -> (Scores, bool) {
    let mut scores = read(path);
    let mut changed = false;
    if let Some(previous) = previous {
        for (key, ms) in read(previous) {
            changed |= update(&mut scores, &key, ms) != Update::Unchanged;
        }
    }
    (scores, changed)
}

/// Read which exact recipes and costs to match against the validated catalog.
pub(super) fn catalog_scores(path: &Path, previous: Option<&Path>) -> Scores {
    read_with_previous(path, previous).0
}

/// Start learning and select the prior exact-key hints for this startup.
pub(super) fn begin(path: PathBuf, previous: Option<&Path>) -> Scores {
    let (scores, migrated) = read_with_previous(&path, previous);
    let _ = PREFETCH.set(scores.keys().cloned().collect());
    *LEARNED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Learned { path, scores: scores.clone() });
    if migrated {
        DIRTY.store(true, Ordering::Release);
    }
    scores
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
    let update = update(&mut learned.scores, key, ms);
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

fn update(scores: &mut Scores, key: &str, ms: u64) -> Update {
    if let Some(recorded) = scores.get_mut(key) {
        if *recorded < ms {
            *recorded = ms;
            return Update::Raised;
        }
        return Update::Unchanged;
    }
    if scores.len() >= LIMIT {
        let Some((weakest, &cost)) = scores.iter().min_by_key(|(_, cost)| **cost) else { return Update::Unchanged };
        if ms <= cost {
            return Update::Unchanged;
        }
        let weakest = weakest.clone();
        scores.remove(&weakest);
    }
    scores.insert(key.to_owned(), ms);
    Update::Added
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learning_keeps_only_exact_slow_keys_and_displaces_the_cheapest() {
        begin(PathBuf::from("unused-required-psos"), None);
        assert!(!note("not-a-pipeline-key", 100));
        assert!(!note("ffffffffffffffffffffffffffffffff", 7));
        for index in 0..64 {
            assert!(note(&format!("{index:032x}"), 8 + index));
        }
        assert!(!note("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", 8));
        assert!(note("dddddddddddddddddddddddddddddddd", 500));
        let learned = LEARNED.lock().unwrap();
        let scores = &learned.as_ref().unwrap().scores;
        assert_eq!(scores.len(), 64);
        assert!(!scores.contains_key("00000000000000000000000000000000"));
        assert_eq!(scores.get("dddddddddddddddddddddddddddddddd"), Some(&500));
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
