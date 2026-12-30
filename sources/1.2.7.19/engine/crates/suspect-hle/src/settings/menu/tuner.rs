//! The automatic adjustment on the page of the recommendations: the FPS the player wants, the button that measures
//! (`crate::autotune` does, with the menu closed), and what came of it. The winner is only prepared: the player applies
//! it or discards it as any other change.

use suspect_gpu::dlss;
use suspect_gpu::metrics;
use suspect_gpu::overlay::suspect::theme;
use suspect_ingame_ui::{GamePauseState, SettingId, When};
use suspect_settings_core::autotune::{self as rules, Limit, Outcome, SAME, Unsure};
use suspect_settings_core::own::OWN;

use super::draft::{prepared, stage_all, staged};
use super::rows::{Page, Row, own};
use super::view::{Control, Help, RowView};
use super::words::{capital, label, own_words, say, t};
use super::{CONFIRM, LEFT, Menu, RIGHT, TOGGLE, optimize};
use crate::autotune::{self, Cap, Holds, Plan, Report, Stop};
use crate::benchmark;

const TARGETS: [u32; 7] = [30, 40, 50, 60, 75, 90, 120];
/// 60, where nothing says what the game does now.
const USUAL: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Target,
    Measure,
    /// What went best, while there is something to propose.
    Winner,
}

/// What the page keeps while the game runs.
#[derive(Default)]
pub(super) struct Desk {
    /// The place in [`TARGETS`], and whether the player chose it.
    target: Option<usize>,
    chosen: bool,
    /// The rows behind the last run's ladders, and its result.
    planned: Planned,
    report: Option<Report>,
    /// What this opening of the menu found: the result has not been shown yet, or the run stopped.
    fresh: bool,
    stopped: Option<Stop>,
}

/// A row to try: its values from the best picture down, the number of each, and the place of the player's.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ladder {
    row: Row,
    values: Vec<u16>,
    numbers: Vec<f64>,
    at: usize,
}

/// `None` for what cannot be tried.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Planned {
    modes: Option<Ladder>,
    fars: Option<Ladder>,
}

// ---- What can be tried ------------------------------------------------------------------------

/// The render scale the value `v` of a row of modes stands for, by the title's own table; `None` for "auto".
fn scale_of(id: SettingId, v: u16) -> Option<f64> {
    let key = if id == SettingId::RrMode { "rr_mode" } else { "upscaler_mode" };
    let word = id.spec().options.get(usize::from(v))?.to_ascii_lowercase();
    let mode = suspect_game::settings::SETTINGS.iter().find(|s| s.key == key)?;
    // (The menu's "Ultra Perf" is the table's "ultra performance".)
    mode.choices.iter().find(|choice| choice.text.starts_with(&word)).map(|choice| choice.value)
}

/// `steps` as values of `row`, with the player's own among them; `None` where that is none of its choices.
fn ladder(menu: &Menu, row: Row, steps: &[f64], number: impl Fn(u16) -> Option<f64>) -> Option<Ladder> {
    let own = menu.held.running(row)?;
    let choices = super::draft::choices(menu, row);
    let of = |step: f64| choices.iter().copied().find(|&v| number(v).is_some_and(|n| (n - step).abs() < 0.005));
    let there: Vec<f64> = steps.iter().copied().filter(|&step| of(step).is_some()).collect();
    let (numbers, at) = rules::ladder(&there, number(own)?);
    let values = numbers.iter().enumerate().map(|(i, &n)| if i == at { Some(own) } else { of(n) }).collect::<Option<Vec<u16>>>()?;
    Some(Ladder { row, values, numbers, at })
}

/// The row that says at what size the scene is drawn: Ray Reconstruction's own while it runs and is not on auto.
fn mode_row(menu: &Menu) -> SettingId {
    let own = menu.held.running(Row::Engine(SettingId::RrMode)).is_some_and(|v| scale_of(SettingId::RrMode, v).is_some());
    if own && dlss::effective_upscaler() == dlss::DLSS_RR { SettingId::RrMode } else { SettingId::UpscaleQuality }
}

pub(super) fn modes(menu: &Menu) -> Option<Ladder> {
    let id = mode_row(menu);
    ladder(menu, Row::Engine(id), &rules::MODES, |v| scale_of(id, v))
}

pub(super) fn fars(menu: &Menu) -> Option<Ladder> {
    let row = own("draw_scale")?;
    let Row::Own(i) = row else { return None };
    ladder(menu, row, &rules::FARS, |v| own_words(&OWN[i]).get(usize::from(v)).and_then(|word| OWN[i].number(word)))
}

/// The mode can change while the game runs: something upscales, the change needs no restart and nothing fixes it.
fn modes_free(menu: &Menu) -> bool {
    let row = Row::Engine(mode_row(menu));
    !menu.held.launcher_only(row) && menu.held.lock(row).is_none()
        && dlss::effective_upscaler() != dlss::OWN
        && dlss::live()
        && !suspect_gpu::rrraw::state::armed()
        && menu.held.running(row).is_some_and(|v| menu.held.timing(row, v) != When::Start)
}

/// The same of the distance: the game takes one while it runs, nothing fixes it and it reaches a field.
pub(super) fn fars_free(menu: &Menu) -> bool {
    own("draw_scale").is_some_and(|row| menu.held.lock(row).is_none()) && crate::settings::live() && crate::settings::draw_scale_counts()
}

/// The plan of a run in plain figures. A ladder of one step is one that is not tried.
pub(super) fn plan(menu: &Menu, planned: &Planned, target: u32, cap: Option<Cap>) -> Plan {
    let modes = planned.modes.as_ref();
    let named = |of: &Ladder| of.numbers.iter().zip(&of.values).map(|(&n, &v)| (n, menu.held.text(of.row, Some(v)))).collect();
    Plan {
        target: f64::from(target),
        modes: modes.map_or_else(|| vec![(1.0, String::new())], named),
        mode: modes.map_or(0, |of| of.at),
        fars: planned.fars.as_ref().map_or_else(|| vec![1.0], |of| of.numbers.clone()),
        far: planned.fars.as_ref().map_or(0, |of| of.at),
        cap,
    }
}

// ---- Asking and starting ----------------------------------------------------------------------

/// The first target offered: the first over what the game does now, and none over what it is held to.
fn first_target(fps: Option<f64>, cap: Option<Cap>) -> usize {
    let over = fps.map_or(USUAL, |fps| TARGETS.iter().position(|&t| f64::from(t) > fps).unwrap_or(TARGETS.len() - 1));
    let held = cap.map_or(TARGETS.len() - 1, |cap| TARGETS.iter().rposition(|&t| f64::from(t) <= cap.fps / 0.98).unwrap_or(0));
    over.min(held)
}

/// As the menu opens: the result of a run that ended meanwhile, and the target to offer until the player chooses one.
pub(super) fn look(menu: &mut Menu) {
    let desk = &mut menu.tune.auto;
    (desk.fresh, desk.stopped) = (false, None);
    match autotune::take_last() {
        Some(Ok(report)) => (desk.report, desk.fresh) = (Some(report), true),
        Some(Err(why)) => desk.stopped = Some(why),
        None => {}
    }
    if !desk.chosen
        && let Some(second) = metrics::last_second()
    {
        desk.target = Some(first_target(Some(second.fps), autotune::cap()));
    }
}

fn target(menu: &Menu) -> usize {
    menu.tune.auto.target.unwrap_or(USUAL)
}

/// The player opened the menu after a run: it is on the result, the winner prepared.
pub(super) fn offer(menu: &mut Menu) {
    let (fresh, stopped) = (std::mem::take(&mut menu.tune.auto.fresh), menu.tune.auto.stopped.take());
    if !fresh && stopped.is_none() {
        return;
    }
    menu.page = Page::Optimize;
    let won = fresh && winner(menu).is_some();
    if won {
        prepare(menu);
    }
    if let Some(why) = stopped {
        menu.note = Some(t(why.key()).to_owned());
    }
    let line = Row::Tune(optimize::Line::Auto(if won { Line::Winner } else { Line::Measure }));
    let at = menu.rows().iter().position(|row| *row == line);
    menu.set_cursor(at.unwrap_or(0));
    menu.show();
}

/// What stands in the way of a run now.
#[derive(Clone, Copy, Debug, Default)]
struct Now {
    staged: bool,
    drawn: bool,
    playing: bool,
    busy: bool,
    cap: Option<Cap>,
    /// Something can be tried.
    free: bool,
}

fn refused(now: &Now, target: u32) -> Option<String> {
    let why = if now.staged {
        "bench.staged"
    } else if !now.drawn {
        "bench.not_playing"
    } else if !now.playing {
        "tune.not_playing"
    } else if now.busy {
        "tune.busy"
    } else if let Some(cap) = now.cap.filter(|cap| cap.fps < 0.98 * f64::from(target)) {
        return Some(held_to(cap, target));
    } else if !now.free {
        "tune.nothing"
    } else {
        return None;
    };
    Some(t(why).to_owned())
}

fn held_to(cap: Cap, target: u32) -> String {
    let by = label(Row::Engine(match cap.by {
        Holds::Limit => SettingId::Refresh,
        Holds::VSync => SettingId::Vsync,
        Holds::Pacing => SettingId::FramePacing,
    }));
    say("tune.cap", &[&format!("{:.0}", cap.fps), &target, &by])
}

fn begin(menu: &mut Menu) {
    let planned = Planned {
        modes: Some(()).filter(|()| modes_free(menu)).and_then(|()| modes(menu)),
        fars: Some(()).filter(|()| fars_free(menu)).and_then(|()| fars(menu)),
    };
    let target = TARGETS[target(menu)];
    let cap = autotune::cap();
    let now = Now {
        staged: prepared(menu) > 0,
        drawn: metrics::last_second().is_some(),
        playing: crate::mousehook::pause_state() == GamePauseState::Playing,
        busy: autotune::running() || benchmark::running(),
        cap,
        free: planned != Planned::default(),
    };
    let start = || autotune::start(plan(menu, &planned, target, cap)).err().map(|why| t(why).to_owned());
    let refused = refused(&now, target).or_else(start);
    if refused.is_some() {
        menu.note = refused;
        return;
    }
    started(menu, planned);
    menu.close_with(CONFIRM | TOGGLE);
}

/// A run with `planned` is going on: the result shown is not of it.
pub(super) fn started(menu: &mut Menu, planned: Planned) {
    menu.tune.auto.target = Some(target(menu));
    let desk = &mut menu.tune.auto;
    (desk.chosen, desk.planned, desk.report) = (true, planned, None);
}

/// What `begin` does, by a made-up title in place of the one that would have to run.
#[cfg(test)]
pub(super) fn pretend(menu: &mut Menu, target: u32, run: impl FnOnce(Plan)) {
    menu.tune.auto.target = TARGETS.iter().position(|&t| t == target);
    let planned = Planned { modes: modes(menu), fars: fars(menu) };
    let plan = plan(menu, &planned, target, None);
    started(menu, planned);
    run(plan);
}

/// The rows the winner changes, with their values; `None` where nothing is proposed.
fn winner(menu: &Menu) -> Option<Vec<(Row, u16)>> {
    let desk = &menu.tune.auto;
    let report = desk.report.as_ref()?;
    let (pick, start) = (report.verdict.pick, report.plan.start());
    let of = |ladder: &Option<Ladder>, to: usize, was: usize| {
        let ladder = ladder.as_ref().filter(|_| to != was)?;
        Some((ladder.row, *ladder.values.get(to)?))
    };
    let picks: Vec<(Row, u16)> =
        [of(&desk.planned.modes, pick.mode, start.mode), of(&desk.planned.fars, pick.far, start.far)].into_iter().flatten().collect();
    (!picks.is_empty()).then_some(picks)
}

fn prepare(menu: &mut Menu) {
    let Some(picks) = winner(menu) else { return };
    stage_all(menu, &picks);
    let n = prepared(menu);
    menu.note = Some(if n == 0 { t("menu.note.nothing_staged").to_owned() } else { say("menu.note.staged", &[&n]) });
}

// ---- The page's lines ---------------------------------------------------------------------------

pub(super) fn lines(menu: &Menu) -> impl Iterator<Item = Line> {
    [Line::Target, Line::Measure].into_iter().chain(winner(menu).map(|_| Line::Winner))
}

pub(super) fn act(menu: &mut Menu, line: Line, held: u32) {
    let n = TARGETS.len();
    match line {
        Line::Target if held & (LEFT | RIGHT | CONFIRM) != 0 => {
            let at = target(menu) + if held & LEFT != 0 { n - 1 } else { 1 };
            (menu.tune.auto.target, menu.tune.auto.chosen) = (Some(at % n), true);
        }
        Line::Measure if held & CONFIRM != 0 => begin(menu),
        Line::Winner if held & CONFIRM != 0 => prepare(menu),
        _ => {}
    }
}

pub(super) fn row_view(menu: &Menu, line: Line) -> RowView {
    let button = |label: &'static str, value: &'static str| RowView {
        label: t(label).to_owned(),
        value: t(value).to_owned(),
        control: Control::Button,
        ..RowView::default()
    };
    match line {
        Line::Target => RowView { label: t("tune.target").to_owned(), value: TARGETS[target(menu)].to_string(), arrows: true, ..RowView::default() },
        Line::Measure => button("tune.measure", "bench.start_now"),
        Line::Winner => {
            let picks = winner(menu).unwrap_or_default();
            let ready = picks.iter().any(|&(row, _)| staged(menu, row));
            let there = !ready && picks.iter().all(|&(row, v)| menu.held.value(row) == Some(v));
            RowView {
                staged: ready,
                quiet: there,
                tag: ready.then(|| (t("menu.tag.staged"), theme::ACCENT)),
                ..button("tune.winner", "adapt.prepare")
            }
        }
    }
}

pub(super) fn help(menu: &Menu, line: Line) -> Help {
    match &menu.tune.auto.report {
        Some(report) if line != Line::Target => result(menu, report),
        _ => Help {
            name: t("tune.group").to_owned(),
            about: t("tune.about").to_owned(),
            effect: Some((t("tune.frames").to_owned(), theme::ACCENT)),
            ..Help::default()
        },
    }
}

fn fps(of: Option<f64>) -> String {
    of.map_or_else(|| "-".to_owned(), |fps| format!("{fps:.1}"))
}

/// The answer in one sentence.
fn answer(report: &Report) -> String {
    let (plan, verdict) = (&report.plan, &report.verdict);
    let (target, name) = (plan.target, plan.name(verdict.pick));
    let (was, now, most) = (fps(verdict.fps_start), fps(verdict.fps_pick), fps(verdict.fps_most));
    match verdict.outcome {
        Outcome::Already => say("tune.result.already", &[&target, &was]),
        Outcome::Barely if verdict.pick == plan.start() => say("tune.result.barely", &[&target, &was]),
        Outcome::Barely => say("tune.result.barely_pick", &[&capital(&name), &now, &was]),
        Outcome::Uneven if verdict.pick == plan.start() => say("tune.result.uneven", &[&target, &was]),
        Outcome::Uneven => say("tune.result.uneven_pick", &[&capital(&name), &now, &was]),
        Outcome::Better => say("tune.result.better", &[&name, &now]),
        Outcome::Reached => say("tune.result.reached", &[&capital(&name), &now, &was]),
        Outcome::Closest => say("tune.result.closest", &[&target, &name, &now, &was]),
        Outcome::NothingHelps => say("tune.result.nothing", &[&target, &most, &was]),
        Outcome::CapUnderTarget => plan.cap.map_or_else(String::new, |cap| held_to(cap, target as u32)),
        Outcome::DontKnow(why) => t(match why {
            Unsure::ShadersMade => "tune.unsure.shaders",
            Unsure::SceneMoved => "tune.unsure.scene",
            Unsure::TooFewFrames => "tune.unsure.frames",
            Unsure::NoTime => "tune.unsure.time",
            Unsure::FellBack => "tune.unsure.fell_back",
        })
        .to_owned(),
    }
}

/// What limits this PC, what may still help, and always that it is said of one place.
fn remarks(menu: &Menu, report: &Report) -> String {
    let verdict = &report.verdict;
    let planned = &menu.tune.auto.planned;
    let mut said: Vec<String> = Vec::new();
    said.extend(match verdict.limit {
        Limit::Card => Some(t("tune.limit.card").to_owned()),
        Limit::Processor => Some(t("tune.limit.processor").to_owned()),
        Limit::Both => Some(t("tune.limit.both").to_owned()),
        Limit::Neither => Some(t("tune.limit.neither").to_owned()),
        Limit::Unknown => None,
    });
    if verdict.memory_tight {
        said.push(say("tune.hint.memory", &[&label(Row::Engine(SettingId::TextureDetail))]));
    }
    if planned.fars.is_none() {
        said.push(t("tune.hint.no_distance").to_owned());
    } else if planned.modes.is_none() {
        said.push(t("tune.hint.no_mode").to_owned());
    }
    let short = matches!(verdict.outcome, Outcome::Closest | Outcome::NothingHelps) && matches!(verdict.limit, Limit::Processor | Limit::Neither);
    if short
        && let Some(row) = own("fps_mode").filter(|&row| !menu.held.launcher_only(row) && menu.held.lock(row).is_none())
        && crate::settings::own::get("fps_mode") == "off"
    {
        said.push(say("tune.hint.fps_mode", &[&label(row)]));
    }
    // The card has room for so many lines, and the last one is not to be the one left out.
    said.truncate(3);
    said.push(t("tune.place").to_owned());
    said.join(" ")
}

/// The measures side by side, each against the player's own settings, and what they come to.
fn result(menu: &Menu, report: &Report) -> Help {
    let (plan, verdict) = (&report.plan, &report.verdict);
    let mut help = Help { name: say("tune.result.title", &[&plan.target]), card: true, ..Help::default() };
    help.pairs.push((String::new(), "FPS".into(), "ms".into(), String::new(), theme::DIM));
    let mut own = 0;
    for trial in report.trials.iter().filter(|trial| trial.spoiled.is_none()) {
        let rate = 1000.0 / trial.ms;
        let (name, change, colour) = if trial.setup == plan.start() {
            own += 1;
            (t(if own == 1 { "tune.mine" } else { "tune.mine_again" }).to_owned(), String::new(), theme::DIM)
        } else {
            let gain = verdict.fps_start.map_or(0.0, |was| rate / was - 1.0);
            let colour = if trial.setup == verdict.pick {
                theme::ACCENT
            } else if gain.abs() < SAME {
                theme::DIM
            } else {
                theme::TEXT
            };
            (plan.short(trial.setup), format!("{:+.0} %", 100.0 * gain), colour)
        };
        help.pairs.push((name, format!("{rate:.1}"), format!("{:.1}", trial.ms), change, colour));
    }
    let good = verdict.pick != plan.start() || verdict.outcome == Outcome::Already;
    help.effect = Some((answer(report), if good { theme::ACCENT } else { theme::WARN }));
    help.status = Some((remarks(menu, report), theme::TEXT));
    help
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_target_is_the_next_one_up() {
        let at = |fps, cap: Option<f64>| TARGETS[first_target(fps, cap.map(|fps| Cap { fps, by: Holds::VSync }))];
        assert_eq!((at(Some(27.0), None), at(Some(45.0), None), at(None, None)), (30, 50, 60));
        assert_eq!((at(Some(200.0), None), at(Some(8.0), None)), (120, 30));
        assert_eq!((at(Some(59.6), Some(59.0)), at(Some(60.2), Some(60.0)), at(Some(29.0), Some(25.0))), (60, 60, 30), "not over what holds it");
    }

    #[test]
    fn every_refusal_says_its_own_text_in_its_order() {
        suspect_core::i18n::initialize(Some("en"));
        let mut now = Now { staged: true, cap: Some(Cap { fps: 30.0, by: Holds::Limit }), busy: true, ..Now::default() };
        let mut said = Vec::new();
        for mend in [
            |now: &mut Now| now.staged = false,
            |now: &mut Now| now.drawn = true,
            |now: &mut Now| now.playing = true,
            |now: &mut Now| now.busy = false,
            |now: &mut Now| now.cap = Some(Cap { fps: 60.0, by: Holds::VSync }),
            |now: &mut Now| now.cap = Some(Cap { fps: 58.0, by: Holds::Pacing }),
            |now: &mut Now| now.cap = Some(Cap { fps: 74.0, by: Holds::VSync }),
            |now: &mut Now| now.free = true,
        ] {
            said.push(refused(&now, 75).unwrap());
            mend(&mut now);
        }
        assert_eq!(refused(&now, 75), None, "a screen of 74.97 beats is one of 75");
        assert_eq!(
            said,
            [
                "Apply or discard the prepared changes first.",
                "The game is not drawing frames now.",
                "Start it in free play, not in a menu or a loading screen.",
                "A benchmark or an adjustment is already running.",
                "The game is held to 30 FPS now, under the 75 you want. Change \"Frame Rate Limit\" first.",
                "The game is held to 60 FPS now, under the 75 you want. Change \"VSync\" first.",
                "The game is held to 58 FPS now, under the 75 you want. Change \"Frame Pacing\" first.",
                "Nothing can be tried now: the upscaler mode and the draw distance are fixed on this PC.",
            ]
        );
    }

    #[test]
    fn every_mode_of_the_menu_has_the_titles_scale() {
        let scales = |id: SettingId| (0..id.spec().options.len() as u16).map(|v| scale_of(id, v)).collect::<Vec<_>>();
        assert_eq!(scales(SettingId::UpscaleQuality), [0.5, 0.58, 2.0 / 3.0, 0.77, 1.0, 1.0 / 3.0, 0.7].map(Some));
        assert_eq!(scales(SettingId::RrMode), [None, Some(1.0), Some(2.0 / 3.0), Some(0.58), Some(0.5), Some(1.0 / 3.0)]);
        let all = scales(SettingId::UpscaleQuality);
        assert!(rules::MODES.iter().all(|mode| all.contains(&Some(*mode))), "every mode tried is one of the row's");
    }
}
