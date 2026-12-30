//! The benchmark's page of the menu: the comparison's picture ([`compare`]), where the player is, the start, and the
//! results, two of which can be put side by side.

use std::sync::Mutex;

use suspect_core::i18n::own::lookup;
use suspect_gpu::dlss;
use suspect_gpu::overlay::suspect::theme;
use suspect_ingame_ui::SettingId;

use super::rows::{self, Page, Row, page_of};
use super::view::{Control, Fact, Help, RowView};
use super::words::{say, t};
use super::{CONFIRM, LEFT, Menu, RIGHT, TOGGLE, compare, draft, optimize, saved};
use crate::benchmark::{self, Bench, Value};

/// Places to repeat a run at; the last is the player's own words.
const SCENES: [&str; 6] =
    ["bench.scene.drive_city", "bench.scene.walk_city", "bench.scene.beach", "bench.scene.night_rain", "bench.scene.indoors", "bench.scene.own"];
const OWN: usize = SCENES.len() - 1;
/// The longest name typed.
const LONGEST: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// The picture of before and after.
    Compare,
    Scene,
    Start,
    /// A saved result, the newest first.
    Result(usize),
}

/// What the page keeps while the game runs.
#[derive(Default)]
pub(super) struct Desk {
    scene: usize,
    own: String,
    typing: Option<Typing>,
    /// The results put side by side, by name.
    marks: [Option<String>; 2],
    results: Vec<Bench>,
    /// The run just finished, to be shown when the files are read.
    finished: Option<String>,
}

/// The results as a thread read them, until the menu takes them.
static READ: Mutex<Option<Vec<Bench>>> = Mutex::new(None);

impl Desk {
    pub(super) fn stop_typing(&mut self) {
        self.typing = None;
    }
}

/// A name being typed: its text and the keys down at the last poll.
struct Typing {
    text: String,
    held: Vec<u8>,
}

impl Typing {
    /// This poll's keys. `Some(true)`: done, `Some(false)`: left as it was.
    fn keys(&mut self, down: &[u8]) -> Option<bool> {
        let fresh: Vec<u8> = down.iter().copied().filter(|k| !self.held.contains(k)).collect();
        self.held = down.to_vec();
        for key in fresh {
            let c = match key {
                0x0D => return Some(true),
                0x1B => return Some(false),
                0x08 => {
                    self.text.pop();
                    continue;
                }
                b'A'..=b'Z' => char::from(key).to_ascii_lowercase(),
                b'0'..=b'9' => char::from(key),
                0x60..=0x69 => char::from(key - 0x60 + b'0'),
                0x20 if !self.text.is_empty() && !self.text.ends_with(' ') => ' ',
                0xBD | 0x6D => '-',
                _ => continue,
            };
            if self.text.chars().count() < LONGEST {
                self.text.push(if self.text.is_empty() { c.to_ascii_uppercase() } else { c });
            }
        }
        None
    }
}

/// Has the results read again, as the menu opens, by a thread of its own; after a run, the menu opens on its result.
pub(super) fn look(menu: &mut Menu) {
    match benchmark::take_last() {
        Some(Ok(stem)) => {
            menu.page = Page::Bench;
            menu.note = Some(say("bench.written", &[&stem]));
            menu.bench.finished = Some(stem);
        }
        Some(Err(why)) => menu.note = Some(t(why).to_owned()),
        None => {}
    }
    let Some(folder) = benchmark::folder().filter(|_| !cfg!(test)) else { return };
    let read = std::thread::Builder::new().name("suspect-results".into()).spawn(move || {
        let found = benchmark::results(&folder);
        *READ.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
    });
    if let Err(e) = read {
        tracing::warn!(%e, "menu: the benchmark's results are not read");
    }
}

/// Takes the results that were read; `true` if there were any to take.
pub(super) fn arrived(menu: &mut Menu) -> bool {
    let Some(found) = READ.try_lock().ok().and_then(|mut read| read.take()) else { return false };
    let desk = &mut menu.bench;
    desk.results = found;
    if let Some(stem) = desk.finished.take()
        && let Some(i) = desk.results.iter().position(|bench| bench.stem == stem)
    {
        let at = lines(menu).iter().position(|row| *row == Row::Bench(Line::Result(i)));
        menu.cursor[Page::Bench as usize] = at.unwrap_or(0);
    }
    true
}

pub(super) fn is_typing(menu: &Menu) -> bool {
    menu.bench.typing.is_some()
}

/// The keys while a name is typed; `true` if they changed something.
pub(super) fn typed(menu: &mut Menu, keys: &[u8]) -> bool {
    let Some(typing) = &mut menu.bench.typing else { return false };
    let was = typing.text.clone();
    let Some(done) = typing.keys(keys) else { return typing.text != was };
    let text = typing.text.trim().to_owned();
    menu.bench.typing = None;
    if done && !text.is_empty() {
        menu.bench.own = text;
    }
    true
}

fn scene(menu: &Menu) -> String {
    let desk = &menu.bench;
    if desk.scene == OWN && !desk.own.is_empty() { desk.own.clone() } else { t(SCENES[desk.scene]).to_owned() }
}

pub(super) fn lines(menu: &Menu) -> Vec<Row> {
    let results = (0..menu.bench.results.len()).map(Line::Result);
    [Line::Compare, Line::Scene, Line::Start].into_iter().chain(results).map(Row::Bench).collect()
}

pub(super) fn act(menu: &mut Menu, line: Line, held: u32) {
    let n = SCENES.len();
    let desk = &mut menu.bench;
    match line {
        Line::Compare if held & CONFIRM != 0 => compare::ask(menu),
        Line::Scene if held & LEFT != 0 => desk.scene = (desk.scene + n - 1) % n,
        Line::Scene if held & RIGHT != 0 => desk.scene = (desk.scene + 1) % n,
        Line::Scene if held & CONFIRM != 0 => {
            desk.scene = OWN;
            // The Enter that starts it is not typed.
            desk.typing = Some(Typing { text: String::new(), held: vec![0x0D] });
        }
        Line::Start if held & CONFIRM != 0 => start(menu),
        Line::Result(i) if held & CONFIRM != 0 => {
            let Some(stem) = desk.results.get(i).map(|bench| bench.stem.clone()) else { return };
            let marks = &mut desk.marks;
            match marks.iter().position(|mark| mark.as_ref() == Some(&stem)) {
                Some(at) => marks[at] = None,
                None if marks[0].is_none() => marks[0] = Some(stem),
                None => marks[1] = Some(stem),
            }
        }
        _ => {}
    }
}

fn start(menu: &mut Menu) {
    let refused = if draft::prepared(menu) > 0 {
        Some("bench.staged")
    } else if suspect_gpu::metrics::last_second().is_none() {
        Some("bench.not_playing")
    } else if !benchmark::folder().is_some_and(|folder| benchmark::start(folder, scene(menu), conditions(menu))) {
        Some("bench.busy")
    } else {
        None
    };
    match refused {
        Some(why) => menu.note = Some(t(why).to_owned()),
        None => menu.close_with(CONFIRM | TOGGLE),
    }
}

/// The menu's share of what a result says: the profile, the limits and every option in force, by the file's keys and
/// words.
pub(super) fn conditions(menu: &Menu) -> Vec<(String, Value)> {
    let in_force = in_force(menu);
    let of = |key: &str| in_force.iter().find(|option| option.0 == key).map_or(Value::None, |option| Value::from(option.1.as_str()));
    let limit = match of("frame_rate") {
        Value::Text(text) if text == "0" => Value::from("unlimited"),
        limit => limit,
    };
    let mut out = vec![("profile".to_owned(), Value::from(optimize::current(menu))), ("fps_limit".to_owned(), limit), ("vsync".to_owned(), of("vsync"))];
    out.extend(in_force.iter().map(|(key, value)| (format!("setting.{key}"), Value::from(value.as_str()))));
    out
}

/// The options that say most about a run, as it runs. The upscaler is the one that runs, which is not the chosen one
/// where that one's files are missing; the fields of the title's settings block are named only where one was chosen.
fn in_force(menu: &Menu) -> Vec<(&'static str, String)> {
    let upscaler = match dlss::effective_upscaler() {
        dlss::DLSS => "dlss",
        dlss::DLSS_RR => "dlss-rr",
        dlss::FSR => "fsr",
        dlss::XESS => "xess",
        dlss::DITTO => "dittosr",
        _ => "off",
    };
    let counts = |row: &Row| {
        !matches!(page_of(*row), Some(Page::Monitor | Page::Controller | Page::Controls | Page::Achievements))
            && !matches!(row, Row::Engine(SettingId::GraphicsPreset | SettingId::RawTweaks))
            && !(upscaler == "off" && *row == Row::Engine(SettingId::UpscaleQuality))
    };
    let said = |row: Row| {
        let (_, key) = saved::place(row)?;
        let value = match menu.held.running(row) {
            _ if row == Row::Engine(SettingId::Upscaler) => upscaler.to_owned(),
            Some(0) if matches!(row, Row::Engine(id) if id.is_raw()) => return None,
            Some(v) => saved::word(row, v)?.to_owned(),
            None => menu.held.text(row, None),
        };
        Some((key, value))
    };
    rows::options().filter(counts).filter_map(said).collect()
}

// ---- What is shown -------------------------------------------------------------------

fn figure(bench: &Bench, key: &str) -> String {
    match bench.get(key) {
        Value::Number(v) if *v >= 1000.0 => format!("{v:.0}"),
        Value::Number(v) => format!("{v:.1}"),
        Value::Text(text) if key == "profile" => lookup(&format!("profile.{text}")).unwrap_or(text).to_owned(),
        Value::Text(text) if key == "commit" => text.chars().take(10).collect(),
        other => other.shown(),
    }
}

pub(super) fn row_view(menu: &Menu, line: Line) -> RowView {
    let desk = &menu.bench;
    match line {
        Line::Compare => compare::row_view(),
        Line::Scene => RowView {
            label: t("bench.scene").to_owned(),
            value: desk.typing.as_ref().map_or_else(|| scene(menu), |typing| format!("{}_", typing.text)),
            editing: desk.typing.is_some(),
            arrows: desk.typing.is_none(),
            ..RowView::default()
        },
        Line::Start => {
            RowView { label: t("bench.start").to_owned(), value: t("bench.start_now").to_owned(), control: Control::Button, ..RowView::default() }
        }
        Line::Result(i) => {
            let Some(bench) = desk.results.get(i) else { return RowView::default() };
            let mark = desk.marks.iter().position(|mark| mark.as_ref() == Some(&bench.stem));
            RowView {
                label: format!("{}  {}", bench.get("date").shown().get(5..16).unwrap_or_default(), bench.get("scene").shown()),
                value: say("bench.row", &[&figure(bench, "avg_fps"), &figure(bench, "p99_ms")]),
                // The colours of their columns on the card.
                tag: mark.map(|mark| [("A", theme::ACCENT_DEEP), ("B", theme::ACCENT)][mark]),
                ..RowView::default()
            }
        }
    }
}

pub(super) fn help(menu: &Menu, line: Line) -> Help {
    match line {
        Line::Compare => compare::help(menu),
        Line::Result(i) if i < menu.bench.results.len() => result_help(menu, i),
        _ => Help {
            name: t("bench.title").to_owned(),
            about: t("bench.about").to_owned(),
            effect: Some((t("bench.saved_in").to_owned(), theme::ACCENT)),
            ..Help::default()
        },
    }
}

fn result_help(menu: &Menu, i: usize) -> Help {
    const FACTS: [&str; 17] = [
        "avg_fps",
        "min_fps",
        "low_1pct_fps",
        "low_01pct_fps",
        "p95_ms",
        "p99_ms",
        "over_60fps_budget_pct",
        "frames_over_50_ms",
        "hitches_100ms_per_min",
        "freezes_500ms",
        "seconds_left_out",
        "vram_peak_mb",
        "gpu_busy_estimate_ms",
        "internal_resolution",
        "profile",
        "version",
        "commit",
    ];
    let desk = &menu.bench;
    let marked = |mark: usize| desk.marks[mark].as_ref().and_then(|stem| desk.results.iter().find(|bench| &bench.stem == stem));
    if let (Some(first), Some(second)) = (marked(0), marked(1)) {
        return compared_help(first, second);
    }
    let bench = &desk.results[i];
    let fact = |key: &str| -> Fact { (benchmark::name(key), figure(bench, key), theme::WHITE) };
    Help {
        name: bench.get("scene").shown(),
        card: true,
        facts: FACTS.map(fact).into(),
        effect: Some((t(if desk.marks[0].is_some() { "bench.mark_second" } else { "bench.mark_first" }).to_owned(), theme::ACCENT)),
        ..Help::default()
    }
}

fn compared_help(first: &Bench, second: &Bench) -> Help {
    let (rows, differ) = benchmark::compare(first, second);
    let mut help = Help { name: t("bench.compare").to_owned(), card: true, ..Help::default() };
    help.pairs.push((String::new(), "A".into(), "B".into(), String::new(), theme::DIM));
    for row in rows {
        let (change, colour) = match row.change {
            // Under one in a hundred says nothing in one run each.
            Some((pct, _)) if pct.abs() < 1.0 => (format!("{pct:+.1} %"), theme::DIM),
            Some((pct, better)) => (format!("{pct:+.1} %"), if better { theme::ACCENT } else { theme::WARN }),
            None => ("-".into(), theme::DIM),
        };
        let short = |bench: &Bench| if bench.get(row.key) == &Value::None { "-".to_owned() } else { figure(bench, row.key) };
        help.pairs.push((benchmark::name(row.key), short(first), short(second), change, colour));
    }
    help.effect = Some(if differ.is_empty() {
        (t("bench.same").to_owned(), theme::ACCENT)
    } else {
        let names: Vec<String> = differ.iter().map(|key| benchmark::name(key)).collect();
        (say("bench.differ", &[&names.join(", ")]), theme::WARN)
    });
    help.status = Some((t("bench.one_run").to_owned(), theme::DIM));
    help
}

#[cfg(test)]
pub(super) fn unmark(menu: &mut Menu) {
    menu.bench.marks = [None, None];
}

#[cfg(test)]
pub(super) fn pretend(menu: &mut Menu, results: Vec<Bench>, marked: bool) {
    menu.bench.marks = if marked { [Some(results[0].stem.clone()), Some(results[1].stem.clone())] } else { [None, None] };
    menu.bench.results = results;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_typed_with_the_keyboard_alone() {
        let mut typing = Typing { text: String::new(), held: vec![0x0D] };
        // The Enter that began it is still down: it does not end it.
        assert_eq!(typing.keys(&[0x0D]), None);
        for keys in [&b"R"[..], b"RU", b"U", &[], b"T", &[], b"A", &[0x20], &[], &[0x20], b"2", &[0x62], b"A", &[0x08]] {
            assert_eq!(typing.keys(keys), None);
        }
        assert_eq!(typing.text, "Ruta 22");
        assert_eq!(typing.keys(&[0x0D]), Some(true));
        assert_eq!(Typing { text: "x".into(), held: vec![] }.keys(&[0x1B]), Some(false));
    }
}
