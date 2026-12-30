//! The graphics options as one short code, for another player or for a game that is running: `VS`, a format digit, the
//! content in Crockford's base32 and two characters that check it. The launcher and the F10 menu make and read the same.
//!
//! A code holds only numbers: which options, and which of the words that [`table`](mod@table) lists for each. Nothing of
//! the sender's PC can be in one, and a made-up one can only choose among words the menus offer.
//!
//! The content, in bits: the starting point (5), then two numbers for each option that is not as there: how many ids were
//! skipped (Exp-Golomb of order 1) and the place of its word in the row (order 0). An option without an entry is as in the
//! starting point, so a code says every option of the picture, not only the changed ones.

use crate::own;
use crate::pipeline::{FeatureStatus, GpuVendor, PipelineIntent, SystemCaps, resolve_pipeline};
use crate::presets::{BUILTIN_PRESETS, default_word, detect_active_preset, picture_mode_in, validated};
use crate::toml::{UnifiedDoc, UnifiedValue, migrate_in_place};

mod table;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tool;

pub use table::{NOT_SHARED, ROWS};
use table::{CLEARS, STARTS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The picture. Whole in every code.
    Look,
    /// The title's HUD: whole in a code whose sender changed any of it, else left alone.
    Hud,
    /// The F9 monitor and the shader notice, as `Hud`.
    Monitor,
}

/// The card an option needs. On another it stays as the player has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Any,
    Rtx,
    /// Ray tracing: not a GeForce GTX.
    Rays,
}

/// An option a code can carry. `id` and the places of `words` are the format: after a release they only grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u32,
    pub section: &'static str,
    pub key: &'static str,
    pub part: Part,
    pub needs: Needs,
    /// The word of an option that nobody set.
    pub base: &'static str,
    pub words: &'static [&'static str],
}

impl Row {
    pub fn is(&self, section: &str, key: &str) -> bool {
        self.section == section && self.key == key
    }

    /// `section.key`, as the launcher names its options.
    pub fn name(&self) -> String {
        format!("{}.{}", self.section, self.key)
    }
}

const fn row(
    id: u32,
    section: &'static str,
    key: &'static str,
    part: Part,
    needs: Needs,
    base: &'static str,
    words: &'static [&'static str],
) -> Row {
    Row { id, section, key, part, needs, base, words }
}

/// A preset, a picture mode or the empty file, by what it changes in the options of [`ROWS`].
type Start = (&'static str, &'static [(u32, &'static str)]);
/// An option, the numbers of its words that set others back to "default", and those others.
type Clear = (u32, &'static [u32], &'static [u32]);

#[derive(Clone, Copy)]
struct Table {
    rows: &'static [Row],
    starts: &'static [Start],
    clears: &'static [Clear],
}

const V1: Table = Table { rows: ROWS, starts: STARTS, clears: CLEARS };

const FORMAT: u8 = 1;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// In place of the number of a word: the sender's value is none of the row's words, so keep yours.
const KEEP: u32 = 131_070;
/// The value of id 0: the options of the picture are not in the code. Not written by this version.
const NO_LOOK: u32 = 1;
const MOST_TEXT: usize = 4096;
const MOST_CODE: usize = 1000;
const MOST_CANDIDATES: usize = 16;

const GAME: &str = "graphics.game";
const RAW: &str = "raw_block";

/// A code, and the options whose value it cannot hold: one written by hand that is none of the menus' words.
#[derive(Debug)]
pub struct Made {
    pub code: String,
    pub left: Vec<&'static Row>,
}

/// The code of the options of `doc`.
pub fn make(doc: &UnifiedDoc) -> Made {
    let mut doc = doc.clone();
    migrate_in_place(&mut doc);
    let words = words_in(&V1, &doc);
    let left = ROWS.iter().zip(&words).filter(|(_, word)| word.is_none()).map(|(row, _)| row).collect();
    Made { code: encode(&V1, &words), left }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// Nothing in the text looks like a code.
    None,
    /// Cut, or with a character that is not the sender's.
    Wrong,
    /// Of a version that knows more than this one.
    Newer,
}

/// What a code says.
#[derive(Clone, Debug)]
pub struct Code {
    words: Vec<(&'static Row, Option<&'static str>)>,
    /// Entries for options or words that this version does not have.
    pub unknown: usize,
}

/// Reads the code in a text somebody copied: alone, inside a sentence, in quotes or typed in groups.
pub fn read(text: &str) -> Result<Code, Bad> {
    decode(&V1, text)
}

impl Code {
    /// The options it says and their words. `None`: keep yours.
    pub fn words(&self) -> &[(&'static Row, Option<&'static str>)] {
        &self.words
    }

    /// Writes the code into `doc` as it fits this card. Answers the options that stay as they were because of the card.
    pub fn put(&self, doc: &mut UnifiedDoc, caps: &SystemCaps) -> Vec<&'static Row> {
        let former = doc.clone();
        migrate_in_place(doc);
        let before = words_in(&V1, doc);
        let mut kept = Vec::new();
        for &(row, word) in &self.words {
            let Some(word) = word else { continue };
            if row.is(own::SECTION, own::PICTURE_MODE) || word_in(doc, row) == Some(word) {
                continue;
            }
            let lacks = match row.needs {
                Needs::Any => false,
                Needs::Rtx => !caps.rtx(),
                Needs::Rays => caps.gpu_vendor == GpuVendor::Nvidia && !caps.rtx(),
            };
            // A card without DLSS upscales by FSR, or by what the player has.
            let word = match word {
                "dlss" if row.is("graphics", "upscaler") && !caps.rtx() => {
                    word_in(doc, row).filter(|now| matches!(*now, "fsr" | "xess")).unwrap_or("fsr")
                }
                word => word,
            };
            if lacks || !write(doc, row, word) {
                kept.push(row);
            }
        }
        if self.words.iter().any(|(row, _)| row.part == Part::Look) {
            link(doc);
            open_generation(doc, caps);
            self.name_mode(doc);
        }
        if words_in(&V1, doc) == before {
            *doc = former;
        } else {
            let preset = detect_active_preset(doc, &BUILTIN_PRESETS[..]);
            doc.set("meta", "profile", if preset == "Custom" { "custom" } else { preset });
        }
        kept
    }

    /// The picture mode's name, where its whole set is here. Some also set the resolution, which no code carries.
    fn name_mode(&self, doc: &mut UnifiedDoc) {
        let of = |(row, word): &(&'static Row, Option<&'static str>)| word.filter(|_| row.is(own::SECTION, own::PICTURE_MODE));
        let Some(mode) = self.words.iter().find_map(of) else { return };
        doc.set(own::SECTION, own::PICTURE_MODE, mode);
        if mode == "custom" || picture_mode_in(doc) != mode {
            doc.remove(own::SECTION, own::PICTURE_MODE);
            doc.remove_empty_section(own::SECTION);
        }
    }
}

/// The options whose word differs, with both words: what a preview shows.
pub fn changed(before: &UnifiedDoc, after: &UnifiedDoc) -> Vec<(&'static Row, String, String)> {
    let [before, after] = [before, after].map(|doc| {
        let mut doc = doc.clone();
        migrate_in_place(&mut doc);
        doc
    });
    // A value that is none of the row's words is shown as it is written.
    let said = |doc: &UnifiedDoc, row: &Row| {
        let written = || doc.get(row.section, row.key).and_then(UnifiedValue::scalar_text).unwrap_or_default();
        word_in(doc, row).map_or_else(written, str::to_owned)
    };
    ROWS.iter().map(|row| (row, said(&before, row), said(&after, row))).filter(|(_, now, then)| now != then).collect()
}

/// The row's word that `doc` has, `None` for a value that is none of them.
fn word_in(doc: &UnifiedDoc, row: &Row) -> Option<&'static str> {
    if row.section == own::SECTION {
        return same(row, own::find(row.key)?.read(doc));
    }
    let value = doc.get(row.section, row.key);
    let text = match (row.section, value) {
        (GAME | RAW, None) => "default".to_owned(),
        (_, None) => default_word(row.section, row.key)?.to_owned(),
        (GAME | RAW, Some(value)) if inherits(value) => "default".to_owned(),
        (GAME, Some(value)) => value.scalar_text()?,
        (section, Some(value)) => match validated(section, row.key, value)? {
            UnifiedValue::Bool(on) => if on { "on" } else { "off" }.to_owned(),
            value => value.scalar_text()?,
        },
    };
    same(row, &text)
}

fn inherits(value: &UnifiedValue) -> bool {
    value.as_str().is_some_and(|text| text.trim().is_empty() || text.trim().eq_ignore_ascii_case("default"))
}

fn same(row: &Row, text: &str) -> Option<&'static str> {
    let text = text.trim();
    let number = || {
        let number = text.parse::<f64>().ok()?;
        row.words.iter().find(|word| word.parse::<f64>() == Ok(number))
    };
    row.words.iter().find(|word| word.eq_ignore_ascii_case(text)).or_else(number).copied()
}

fn words_in(table: &Table, doc: &UnifiedDoc) -> Vec<Option<&'static str>> {
    table.rows.iter().map(|row| word_in(doc, row)).collect()
}

/// `false` where the option does not take the word (any more), and `doc` is as it was.
fn write(doc: &mut UnifiedDoc, row: &Row, word: &str) -> bool {
    let unset = match row.section {
        GAME | RAW => Some("default"),
        section => default_word(section, row.key),
    };
    if unset == Some(word) {
        doc.remove(row.section, row.key);
        doc.remove_empty_section(row.section);
        return true;
    }
    let value = match row.section {
        own::SECTION => own::find(row.key).and_then(|def| def.word(word)).map(UnifiedValue::from),
        GAME => Some(UnifiedValue::from(word)),
        section => validated(section, row.key, &UnifiedValue::from(word)),
    };
    let Some(value) = value else { return false };
    doc.set(row.section, row.key, value);
    true
}

/// The row of an option, `None` while no code carries it.
fn shared(section: &str, key: &str) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.is(section, key))
}

fn said(doc: &UnifiedDoc, key: &str) -> Option<&'static str> {
    word_in(doc, shared("graphics", key)?)
}

/// What the F10 menu forces when these options are chosen there, so that both programs leave the same file.
fn link(doc: &mut UnifiedDoc) {
    let set = |doc: &mut UnifiedDoc, key: &str, word: &str| {
        if let Some(row) = shared("graphics", key) {
            write(doc, row, word);
        }
    };
    if said(doc, "ray_reconstruction") == Some("on") && said(doc, "upscaler").is_some_and(|upscaler| upscaler != "dlss") {
        set(doc, "ray_reconstruction", "off");
    }
    if said(doc, "rr_raw") == Some("on") {
        if said(doc, "ray_reconstruction") == Some("off") {
            set(doc, "rr_raw", "off");
        } else if said(doc, "rt_ultra") == Some("off") {
            set(doc, "rt_ultra", "crisp");
        }
    }
}

/// Frame generation by a generator this PC cannot run is done by the one it can.
fn open_generation(doc: &mut UnifiedDoc, caps: &SystemCaps) {
    let blocked = |doc: &UnifiedDoc| {
        matches!(resolve_pipeline(&PipelineIntent::from_unified(doc), caps).frame_gen.status, FeatureStatus::Blocked { .. })
    };
    // "off" stays off: a sender without frame generation must not turn it on here.
    if matches!(said(doc, "fg_backend"), None | Some("auto" | "off")) || !blocked(doc) {
        return;
    }
    let mut auto = doc.clone();
    auto.remove("graphics", "fg_backend");
    if !blocked(&auto) {
        *doc = auto;
    }
}

/// The table's words for a starting point.
fn start_words(table: &Table, start: &Start) -> Vec<Option<&'static str>> {
    let of = |row: &Row| start.1.iter().find(|(id, _)| *id == row.id).map_or(row.base, |&(_, word)| word);
    table.rows.iter().map(|row| Some(of(row))).collect()
}

/// An entry of `row` with `word` was read: what it governs goes back to "default", for later entries to change.
fn clear(table: &Table, row: &Row, word: &str, mut put: impl FnMut(&'static Row)) {
    let number = row.words.iter().position(|of| *of == word).map(|n| n as u32);
    for (_, _, fields) in table.clears.iter().filter(|(id, words, _)| *id == row.id && number.is_some_and(|n| words.contains(&n))) {
        table.rows.iter().filter(|row| fields.contains(&row.id)).for_each(&mut put);
    }
}

/// The shortest code of `words`, which has one for each row of the table.
fn encode(table: &Table, words: &[Option<&'static str>]) -> String {
    let mut best: Option<Vec<bool>> = None;
    for (number, start) in table.starts.iter().enumerate() {
        let mut from = start_words(table, start);
        for (at, row) in table.rows.iter().enumerate() {
            if let Some(word) = words[at].filter(|word| from[at] != Some(word)) {
                clear(table, row, word, |field| from[place(table, field)] = Some("default"));
            }
        }
        let entries = table.rows.iter().enumerate().filter(|(at, _)| words[*at] != from[*at]).map(|(at, row)| {
            let word = words[at].and_then(|word| row.words.iter().position(|of| *of == word));
            (row.id, word.map_or(KEEP, |word| word as u32))
        });
        let bits = pack(number as u32, entries);
        if best.as_ref().is_none_or(|best| bits.len() < best.len()) {
            best = Some(bits);
        }
    }
    seal(FORMAT, &best.unwrap_or_default())
}

fn place(table: &Table, row: &Row) -> usize {
    table.rows.iter().position(|of| of.id == row.id).unwrap_or_default()
}

fn pack(start: u32, entries: impl Iterator<Item = (u32, u32)>) -> Vec<bool> {
    let mut bits: Vec<bool> = (0..5).rev().map(|i| start >> i & 1 == 1).collect();
    let mut next = 0;
    for (id, number) in entries {
        put_number(&mut bits, id - next, 1);
        put_number(&mut bits, number, 0);
        next = id + 1;
    }
    bits
}

/// The text of `bits`, filled up with zeros and with its check.
fn seal(format: u8, bits: &[bool]) -> String {
    let content: Vec<u8> =
        bits.chunks(5).map(|five| (0..5).fold(0, |n, i| n << 1 | u8::from(five.get(i).copied().unwrap_or(false)))).collect();
    let sum = check(std::iter::once(format).chain(content.iter().copied()));
    let end = [(sum >> 5) as u8, (sum & 31) as u8];
    let text = std::iter::once(format).chain(content).chain(end).map(|value| char::from(ALPHABET[usize::from(value)]));
    "VS".chars().chain(text).collect()
}

fn decode(table: &Table, text: &str) -> Result<Code, Bad> {
    let found = candidates(text);
    if found.is_empty() {
        return Err(Bad::None);
    }
    // The check before anything else: a slip of the hand is never "a newer version".
    let (format, content) = found.iter().find_map(|word| values(word)).ok_or(Bad::Wrong)?;
    if format != FORMAT {
        return Err(Bad::Newer);
    }
    let bits: Vec<bool> = content.iter().flat_map(|value| (0..5).rev().map(move |i| value >> i & 1 == 1)).collect();
    let (start, mut at) = (bits[..5].iter().fold(0, |n, bit| n << 1 | usize::from(*bit)), 5);
    let start = table.starts.get(start).ok_or(Bad::Newer)?;
    let mut entries = Vec::new();
    let mut next = 0;
    while bits[at..].contains(&true) {
        let id = next + number(&bits, &mut at, 1).ok_or(Bad::Wrong)?;
        entries.push((id, number(&bits, &mut at, 0).ok_or(Bad::Wrong)?));
        next = id + 1;
    }
    if bits.len() - at >= 5 {
        return Err(Bad::Wrong);
    }
    let flags = entries.first().filter(|(id, _)| *id == 0).map_or(0, |&(_, flags)| flags);
    if flags > NO_LOOK {
        return Err(Bad::Newer);
    }

    let entries: Vec<_> = entries.into_iter().filter(|(id, _)| *id != 0).collect();
    let row_of = |id: u32| table.rows.iter().find(|row| row.id == id);
    let has = |part: Part| match part {
        Part::Look => flags != NO_LOOK,
        part => entries.iter().any(|&(id, _)| row_of(id).is_some_and(|row| row.part == part)),
    };
    let mut words: Vec<(&'static Row, Option<&'static str>)> =
        table.rows.iter().zip(start_words(table, start)).filter(|(row, _)| has(row.part)).collect();
    let mut unknown = 0;
    for &(id, number) in &entries {
        let Some(at) = words.iter().position(|(row, _)| row.id == id) else {
            unknown += 1;
            continue;
        };
        let row = words[at].0;
        let word = row.words.get(number as usize).copied();
        words[at].1 = word;
        match word {
            Some(word) => clear(table, row, word, |field| {
                words.iter_mut().filter(|(row, _)| row.id == field.id).for_each(|(_, word)| *word = Some("default"));
            }),
            None => unknown += usize::from(number != KEEP),
        }
    }
    Ok(Code { words, unknown })
}

/// What may be the code in `text`: its words of letters and digits that begin as one, then the text as a whole if it is
/// nothing but a code in groups or with characters that do not show.
fn candidates(text: &str) -> Vec<String> {
    let begins = |word: &str| {
        let mut letters = word.chars().map(|c| c.to_ascii_uppercase());
        letters.next() == Some('V') && letters.next() == Some('S') && letters.next().is_some_and(|c| c.is_ascii_digit() || "OIL".contains(c))
    };
    let text: String = text.chars().take(MOST_TEXT).collect();
    let mut found: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| word.len() >= 6 && begins(word))
        .take(MOST_CANDIDATES)
        .map(str::to_owned)
        .collect();
    let whole: String = text.chars().filter(char::is_ascii_alphanumeric).collect();
    if whole.len() >= 6 && begins(&whole) && !found.contains(&whole) {
        found.push(whole);
    }
    found.retain(|word| word.len() <= MOST_CODE);
    found
}

/// The format digit and the content of a word whose check is right.
fn values(word: &str) -> Option<(u8, Vec<u8>)> {
    let value = |c: u8| {
        let c = match c.to_ascii_uppercase() {
            b'O' => b'0',
            b'I' | b'L' => b'1',
            c => c,
        };
        ALPHABET.iter().position(|of| *of == c).map(|n| n as u8)
    };
    let mut all: Vec<u8> = word.bytes().skip(2).map(value).collect::<Option<_>>()?;
    let sum = all.split_off(all.len().checked_sub(2)?);
    let right = check(all.iter().copied()) == u16::from(sum[0]) << 5 | u16::from(sum[1]);
    let (&format, content) = all.split_first()?;
    (right && !content.is_empty()).then(|| (format, content.to_vec()))
}

/// CRC-10, polynomial 0x233, over values of five bits, turned over at the end: as it is, its own characters would bring
/// it to 0, and a 0 written after a right code would leave it there. With `VS`, the digit and its place at the end, the
/// same in every format to come: without it a version could not tell a newer code from a wrong one.
fn check(values: impl Iterator<Item = u8>) -> u16 {
    let sum = values.fold(0x3FF, |sum, value| {
        (0..5).rev().fold(sum, |sum, i| {
            let top = (sum >> 9 & 1) ^ u16::from(value >> i & 1);
            (sum << 1 & 0x3FF) ^ if top == 1 { 0x233 } else { 0 }
        })
    });
    sum ^ 0x3FF
}

/// Exp-Golomb of order `k`: small numbers take few bits, and any number can be read by who does not know what it is.
fn put_number(bits: &mut Vec<bool>, n: u32, k: u32) {
    let n = n + (1 << k);
    let len = 32 - n.leading_zeros();
    bits.extend(std::iter::repeat_n(false, (len - 1 - k) as usize));
    bits.extend((0..len).rev().map(|i| n >> i & 1 == 1));
}

fn number(bits: &[bool], at: &mut usize, k: u32) -> Option<u32> {
    let zeros = bits.get(*at..)?.iter().take_while(|bit| !**bit).count();
    if zeros > 16 {
        return None;
    }
    let end = *at + 2 * zeros + k as usize + 1;
    let n = bits.get(*at + zeros..end)?.iter().fold(0u32, |n, bit| n << 1 | u32::from(*bit));
    *at = end;
    Some(n - (1 << k))
}
