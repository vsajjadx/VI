//! What the build's seed list may do to a player's cache: nothing but add to what is known in memory.

use super::super::blobs::{WindowsIdentity, name_with_hdr, scope_dir, use_pipeline_cache};
use super::*;

const SHIPPED_DRAWN: &str = include_str!("../../../../suspect-game/src/seed_pipelines/drawn-b99f876b74d4a77f.txt");
const SHIPPED_QUADS: &str = include_str!("../../../../suspect-game/src/seed_pipelines/quad-b99f876b74d4a77f.txt");

/// The folder with every file in it, to the last byte.
fn contents(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut all = std::collections::BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                all.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    all
}

/// A player who has a cache keeps it whatever list a build ships: the compiled pipelines go by the same folder and the
/// same names, no file is written again, their own keys count as before, a later save adds only what they drew, and
/// their start stays the one they had.
#[test]
fn a_player_with_a_cache_keeps_it_whatever_list_the_build_ships() {
    if crate::overlay::ingame::tests::run_in_child_of(
        "pipeline::created::seed_tests",
        "a_player_with_a_cache_keeps_it_whatever_list_the_build_ships",
    ) {
        return;
    }
    // In one step, the default, there is no first start for anyone. This is the other case.
    // SAFETY: this process runs this test alone.
    unsafe { std::env::set_var("SUSPECT_FIRST_START", "steps") };
    let dir = std::env::temp_dir().join(format!("suspect-players-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    use_pipeline_cache(dir.clone());

    // As an earlier version left it: its list, the keys of what was drawn, and compiled pipelines.
    let own_drawn = ["0123456789abcdef0123456789abcdef", "fedcba9876543210fedcba9876543210"];
    let (noted, mut disk) = (Mutex::new(Some(Noted::default())), None);
    {
        let mut noted = noted.lock().unwrap();
        let noted = noted.as_mut().unwrap();
        noted.note("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &Record::new(false), &[]);
        noted.fresh_drawn = own_drawn.map(str::to_owned).to_vec();
        noted.fresh_quads = vec![own_drawn[0].to_owned()];
    }
    save_to(&dir, &mut disk, &noted, append_shaders).unwrap().unwrap();
    let identity = WindowsIdentity { adapter: [7; 32], driver: 0x0020_0000_1234, pix: false };
    let named = || {
        let name = name_with_hdr("graphics", b"root", &[b"vertex", b"pixel"], "state", false);
        (scope_dir(&dir, identity), name)
    };
    let (scope, name) = named();
    std::fs::create_dir_all(&scope).unwrap();
    std::fs::write(scope.join(&name), b"a compiled pipeline").unwrap();
    let before = contents(&dir);

    seed_pipelines(SHIPPED_DRAWN, SHIPPED_QUADS);

    assert_eq!(named(), (scope, name), "the compiled pipelines are looked for where they are");
    let (drawn, quads) = (drawn(), quads());
    assert!(own_drawn.iter().all(|key| drawn.contains(*key)) && quads.contains(own_drawn[0]));
    assert!(SHIPPED_DRAWN.lines().all(|key| drawn.contains(key)) && SHIPPED_QUADS.lines().all(|key| quads.contains(key)));
    assert!(
        super::super::first_start::begin(|| true).is_none(),
        "a player with a list is in no first start: the title is held for all of them, as before"
    );
    assert_eq!(contents(&dir), before, "nothing was written");

    // They play, and draw with one pipeline more.
    let new = "11111111111111111111111111111111";
    noted.lock().unwrap().as_mut().unwrap().fresh_drawn.push(new.to_owned());
    save_to(&dir, &mut None, &noted, append_shaders).unwrap().unwrap();
    let after = contents(&dir);
    assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    for (path, old) in &before {
        let grown = path.ends_with(DRAWN_FILE);
        let expected = if grown { [old.as_slice(), format!("{new}\n").as_bytes()].concat() } else { old.clone() };
        assert_eq!(after[path], expected, "{}: the shipped keys are never written into a player's cache", path.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The caches of translated shaders and of pipelines are thrown away when the translator changes, which is told by the
/// text of its sources. The list is not one of them.
#[test]
fn the_seed_list_is_outside_the_sources_that_name_the_caches() {
    let digest = include_str!("../../../../suspect-shader/build.rs");
    assert!(digest.contains("const SOURCES") && digest.contains("const DATA_SOURCES"), "the sources are listed there");
    assert!(!digest.contains("seed_pipelines") && !digest.contains("suspect-game"));
}

/// For making the shipped lists: writes this engine's own keys of the graphics creations in the list
/// `SUSPECT_TEST_LIST` into `SUSPECT_TEST_KEYS`, a line each with the key of its quad mask variant behind it. The formats
/// the card refuses are part of some keys (`resource::target_format`), so it needs the card.
#[test]
#[ignore = "needs a list of creations recorded by a run, in SUSPECT_TEST_LIST"]
fn the_keys_of_a_recorded_list() {
    assert!(crate::host::host().is_some(), "no D3D12 device: the keys would be those of a card that refuses no format");
    let bytes = std::fs::read(std::env::var("SUSPECT_TEST_LIST").unwrap()).unwrap();
    let mut keys = std::collections::BTreeSet::new();
    let (mut records, mut graphics) = (0, 0);
    let whole = visit_listed(&bytes, |listed| {
        records += 1;
        if listed.state.is_some() {
            graphics += 1;
            keys.insert(listed.key());
        }
    });
    println!("{records} creations, {graphics} of graphics, {} keys, {} bytes not read", keys.len(), bytes.len() as u64 - whole);
    let lines: String = keys.iter().map(|key| format!("{key} {}\n", super::super::make::quad_key(key))).collect();
    std::fs::write(std::env::var("SUSPECT_TEST_KEYS").unwrap(), lines).unwrap();
}
