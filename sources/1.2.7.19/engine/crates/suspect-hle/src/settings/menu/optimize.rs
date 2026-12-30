//! VIctory Adaptive Graphics in the menu: the recommendations of `suspect_settings_core::adaptive` for this PC, beside
//! the player's own profiles. Every row says what it is now and what it would be; choosing one only prepares it, and
//! the player applies.

use std::sync::{Mutex, MutexGuard};

use suspect_gpu::hardware::Hardware;
use suspect_gpu::overlay::suspect::theme;
use suspect_ingame_ui::SettingId;
use suspect_settings_core::adaptive::{self, Machine, PREFERENCES, Plan, Tier, Why};
use suspect_settings_core::toml::UnifiedDoc;

use super::draft::{chosen, loose_text, prepared, put_all, put_beside, stage, stage_all, staged};
use super::rows::{self, Page, Row, page_of};
use super::saved::Loose;
use super::view::{Control, Help, RowView};
use super::words::{about, label, say, t};
use super::{CONFIRM, LEFT, Menu, RIGHT, saved, tuner};
use crate::settings::{copies, unified_config};

/// Balanced, where the player has not looked at another.
const FIRST: usize = 2;
const PROFILES: usize = PREFERENCES.len() + copies::SLOTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// A line of the automatic adjustment.
    Auto(tuner::Line),
    Profile,
    StageAll,
    Keep,
    /// One value the profile shown would give.
    Item(usize),
}

/// What the page keeps while the game runs.
#[derive(Default)]
pub(super) struct Desk {
    pub(super) auto: tuner::Desk,
    /// The profile shown: the computed ones, then the player's.
    shown: Option<usize>,
    /// The player's profiles as they were kept; `None` for an empty one.
    slots: [Option<Kept>; copies::SLOTS],
}

/// A profile of the player's: the values of its rows, and the copy they were read from.
struct Kept {
    picks: Vec<(Row, u16)>,
    doc: UnifiedDoc,
}

/// This PC, asked by a thread of its own (the first time loads the driver's library); the output size is added when it
/// is used.
static MACHINE: Mutex<Option<Hardware>> = Mutex::new(None);

fn machine() -> MutexGuard<'static, Option<Hardware>> {
    MACHINE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks the hardware again, as the menu opens (the budget and the battery change), and reads the player's profiles.
pub(super) fn look(menu: &mut Menu) {
    tuner::look(menu);
    if let Some(settings) = unified_config::active_path() {
        for (slot, kept) in menu.tune.slots.iter_mut().enumerate() {
            *kept = copies::read(&copies::slot_path(&settings, slot)).map(|doc| Kept {
                picks: options().filter_map(|row| Some((row, saved::value_in(&doc, row)?))).collect(),
                doc,
            });
        }
    }
    if cfg!(test) {
        return;
    }
    let asked = std::thread::Builder::new().name("suspect-hardware".into()).spawn(|| {
        let now = suspect_gpu::hardware::now();
        *machine() = Some(now);
    });
    if let Err(e) = asked {
        tracing::warn!(%e, "menu: the hardware is not asked");
    }
}

#[cfg(test)]
pub(super) fn pretend(pc: Hardware) {
    *machine() = Some(pc);
}

#[cfg(test)]
pub(super) fn line_of(menu: &Menu, row: Row) -> Option<Line> {
    items(menu, shown(menu))?.iter().position(|item| item.row == row).map(Line::Item)
}

/// What a profile of the player's holds: the picture's and the performance's rows. Not the screen's (its size, mode
/// and HDR), the language, the controller, the keys or the monitor, which do not go with a profile.
fn options() -> impl Iterator<Item = Row> {
    let of_a_profile = |row: &Row| {
        let page = page_of(*row);
        matches!(page, Some(Page::Upscaling | Page::Performance | Page::Image | Page::RayTracing | Page::Textures | Page::Advanced))
            && *row != Row::Engine(SettingId::RawTweaks)
    };
    rows::options().filter(of_a_profile)
}

/// The options of a profile that are not offered: kept and given back with the others, without a line.
fn unlisted() -> impl Iterator<Item = Row> {
    rows::unlisted().filter(|&row| matches!(saved::place(row), Some(("graphics" | "raw_block", _))))
}

/// The output size the recommendations are for: the resolution chosen, else this run's or the screen's.
fn output(menu: &Menu) -> (u32, u32) {
    let row = Row::Engine(SettingId::Resolution);
    match chosen(menu, row) {
        Some(0) if menu.held.running(row) != Some(0) => {
            machine().as_ref().and_then(|pc| pc.screen).map_or(menu.held.output, |(width, height, _)| (width, height))
        }
        Some(v) => saved::word(row, v)
            .and_then(|size| size.split_once('x'))
            .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
            .unwrap_or(menu.held.output),
        None => menu.held.output,
    }
}

fn plan(menu: &Menu, preference: usize) -> Option<Plan> {
    let (width, height) = output(menu);
    let pc = {
        let guard = machine();
        let pc = guard.as_ref().filter(|pc| pc.nvidia)?;
        Machine {
            gpu: pc.gpu.clone(),
            nvidia: pc.nvidia,
            vram_mb: pc.vram >> 20,
            budget_mb: pc.budget.unwrap_or(0) >> 20,
            laptop: pc.laptop,
            on_battery: pc.on_battery,
            threads: pc.threads,
            width,
            height,
        }
    };
    Some(adaptive::plan(&pc, PREFERENCES[preference]))
}

/// One value a profile would give.
struct Item {
    row: Row,
    to: u16,
    why: Option<Why>,
}

/// What `profile` would give; `None` without this PC's figures, or for a profile of the player's that is not kept yet.
fn items(menu: &Menu, profile: usize) -> Option<Vec<Item>> {
    let free = |item: &Item| !menu.held.launcher_only(item.row) && menu.held.lock(item.row).is_none();
    if profile < PREFERENCES.len() {
        let item = |advice: &adaptive::Advice| {
            let row = saved::row_of(advice.section, advice.key)?;
            Some(Item { row, to: saved::of_word(row, advice.value)?, why: Some(advice.why) })
        };
        return Some(plan(menu, profile)?.advice.iter().filter_map(item).filter(free).collect());
    }
    let kept = menu.tune.slots[profile - PREFERENCES.len()].as_ref()?;
    let differs = |item: &Item| !menu.held.has(item.row, item.to) || staged(menu, item.row);
    Some(kept.picks.iter().map(|&(row, to)| Item { row, to, why: None }).filter(free).filter(differs).collect())
}

/// What a profile of the player's would give besides the choices of its rows.
fn beside(menu: &Menu, profile: usize, picks: &[(Row, u16)]) -> Vec<Loose> {
    let Some(kept) = profile.checked_sub(PREFERENCES.len()).and_then(|slot| menu.tune.slots[slot].as_ref()) else { return Vec::new() };
    let mut beside = saved::beside(&kept.doc, menu.held.file(), options().filter(|&row| !menu.held.launcher_only(row) && menu.held.lock(row).is_none()), picks);
    beside.extend(saved::untold(&kept.doc, menu.held.file(), unlisted()));
    beside
}

/// Whether the row with `now` already is what the item says. (DLSS is said of Ray Reconstruction too: a recommendation
/// of DLSS leaves it on. A profile of the player's says which.)
fn same(item: &Item, now: Option<u16>) -> bool {
    now == Some(item.to)
        || (item.why.is_some() && now.and_then(|v| saved::word(item.row, v)).is_some_and(|word| saved::word(item.row, item.to) == Some(word)))
}

/// The computed profile the options make up, or "custom".
pub(super) fn current(menu: &Menu) -> &'static str {
    let all_the_same = |profile: usize| {
        items(menu, profile).is_some_and(|items| !items.is_empty() && items.iter().all(|item| same(item, menu.held.value(item.row))))
    };
    (0..PREFERENCES.len()).find(|&p| all_the_same(p)).map_or("custom", |p| PREFERENCES[p].key())
}

/// What Balanced recommends for `row`, in words.
pub(super) fn advice_for(menu: &Menu, row: Row) -> Option<String> {
    let item = items(menu, FIRST)?.into_iter().find(|item| item.row == row)?;
    Some(menu.held.text(row, Some(item.to)))
}

fn profile_name(profile: usize) -> String {
    match PREFERENCES.get(profile) {
        Some(preference) => say(&format!("profile.{}", preference.key()), &[]),
        None => say("profile.personal", &[&(profile - PREFERENCES.len() + 1)]),
    }
}

fn shown(menu: &Menu) -> usize {
    menu.tune.shown.unwrap_or(FIRST)
}

pub(super) fn lines(menu: &Menu) -> Vec<Row> {
    let items = items(menu, shown(menu)).map_or(0, |items| items.len());
    let mut lines: Vec<Line> = tuner::lines(menu).map(Line::Auto).collect();
    lines.push(Line::Profile);
    if items > 0 || beside(menu, shown(menu), &[]).iter().any(saved::counts) {
        lines.push(Line::StageAll);
    }
    if shown(menu) >= PREFERENCES.len() {
        lines.push(Line::Keep);
    }
    lines.extend((0..items).map(Line::Item));
    lines.into_iter().map(Row::Tune).collect()
}

/// The page's own answer to `held`: another profile, one value or all.
pub(super) fn act(menu: &mut Menu, line: Line, held: u32) {
    let profile = shown(menu);
    match line {
        Line::Auto(line) => tuner::act(menu, line, held),
        Line::Profile if held & LEFT != 0 => menu.tune.shown = Some((profile + PROFILES - 1) % PROFILES),
        Line::Profile if held & (RIGHT | CONFIRM) != 0 => menu.tune.shown = Some((profile + 1) % PROFILES),
        Line::StageAll if held & CONFIRM != 0 => {
            let items = items(menu, profile).unwrap_or_default();
            let picks: Vec<(Row, u16)> = items.iter().filter(|item| !same(item, chosen(menu, item.row))).map(|item| (item.row, item.to)).collect();
            // A profile of the player's has every row, as they went together; a recommendation names a few, and those
            // that go with them follow.
            let beside = beside(menu, profile, &picks);
            if profile < PREFERENCES.len() { stage_all(menu, &picks) } else { put_all(menu, &picks) };
            put_beside(menu, beside);
            let n = prepared(menu);
            menu.note = Some(if n == 0 { t("adapt.nothing").to_owned() } else { say("menu.note.staged", &[&n]) });
        }
        Line::Keep if held & CONFIRM != 0 => {
            menu.note = Some(match keep(menu, profile - PREFERENCES.len()) {
                Ok(()) => say("adapt.kept", &[&profile_name(profile)]),
                Err(e) => {
                    tracing::warn!(%e, "settings: the profile is not kept");
                    t("menu.note.not_saved").to_owned()
                }
            });
        }
        // Each on its own: prepared, or as it was.
        Line::Item(i) if held & (LEFT | RIGHT | CONFIRM) != 0 => {
            let Some(item) = items(menu, profile).and_then(|items| items.into_iter().nth(i)) else { return };
            let to = if staged(menu, item.row) { menu.held.value(item.row) } else { Some(item.to) };
            if let Some(to) = to {
                stage(menu, item.row, to);
            }
        }
        _ => {}
    }
}

/// Keeps the saved values of a profile's rows as the player's profile `slot`, one the menu has no choice for as the
/// file has it.
fn keep(menu: &mut Menu, slot: usize) -> std::io::Result<()> {
    let settings = unified_config::active_path().ok_or(std::io::ErrorKind::NotFound)?;
    menu.held.read();
    let mut doc = UnifiedDoc::new();
    let mut kept = Vec::new();
    for row in options() {
        if let Some(v) = menu.held.saved(row) {
            saved::put(&mut doc, row, v);
            kept.push((row, v));
        } else if let Some((section, key)) = saved::place(row)
            && let Some(value) = menu.held.file().get(section, key)
        {
            doc.set(section, key, value.clone());
        }
    }
    for (section, key) in unlisted().filter_map(saved::place) {
        if let Some(value) = menu.held.file().get(section, key) {
            doc.set(section, key, value.clone());
        }
    }
    copies::write(&copies::slot_path(&settings, slot), &doc)?;
    menu.tune.slots[slot] = Some(Kept { picks: kept, doc });
    Ok(())
}

// ---- What is shown -------------------------------------------------------------------

pub(super) fn row_view(menu: &Menu, line: Line) -> RowView {
    let button = |label: &'static str, value: &'static str| RowView {
        label: t(label).to_owned(),
        value: t(value).to_owned(),
        control: Control::Button,
        ..RowView::default()
    };
    match line {
        Line::Auto(line) => tuner::row_view(menu, line),
        Line::Profile => RowView { label: t("adapt.profile").to_owned(), value: profile_name(shown(menu)), arrows: true, ..RowView::default() },
        Line::StageAll => button("adapt.stage_all", "adapt.prepare"),
        Line::Keep => button("adapt.keep", "adapt.save"),
        Line::Item(i) => items(menu, shown(menu)).and_then(|items| items.into_iter().nth(i)).map_or_else(RowView::default, |item| item_view(menu, &item)),
    }
}

fn item_view(menu: &Menu, item: &Item) -> RowView {
    let staged = staged(menu, item.row);
    let same = !staged && same(item, chosen(menu, item.row));
    let now = menu.held.text(item.row, menu.held.value(item.row));
    // What is prepared may be another value than this profile's: then it is what is applied.
    let next = if staged {
        loose_text(menu, item.row).unwrap_or_else(|| menu.held.text(item.row, chosen(menu, item.row)))
    } else {
        menu.held.text(item.row, Some(item.to))
    };
    RowView {
        label: label(item.row).to_owned(),
        value: if same { now } else { format!("{now}  \u{2192}  {next}") },
        staged,
        quiet: same,
        tag: if staged {
            Some((t("menu.tag.staged"), theme::ACCENT))
        } else {
            (!same).then(|| (t("adapt.differs"), theme::WARN))
        },
        ..RowView::default()
    }
}

pub(super) fn help(menu: &Menu, line: Line) -> Help {
    if let Line::Auto(line) = line {
        return tuner::help(menu, line);
    }
    let profile = shown(menu);
    if let Line::Item(i) = line
        && let Some(item) = items(menu, profile).and_then(|items| items.into_iter().nth(i))
    {
        return Help {
            name: label(item.row).to_owned(),
            about: about(item.row),
            effect: item.why.map(|why| (t(why.key()).to_owned(), theme::ACCENT)),
            ..Help::default()
        };
    }
    if profile >= PREFERENCES.len() {
        let empty = menu.tune.slots[profile - PREFERENCES.len()].is_none();
        return Help { name: profile_name(profile), about: t(if empty { "adapt.personal_empty" } else { "adapt.personal" }).to_owned(), ..Help::default() };
    }
    this_pc(menu, profile)
}

/// This PC, as the recommendations see it.
fn this_pc(menu: &Menu, profile: usize) -> Help {
    let mut help = Help { name: t("adapt.title").to_owned(), about: t("adapt.about").to_owned(), ..Help::default() };
    let Some(pc) = machine().clone() else {
        help.status = Some((t("adapt.looking").to_owned(), theme::DIM));
        return help;
    };
    if !pc.nvidia {
        help.status = Some((t("adapt.not_nvidia").to_owned(), theme::WARN));
        return help;
    }
    let gb = |bytes: u64| format!("{:.1} GB", bytes as f64 / f64::from(1 << 30));
    let none = || t("perf.no_data").to_owned();
    help.card = true;
    let mut fact = |key: &'static str, value: String| help.facts.push((t(key).to_owned(), value, theme::WHITE));
    fact("adapt.gpu", pc.gpu.trim_start_matches("NVIDIA GeForce ").to_owned());
    fact("adapt.vram", if pc.vram == 0 { none() } else { gb(pc.vram) });
    fact("adapt.budget", pc.budget.map_or_else(none, gb));
    let tier = Tier::effective(pc.vram >> 20, pc.budget.unwrap_or(0) >> 20);
    fact("adapt.tier", format!("{} ({} GB)", t(tier.name().0), tier.gigabytes()));
    let (width, height) = output(menu);
    fact("adapt.output", if width == 0 { none() } else { format!("{width}x{height}") });
    fact("adapt.driver", pc.driver.clone().unwrap_or_else(none));
    if let Some(on) = pc.resizable_bar {
        fact("adapt.bar", t(if on { "menu.choice.on" } else { "menu.choice.off" }).to_owned());
    }
    help.facts.push((t("adapt.current").to_owned(), say(&format!("profile.{}", current(menu)), &[]), theme::ACCENT));
    help.effect = Some((t("adapt.estimate").to_owned(), theme::ACCENT));
    let notes: Vec<&str> = plan(menu, profile).map(|plan| plan.notes.iter().map(|note| t(note.key())).collect()).unwrap_or_default();
    if !notes.is_empty() {
        help.status = Some((notes.join(" "), theme::WARN));
    }
    help
}
