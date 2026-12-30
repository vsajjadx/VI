//! Makes `table.rs` and the files of codes again from the option tables, the presets and the picture modes. From `engine`:
//!
//! ```text
//! cargo test --locked -p suspect-settings-core --lib share::tool::write_the_table -- --ignored --exact
//! ```
//!
//! To be decided by hand in `table.rs`, before the command:
//! - A new option goes in a code: `row(0, "section", "key", Look, Any, "", &[]),` in `ROWS`, where it should be. The first
//!   rows are the options most people change, and the first words of a row the ones most people choose: they cost least.
//! - An option goes in no code: its key in `NOT_SHARED`, with the reason. A row that is there too is dropped.
//! - Before the programs of a release are built: `FROZEN` = true, after the last run. From then on ids, words and starting
//!   points are only added, and `tests/share_table_v1.txt` is not written again. `scripts/check-share-table.ps1` stops the
//!   packaging of a release, a beta too, while it is false.

use std::fmt::Write as _;
use std::path::PathBuf;

use super::table::{FROZEN, GONE};
use super::*;
use crate::presets::{GOVERNING, PICTURE_MODES, Preset, apply_picture_mode, apply_preset, governed};
use crate::registry::{BlockKind, Choice, Kind, RAW_BLOCK_REGISTRY, REGISTRY};
use crate::toml::parse_tolerant_bool;

const COMMAND: &str = "cargo test --locked -p suspect-settings-core --lib share::tool::write_the_table -- --ignored --exact";
pub(super) const TABLE: &str = "src/share/table.rs";
pub(super) const RELEASED: &str = "tests/share_table_v1.txt";
pub(super) const CODES: &str = "tests/share_codes_v1.txt";

/// An option of the live tables: where it is, its default and its words. No words: any number, or a text.
type Live = (&'static str, &'static str, &'static str, Vec<&'static str>);

/// What `table.rs` has to say.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Made {
    pub rows: Vec<Row>,
    pub gone: Vec<u32>,
    pub starts: Vec<Start>,
    pub clears: Vec<Clear>,
    pub not_shared: Vec<(&'static str, Vec<&'static str>)>,
}

fn keep<T>(list: Vec<T>) -> &'static [T] {
    Vec::leak(list)
}

fn text(text: String) -> &'static str {
    String::leak(text)
}

fn texts(choices: &'static [Choice]) -> Vec<&'static str> {
    choices.iter().map(|choice| choice.text).collect()
}

fn words_of(kind: Kind) -> Vec<&'static str> {
    match kind {
        Kind::Bool => vec!["off", "on"],
        Kind::Enum(choices) => texts(choices),
        Kind::FloatStep { values } => values.iter().map(|value| text(value.to_string())).collect(),
        Kind::IntRange { .. } | Kind::Text => Vec::new(),
    }
}

pub(super) fn live() -> Vec<Live> {
    let switch = |kind: Kind, default: &'static str| match (kind, parse_tolerant_bool(default)) {
        (Kind::Bool, Some(on)) => if on { "on" } else { "off" },
        _ => default,
    };
    let registry = REGISTRY.iter().map(|def| (def.section, def.key, switch(def.kind, def.default), words_of(def.kind)));
    let own = own::OWN.iter().map(|def| (own::SECTION, def.key, switch(def.kind, def.default), words_of(def.kind)));
    let raw = RAW_BLOCK_REGISTRY.iter().map(|raw| {
        let mut words = if raw.kind == BlockKind::Bool { vec!["off", "on"] } else { texts(raw.choices) };
        words.push("default");
        (RAW, raw.key, "default", words)
    });
    // A word that no window offers goes in no code either.
    let offered = |(section, key, default, mut words): Live| {
        words.retain(|word| crate::offered::word(section, key, word));
        (section, key, default, words)
    };
    registry.chain(own).chain(raw).map(offered).collect()
}

fn name(section: &str, key: &str) -> String {
    format!("{section}.{key}")
}

/// What `table.rs` says.
fn now() -> Made {
    Made {
        rows: ROWS.to_vec(),
        gone: GONE.to_vec(),
        starts: STARTS.to_vec(),
        clears: CLEARS.to_vec(),
        not_shared: NOT_SHARED.iter().map(|(why, names)| (*why, names.to_vec())).collect(),
    }
}

/// The table `now` for the options of `live`, or what has to be decided first. `frozen`: it only grows.
fn made(now: &Made, live: &[Live], frozen: bool) -> Result<Made, Vec<String>> {
    let mut wrong = Vec::new();
    let not_shared: Vec<(&str, Vec<&str>)> = now
        .not_shared
        .iter()
        .map(|(why, names)| (*why, names.iter().copied().filter(|of| live.iter().any(|(s, k, ..)| name(s, k) == **of)).collect()))
        .filter(|(_, names): &(_, Vec<_>)| !names.is_empty())
        .collect();
    let out = |of: &str| not_shared.iter().any(|(_, names)| names.contains(&of));
    let of_live = |row: &Row| live.iter().find(|(section, key, ..)| row.is(section, key));

    let mut rows = Vec::new();
    let mut gone = now.gone.clone();
    let last = now.rows.iter().map(|row| row.id).chain(now.gone.iter().copied()).max().unwrap_or(0);
    for row in &now.rows {
        // The title's own table is another crate's: the F10 menu's tests compare those rows.
        let here = row.section == GAME || of_live(row).is_some();
        if !here || out(&row.name()) {
            gone.extend((row.id != 0).then_some(row.id));
            continue;
        }
        let mut row = *row;
        if let Some((.., default, words)) = of_live(&row) {
            if words.is_empty() {
                wrong.push(format!("{} has no list of words: it cannot go in a code", row.name()));
                continue;
            }
            let released = frozen && row.id != 0;
            row.words = words_after(&row, default, words, released);
            if !released {
                row.base = default;
            }
        }
        rows.push(row);
    }
    if frozen {
        let added = rows.iter_mut().filter(|row| row.id == 0);
        added.enumerate().for_each(|(i, row)| row.id = last + 1 + i as u32);
        rows.sort_by_key(|row| row.id);
    } else {
        gone.clear();
        (1..).zip(&mut rows).for_each(|(id, row)| row.id = id);
    }
    gone.sort_unstable();

    for (section, key, ..) in live {
        let name = name(section, key);
        if !out(&name) && !rows.iter().any(|row| row.is(section, key)) {
            wrong.push(format!("{name} is in neither ROWS nor NOT_SHARED: decide whether a code carries it"));
        }
    }
    let rows = keep(rows);
    let starts = starts(rows, frozen.then_some(&now.starts));
    let clears = clears(rows);
    for (id, _, fields) in &clears {
        // An entry read after the one that clears it has the last word, so it needs a later id.
        wrong.extend(fields.iter().filter(|field| *field < id).map(|field| format!("row {field} has to come after row {id}, which sets it")));
    }
    if starts.len() > 32 {
        wrong.push("more starting points than five bits can say".to_owned());
    }
    if frozen && clears != now.clears {
        wrong.push("what an option sets for others changed after the release: the format needs a new digit".to_owned());
    }
    if wrong.is_empty() { Ok(Made { rows: rows.to_vec(), gone, starts, clears, not_shared }) } else { Err(wrong) }
}

/// The row's words in its order, then those the option has besides, then its default.
fn words_after(row: &Row, default: &str, live: &[&'static str], released: bool) -> &'static [&'static str] {
    let new = live.iter().copied().filter(|word| !row.words.contains(word));
    if released {
        return keep(row.words.iter().copied().chain(new).collect());
    }
    let here = row.words.iter().copied().filter(|word| live.contains(word));
    let (base, mut words): (Vec<_>, Vec<_>) = here.chain(new).partition(|word| *word == default);
    words.extend(base);
    keep(words)
}

/// The empty file, the built-in presets and the picture modes, as they change the options of `rows`. A released code names
/// one by its number: one that is not as in `released` any more gets a new number.
fn starts(rows: &'static [Row], released: Option<&Vec<Start>>) -> Vec<Start> {
    let mut docs = vec![("defaults", UnifiedDoc::new())];
    for (name, preset) in BUILTIN_PRESETS.iter().flat_map(Preset::named_sizes) {
        let mut doc = UnifiedDoc::new();
        apply_preset(&mut doc, preset);
        docs.push((text(name), doc));
    }
    for mode in PICTURE_MODES {
        let mut doc = UnifiedDoc::new();
        assert!(apply_picture_mode(&mut doc, mode.key), "{}", mode.key);
        docs.push((mode.key, doc));
    }
    let now = docs.into_iter().map(|(name, doc)| {
        let of = |row: &Row| {
            let word = word_in(&doc, row).unwrap_or_else(|| panic!("{name} sets {} to a word it does not have", row.name()));
            (word != row.base).then_some((row.id, word))
        };
        (name, keep(rows.iter().filter_map(of).collect()))
    });
    let Some(mut all) = released.cloned() else { return now.collect() };
    for start in now {
        if all.iter().rfind(|(name, _)| *name == start.0) != Some(&start) {
            all.push(start);
        }
    }
    all
}

fn clears(rows: &'static [Row]) -> Vec<Clear> {
    let mut all: Vec<Clear> = Vec::new();
    for key in GOVERNING {
        let Some(row) = rows.iter().find(|row| row.is(own::SECTION, key)) else { continue };
        let mut sets: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
        for (number, word) in (0..).zip(row.words) {
            let id = |&(section, key): &(&str, &str)| rows.iter().find(|row| row.is(section, key)).map(|row| row.id);
            let fields: Vec<u32> = governed(key, word).iter().filter_map(id).collect();
            match sets.iter_mut().find(|(_, of)| *of == fields) {
                Some((words, _)) => words.push(number),
                None if !fields.is_empty() => sets.push((vec![number], fields)),
                None => {}
            }
        }
        all.extend(sets.into_iter().map(|(words, fields)| (row.id, keep(words), keep(fields))));
    }
    all
}

fn list<T: std::fmt::Debug>(items: &[T]) -> String {
    items.iter().map(|item| format!("{item:?}")).collect::<Vec<_>>().join(", ")
}

/// A field of the files of lines, which has something in it.
fn or_none(text: String) -> String {
    if text.is_empty() { "-".to_owned() } else { text }
}

/// `table.rs`.
pub(super) fn source(made: &Made) -> String {
    let mut out = format!(
        "//! What a code can carry: the numbers of the options, of their words and of the starting points. Written by\n\
         //!\n//! ```text\n//! {COMMAND}\n//! ```\n//!\n\
         //! from the option tables; only what `tool.rs` says is decided by hand here.\n\n\
         use super::{{Clear, Needs::*, Part::*, Row, Start, row}};\n\n\
         /// Codes made with this table are out there: from here on it only grows.\n\
         #[cfg(test)]\npub const FROZEN: bool = {FROZEN};\n\
         /// Ids of options that went, never given to another.\n\
         #[cfg(test)]\npub const GONE: &[u32] = &{:?};\n\n#[rustfmt::skip]\npub const ROWS: &[Row] = &[\n",
        made.gone
    );
    for row in &made.rows {
        let Row { id, section, key, part, needs, base, words } = row;
        let _ = writeln!(out, "    row({id}, {section:?}, {key:?}, {part:?}, {needs:?}, {base:?}, &[{}]),", list(words));
    }
    out += "];\n\n#[rustfmt::skip]\npub const STARTS: &[Start] = &[\n";
    for (number, (name, words)) in made.starts.iter().enumerate() {
        let _ = writeln!(out, "    // {number}\n    ({name:?}, &[{}]),", list(words));
    }
    out += "];\n\npub const CLEARS: &[Clear] = &[\n";
    let of = |id: u32| made.rows.iter().find(|row| row.id == id).expect("a row");
    for (id, words, fields) in &made.clears {
        let said: Vec<&str> = words.iter().map(|&number| of(*id).words[number as usize]).collect();
        let keys: Vec<&str> = fields.iter().map(|&field| of(field).key).collect();
        let _ = writeln!(out, "    // {} = {}: {}", of(*id).name(), said.join(" or "), keys.join(", "));
        let _ = writeln!(out, "    ({id}, &{words:?}, &{fields:?}),");
    }
    out += "];\n\n/// The options no code carries, by the reason. Every option is in `ROWS` or here.\n#[rustfmt::skip]\n\
            pub const NOT_SHARED: &[(&str, &[&str])] = &[\n";
    for (why, names) in &made.not_shared {
        let _ = writeln!(out, "    ({why:?}, &[");
        names.chunks(5).for_each(|some| {
            let _ = writeln!(out, "        {},", list(some));
        });
        out += "    ]),\n";
    }
    out + "];\n"
}

/// What a code made with this table means, for the versions to come: one line for each row, start and clear.
pub(super) fn released(made: &Made) -> String {
    let mut out = "# The numbers in the codes that begin with VS1. Once released, these lines stay true: ids, words and starting points\n\
                   # are only added. Written with src/share/table.rs, whose first lines have the command.\n"
        .to_owned();
    for row in &made.rows {
        let _ = writeln!(out, "row | {} | {} | {:?} | {} | {}", row.id, row.name(), row.part, row.base, row.words.join(", "));
    }
    for (number, (name, words)) in made.starts.iter().enumerate() {
        let words: Vec<String> = words.iter().map(|(id, word)| format!("{id}={word}")).collect();
        let _ = writeln!(out, "start | {number} | {name} | {}", or_none(words.join(", ")));
    }
    for (id, words, fields) in &made.clears {
        let _ = writeln!(out, "clear | {id} | {} | {}", list(words), list(fields));
    }
    out
}

/// Ten changes a player may make, the first four of them the example of the format's description.
const TEN: [(&str, &str); 10] = [
    ("graphics.upscaler_mode", "balanced"),
    ("graphics.fg_multiplier", "2x"),
    ("suspect.ray_tracing", "lite"),
    ("graphics.motion_blur", "off"),
    ("graphics.texture_detail", "1 level down"),
    ("graphics.vignette", "off"),
    ("graphics.depth_of_field", "off"),
    ("suspect.crowd_density", "75%"),
    ("suspect.traffic_density", "75%"),
    ("graphics.sharpening", "0.3"),
];

/// Codes with what they say: every starting point, some changes, and what other versions and mistakes may bring.
/// Fields: the code; the starting point, or "newer" or "wrong"; the words that are not as there ("?": keep yours); and
/// how many entries this version does not know.
pub(super) fn codes(made: &Made) -> String {
    let table = Table { rows: keep(made.rows.clone()), starts: keep(made.starts.clone()), clears: keep(made.clears.clone()) };
    let mut out = "# Codes and what they say. Written with src/share/table.rs, whose first lines have the command.\n".to_owned();
    let id = |of: &str| table.rows.iter().find(|row| row.name() == of).map(|row| row.id);
    let mut line = |code: &str, what: &str, changes: &[(&str, &str)], unknown: usize| {
        let here = changes.iter().filter(|(of, _)| id(of).is_some());
        let changes: Vec<String> = here.map(|(of, word)| format!("{of}={word}")).collect();
        let _ = writeln!(out, "{code} | {what} | {} | {unknown}", or_none(changes.join(", ")));
    };
    let of = |start: usize, changes: &[(&str, &str)]| {
        let mut words = start_words(&table, &table.starts[start]);
        for (of, word) in changes {
            let Some(at) = table.rows.iter().position(|row| row.name() == *of) else { continue };
            words[at] = table.rows[at].words.iter().find(|here| *here == word).copied();
        }
        encode(&table, &words)
    };

    let names: Vec<String> = table.rows.iter().map(Row::name).collect();
    for (number, start) in table.starts.iter().enumerate() {
        // One that is not the last of its name is a released preset that changed since: the preset, with what it had then.
        let last = table.starts.iter().rfind(|(name, _)| *name == start.0).unwrap_or(start);
        let then = names.iter().zip(start_words(&table, start)).zip(start_words(&table, last));
        let changes: Vec<(&str, &str)> = then.filter(|((_, then), now)| then != now).filter_map(|((name, then), _)| Some((name.as_str(), then?))).collect();
        line(&of(number, &[]), start.0, &changes, 0);
    }
    let preset = |name: &str| table.starts.iter().rposition(|(of, _)| *of == name).unwrap_or_default();
    let mut lite = vec![("suspect.ray_tracing", "lite")];
    let governed: Vec<String> = governed("ray_tracing", "lite").iter().map(|(section, key)| name(section, key)).collect();
    lite.extend(governed.iter().map(|of| (of.as_str(), "default")));
    line(&of(preset("ps5_pro"), &lite), "ps5_pro", &lite, 0);
    let by_hand: Vec<_> = lite.iter().map(|&(of, word)| (of, if of == "raw_block.bvh_quality" { "ultra" } else { word })).collect();
    line(&of(preset("ps5_pro"), &by_hand), "ps5_pro", &by_hand, 0);
    line(&of(0, &TEN[..4]), "defaults", &TEN[..4], 0);
    line(&of(0, &TEN), "defaults", &TEN, 0);
    let monitor = [("suspect.monitor", "compact")];
    line(&of(0, &monitor), "defaults", &monitor, 0);
    let by_hand = [("graphics.game.hud_scale", "?")];
    line(&of(0, &by_hand), "defaults", &by_hand, 0);

    let mode = [("graphics.upscaler_mode", "balanced")];
    if let Some(id) = id(mode[0].0) {
        let number = table.rows.iter().find(|row| row.id == id).and_then(|row| row.words.iter().position(|word| *word == mode[0].1));
        let number = number.expect("the word") as u32;
        line(&seal(FORMAT, &pack(0, [(id, number), (300, 1)].into_iter())), "defaults", &mode, 1);
        line(&seal(FORMAT, &pack(0, [(id, 40)].into_iter())), "defaults", &[(mode[0].0, "?")], 1);
    }
    line(&seal(FORMAT, &pack(0, [(0, NO_LOOK), (300, 1)].into_iter())), "no look", &[], 1);
    line(&seal(FORMAT, &pack(0, [(0, 2)].into_iter())), "newer", &[], 0);
    line(&seal(FORMAT, &pack(30, std::iter::empty())), "newer", &[], 0);
    line(&seal(FORMAT + 1, &pack(0, std::iter::empty())), "newer", &[], 0);
    line(&seal(FORMAT, &[false; 10]), "wrong", &[], 0);
    // A number with 17 zeros before it.
    let long: Vec<bool> = std::iter::repeat_n(false, 5 + 17).chain([true; 33]).collect();
    line(&seal(FORMAT, &long), "wrong", &[], 0);
    out
}

pub(super) fn file(of: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(of)
}

/// Without the carriage returns a checkout may have.
pub(super) fn on_disk(of: &str) -> String {
    std::fs::read_to_string(file(of)).unwrap_or_default().replace("\r\n", "\n")
}

#[test]
#[ignore = "writes the table of the share codes again"]
fn write_the_table() {
    let made = made(&now(), &live(), FROZEN).unwrap_or_else(|wrong| panic!("to be decided first, in {TABLE}:\n  {}", wrong.join("\n  ")));
    let mut files = vec![(TABLE, source(&made)), (CODES, codes(&made))];
    if !FROZEN {
        files.push((RELEASED, released(&made)));
    }
    for (of, text) in files {
        let same = on_disk(of) == text;
        if !same {
            std::fs::write(file(of), text).unwrap_or_else(|e| panic!("{of}: {e}"));
        }
        println!("{of}: {}", if same { "as it was" } else { "written" });
    }
}

/// An option, a word, a default, a preset or a picture mode that changed is not in the table until somebody looks at it.
#[test]
fn the_table_is_that_of_the_options() {
    let now = now();
    let made = made(&now, &live(), FROZEN).unwrap_or_else(|wrong| panic!("to be decided in {TABLE}:\n  {}\nthen: {COMMAND}", wrong.join("\n  ")));
    let differs = |of: &str, same: bool| assert!(same, "{of} is not that of the option tables any more. Look at the change, then: {COMMAND}");
    for (row, new) in now.rows.iter().zip(&made.rows) {
        assert_eq!(row, new, "the option tables changed. Look at it, then: {COMMAND}");
    }
    differs(TABLE, now == made);
    differs(TABLE, on_disk(TABLE) == source(&made));
    differs(CODES, on_disk(CODES) == codes(&made));
    differs(RELEASED, FROZEN || on_disk(RELEASED) == released(&made));
}

/// What the released list says still holds: its codes are read as they were made.
#[test]
fn a_released_code_keeps_its_meaning() {
    let said = on_disk(RELEASED);
    let grown = |now: &str, before: &str| now == before || now.starts_with(&format!("{before}, "));
    let (mut rows, mut starts, mut clears) = (0, 0, Vec::new());
    for line in said.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(" | ").collect();
        match fields[..] {
            ["row", id, name, part, base, words] => {
                rows += 1;
                let id: u32 = id.parse().unwrap();
                let Some(row) = ROWS.iter().find(|row| row.id == id) else {
                    assert!(GONE.contains(&id), "{line}: the id is used by nothing and not in GONE");
                    continue;
                };
                assert_eq!((row.name().as_str(), format!("{:?}", row.part).as_str(), row.base), (name, part, base), "{line}");
                assert!(grown(&row.words.join(", "), words), "{line}: now {}", row.words.join(", "));
            }
            ["start", number, name, words] => {
                starts += 1;
                let now = STARTS[number.parse::<usize>().unwrap()];
                let of: Vec<String> = now.1.iter().map(|(id, word)| format!("{id}={word}")).collect();
                assert_eq!((now.0, or_none(of.join(", ")).as_str()), (name, words), "{line}");
            }
            ["clear", ..] => clears.push(line.to_owned()),
            _ => panic!("{line}"),
        }
    }
    assert!(rows > 100 && starts > 10, "{rows} rows, {starts} starts");
    let now: Vec<String> = CLEARS.iter().map(|(id, words, fields)| format!("clear | {id} | {} | {}", list(words), list(fields))).collect();
    assert_eq!(now, clears);
}

#[test]
fn the_table_is_made_again_when_the_options_change() {
    let (now, live) = (now(), live());
    let id = |made: &Made, name: &str| made.rows.iter().find(|row| row.name() == name).map(|row| row.id);
    let open = made(&now, &live, false).unwrap();
    // Only a released table keeps the starts that changed since, before those of today.
    for start in &open.starts {
        assert_eq!(now.starts.iter().rfind(|(name, _)| *name == start.0), Some(start));
    }
    assert_eq!(Made { starts: now.starts.clone(), ..open }, now);
    // After the release nothing it says may change by making it again.
    let same = made(&now, &live, true).unwrap();
    assert_eq!((&same.rows, &same.starts), (&now.rows, &now.starts));

    // An option goes, another gets a word, and a third comes: one of today's, which the table did not have.
    let mut now = now;
    let whole = now.rows.len();
    now.rows.retain(|row| row.key != "heatwave");
    let mut changed: Vec<Live> = live.iter().filter(|(_, key, ..)| *key != "vignette" && *key != "movies").cloned().collect();
    let of = |live: &mut Vec<Live>, key: &str, word| live.iter_mut().filter(|(_, here, ..)| *here == key).for_each(|(.., words)| words.insert(0, word));
    of(&mut changed, "upscaler", "new-one");
    assert_eq!(made(&now, &changed, false).unwrap_err().len(), 1, "nobody said what to do with the new one");
    let mut decided = now.clone();
    decided.rows.insert(0, row(0, "graphics", "heatwave", Part::Look, Needs::Any, "", &[]));

    let before = made(&decided, &changed, false).unwrap();
    assert_eq!((before.rows.len(), &before.gone[..]), (whole - 1, &[][..]));
    assert_eq!(before.rows.iter().map(|row| row.id).collect::<Vec<_>>(), (1..whole as u32).collect::<Vec<_>>());
    assert_eq!((before.rows[0].key, before.rows[0].words, before.rows[0].base), ("heatwave", &["off", "on"][..], "on"));
    assert_eq!(id(&before, "graphics.vignette"), None);
    let words = |made: &Made| made.rows.iter().find(|row| row.key == "upscaler").unwrap().words;
    assert_eq!(words(&before)[words(&before).len() - 2..], ["new-one", "dlss"], "the default last");
    assert!(!before.not_shared.iter().any(|(_, names)| names.contains(&"graphics.movies")));

    let after = made(&decided, &changed, true).unwrap();
    let last = now.rows.iter().map(|row| row.id).max().unwrap();
    assert_eq!((id(&after, "graphics.heatwave"), &after.gone[..]), (Some(last + 1), &[id(&now, "graphics.vignette").unwrap()][..]));
    assert!(words(&after).starts_with(words(&now)) && words(&after).ends_with(&["new-one"]));
    for row in &now.rows {
        assert_eq!(id(&after, &row.name()), Some(row.id).filter(|_| row.key != "vignette"), "{}", row.name());
    }
    assert_eq!(after.starts[..now.starts.len()], now.starts[..]);

    // Taken out by hand: its key with the reason, and the command.
    let mut out = decided.clone();
    out.not_shared[0].1.push("graphics.vignette");
    assert_eq!(id(&made(&out, &live, false).unwrap(), "graphics.vignette"), None);
}