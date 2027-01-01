//! What the panel shows for the menu as it stands: the header, the side bar, the rows of the category and what the
//! selected one does.

use suspect_gpu::metrics;
use suspect_gpu::overlay::suspect::scene::{Rgb, Scene};
use suspect_gpu::overlay::suspect::theme;
use suspect_gpu::running;
use suspect_gpu::vramzones::Zone;
use suspect_ingame_ui::settings::{Control as Kind, value};
use suspect_ingame_ui::{Settings, Truth, When};

use super::reasons::{self, Reason, standing, why_not};
use super::rows::{self, Notice, Page, Press, Row, def_of, group_of};
use super::view::{self, Control, Help, RowView, Shown, Tag, View};
use super::words::{self, about, keys, label, say, t};
use super::{Device, Menu, bench, compare, culprit, draft, mods, optimize, tuner, when_words};
use crate::modules::gameinput::mouse::rebind;

/// A list of levels: it ends at its ends and the mouse drags it.
pub(super) fn is_level(row: Row) -> bool {
    match row {
        Row::Engine(id) => id.spec().control == Kind::Slider,
        Row::Notice(notice) => notice == Notice::Volume,
        _ => false,
    }
}

fn is_switch(menu: &Menu, row: Row) -> bool {
    match row {
        Row::Engine(id) => id.spec().control == Kind::Toggle,
        Row::Own(i) => matches!(suspect_settings_core::own::OWN[i].kind, suspect_settings_core::registry::Kind::Bool),
        Row::Notice(_) => super::draft::choices(menu, row).len() == 2,
        _ => false,
    }
}

/// The menu as it stands, drawn.
pub(super) fn scene(menu: &mut Menu) -> Scene {
    let list = menu.rows();
    // The list scrolls to the cursor, however it moved; a list that became shorter keeps it inside.
    let at = menu.cursor().min(list.len().saturating_sub(1));
    menu.set_cursor(at);
    let groups: Vec<Option<&'static str>> = list.iter().map(|&row| group(menu, row)).collect();
    let starts: Vec<bool> = groups.iter().map(Option::is_some).collect();
    let top = &mut menu.top[menu.page as usize];
    let (first, count) = view::window(&starts, *top, at);
    *top = first;
    let shown: Vec<Row> = list.iter().skip(first).take(count).copied().collect();
    let prepared = reasons::as_prepared(menu);
    let truth = reasons::truth(menu);
    let all = Standing { settings: prepared, truth };

    let mut view = frame(menu, list.len(), first);
    view.rows = shown
        .iter()
        .enumerate()
        .map(|(slot, &row)| RowView {
            // The first one shown is under the name of its group too, however far up that one starts.
            group: if slot == 0 { groups.iter().take(first + 1).rev().find_map(|group| *group) } else { groups[first + slot] },
            ..row_view(menu, row, first + slot == at && menu.bar.is_none(), &all)
        })
        .collect();
    if let Some(&row) = list.get(at) {
        view.help = help(menu, row, &all);
    }
    let bits = |of: &dyn Fn(usize) -> bool| (0..shown.len()).filter(|&slot| of(slot)).fold(0, |bits, slot| bits | 1 << slot);
    menu.shown = Shown {
        categories: view.categories.len(),
        rows: view.rows.len(),
        buttons: draft::buttons(menu),
        heads: bits(&|slot| view.rows[slot].group.is_some()),
        levels: bits(&|slot| is_level(shown[slot])),
        arrows: bits(&|slot| view.rows[slot].arrows),
        long: bits(&|slot| view::is_long(&view.rows[slot])),
        actions: Shown::letters(&view.actions),
    };
    view::draw(&view, menu.shown)
}

/// The name of the group that starts at `row`, those of the lists the player makes among them.
fn group(menu: &Menu, row: Row) -> Option<&'static str> {
    match row {
        Row::Mod(line) => mods::group(menu, line),
        Row::Medal(0) => Some(t("menu.group.achievements")),
        Row::Tune(optimize::Line::Auto(tuner::Line::Target)) => Some(t("tune.group")),
        Row::Tune(optimize::Line::Profile) => Some(t("adapt.title")),
        Row::Tune(optimize::Line::Item(0)) => Some(t("adapt.changes")),
        Row::Bench(bench::Line::Compare) => Some(t("compare.group")),
        Row::Bench(bench::Line::Scene) => Some(t("bench.title")),
        Row::Bench(bench::Line::Result(0)) => Some(t("bench.results")),
        _ => group_of(row).map(t),
    }
}

/// The engine's values with what is prepared, and what it makes of them on this PC.
struct Standing {
    settings: Settings,
    truth: Option<Truth>,
}

/// The side bar, header, actions and hints: what every category shows.
fn frame(menu: &Menu, total: usize, first: usize) -> View {
    let def = def_of(menu.page);
    let waiting = rows::options().filter(|&row| menu.held.pending(row)).count();
    View {
        live: live(),
        chain: chain(menu),
        pending: if menu.page == Page::Mods {
            let n = mods::pending_count(menu);
            (n > 0).then(|| format!("Queued mod changes: {n}"))
        } else { (waiting > 0).then(|| format!("{}: {waiting}", t("menu.restart_needed"))) },
        categories: menu.held.pages().map(|def| (def.icon, t(def.name), def.page == menu.page)).collect(),
        title: t(def.name),
        about_title: t(def.about),
        total,
        selected: menu.bar.is_none().then(|| menu.cursor()),
        first,
        actions: if menu.page == Page::Mods { Vec::new() } else { draft::actions(menu) },
        action: menu.bar,
        note: menu.note.clone().or_else(|| {
            if menu.page == Page::Mods { return Some("Mod choices are saved immediately for the next launch.".into()); }
            let n = draft::prepared(menu);
            (n > 0).then(|| say("menu.note.waiting", &[&n]))
        }),
        hints: hints(menu),
        dialog: draft::dialog_view(menu),
        ..View::default()
    }
}

/// The generated frames a second and the multiplier reached ("40  ×2.0"), counted over the same second as the title's
/// own; one figure, for the header's room on a narrow screen. A dash where the generator does not count what it
/// presents, "-" before a second was counted.
fn generated_figure(generation: Option<metrics::Generation>) -> (&'static str, String, Rgb) {
    let label = t("perf.fg_generated");
    match generation.map(|g| (g.generated_fps, g.multiplier)) {
        Some((Some(fps), Some(times))) => (label, format!("{fps:.0}  \u{00D7}{times:.1}"), theme::ACCENT),
        Some((Some(fps), None)) => (label, format!("{fps:.0}"), theme::ACCENT),
        Some(_) => (label, "\u{2014}".to_owned(), theme::DIM),
        None => (label, "-".to_owned(), theme::DIM),
    }
}

/// The last second as it was measured, and the card's memory now, for the header. The rate is the title's own.
fn live() -> Vec<(&'static str, String, Rgb)> {
    // VI already draws one measured rate at the top of the output.
    if crate::settings::vi_limits().is_some() {
        return Vec::new();
    }
    let mut out = match metrics::last_second() {
        Some(second) => vec![("FPS", format!("{:.0}", second.fps), theme::WHITE), ("ms", format!("{:.1}", second.ms), theme::WHITE)],
        None => vec![("FPS", t("perf.no_data").to_owned(), theme::DIM)],
    };
    if suspect_gpu::dlssfg::generating().is_some() {
        // In place of the frame's time: with both, a narrow screen has them over the name.
        out.truncate(1);
        out.push(generated_figure(metrics::generation()));
    }
    let vram = metrics::vram();
    let colour = match metrics::zone_of(vram).0 {
        Zone::Critical => theme::ERROR,
        Zone::Recycle | Zone::Reduce => theme::WARN,
        _ => theme::WHITE,
    };
    let gb = |bytes: u64| bytes as f64 / f64::from(1 << 30);
    if let Some((used, budget)) = vram {
        out.push(("VRAM", format!("{:.1} / {:.1} GB", gb(used), gb(budget)), colour));
    }
    out
}

/// How the picture is made this run: the size the scene is drawn at, what upscales it and the size of the output.
fn chain(menu: &Menu) -> Vec<(String, Rgb)> {
    use suspect_gpu::dlss;
    let upscaler = match dlss::effective_upscaler() {
        dlss::DLSS => Some("DLSS"),
        dlss::DLSS_RR => Some("DLSS RR"),
        dlss::FSR => Some("FSR"),
        dlss::XESS => Some("XeSS"),
        dlss::DITTO => Some("DittoSR"),
        _ => None,
    };
    // Only an upscaler of ours tells its sizes.
    let sizes = dlss::dispatched_sizes().filter(|_| upscaler.is_some());
    let (w, h) = sizes.map_or(menu.held.output, |[_, _, w, h]| (w, h));
    let mut out: Vec<(String, Rgb)> = sizes.into_iter().map(|[w, h, ..]| (format!("{w}x{h}"), theme::TEXT)).collect();
    out.extend(upscaler.map(|name| (name.to_owned(), theme::ACCENT)));
    if w > 0 {
        out.push((format!("{w}x{h}"), theme::WHITE));
    }
    out
}

/// The keys that work now, of the device the player last used.
fn hints(menu: &Menu) -> Vec<(&'static str, &'static str)> {
    let pad = menu.device == Device::Pad;
    let by = |pad_key: &'static str, key: &'static str| if pad { pad_key } else { key };
    let confirm = by("A", "Enter");
    let back = by("B", "Esc");
    let arrows = "\u{2190} \u{2192}";
    let menu_key = super::super::own::get("menu_key");
    if compare::is_running(menu) {
        return vec![(back, t("menu.hint.cancel"))];
    }
    if menu.rebind.is_some() {
        return vec![(t("menu.key.any"), t("menu.hint.bind")), ("Esc", t("menu.hint.cancel")), (t("menu.key.delete"), t("menu.hint.clear"))];
    }
    if bench::is_typing(menu) || mods::is_typing(menu) {
        return vec![("A-Z  0-9", t("menu.hint.type")), ("Enter", t("menu.hint.set")), ("Esc", t("menu.hint.cancel"))];
    }
    if menu.dialog.is_some() || menu.edit.is_some() {
        return vec![(arrows, t("menu.hint.choose")), (confirm, t("menu.hint.set")), (back, t("menu.hint.cancel"))];
    }
    if menu.device == Device::Mouse {
        return vec![
            (t("menu.key.click"), t("menu.hint.change")),
            (t("menu.key.wheel"), t("menu.hint.move")),
            (t("menu.key.right_click"), t("menu.hint.back")),
            (menu_key, t("menu.hint.close")),
        ];
    }
    let mut hints = vec![
        ("\u{2191} \u{2193}", t("menu.hint.move")),
        (arrows, t("menu.hint.change")),
        (by("LB RB", "Tab"), t("menu.hint.tab")),
        (confirm, t("menu.hint.choose")),
        (by("B", menu_key), t("menu.hint.close")),
    ];
    // Only while there is something to apply or to discard.
    if draft::prepared(menu) > 0 {
        hints.extend([(by("X", t("menu.key.space")), t("menu.hint.apply")), (by("Y", t("menu.key.backspace")), t("menu.hint.discard"))]);
    } else if menu.page == Page::Mods {
        hints.extend([(by("X", t("menu.key.space")), "Browse top"), (by("Y", t("menu.key.backspace")), "Clear filters")]);
    }
    hints
}

fn control(menu: &Menu, row: Row, v: Option<u16>) -> Control {
    if is_level(row) {
        let choices = super::draft::choices(menu, row);
        let at = v.and_then(|v| choices.iter().position(|c| *c == v)).unwrap_or(0);
        return Control::Level(at as f32 / choices.len().saturating_sub(1).max(1) as f32);
    }
    if is_switch(menu, row) {
        return Control::Switch(v == Some(value::ON));
    }
    match row {
        Row::Press(_) => Control::Button,
        Row::Medal(i) => menu.held.medal(i).filter(|medal| !medal.unlocked()).map_or(Control::Words, |medal| Control::Share(f32::from(medal.percent) / 100.0)),
        _ => Control::Words,
    }
}

fn row_view(menu: &Menu, row: Row, selected: bool, all: &Standing) -> RowView {
    match row {
        Row::Medal(i) => return medal_view(menu, i),
        Row::Tune(line) => return optimize::row_view(menu, line),
        Row::Bench(line) => return bench::row_view(menu, line),
        Row::Mod(line) => return mods::row_view(menu, line),
        _ => {}
    }
    let edit = menu.edit.filter(|_| selected);
    let v = edit.or_else(|| draft::chosen(menu, row));
    let listening = selected && menu.rebind.is_some();
    let value = match row {
        Row::Press(_) => t("menu.value.press_enter").to_owned(),
        _ if listening => t("menu.value.press_key").to_owned(),
        _ => draft::loose_text(menu, row).filter(|_| edit.is_none()).unwrap_or_else(|| menu.held.text(row, v)),
    };
    let staged = draft::staged(menu, row);
    let locked = menu.held.lock(row).is_some();
    let why = why_not(menu, row, &all.settings, all.truth.as_ref());
    let control = control(menu, row, v);
    RowView {
        label: label(row).to_owned(),
        value,
        tag: tag(menu, row, locked, staged, why.as_ref()),
        arrows: !locked && !matches!(control, Control::Level(_)) && !super::draft::choices(menu, row).is_empty(),
        control,
        editing: edit.is_some() || listening,
        staged,
        quiet: locked || why.is_some_and(|why| why.marked),
        group: None,
    }
}

/// What stands out of a row: fixed, prepared, without effect, or waiting for the next start.
fn tag(menu: &Menu, row: Row, locked: bool, staged: bool, why: Option<&Reason>) -> Option<Tag> {
    if locked {
        return Some((t("menu.badge.locked"), theme::DIM));
    }
    if staged {
        let start = draft::chosen(menu, row).is_some_and(|v| menu.held.timing(row, v) == When::Start);
        return Some(if start { (t("menu.badge.restart"), theme::WARN) } else { (t("menu.tag.staged"), theme::ACCENT) });
    }
    match why {
        Some(Reason { cannot: true, marked: true, .. }) => return Some((t("menu.badge.unavailable"), theme::WARN)),
        Some(Reason { marked: true, .. }) => return Some((t("menu.badge.no_effect"), theme::DIM)),
        _ => {}
    }
    menu.held.pending(row).then(|| (t("menu.badge.pending"), theme::WARN))
}

fn effect(when: When) -> (String, Rgb) {
    let colour = match when {
        When::Now => theme::ACCENT,
        When::Reset => theme::ACCENT_DEEP,
        When::Start => theme::WARN,
    };
    (when_words(when).to_owned(), colour)
}

/// What the selected row does, where it stands and when a change applies.
fn help(menu: &Menu, row: Row, all: &Standing) -> Help {
    match row {
        Row::Medal(i) => return medal_help(menu, i),
        Row::Bind(i) => return bind_help(menu, row, i, all),
        Row::Press(Press::Culprit) => return culprit::help(menu),
        Row::Press(_) => return Help { name: label(row).to_owned(), about: about(row), ..Help::default() },
        Row::Tune(line) => return optimize::help(menu, line),
        Row::Bench(line) => return bench::help(menu, line),
        Row::Mod(line) => return mods::help(menu, line),
        _ => {}
    }
    let held = &menu.held;
    let mut facts = Vec::new();
    let mut fact = |key: &'static str, value: String, colour| facts.push((t(key).to_owned(), value, colour));
    if held.pending(row) {
        fact("menu.fact.active", held.text(row, held.running(row)), theme::WHITE);
        fact("menu.fact.saved", held.text(row, held.value(row)), theme::WARN);
    } else {
        fact("menu.fact.active", held.text(row, held.value(row)), theme::WHITE);
    }
    if draft::staged(menu, row) {
        let to = draft::loose_text(menu, row).unwrap_or_else(|| held.text(row, draft::chosen(menu, row)));
        fact("menu.fact.staged", to, theme::ACCENT);
    }
    let mut sentence = None;
    if let Some((words, colour)) = reasons::running_now(menu, row) {
        let (line, whole) = running_line(words);
        fact("menu.fact.running", line, colour);
        sentence = whole;
    }
    if let Some(v) = held.default_of(row) {
        fact("menu.fact.default", held.text(row, Some(v)), theme::TEXT);
    }
    if let Some(advice) = optimize::advice_for(menu, row) {
        fact("menu.fact.advice", advice, theme::ACCENT);
    }
    let lock = held.lock(row);
    let to = menu.edit.or_else(|| draft::chosen(menu, row)).unwrap_or(0);
    let reason = lock.map(|lock| (reasons::of_lock(lock), theme::DIM)).or_else(|| {
        let why = why_not(menu, row, &all.settings, all.truth.as_ref())?;
        Some((why.text, if why.cannot { theme::WARN } else { theme::TEXT }))
    });
    let status = match row {
        Row::Engine(id) => standing(id),
        Row::Notice(_) if !held.achievements.external_mod.as_str().is_empty() => {
            say("menu.status.achievements_mod", &[&held.achievements.external_mod.as_str()])
        }
        _ => String::new(),
    };
    // A bare "No." says less than the value above it.
    let status = Some((status, theme::DIM)).filter(|(text, _)| text.split_whitespace().count() > 1);
    let (reason, status) = with_sentence(sentence, reason, status);
    Help {
        name: label(row).to_owned(),
        about: about(row),
        // Under the rows there is no room for a reason and the engine's own words too: these go on the card.
        card: reason.is_some() && status.is_some(),
        facts,
        effect: lock.is_none().then(|| effect(held.timing(row, to))),
        status,
        reason,
        ..Help::default()
    }
}

/// What the line of what runs says for `words`, and the words themselves where they are a sentence, which it would cut.
pub(super) fn running_line(words: String) -> (String, Option<String>) {
    if running::is_a_sentence(&words) { (t("menu.choice.on").to_owned(), Some(words)) } else { (words, None) }
}

type Said = Option<(String, Rgb)>;

/// The reason and the status with a technology's own `sentence`: under the rows, or on the card where a reason is there
/// already, in place of the engine's words.
pub(super) fn with_sentence(sentence: Option<String>, reason: Said, status: Said) -> (Said, Said) {
    match sentence.map(|words| (words, theme::WARN)) {
        None => (reason, status),
        said if reason.is_none() => (said, status),
        said => (reason, said),
    }
}

fn bind_help(menu: &Menu, row: Row, i: usize, all: &Standing) -> Help {
    let action = rebind::binds().get(i).copied().unwrap_or_default();
    let effect = if menu.rebind.is_some() {
        (t("menu.effect.listening").to_owned(), theme::WARN)
    } else {
        (say("menu.effect.bind", &[&keys(&rebind::default_keys(action))]), theme::ACCENT)
    };
    let reason = why_not(menu, row, &all.settings, all.truth.as_ref()).map(|why| (why.text, theme::TEXT));
    Help {
        name: label(row).to_owned(),
        about: about(row),
        effect: Some(effect),
        status: Some((t("menu.effect.controls").to_owned(), theme::DIM)),
        reason,
        ..Help::default()
    }
}

// ---- The achievements ----------------------------------------------------------------

fn medal_view(menu: &Menu, i: usize) -> RowView {
    let Some(medal) = menu.held.medal(i) else { return RowView::default() };
    let masked = medal.masked(menu.held.achievements.settings.hide_secrets);
    let value = match medal.unlocked() {
        true if medal.unlocked_date.as_str().is_empty() => t("menu.choice.unlocked_one").to_owned(),
        true => medal.unlocked_date.as_str().to_owned(),
        false if medal.max_value > 1 && !masked => format!("{} / {}", medal.current_value(), medal.max_value),
        false => t("menu.choice.locked_one").to_owned(),
    };
    RowView {
        label: if masked { t("notice.secret").to_owned() } else { medal.title.as_str().to_owned() },
        value,
        control: control(menu, Row::Medal(i), None),
        quiet: !medal.unlocked(),
        ..RowView::default()
    }
}

fn medal_help(menu: &Menu, i: usize) -> Help {
    let all = &menu.held.achievements;
    let Some(medal) = menu.held.medal(i) else { return Help::default() };
    let masked = medal.masked(all.settings.hide_secrets);
    let tier = words::t(crate::achievements::tier_key(medal.tier));
    let mut facts = vec![
        (t("notice.fact.score").to_owned(), format!("{} G", medal.gamerscore), theme::WHITE),
        (t("notice.fact.tier").to_owned(), tier.to_owned(), theme::TEXT),
        (t("notice.fact.progress").to_owned(), format!("{}%", medal.percent.min(100)), theme::ACCENT),
        (t("notice.fact.unlocked").to_owned(), format!("{} / {}", all.unlocked_base, all.total_base), theme::TEXT),
        (t("notice.fact.total").to_owned(), format!("{} / {} G", all.earned_gamerscore, all.total_gamerscore), theme::TEXT),
    ];
    if medal.imported {
        facts.push((t("notice.fact.imported").to_owned(), t("menu.choice.on").to_owned(), theme::DIM));
    }
    Help {
        name: if masked { t("notice.secret").to_owned() } else { medal.title.as_str().to_owned() },
        about: if masked { t("notice.secret.about").to_owned() } else { medal.description.as_str().to_owned() },
        card: true,
        facts,
        ..Help::default()
    }
}

#[cfg(test)]
pub(super) fn text_of(menu: &mut Menu) -> String {
    scene(menu).texts()
}

#[cfg(test)]
pub(super) fn tag_of(menu: &Menu, row: Row) -> Option<&'static str> {
    let all = Standing { settings: reasons::as_prepared(menu), truth: reasons::truth(menu) };
    let why = why_not(menu, row, &all.settings, all.truth.as_ref());
    tag(menu, row, menu.held.lock(row).is_some(), draft::staged(menu, row), why.as_ref()).map(|tag| tag.0)
}

#[cfg(test)]
pub(super) fn go_to(menu: &mut Menu, row: Row) {
    let page = rows::page_of(row).unwrap_or_else(|| panic!("{row:?} is on no page"));
    menu.page = page;
    let at = menu.rows().iter().position(|of| *of == row);
    menu.set_cursor(at.unwrap_or_else(|| panic!("{row:?} is not on {page:?}")));
}
