use std::sync::Mutex;

use suspect_ingame_ui::Settings;
use suspect_settings_core::own::OwnDef;

use super::super::compare::tests::{Fake, Script};
use super::super::pages::{go_to, text_of};
use super::super::rows::{Press, own as own_row};
use super::super::tests::{NOTHING, Rig, alone, alone_with, engine};
use super::super::{DISCARD, PAD_BACK};
use super::*;
use crate::settings::{OverlaySettings, own};
use suspect_ingame_ui::OverlayHost;

const BIAS: SettingId = SettingId::TextureBias;
const DETAIL: SettingId = SettingId::TextureDetail;
const VIGNETTE: SettingId = SettingId::Vignette;
const ROW: Row = Row::Press(Press::Culprit);
const UP_KEY: u32 = super::super::UP;

/// Its cards, for the pictures of the menu: a question, and each of its ends.
pub(in crate::settings::menu) fn cards(menu: &Menu) -> Vec<(&'static str, Scene)> {
    let of = |menu: &Menu, id: SettingId| plan(menu).suspects.iter().position(|s| s.row == engine(id)).unwrap();
    let [bias, detail] = [BIAS, DETAIL].map(|id| of(menu, id));
    let ends = [
        ("culprit-wait", Stage::Settle { put: Instant::now(), taken: None }, 0),
        ("culprit-ask", Stage::Ask, 0),
        ("culprit-look", Stage::Look, 0),
        ("culprit-one", Stage::End(Verdict::One(detail)), 1 << detail),
        ("culprit-both", Stage::End(Verdict::Both(bias, detail)), 1 << detail | 1 << bias),
        ("culprit-none", Stage::End(Verdict::Nothing), 0),
        ("culprit-unsure", Stage::End(Verdict::Unsure), 0),
    ];
    let card = |(name, stage, tried)| {
        let mut run = Run::new(plan(menu), Device::Keyboard, Instant::now());
        (run.stage, run.tried, run.at) = (stage, tried, if matches!(stage, Stage::Ask) { 2 } else { 1 });
        run.said = vec![Answer { tried: 1, better: true }; 3];
        (name, scene(menu, &mut run))
    };
    ends.into_iter().map(card).collect()
}

fn now(id: SettingId) -> Option<u16> {
    OverlaySettings.current(id)
}

fn all() -> Settings {
    OverlaySettings.snapshot().unwrap()
}

/// Every option that was put in force is as the player had it.
fn is_back(game: &Fake, before: &Settings) -> bool {
    all() == *before && game.touched().into_iter().all(|id| game.in_force(id) == before.known(id))
}

impl Rig {
    /// Presses the row; whether a search began.
    fn search(&mut self) -> bool {
        go_to(&mut self.menu, ROW);
        self.tap(CONFIRM);
        is_running(&self.menu)
    }

    fn stage(&self) -> Option<Stage> {
        self.menu.culprit.run.as_ref().map(|run| run.stage)
    }

    fn passes(&mut self, game: &Fake, seconds: f64) {
        for _ in 0..(seconds / 0.05) as usize {
            game.pass(0.05);
            self.menu.poll(&NOTHING);
        }
    }

    /// Polls until it asks something, or is over.
    fn until_asked(&mut self, game: &Fake) -> Option<Stage> {
        for _ in 0..600 {
            match self.stage() {
                Some(Stage::Settle { .. }) => self.passes(game, 0.05),
                stage => return stage,
            }
        }
        panic!("it never asks");
    }

    fn says(&self, better: bool) -> u32 {
        // From the third button: one step to the right is the first, one to the left the second.
        assert_eq!(self.menu.culprit.run.as_ref().map(|run| run.at), Some(2));
        if better { RIGHT } else { LEFT }
    }

    fn answer(&mut self, better: bool) {
        self.tap(self.says(better));
        self.tap(CONFIRM);
    }

    /// Answers as `better` sees the picture until the search ends; what it ends with, and the questions it took.
    fn until_told(&mut self, game: &Fake, better: impl Fn() -> bool) -> (Verdict, usize) {
        for asked in 0..30 {
            match self.until_asked(game) {
                Some(Stage::Ask) => self.answer(better()),
                Some(Stage::End(verdict)) => return (verdict, asked),
                stage => panic!("{stage:?}"),
            }
        }
        panic!("it never ends");
    }

    fn row_of(&self, i: usize) -> Row {
        self.menu.culprit.run.as_ref().unwrap().plan.suspects[i].row
    }

    fn shown(&mut self) -> String {
        let mut run = self.menu.culprit.run.take().unwrap();
        let text = scene(&self.menu, &mut run).texts();
        self.menu.culprit.run = Some(run);
        text
    }

    fn two_changed(&mut self) -> (Settings, Vec<u8>) {
        self.choose(engine(BIAS), 3);
        self.choose(engine(DETAIL), 1);
        (all(), self.bytes())
    }
}

#[test]
fn what_differs_is_tried_at_its_default_and_some_of_the_rest_the_other_way() {
    let settings = "[graphics]\nupscaler = \"dlss\"\naim_vignette = false\nheatwave = false\n";
    let Some(mut rig) = alone_with("settings::menu::culprit::tests::what_differs_is_tried_at_its_default_and_some_of_the_rest_the_other_way", settings) else { return };
    rig.choose(engine(BIAS), 3);
    rig.choose(engine(VIGNETTE), value::OFF);
    rig.choose(engine(SettingId::Resolution), 3);
    rig.choose(own_row("dark_edges").unwrap(), 1);
    let found = plan(&rig.menu);
    let tried: Vec<(Row, u16)> = found.suspects.iter().map(|s| (s.row, s.to)).collect();
    // The vignette, off here, is tried on; what is as it comes, off.
    for (row, to) in [(engine(BIAS), 0), (engine(VIGNETTE), value::ON), (own_row("dark_edges").unwrap(), 0), (engine(SettingId::DepthOfField), value::OFF)] {
        assert!(tried.contains(&(row, to)), "{row:?} {to}: {tried:?}");
    }
    assert!(!tried.iter().any(|&(row, _)| row == engine(DETAIL)), "it is at its default");
    assert_eq!(tried.iter().filter(|&&(row, _)| row == engine(VIGNETTE)).count(), 1);
    // Two groups that share nothing and leave nobody out: they are never tried together.
    let [first, second] = found.groups[..] else { panic!("{:?}", found.groups) };
    assert_eq!((first & second, first | second), (0, (1 << found.suspects.len()) - 1));
    // It is what runs that is named, also once it was put back for the next start; a new choice does nothing yet. The
    // aim's vignette has its own word whatever the screen's says.
    assert_eq!(found.restart, [label(engine(SettingId::HeatHaze)), label(engine(SettingId::AimVignette))]);
    rig.choose(engine(SettingId::HeatHaze), value::ON);
    assert_eq!(plan(&rig.menu).restart, found.restart);
    let text = {
        go_to(&mut rig.menu, ROW);
        text_of(&mut rig.menu)
    };
    for word in ["Find which option spoils the picture", "SOMETHING LOOKS WRONG", label(engine(BIAS)), "\u{203A} Off", "Needs a restart", "What needs a restart is not tried"] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn an_option_that_ran_with_another_value_from_the_start_is_named() {
    let settings = "[graphics]\nupscaler = \"dlss\"\nsharpening = 0.37\n\n[suspect]\ndark_edges = \"on\"\n";
    let Some(rig) = alone_with("settings::menu::culprit::tests::an_option_that_ran_with_another_value_from_the_start_is_named", settings) else { return };
    let found = plan(&rig.menu);
    let named = [found.restart.as_slice(), found.custom.as_slice()].concat();
    // Whatever is at another value is tried or named.
    let (prepared, truth) = (reasons::as_prepared(&rig.menu), reasons::truth(&rig.menu));
    let idle = |row: Row| reasons::why_not(&rig.menu, row, &prepared, truth.as_ref()).is_some_and(|why| why.marked);
    for row in rows::options().filter(|&row| is_tried(row) && !idle(row) && rig.menu.held.before(row) != rig.menu.held.default_of(row)) {
        assert!(found.suspects.iter().any(|s| s.row == row) || named.contains(&label(row)), "{row:?}");
    }
    assert!(found.suspects.iter().any(|s| s.row == own_row("dark_edges").unwrap()), "{named:?}");
}

#[test]
fn the_one_found_is_left_so_only_when_the_player_says_and_can_be_undone() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::the_one_found_is_left_so_only_when_the_player_says_and_can_be_undone") else { return };
    let (before, file) = rig.two_changed();
    let game = rig.playing(Script::default());
    assert!(rig.search() && !rig.menu.open);
    let (verdict, asked) = rig.until_told(&game, || now(DETAIL) == Some(0));
    let Verdict::One(i) = verdict else { panic!("{verdict:?}") };
    assert_eq!(rig.row_of(i), engine(DETAIL));
    assert!((3..=9).contains(&asked), "{asked}");
    // It is seen without it, and the other is the player's again; the file has nothing of all this.
    assert_eq!((now(DETAIL), now(BIAS)), (Some(0), Some(3)));
    assert_eq!(rig.bytes(), file);
    let text = rig.shown();
    for word in ["It was this one: Texture", "Leave it so", "Put everything back"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    // The way back has the focus.
    assert_eq!(rig.menu.culprit.run.as_ref().unwrap().at, 1);
    rig.tap(LEFT);
    rig.tap(CONFIRM);
    assert!(rig.menu.open && !is_running(&rig.menu) && rig.menu.draft.is_empty());
    assert_eq!(rig.menu.selected(), Some(engine(DETAIL)));
    assert!(rig.note().contains("and saved"), "{}", rig.note());
    assert_eq!((now(DETAIL), rig.saved("graphics", "texture_bias").as_deref()), (Some(0), Some("0.5")));
    assert_ne!(rig.bytes(), file);
    rig.tap(DISCARD);
    assert_eq!((all(), now(DETAIL)), (before, Some(1)));
}

#[test]
fn one_that_comes_on_is_found_among_those_nobody_changed() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::one_that_comes_on_is_found_among_those_nobody_changed") else { return };
    let (before, file) = (all(), rig.bytes());
    let game = rig.playing(Script::default());
    assert!(rig.search());
    let (verdict, _) = rig.until_told(&game, || game.in_force(SettingId::DepthOfField) == Some(value::OFF));
    let Verdict::One(i) = verdict else { panic!("{verdict:?}") };
    assert_eq!(rig.row_of(i), engine(SettingId::DepthOfField));
    // Escape is "put everything back" too.
    rig.tap(BACK);
    assert!(!is_running(&rig.menu) && !rig.menu.open);
    assert!(is_back(&game, &before) && game.touched().contains(&SettingId::DepthOfField));
    assert_eq!(rig.bytes(), file);
}

#[test]
fn two_that_fail_together_are_told_together_and_kept_together() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::two_that_fail_together_are_told_together_and_kept_together") else { return };
    let (_, file) = rig.two_changed();
    let game = rig.playing(Script::default());
    assert!(rig.search());
    let (verdict, _) = rig.until_told(&game, || now(DETAIL) == Some(0) && now(BIAS) == Some(0));
    let Verdict::Both(a, b) = verdict else { panic!("{verdict:?}") };
    assert!([rig.row_of(a), rig.row_of(b)].iter().all(|row| [engine(DETAIL), engine(BIAS)].contains(row)));
    assert!(rig.shown().contains("It was these two together"));
    assert_eq!(rig.bytes(), file);
    rig.tap(LEFT);
    rig.tap(CONFIRM);
    assert_eq!((now(DETAIL), now(BIAS)), (Some(0), Some(0)));
    rig.tap(DISCARD);
    assert_eq!((now(DETAIL), now(BIAS)), (Some(1), Some(3)), "{}", rig.note());
}

#[test]
fn when_it_is_none_of_them_everything_is_back_before_it_says_so() {
    let settings = "[graphics]\nupscaler = \"dlss\"\naim_vignette = false\n";
    let Some(mut rig) = alone_with("settings::menu::culprit::tests::when_it_is_none_of_them_everything_is_back_before_it_says_so", settings) else { return };
    let untried = format!("they need a restart: {}.", label(engine(SettingId::AimVignette)));
    let (before, file) = rig.two_changed();
    let game = rig.playing(Script::default());
    assert!(rig.search());
    let (verdict, asked) = rig.until_told(&game, || false);
    assert_eq!(verdict, Verdict::Nothing);
    assert!(asked <= 6, "{asked}");
    assert!(is_back(&game, &before));
    assert_eq!(rig.bytes(), file);
    let text = rig.shown();
    for word in ["It is none of them", untried.as_str(), "Save a bug report", "Close"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    rig.tap(CONFIRM);
    assert!(!is_running(&rig.menu) && !rig.menu.open);

    // One who sees everything better is told no option either, and can begin again.
    rig.tap(TOGGLE);
    assert!(rig.search());
    let (verdict, _) = rig.until_told(&game, || true);
    assert_eq!((verdict, is_back(&game, &before)), (Verdict::Unsure, true));
    rig.tap(LEFT);
    rig.tap(CONFIRM);
    assert!(matches!(rig.stage(), Some(Stage::Settle { .. })) && rig.menu.culprit.run.as_ref().unwrap().said.is_empty());
    rig.tap(BACK);
    assert_eq!((is_running(&rig.menu), is_back(&game, &before), rig.bytes()), (false, true, file));
}

#[test]
fn every_way_out_gives_everything_back() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::every_way_out_gives_everything_back") else { return };
    // One of Suspect's own too: what follows it hears the value tried, and then its own.
    static HEARD: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let edges = own_row("dark_edges").unwrap();
    rig.choose(edges, 1);
    own::on_change("dark_edges", |_: &'static OwnDef, word| HEARD.lock().unwrap().push(word));
    let mine = own::get("dark_edges");
    let (before, file) = rig.two_changed();
    let home = |rig: &Rig, game: &Fake, case: &str| {
        assert!(!is_running(&rig.menu) && is_back(game, &before), "{case}");
        assert_eq!(rig.bytes(), file, "{case}");
        assert_eq!((own::get("dark_edges"), HEARD.lock().unwrap().last().copied()), (mine, Some(mine)), "{case}");
        assert!(rig.menu.held.value(engine(BIAS)) == Some(3) && rig.menu.draft.is_empty(), "{case}");
    };
    let begin = |rig: &mut Rig, script: Script| {
        if !rig.menu.open {
            rig.tap(TOGGLE);
        }
        let game = rig.playing(script);
        assert!(rig.search());
        rig.passes(&game, 0.5);
        assert_eq!((now(DETAIL), now(BIAS)), (Some(0), Some(0)), "all of the first group are tried first");
        assert_ne!(HEARD.lock().unwrap().last(), Some(&mine));
        assert_eq!(own::get("dark_edges"), mine, "it is only tried");
        game
    };

    // Escape, B, and the menu's key, while it changes, while it asks, and after a look around.
    for (press, opens) in [(BACK, false), (PAD_BACK, false), (TOGGLE, true)] {
        for when in 0..3 {
            let case = format!("{press:#x} {when}");
            let game = begin(&mut rig, Script::default());
            if when > 0 {
                assert_eq!(rig.until_asked(&game), Some(Stage::Ask), "{case}");
            }
            if when == 2 {
                rig.tap(CONFIRM);
                rig.tap(TOGGLE);
                assert_eq!(rig.stage(), Some(Stage::Ask), "{case}");
            }
            rig.tap(press);
            home(&rig, &game, &case);
            assert_eq!(rig.menu.open, opens, "{case}");
            if opens {
                assert_eq!(rig.note(), "Everything is as it was.");
            } else {
                assert!(compare::has_card(&rig.menu), "{case}");
            }
        }
    }
    // The title goes to its first menu, also while it has the input.
    for look in [false, true] {
        let game = begin(&mut rig, Script::default());
        rig.until_asked(&game);
        if look {
            rig.tap(CONFIRM);
            assert_eq!(rig.stage(), Some(Stage::Look));
        }
        game.leave_the_world();
        rig.passes(&game, 0.1);
        home(&rig, &game, "the first menu");
    }
    // The engine refuses one with others in force already.
    rig.tap(TOGGLE);
    let game = rig.playing(Script::refusing(DETAIL));
    assert!(!rig.search());
    home(&rig, &game, "refused");
    assert!(compare::has_card(&rig.menu));
    // Something else opens the menu.
    let game = begin(&mut rig, Script::default());
    rig.until_asked(&game);
    rig.menu.open_on(Page::Achievements);
    home(&rig, &game, "another page");
}

#[test]
fn what_goes_into_the_titles_settings_is_tried_where_it_takes_them_and_named_elsewhere() {
    use crate::settings::own_fields::{tests::TEST_MANAGER, tried};
    let Some(mut rig) = alone("settings::menu::culprit::tests::what_goes_into_the_titles_settings_is_tried_where_it_takes_them_and_named_elsewhere") else { return };
    let far = own_row("draw_scale").unwrap();
    let Row::Own(i) = far else { unreachable!() };
    let half = own_words(&OWN[i]).iter().position(|word| *word == "50%").unwrap();
    rig.choose(far, u16::try_from(half).unwrap());
    let has = |plan: &Plan, row: Row| plan.suspects.iter().any(|s| s.row == row);
    // A game version that is given its settings at the start alone.
    crate::settings::hooked(&TEST_MANAGER, false);
    let found = plan(&rig.menu);
    assert!(!has(&found, far) && !has(&found, engine(SettingId::MotionBlur)) && found.restart.contains(&label(far)));
    crate::settings::hooked(&TEST_MANAGER, true);
    rig.menu.held.read();
    let found = plan(&rig.menu);
    assert!(has(&found, far) && has(&found, engine(SettingId::MotionBlur)) && !found.restart.contains(&label(far)));
    let (before, file) = (all(), rig.bytes());
    let game = rig.playing(Script::default());
    for leave in [false, true] {
        assert!(rig.search());
        let (verdict, _) = rig.until_told(&game, || tried() == Some(1.0));
        let Verdict::One(i) = verdict else { panic!("{verdict:?}") };
        assert_eq!((rig.row_of(i), own::get("draw_scale"), rig.bytes()), (far, "50%", file.clone()));
        if leave {
            rig.tap(LEFT);
            rig.tap(CONFIRM);
        } else {
            rig.tap(BACK);
            assert_eq!(rig.bytes(), file);
            rig.tap(TOGGLE);
        }
        assert!(rig.menu.open && tried().is_none() && is_back(&game, &before));
    }
    assert_eq!((own::get("draw_scale"), rig.menu.selected()), ("100%", Some(far)));
}

#[test]
fn the_title_has_the_input_only_while_the_player_looks_around() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::the_title_has_the_input_only_while_the_player_looks_around") else { return };
    rig.two_changed();
    let game = rig.playing(Script::default());
    assert!(rig.search());
    let held = |action: u32| Poll { held: action, anything: true, ..NOTHING };
    assert!(rig.menu.poll(&held(UP_KEY)), "the card has it while the options change");
    rig.menu.poll(&NOTHING);
    assert_eq!(rig.until_asked(&game), Some(Stage::Ask));
    assert!(rig.menu.poll(&held(UP_KEY)) && rig.menu.poll(&NOTHING));
    // The press that gives it back is not the title's while it is held.
    assert!(rig.menu.poll(&held(CONFIRM)) && rig.menu.poll(&held(CONFIRM)));
    assert!(!rig.menu.poll(&NOTHING) && !rig.menu.poll(&held(UP_KEY)) && !rig.menu.poll(&held(BACK)));
    assert_eq!(rig.stage(), Some(Stage::Look));
    // (A press without a key is a controller's.)
    assert!(rig.shown().contains("View + Menu brings the question back"), "{}", rig.shown());
    // It may be paused or load meanwhile, and the values tried stay.
    rig.passes(&game, 30.0);
    assert_eq!((rig.stage(), now(DETAIL)), (Some(Stage::Look), Some(0)));
    rig.menu.poll(&NOTHING);
    assert!(rig.menu.poll(&held(TOGGLE)) && !rig.menu.open);
    assert_eq!(rig.stage(), Some(Stage::Ask));
}

#[test]
fn nothing_is_asked_until_the_picture_is_as_it_will_be() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::nothing_is_asked_until_the_picture_is_as_it_will_be") else { return };
    rig.choose(engine(SettingId::DepthOfField), value::OFF);
    let game = rig.playing(Script::default());
    assert!(rig.search());
    rig.passes(&game, 1.2);
    assert!(matches!(rig.stage(), Some(Stage::Settle { .. })), "{:?}", rig.stage());
    rig.passes(&game, 0.6);
    assert_eq!(rig.stage(), Some(Stage::Ask));
    rig.tap(BACK);
    // Textures are read again from the disk.
    rig.tap(TOGGLE);
    rig.choose(engine(DETAIL), 1);
    assert!(rig.search());
    rig.passes(&game, 4.5);
    assert!(matches!(rig.stage(), Some(Stage::Settle { .. })));
    rig.passes(&game, 1.0);
    assert_eq!(rig.stage(), Some(Stage::Ask));
    rig.tap(BACK);
    // While the window is behind another the title may not draw: no time passes then.
    rig.tap(TOGGLE);
    let game = rig.playing(Script::behind_from(0.5));
    assert!(rig.search());
    rig.passes(&game, 60.0);
    assert!(matches!(rig.stage(), Some(Stage::Settle { .. })));
}

/// The upscaler goes home while the vignette is tried, and its frame reset never comes: it is the one waited for.
#[test]
fn the_option_whose_frame_reset_does_not_come_is_the_one_named() {
    let upscaler = SettingId::Upscaler;
    let of = |id: SettingId, v: u16, to: u16| {
        Suspect { row: engine(id), to, changes: vec![Change::test(id, v, to)], rest: compare::SETTLE }
    };
    let end = |script: Script, sets: &[Set]| {
        let suspects = vec![of(VIGNETTE, value::ON, value::OFF), of(upscaler, value::UPSCALER_DLSS, value::UPSCALER_OFF)];
        let game = Fake::new(script, &[(VIGNETTE, value::ON), (upscaler, value::UPSCALER_DLSS)], (VIGNETTE, value::OFF));
        let mut run = Run::new(Plan { suspects, groups: vec![0b11], ..Plan::default() }, Device::Keyboard, game.now());
        sets.iter().for_each(|&set| run.put_in_force(&game, set).unwrap());
        for _ in 0..600 {
            game.pass(0.05);
            match run.settled(&game) {
                Ok(false) => {}
                Ok(true) => return None,
                Err(stop) => return Some(stop),
            }
        }
        panic!("it waits for ever");
    };
    assert_eq!(end(Script::default(), &[0b10, 0b01]), None);
    assert_eq!(end(Script::stuck(), &[0b11]), Some(Stop::NotTaken(Some(engine(upscaler)))));
    assert_eq!(end(Script::stuck(), &[0b10, 0b01]), Some(Stop::NotTaken(Some(engine(upscaler)))));
}

/// The last card of a benchmark or of the automatic adjustment is taken away some seconds later.
#[test]
fn a_run_that_ended_does_not_take_the_question_away() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::a_run_that_ended_does_not_take_the_question_away") else { return };
    rig.two_changed();
    let game = rig.playing(Script::default());
    let card = || crate::benchmark::card("Benchmark finished", "", theme::ACCENT);
    rig.tap(TOGGLE);
    let last = card();
    assert!(last.is_some());
    assert!(crate::benchmark::leave(last), "nothing came after it");
    let last = card();
    rig.tap(TOGGLE);
    assert!(card().is_none(), "a menu is there");
    assert!(rig.search());
    rig.until_asked(&game);
    assert!(!crate::benchmark::leave(last));
    // Nor the card of the comparison's key, which another's took the place of before.
    rig.tap(BACK);
    let last = card();
    rig.press_the_key();
    assert!(compare::has_card(&rig.menu) && !crate::benchmark::leave(last));
}

#[test]
fn it_begins_only_with_something_to_try_and_nothing_in_the_way() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::it_begins_only_with_something_to_try_and_nothing_in_the_way") else { return };
    let game = rig.playing(Script::empty());
    assert!(!rig.search());
    assert_eq!(rig.note(), "The game is not drawing the world now.");
    game.fill();
    rig.menu.set(engine(BIAS), 5);
    assert!(!rig.search() && rig.menu.draft.len() == 1);
    assert_eq!(rig.note(), t("bench.staged"));
    rig.tap(DISCARD);
    assert!(rig.search());
    rig.tap(BACK);
    // The comparison's key does nothing of its own meanwhile.
    rig.tap(TOGGLE);
    assert!(rig.search());
    rig.press_the_key();
    rig.until_asked(&game);
    assert!(is_running(&rig.menu) && !compare::has_card(&rig.menu) && !compare::is_trying(&rig.menu));
}

#[test]
fn the_mouse_points_at_a_button_and_clicks_it() {
    let Some(mut rig) = alone("settings::menu::culprit::tests::the_mouse_points_at_a_button_and_clicks_it") else { return };
    rig.two_changed();
    let game = rig.playing(Script::default());
    assert!(rig.search());
    rig.until_asked(&game);
    let run = rig.menu.culprit.run.as_mut().unwrap();
    assert_eq!((run.areas.len(), run.at), (3, 2));
    let middle = |a: &Area| Some([a.x + a.w / 2.0, a.y + a.h / 2.0]);
    let [yes, no] = [middle(&run.areas[0]), middle(&run.areas[1])];
    assert_eq!(run.point(yes, false), (None, true));
    assert_eq!((run.at, run.point(yes, true)), (0, (None, false)));
    assert_eq!(run.point(yes, false), (Some(0), false));
    // Let go on another, or pressed beside them: nothing is said.
    run.point(yes, true);
    assert_eq!(run.point(no, false), (None, true));
    run.point(Some([5.0, 5.0]), true);
    assert_eq!(run.point(no, false), (None, false), "it had the focus");
    assert_eq!((run.at, run.point(None, false)), (1, (None, false)));
    // What it does is what the keys do.
    assert_eq!((run.press(&game, 1), run.said.len()), (Next::Draw, 1));
}
