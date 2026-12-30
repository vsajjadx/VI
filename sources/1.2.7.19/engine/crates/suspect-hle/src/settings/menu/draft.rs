//! What the player's choices become: prepared first, then applied together, discarded or undone; and the questions
//! asked on the way (a restart, leaving with changes, keeping a change of the screen).

use std::time::{Duration, Instant};

use suspect_ingame_ui::settings::value;
use suspect_ingame_ui::{OverlayHost, SettingId, When};
use suspect_settings_core::own::{OWN, PICTURE_MODE, SECTION};
use suspect_settings_core::presets;
use suspect_settings_core::toml::UnifiedValue;

use super::held::{Failure, WARP};
use super::rows::{self, Page, Press, Row, at_once, is_a_set, of_the_screen, on_page, page_of};
use super::saved::{self, Loose};
use super::view::{Action, DialogView};
use super::words::{label, say, t};
use super::{BACK, CONFIRM, DOWN, LEFT, Menu, NEXT_PAGE, PREV_PAGE, RIGHT, TOGGLE, UP, culprit, reasons, share, stable};
use crate::modules::gameinput::mouse::rebind;
use crate::settings::{OverlaySettings, unified_config};

/// How long a change of the screen waits for the player to keep it.
pub(super) const KEEP_WITHIN: Duration = Duration::from_secs(15);

// ---- Preparing -------------------------------------------------------------------

/// The value `row` shows: the prepared one, else the one held.
pub(super) fn chosen(menu: &Menu, row: Row) -> Option<u16> {
    menu.draft.iter().find(|(of, _)| *of == row).map(|(_, v)| *v).or_else(|| menu.held.value(row))
}

fn vi_limit(menu: &Menu, limits: [u16; 7]) -> u16 {
    let backend = chosen(menu, Row::Engine(SettingId::StreamlineFg)).unwrap_or(4);
    limits.get(usize::from(backend)).copied().unwrap_or_default().saturating_sub(1).min(5)
}

pub(super) fn choices(menu: &Menu, row: Row) -> Vec<u16> {
    let mut list = menu.held.choices(row);
    if row == Row::Engine(SettingId::FrameGen) && let Some(limits) = crate::settings::vi_limits() {
        let max = vi_limit(menu, limits);
        list.retain(|&v| v <= max);
    }
    list
}

pub(super) fn staged(menu: &Menu, row: Row) -> bool {
    menu.draft.iter().any(|(of, _)| *of == row) || loose_text(menu, row).is_some()
}

/// What is prepared for `row`, as the file has it, where that is none of its choices or only its name goes in the file.
pub(super) fn loose_text(menu: &Menu, row: Row) -> Option<String> {
    let at = saved::place(row)?;
    let (_, _, value) = menu.beside.iter().find(|loose| (loose.0, loose.1) == at && saved::counts(loose))?;
    let text = value.as_ref()?.scalar_text()?;
    Some(saved::of_word(row, &text).map_or(text, |v| menu.held.text(row, Some(v))))
}

/// How many changes are prepared.
pub(super) fn prepared(menu: &Menu) -> usize {
    menu.draft.len() + menu.beside.iter().filter(|loose| saved::counts(loose)).count()
}

fn put(menu: &mut Menu, row: Row, v: u16) {
    if menu.held.launcher_only(row) { return; }
    menu.draft.retain(|(of, _)| *of != row);
    // What was prepared for the same key goes, and what the choice takes out of the file.
    let (at, fields) = (saved::place(row), saved::governed(row, v));
    menu.beside.retain(|loose| Some((loose.0, loose.1)) != at && !fields.contains(&(loose.0, loose.1)));
    if menu.held.lock_for(row, v).is_none() && menu.held.value(row) != Some(v) && menu.held.before(row) != Some(v) {
        menu.draft.push((row, v));
    }
}

/// Prepares what no choice of a row stands for, in place of what was prepared for the same keys.
pub(super) fn put_beside(menu: &mut Menu, keys: Vec<Loose>) {
    for loose in keys {
        let at = (loose.0, loose.1);
        menu.draft.retain(|(row, _)| saved::place(*row) != Some(at));
        menu.beside.retain(|other| (other.0, other.1) != at);
        menu.beside.push(loose);
    }
    // What is not told goes with a change that is, not by itself.
    if prepared(menu) == 0 {
        menu.beside.clear();
    }
}

/// The other rows that change with `id`: rows that are two views of one option in the engine, or that one of its
/// switches sets with it. `None` where the engine would refuse the choice.
pub(super) fn linked(menu: &Menu, id: SettingId, v: u16) -> Option<Vec<(SettingId, u16)>> {
    use SettingId::{FrameWarp, MotionBlur, MotionBlurScale, RayReconstruction, Reflex, RrRaw, RtQuality, Upscaler};
    let now = |id: SettingId| chosen(menu, Row::Engine(id));
    Some(match id {
        Upscaler => {
            let mut with = vec![(RayReconstruction, u16::from(v == value::UPSCALER_DLSS_RR))];
            if v != value::UPSCALER_DLSS_RR && staged(menu, Row::Engine(RrRaw)) {
                with.push((RrRaw, value::OFF));
            }
            with
        }
        RayReconstruction if v == value::ON => match now(Upscaler)? {
            value::UPSCALER_DLSS | value::UPSCALER_DLSS_RR => vec![(Upscaler, value::UPSCALER_DLSS_RR)],
            _ => return None,
        },
        RayReconstruction if now(Upscaler) == Some(value::UPSCALER_DLSS_RR) => vec![(Upscaler, value::UPSCALER_DLSS)],
        RrRaw if v == value::ON => {
            let mut with = vec![(Upscaler, value::UPSCALER_DLSS_RR), (RayReconstruction, value::ON)];
            if now(RtQuality) == Some(value::RT_STOCK) {
                with.push((RtQuality, value::RT_CRISP));
            }
            with
        }
        Reflex => vec![(FrameWarp, u16::from(v == WARP))],
        FrameWarp if v == value::ON => vec![(Reflex, WARP)],
        FrameWarp if now(Reflex) == Some(WARP) => vec![(Reflex, value::ON)],
        MotionBlur if v != value::OFF => vec![(MotionBlurScale, v - 1)],
        MotionBlurScale if now(MotionBlur).is_some_and(|blur| blur != value::OFF) => vec![(MotionBlur, v + 1)],
        _ => Vec::new(),
    })
}

/// Prepares `v` for `row`; the value it has already takes what was prepared away.
pub(super) fn stage(menu: &mut Menu, row: Row, v: u16) {
    if menu.held.launcher_only(row) { return; }
    if let Some(lock) = menu.held.lock_for(row, v) {
        menu.note = Some(reasons::of_lock(lock));
        return;
    }
    if let Some(used_by) = key_taken(menu, row, v) {
        menu.note = Some(say("menu.note.key_taken", &[&used_by]));
        return;
    }
    if let Row::Engine(id) = row {
        let Some(with) = linked(menu, id, v) else {
            menu.note = Some(t("running.why.rr_needs_dlss").to_owned());
            return;
        };
        for (id, v) in with {
            put(menu, Row::Engine(id), v);
        }
    }
    put(menu, row, v);
    if row == Row::Engine(SettingId::StreamlineFg) && let Some(limits) = crate::settings::vi_limits() {
        let fg = Row::Engine(SettingId::FrameGen);
        let max = vi_limit(menu, limits);
        if chosen(menu, fg).is_some_and(|value| value > max) {
            put(menu, fg, max);
        }
    }
}

/// The options that are a key of the menu's.
const KEYS: [&str; 3] = ["menu_key", "monitor_key", "compare_key"];

/// The virtual key `v` stands for in `row`, one of [`KEYS`]; `None` for any other row and for no key.
fn key_of(row: Row, v: u16) -> Option<u8> {
    let Row::Own(i) = row else { return None };
    let word = super::words::own_words(&OWN[i]).get(usize::from(v)).copied().filter(|_| KEYS.contains(&OWN[i].key))?;
    OWN[i].number(word).map(|vk| vk as u8).filter(|&vk| vk != 0)
}

/// Who has the key `v` gives one of [`KEYS`] already; `None` for any other row and for a free key.
fn key_taken(menu: &Menu, row: Row, v: u16) -> Option<String> {
    let vk = key_of(row, v)?;
    let mut others = KEYS.into_iter().filter_map(rows::own).filter(|&other| other != row);
    let other = others.find(|&other| chosen(menu, other).and_then(|v| key_of(other, v)) == Some(vk));
    other.map(|other| label(other).to_owned()).or_else(|| used_by_a_bind(row, v))
}

/// The action of the game's that has the key `v` stands for in `row`, one of [`KEYS`].
fn used_by_a_bind(row: Row, v: u16) -> Option<String> {
    let vk = key_of(row, v)?;
    let bind = rebind::binds().iter().position(|key| rebind::keys_of(key).contains(&vk))?;
    Some(label(Row::Bind(bind)).to_owned())
}

/// Prepares every one of `picks` that differs.
pub(super) fn stage_all(menu: &mut Menu, picks: &[(Row, u16)]) {
    for &(row, v) in picks {
        if menu.held.lock(row).is_none() {
            stage(menu, row, v);
        }
    }
    menu.note = None;
}

/// The same for the values of a whole copy of the settings: rows that go together have theirs in it already.
pub(super) fn put_all(menu: &mut Menu, picks: &[(Row, u16)]) {
    for &(row, v) in picks {
        put(menu, row, v);
    }
}

// ---- Applying --------------------------------------------------------------------

/// The order of what is applied together: a set of options before each of them by hand, one that takes fields out before
/// those fields, and what two rows share before the row that asks for it.
pub(super) fn turn(row: Row) -> u8 {
    match row {
        Row::Engine(SettingId::GraphicsPreset) => 0,
        Row::Own(_) if is_a_set(row) => 1,
        Row::Own(i) if presets::GOVERNING.contains(&OWN[i].key) => 2,
        Row::Engine(SettingId::StreamlineFg) if crate::settings::vi_limits().is_some() => 2,
        Row::Engine(SettingId::Upscaler) => 3,
        Row::Engine(SettingId::RayReconstruction) => 4,
        Row::Engine(SettingId::RrRaw) => 6,
        _ => 5,
    }
}

/// What came of applying: how many were, how many of them could not be saved, and the rows that were refused.
#[derive(Default)]
struct Outcome {
    done: usize,
    unsaved: usize,
    refused: Vec<Row>,
}

fn commit(menu: &mut Menu, changes: &[(Row, u16)]) -> Outcome {
    let mut changes = changes.to_vec();
    changes.sort_by_key(|&(row, _)| turn(row));
    let mut outcome = Outcome::default();
    for &(row, v) in &changes {
        match menu.held.apply(row, v) {
            Ok(when) => {
                outcome.done += 1;
                tracing::debug!(?row, v, ?when, "menu: applied");
            }
            Err(Failure::NotSaved) => {
                outcome.done += 1;
                outcome.unsaved += 1;
                tracing::warn!(?row, v, "menu: in force and not saved");
            }
            Err(Failure::Refused) => {
                outcome.refused.push(row);
                tracing::warn!(?row, v, "menu: refused");
            }
        }
    }
    // The file is written later, by a thread: only this says whether it can be.
    if outcome.done > 0 && outcome.unsaved == 0 && !on_disk() {
        outcome.unsaved = outcome.done;
    }
    if outcome.done > 0 {
        menu.watch.restart();
        if changes.iter().any(|&(row, _)| is_a_set(row)) {
            menu.watch.stop();
        }
    }
    menu.held.read();
    menu.follow_switches();
    outcome
}

/// The settings file takes what was changed until now.
pub(super) fn on_disk() -> bool {
    let written = unified_config::flush_unified_writes_sync();
    written.inspect_err(|e| tracing::warn!(%e, "menu: suspect.toml is not written")).is_ok()
}

/// Puts what no choice of a row stands for in the file, after `rows`, for some of them take it out.
fn commit_beside(menu: &mut Menu, keys: &[Loose], rows: &[(Row, u16)], outcome: &mut Outcome) {
    if keys.is_empty() {
        return;
    }
    // The key of one of the rows is told with it.
    let of_a_row = |loose: &Loose| rows.iter().any(|&(row, _)| saved::place(row) == Some((loose.0, loose.1)));
    let n = keys.iter().filter(|loose| saved::counts(loose) && !of_a_row(loose)).count();
    outcome.done += n;
    let written = saved::write(keys);
    if let Err(e) = &written {
        tracing::warn!(%e, "menu: what goes with the options is not saved");
    }
    if outcome.unsaved == 0 && (written.is_err() || !on_disk()) {
        outcome.unsaved = n.max(1);
    }
    menu.watch.restart();
    menu.held.read();
}

/// `row` becomes `v` at once ([`at_once`]).
pub(super) fn change(menu: &mut Menu, row: Row, v: u16) {
    if let Some(lock) = menu.held.lock(row) {
        menu.note = Some(reasons::of_lock(lock));
        return;
    }
    if menu.held.value(row) == Some(v) {
        return;
    }
    let result = menu.held.apply(row, v).and_then(|when| if on_disk() { Ok(when) } else { Err(Failure::NotSaved) });
    menu.watch.restart();
    menu.held.read();
    menu.note = Some(match result {
        Ok(When::Start) => say("menu.note.set_next", &[&label(row), &menu.held.text(row, Some(v))]),
        Ok(_) => say("menu.note.set", &[&label(row), &menu.held.text(row, Some(v))]),
        Err(Failure::NotSaved) => t("menu.note.not_saved").to_owned(),
        Err(Failure::Refused) => say("menu.note.refused", &[&label(row)]),
    });
    menu.forget_undo_of(row);
}

/// The names of what is prepared and waits for the next start.
fn for_the_next_start(menu: &Menu) -> Vec<&'static str> {
    let rows = menu.draft.iter().filter(|&&(row, v)| menu.held.timing(row, v) == When::Start).map(|&(row, _)| label(row));
    let beside = menu.beside.iter().filter(|loose| saved::counts(loose)).filter_map(|(section, key, _)| match saved::row_of(section, key) {
        Some(Row::Engine(id)) if OverlaySettings.timing(id) != When::Start => None,
        // Only the name of the set: what it changes is told by itself.
        Some(row) if is_a_set(row) => None,
        Some(row) => Some(label(row)),
        None => Some(stable::name(key)),
    });
    rows.chain(beside).collect()
}

/// "Apply": asks first where something waits for the next start.
pub(super) fn request_apply(menu: &mut Menu) {
    if prepared(menu) == 0 {
        menu.note = Some(t("menu.note.nothing_staged").to_owned());
    } else if for_the_next_start(menu).is_empty() {
        apply_now(menu);
    } else {
        menu.dialog = Some(Dialog { ask: Ask::Restart, at: 0 });
    }
}

/// The way back from `draft` and `beside`: the rows' values, and what the file has that no choice stands for or that one
/// of them takes out.
fn way_back(menu: &Menu, draft: &[(Row, u16)], beside: &[Loose]) -> (Vec<(Row, u16)>, Vec<Loose>) {
    let file = menu.held.file();
    let in_file = |section: &'static str, key: &'static str| (section, key, file.get(section, key).cloned());
    let (mut rows, mut keys) = (Vec::new(), Vec::new());
    let name = (SECTION, PICTURE_MODE);
    let changed = beside.iter().filter(|loose| saved::counts(loose) && (loose.0, loose.1) != name);
    let more: Vec<_> = changed.map(|&(section, key, _)| (saved::row_of(section, key), section, key)).collect();
    keys.extend(more.iter().filter(|(row, ..)| row.is_none()).map(|&(_, section, key)| in_file(section, key)));
    for row in draft.iter().map(|&(row, _)| row).chain(more.iter().filter_map(|(row, ..)| *row)) {
        // The row's value goes back too: with one in the file that the engine does not take, another is in force.
        keys.extend(saved::loose(file, row));
        rows.extend(menu.held.before(row).map(|v| (row, v)));
    }
    // The name of a picture mode goes back by itself: as the choice of its row it would write its whole set.
    if beside.iter().any(|loose| (loose.0, loose.1) == name) {
        keys.push((SECTION, PICTURE_MODE, Some(UnifiedValue::from(presets::picture_mode_in(file)))));
    }
    keys.extend(beside.iter().filter(|loose| !saved::counts(loose)).map(|&(section, key, _)| in_file(section, key)));
    let fields = draft.iter().flat_map(|&(row, v)| saved::governed(row, v));
    keys.extend(fields.map(|&(section, key)| in_file(section, key)).filter(|(.., value)| value.is_some()));
    (rows, keys)
}

/// Applies what is prepared; a change of the screen in force is then to be kept within [`KEEP_WITHIN`]. `false` if the
/// file did not take it.
fn apply_now(menu: &mut Menu) -> bool {
    let (draft, beside) = (std::mem::take(&mut menu.draft), std::mem::take(&mut menu.beside));
    let (before, before_beside) = way_back(menu, &draft, &beside);
    let screen: Vec<(Row, u16)> =
        draft.iter().filter(|&&(row, v)| of_the_screen(row) && menu.held.timing(row, v) != When::Start).map(|&(row, _)| row).filter_map(|row| Some((row, menu.held.value(row)?))).collect();
    let mut outcome = commit(menu, &draft);
    commit_beside(menu, &beside, &draft, &mut outcome);
    menu.note = Some(if let Some(&row) = outcome.refused.first() {
        say("menu.note.refused", &[&label(row)])
    } else if outcome.unsaved > 0 {
        t("menu.note.not_saved").to_owned()
    } else {
        say("menu.note.applied", &[&outcome.done])
    });
    // What was not taken stays prepared: it is told apart and can be tried again.
    menu.draft = draft.iter().filter(|(row, _)| outcome.refused.contains(row)).copied().collect();
    // Where nothing was taken, what there was to undo still is.
    if outcome.done > 0 || !beside.is_empty() {
        // Putting a set back does not undo what it wrote.
        (menu.undo, menu.undo_beside) = if draft.iter().any(|&(row, _)| is_a_set(row)) {
            (Vec::new(), Vec::new())
        } else {
            (before.into_iter().filter(|(row, _)| !outcome.refused.contains(row)).collect(), before_beside)
        };
    }
    let screen: Vec<_> = screen.into_iter().filter(|(row, _)| !outcome.refused.contains(row)).collect();
    if !screen.is_empty() {
        menu.dialog = Some(Dialog { ask: Ask::Keep { until: Instant::now() + KEEP_WITHIN, back: screen }, at: 0 });
    }
    outcome.unsaved == 0
}

/// Applies `picks` at once, of which none waits for the next start; they can be undone as any others. `false` if one was
/// refused or could not be saved: the note says it.
pub(super) fn keep(menu: &mut Menu, picks: &[(Row, u16)]) -> bool {
    stage_all(menu, picks);
    prepared(menu) > 0 && apply_now(menu) && menu.draft.is_empty()
}

// ---- The actions under the rows ----------------------------------------------------

const ACTIONS: usize = 4;

pub(super) fn actions(menu: &Menu) -> Vec<Action> {
    let draft = prepared(menu) > 0;
    let undo = !draft && can_undo(menu);
    let action = |text, usable, main| Action { text, usable, main };
    vec![
        action(t("menu.action.apply"), draft, true),
        if undo { action(t("menu.action.undo"), true, false) } else { action(t("menu.action.discard"), draft, false) },
        action(t("menu.action.reset"), true, false),
        action(t("menu.action.stable"), menu.has_stable, false),
    ]
}

fn can_undo(menu: &Menu) -> bool {
    !menu.undo.is_empty() || !menu.undo_beside.is_empty()
}

pub(super) fn act(menu: &mut Menu, i: usize) {
    menu.note = None;
    match i {
        0 => request_apply(menu),
        1 if prepared(menu) > 0 => {
            menu.draft.clear();
            menu.beside.clear();
            menu.note = Some(t("menu.note.discarded").to_owned());
        }
        1 if can_undo(menu) => {
            let (undo, beside) = (std::mem::take(&mut menu.undo), std::mem::take(&mut menu.undo_beside));
            let mut outcome = commit(menu, &undo);
            commit_beside(menu, &beside, &undo, &mut outcome);
            menu.note = Some(if outcome.unsaved > 0 { t("menu.note.not_saved").to_owned() } else { say("menu.note.undone", &[&outcome.done]) });
        }
        1 => menu.note = Some(t("menu.note.nothing_staged").to_owned()),
        2 => menu.dialog = Some(Dialog { ask: Ask::Reset, at: 0 }),
        _ => menu.note = Some(prepare_stable(menu)),
    }
}

/// Prepares the last stable settings in place of what was prepared, and says what came of it.
fn prepare_stable(menu: &mut Menu) -> String {
    let Some(stable) = stable::read(menu) else { return t("menu.note.no_stable").to_owned() };
    menu.draft.clear();
    menu.beside.clear();
    put_all(menu, &stable.picks);
    put_beside(menu, stable.beside);
    match prepared(menu) {
        0 => t("menu.note.stable_same").to_owned(),
        n => say("menu.note.staged", &[&n]),
    }
}

/// Action `bar` has the focus.
pub(super) fn act_on_bar(menu: &mut Menu, bar: usize, held: u32) {
    if held & LEFT != 0 {
        menu.bar = Some((bar + ACTIONS - 1) % ACTIONS);
    } else if held & RIGHT != 0 {
        menu.bar = Some((bar + 1) % ACTIONS);
    } else if held & (UP | DOWN) != 0 {
        menu.bar = None;
        let last = menu.rows().len().saturating_sub(1);
        menu.set_cursor(if held & UP != 0 { last } else { 0 });
    } else if held & (PREV_PAGE | NEXT_PAGE) != 0 {
        menu.bar = None;
        menu.step_page(held & NEXT_PAGE != 0);
    } else if held & CONFIRM != 0 {
        act(menu, bar);
    } else if held & BACK != 0 {
        menu.bar = None;
    }
}

/// Something to press was.
pub(super) fn press_row(menu: &mut Menu, press: Press) {
    menu.note = Some(match press {
        Press::SavePreset => match crate::settings::OverlaySettings.export_preset() {
            Ok(name) => {
                menu.held.read();
                say("menu.note.preset_saved", &[&name.as_str()])
            }
            Err(_) => t("menu.note.preset_not_saved").to_owned(),
        },
        Press::ShareCopy => share::copy(menu),
        Press::SharePaste => share::paste(menu),
        // Through the engine's overlay, which says how it ends.
        Press::Bundle if suspect_gpu::overlay::ingame::bug_bundle_key() => t("menu.note.bundle_asked").to_owned(),
        Press::Bundle => t("menu.note.bundle_refused").to_owned(),
        Press::TestToast => match crate::settings::OverlaySettings.trigger_test_achievement_toast() {
            Ok(()) => t("menu.note.toast_shown").to_owned(),
            Err(_) => t("menu.why.achievements_off").to_owned(),
        },
        Press::ExitGame => {
            menu.dialog = Some(Dialog { ask: Ask::Exit, at: 1 });
            return;
        }
        Press::ResetKeys => {
            reset_controls(menu);
            return;
        }
        Press::Culprit => return culprit::ask(menu),
    });
}

fn reset_controls(menu: &mut Menu) {
    let rows = on_page(Page::Controls, false, 0);
    let result = menu.held.reset_controls(&rows);
    menu.held.read();
    menu.note = Some(t(if result.is_ok() && on_disk() { "menu.note.controls_default" } else { "menu.note.not_saved" }).to_owned());
}

// ---- The questions -----------------------------------------------------------------

#[derive(Debug)]
pub(super) enum Ask {
    /// Some prepared changes wait for the next start.
    Restart,
    /// The menu is being closed with prepared changes.
    Leave,
    /// A change of the screen is in force; it goes back at `until`.
    Keep { until: Instant, back: Vec<(Row, u16)> },
    Reset,
    Exit,
}

#[derive(Debug)]
pub(super) struct Dialog {
    pub(super) ask: Ask,
    /// The button with the focus.
    pub(super) at: usize,
}

impl Ask {
    fn buttons(&self) -> Vec<&'static str> {
        match self {
            Ask::Restart => vec![t("menu.ask.save"), t("menu.ask.back")],
            Ask::Leave => vec![t("menu.ask.apply_close"), t("menu.ask.discard_close"), t("menu.ask.go_on")],
            Ask::Keep { .. } => vec![t("menu.ask.keep"), t("menu.ask.revert")],
            Ask::Reset => vec![t("menu.ask.reset_page"), t("menu.ask.reset_all"), t("menu.ask.back")],
            Ask::Exit => vec![t("menu.ask.exit_yes"), t("menu.ask.back")],
        }
    }

    /// The button that Escape and B press.
    fn way_out(&self) -> usize {
        match self {
            Ask::Restart | Ask::Keep { .. } | Ask::Exit => 1,
            Ask::Leave | Ask::Reset => 2,
        }
    }
}

/// How many buttons the question has, 0 without one.
pub(super) fn buttons(menu: &Menu) -> usize {
    menu.dialog.as_ref().map_or(0, |d| d.ask.buttons().len())
}

pub(super) fn dialog_view(menu: &Menu) -> Option<DialogView> {
    let d = menu.dialog.as_ref()?;
    let (title, about) = match &d.ask {
        Ask::Restart => {
            let rows = for_the_next_start(menu);
            let names: Vec<&str> = rows.iter().take(5).copied().collect();
            let more = if rows.len() > names.len() { "..." } else { "" };
            (say("menu.ask.restart", &[&rows.len()]), say("menu.ask.restart.saved", &[&format!("{}{more}", names.join(", "))]))
        }
        Ask::Leave => (say("menu.ask.leave", &[&prepared(menu)]), t("menu.ask.leave.about").to_owned()),
        Ask::Keep { until, .. } => {
            let left = until.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32;
            (t("menu.ask.keep_title").to_owned(), say("menu.ask.keep.about", &[&left]))
        }
        Ask::Reset => (t("menu.ask.reset").to_owned(), t("menu.ask.reset.about").to_owned()),
        Ask::Exit => (t("menu.ask.exit").to_owned(), t("menu.ask.exit.about").to_owned()),
    };
    Some(DialogView { title, about, buttons: d.ask.buttons(), at: d.at })
}

pub(super) fn act_on_dialog(menu: &mut Menu, held: u32) {
    let Some(d) = &mut menu.dialog else { return };
    let n = d.ask.buttons().len();
    if held & (LEFT | UP) != 0 {
        d.at = (d.at + n - 1) % n;
    } else if held & (RIGHT | DOWN) != 0 {
        d.at = (d.at + 1) % n;
    } else if held & CONFIRM != 0 {
        let at = d.at;
        press(menu, at);
    } else if held & BACK != 0 {
        let out = d.ask.way_out();
        press(menu, out);
    }
}

/// Button `i` of the question.
pub(super) fn press(menu: &mut Menu, i: usize) {
    let Some(d) = menu.dialog.take() else { return };
    match (d.ask, i) {
        (Ask::Restart, 0) => {
            apply_now(menu);
        }
        (Ask::Leave, 0) => {
            // Something refused or not saved, or a change of the screen to keep: the menu stays and says it.
            if apply_now(menu) && menu.draft.is_empty() && menu.dialog.is_none() {
                menu.close_with(CONFIRM);
            }
        }
        (Ask::Leave, 1) => menu.close_with(CONFIRM),
        (Ask::Keep { .. }, 0) => menu.note = Some(t("menu.note.kept").to_owned()),
        (Ask::Keep { back, .. }, _) => put_back(menu, &back),
        (Ask::Reset, 0) if menu.page == Page::Controls => reset_controls(menu),
        (Ask::Reset, 0 | 1) => reset(menu, i == 0),
        (Ask::Exit, 0) => {
            menu.close_with(CONFIRM);
            crate::settings::OverlaySettings.exit_game();
        }
        _ => {}
    }
}

/// Prepares the default of every row of the category, or of all but the keys and of what a set wrote that no row has;
/// what is taken at once goes back at once.
fn reset(menu: &mut Menu, only_page: bool) {
    let page = menu.page;
    let rows: Vec<Row> = match page {
        Page::Achievements if only_page => menu.rows(),
        _ => rows::options().filter(|&row| if only_page { page_of(row) == Some(page) } else { !at_once(row) }).collect(),
    };
    let mut picks: Vec<(Row, u16)> = rows.into_iter().filter(|&row| !menu.held.launcher_only(row)).filter_map(|row| Some((row, menu.held.default_of(row)?))).collect();
    let mode = picks.iter().position(|&(row, _)| is_a_set(row)).map(|i| picks.remove(i));
    let (now, later): (Vec<_>, Vec<_>) = picks.into_iter().partition(|&(row, _)| at_once(row));
    let now: Vec<_> = now.into_iter().filter(|&(row, v)| menu.held.lock(row).is_none() && menu.held.value(row) != Some(v)).collect();
    let now = if now.is_empty() { Outcome::default() } else { commit(menu, &now) };
    stage_all(menu, &later);
    // The default of the menu's key or of the monitor's may be the other's until both are prepared: the two together
    // never clash, one of them alone may.
    let keys: Vec<_> = ["monitor_key", "menu_key"].into_iter().filter_map(rows::own).filter_map(|key| later.iter().copied().find(|(row, _)| *row == key)).collect();
    if keys.iter().all(|&(row, v)| menu.held.lock(row).is_none() && used_by_a_bind(row, v).is_none()) {
        keys.iter().for_each(|&(row, v)| put(menu, row, v));
    }
    // The comparison's may be one that they had until now.
    let compare = rows::own("compare_key").and_then(|key| later.iter().copied().find(|(row, _)| *row == key));
    if let Some((row, v)) = compare.filter(|&(row, v)| key_taken(menu, row, v).is_none()) {
        put(menu, row, v);
    }
    if !only_page {
        menu.beside.clear();
    }
    // The mode in force goes by its name alone: as the choice of its row, nothing of this could be undone.
    if let Some((row, v)) = mode.filter(|&(row, _)| menu.held.lock(row).is_none()) {
        match presets::picture_mode_in(menu.held.file()) {
            "custom" => put(menu, row, v),
            _ => put_beside(menu, vec![stable::mode_name("custom")]),
        }
    }
    if !only_page {
        let defaults = stable::defaults(menu);
        put_beside(menu, defaults);
    }
    menu.note = Some(match (prepared(menu), now.done) {
        _ if now.unsaved > 0 => t("menu.note.not_saved").to_owned(),
        (0, 0) => t("menu.note.already_default").to_owned(),
        (0, done) => say("menu.note.applied", &[&done]),
        (n, _) => say("menu.note.staged", &[&n]),
    });
}

fn put_back(menu: &mut Menu, back: &[(Row, u16)]) {
    let _ = commit(menu, back);
    back.iter().for_each(|&(row, _)| menu.forget_undo_of(row));
    menu.note = Some(t("menu.note.reverted").to_owned());
}

/// At each poll: a change of the screen nobody kept goes back. `true` if it did.
pub(super) fn tick(menu: &mut Menu, now: Instant) -> bool {
    let over = matches!(&menu.dialog, Some(Dialog { ask: Ask::Keep { until, .. }, .. }) if now >= *until);
    if over {
        press(menu, 1);
    }
    over
}

/// The menu's key, or Escape with nothing else to leave: closes, unless something prepared would be lost unsaid.
/// The key again at that question closes without it.
pub(super) fn leave(menu: &mut Menu, sources: u32) {
    match menu.dialog.take().map(|d| d.ask) {
        Some(Ask::Leave) if sources == TOGGLE => return menu.close_with(sources),
        Some(Ask::Keep { back, .. }) => put_back(menu, &back),
        _ => {}
    }
    menu.leave_row();
    if prepared(menu) == 0 {
        menu.close_with(sources);
    } else {
        menu.dialog = Some(Dialog { ask: Ask::Leave, at: 0 });
    }
}
