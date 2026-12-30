use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use suspect_settings_core::own::OWN;
use suspect_settings_core::toml::{UnifiedDoc, UnifiedValue};

use super::super::pages::{go_to, text_of};
use super::super::rows::own as own_row;
use super::super::tests::{Rig, alone, alone_with, engine};
use super::super::{APPLY, CONFIRM, DISCARD, Page};
use super::*;
use crate::modules::gameinput::mouse::rebind;

const SHARPEN: SettingId = SettingId::Sharpening;
const MODE: SettingId = SettingId::UpscaleQuality;

/// What goes wrong, and when: seconds from the start.
#[derive(Clone, Default)]
pub(in crate::settings::menu) struct Script {
    /// The title says this from then on.
    state: Option<(f64, GamePauseState)>,
    behind: Option<f64>,
    /// Next to nothing is drawn.
    empty: Option<f64>,
    /// Is refused the first time.
    refuses: Option<SettingId>,
    /// Is only taken at the next start.
    starts: Option<SettingId>,
    /// The value tried never reaches the frame.
    never_takes: bool,
    /// The frame of this side cannot be read back.
    blind: Option<usize>,
    /// Pipelines are being made from the first to the second, with a stutter.
    making: Option<(f64, f64)>,
    /// The frame reset that takes the value never comes.
    stuck: bool,
}

struct Pc {
    start: Instant,
    at: f64,
    script: Script,
    /// The values in force; the engine's own settings where there are none.
    values: BTreeMap<u16, u16>,
    /// The option whose value makes the difference, and the value of the other side.
    tells: (SettingId, u16),
    /// The frame reset of a new size ends then.
    reset: f64,
    photos: usize,
    puts: Vec<(SettingId, u16)>,
    saved: Option<std::path::PathBuf>,
}

/// A title that runs in simulated time.
#[derive(Clone)]
pub(in crate::settings::menu) struct Fake(Arc<Mutex<Pc>>);

impl Script {
    pub(in crate::settings::menu) fn refusing(id: SettingId) -> Script {
        Script { refuses: Some(id), ..Script::default() }
    }

    pub(in crate::settings::menu) fn behind_from(at: f64) -> Script {
        Script { behind: Some(at), ..Script::default() }
    }

    pub(in crate::settings::menu) fn empty() -> Script {
        Script { empty: Some(0.0), ..Script::default() }
    }

    pub(in crate::settings::menu) fn stuck() -> Script {
        Script { stuck: true, ..Script::default() }
    }
}

impl Change {
    /// From the player's `v` to `to`.
    pub(in crate::settings::menu) fn test(id: SettingId, v: u16, to: u16) -> Change {
        Change { id, back: v, shown: v, to }
    }
}

impl Fake {
    pub(in crate::settings::menu) fn new(script: Script, values: &[(SettingId, u16)], tells: (SettingId, u16)) -> Fake {
        let values = values.iter().map(|&(id, v)| (id.index() as u16, v)).collect();
        Fake(Arc::new(Mutex::new(Pc { start: Instant::now(), at: 0.0, script, values, tells, reset: 0.0, photos: 0, puts: Vec::new(), saved: None })))
    }

    fn pc(&self) -> MutexGuard<'_, Pc> {
        self.0.lock().unwrap()
    }

    pub(in crate::settings::menu) fn pass(&self, seconds: f64) {
        self.pc().at += seconds;
    }

    /// What the title has for `id`: the last put, for not every option says what it runs with.
    pub(in crate::settings::menu) fn in_force(&self, id: SettingId) -> Option<u16> {
        let pc = self.pc();
        pc.puts.iter().rev().find(|put| put.0 == id).map_or_else(|| pc.value(id), |put| Some(put.1))
    }

    /// The options that were put in force so far.
    pub(in crate::settings::menu) fn touched(&self) -> Vec<SettingId> {
        self.pc().puts.iter().map(|put| put.0).collect()
    }

    /// The title goes to its first menu.
    pub(in crate::settings::menu) fn leave_the_world(&self) {
        self.pc().script.state = Some((0.0, GamePauseState::Frontend));
    }

    /// The world is drawn again.
    pub(in crate::settings::menu) fn fill(&self) {
        self.pc().script.empty = None;
    }
}

impl Pc {
    fn value(&self, id: SettingId) -> Option<u16> {
        if self.values.is_empty() { OverlaySettings.current(id) } else { self.values.get(&(id.index() as u16)).copied() }
    }

    fn other_side(&self) -> bool {
        self.value(self.tells.0) == Some(self.tells.1)
    }

    fn past(&self, at: Option<f64>) -> bool {
        at.is_some_and(|at| self.at >= at)
    }
}

impl Game for Fake {
    fn now(&self) -> Instant {
        let pc = self.pc();
        pc.start + Duration::from_secs_f64(pc.at)
    }

    fn frames(&self) -> u64 {
        (self.pc().at * 60.0) as u64
    }

    fn seconds(&self, since: Instant) -> Vec<Second> {
        let pc = self.pc();
        let since = since.saturating_duration_since(pc.start).as_secs_f64();
        let (fps, card) = if pc.other_side() { (58.0, 16.4) } else { (71.0, 13.2) };
        let ends = (1..).map(f64::from).skip_while(|end| end - 1.0 < since).take_while(|&end| end <= pc.at);
        let of = |end: f64| {
            let making = pc.script.making.is_some_and(|(from, to)| end > from && end - 1.0 < to);
            Second { fps: if making { 9.0 } else { fps }, card: Some(card), drawn: !pc.script.empty.is_some_and(|at| end >= at), making }
        };
        ends.map(of).collect()
    }

    fn drawing(&self) -> bool {
        let pc = self.pc();
        !pc.past(pc.script.empty)
    }

    fn making(&self) -> bool {
        let pc = self.pc();
        pc.script.making.is_some_and(|(from, to)| (from..to).contains(&pc.at))
    }

    fn state(&self) -> GamePauseState {
        let pc = self.pc();
        match pc.script.state {
            Some((at, state)) if pc.at >= at => state,
            // As the title does while it builds its targets again.
            _ if pc.at < pc.reset => GamePauseState::Loading,
            _ => GamePauseState::Playing,
        }
    }

    fn focused(&self) -> bool {
        let pc = self.pc();
        !pc.past(pc.script.behind)
    }

    fn resetting(&self) -> bool {
        let pc = self.pc();
        pc.at < pc.reset
    }

    fn upscaling(&self) -> Upscaling {
        let pc = self.pc();
        let mode = if pc.script.never_takes || pc.at < pc.reset { 0 } else { pc.value(MODE).unwrap_or(0) };
        (dlss::DLSS, Some([1280 + u32::from(mode) * 100, 720, 2560, 1440]))
    }

    fn photo(&self) -> Receiver<Option<Shot>> {
        let mut pc = self.pc();
        let side = pc.photos;
        pc.photos += 1;
        let tint = if pc.other_side() { 200 } else { 40 };
        let (send, receive) = mpsc::channel();
        let shot = Shot { width: 640, height: 360, rgb: vec![tint; 640 * 360 * 3] };
        send.send((pc.script.blind != Some(side)).then_some(shot)).unwrap();
        receive
    }

    fn save(&self) -> Save {
        let to = self.pc().saved.clone();
        Box::new(move |png| {
            std::fs::write(to?, png).ok()?;
            Some("compare-1.png".to_owned())
        })
    }

    fn current(&self, id: SettingId) -> Option<u16> {
        self.pc().value(id)
    }

    fn put(&self, id: SettingId, v: u16) -> Option<When> {
        let mut pc = self.pc();
        pc.puts.push((id, v));
        if pc.script.refuses == Some(id) && pc.puts.iter().filter(|put| put.0 == id).count() == 1 {
            return None;
        }
        if pc.values.is_empty() {
            return OverlaySettings.apply_live_setting(id, v, OverlaySettings.timing(id)).ok();
        }
        let resets = [MODE, SettingId::DlssPreset, SettingId::Upscaler].contains(&id);
        if pc.values.insert(id.index() as u16, v) != Some(v) && resets {
            pc.reset = if pc.script.stuck { f64::INFINITY } else { pc.at + 0.8 };
        }
        Some(if pc.script.starts == Some(id) { When::Start } else if resets { When::Reset } else { When::Now })
    }

    fn try_own(&self, key: &'static str, word: Option<&'static str>) -> bool {
        super::try_own(key, word)
    }

    fn watch(&self, _: bool) {}
}

/// Sharpening 0 against 10 and the upscaler's mode 0 against 2.
fn pair() -> Vec<Change> {
    vec![Change { id: MODE, back: 0, shown: 0, to: 2 }, Change { id: SHARPEN, back: 0, shown: 0, to: 10 }]
}

const HOME: [(SettingId, u16); 2] = [(MODE, 0), (SHARPEN, 0)];

/// Steps the run to its end; what came of it and when, with the player's values back as [`go_on`] has them.
fn run(script: Script, changes: Vec<Change>) -> (Result<Vec<Taken>, Stop>, f64, Fake) {
    let home: Vec<(SettingId, u16)> = HOME.into_iter().chain([(SettingId::DlssPreset, 0)]).collect();
    let game = Fake::new(script, &home, (SHARPEN, 10));
    let mut run = Run::new(&game, changes);
    let end = loop {
        match run.step(&game) {
            Ok(false) => game.pass(0.05),
            Ok(true) => break Ok(std::mem::take(&mut run.taken)),
            Err(stop) => break Err(stop),
        }
        assert!(game.pc().at < 60.0, "it never ends");
    };
    let at = game.pc().at;
    if run.tried {
        assert!(bring_back(&game, &run.changes).is_empty());
    }
    (end, at, game)
}

fn is_home(game: &Fake) -> bool {
    HOME.iter().all(|&(id, v)| game.current(id) == Some(v))
}

#[test]
fn each_side_is_measured_with_its_own_settings_and_the_players_come_back() {
    let (end, at, game) = run(Script::default(), pair());
    let [before, after] = <[Taken; 2]>::try_from(end.unwrap()).unwrap();
    assert_eq!((before.fps, before.card, before.shot.rgb[0]), (71.0, Some(13.2), 40));
    assert_eq!((after.fps, after.card, after.shot.rgb[0]), (58.0, Some(16.4), 200));
    assert!(is_home(&game));
    // Two whole seconds, the reset, three seconds to settle, and two whole seconds.
    assert!((7.5..12.0).contains(&at), "{at}");
    let tried = &game.pc().puts[..2];
    assert_eq!(tried, [(MODE, 2), (SHARPEN, 10)], "in the pair's order");
}

#[test]
fn whatever_goes_wrong_the_players_settings_come_back() {
    use GamePauseState as G;
    let cases = [
        // While the first side is measured, while the second settles, and while it is measured.
        (Script { state: Some((1.0, G::NativePauseMenu)), ..Script::default() }, Stop::Moved),
        (Script { state: Some((3.5, G::NativePauseMenu)), ..Script::default() }, Stop::Moved),
        (Script { state: Some((7.5, G::Loading)), ..Script::default() }, Stop::Moved),
        (Script { state: Some((2.5, G::Loading)), ..Script::default() }, Stop::Failed),
        (Script { behind: Some(1.0), ..Script::default() }, Stop::Focus),
        (Script { behind: Some(4.0), ..Script::default() }, Stop::Focus),
        (Script { empty: Some(1.0), ..Script::default() }, Stop::Moved),
        (Script { empty: Some(7.5), ..Script::default() }, Stop::Moved),
        (Script { blind: Some(0), ..Script::default() }, Stop::Failed),
        (Script { blind: Some(1), ..Script::default() }, Stop::Failed),
        // Refused with the first option in force already.
        (Script { refuses: Some(SHARPEN), ..Script::default() }, Stop::Refused(SHARPEN)),
        (Script { refuses: Some(MODE), ..Script::default() }, Stop::Refused(MODE)),
        (Script { starts: Some(SHARPEN), ..Script::default() }, Stop::Refused(SHARPEN)),
        (Script { never_takes: true, ..Script::default() }, Stop::NotTaken(MODE)),
    ];
    for (i, (script, why)) in cases.into_iter().enumerate() {
        let (end, at, game) = run(script, pair());
        assert_eq!(end.as_ref().err(), Some(&why), "case {i}");
        assert!(is_home(&game), "case {i}: {:?}", game.pc().values);
        assert!(at < 21.0, "case {i}: {at}");
        assert!(!why.says().is_empty());
    }
}

/// The stutter of shaders being prepared is not of the settings, on neither side and however long it lasts.
#[test]
fn a_second_in_which_pipelines_were_made_does_not_count() {
    let fps = |making: (f64, f64)| {
        let (end, at, game) = run(Script { making: Some(making), ..Script::default() }, pair());
        assert!(is_home(&game) && at < 21.0, "{making:?}: {at}");
        end.map(|sides| [sides[0].fps, sides[1].fps])
    };
    assert_eq!(fps((0.0, 1.5)), Ok([71.0, 58.0]), "the first side");
    assert_eq!(fps((3.0, 16.0)), Ok([71.0, 58.0]), "for longer than a side has to settle");
    assert_eq!(fps((7.2, 7.4)), Ok([71.0, 58.0]), "begun while the second is measured");
    for never_ends in [(0.0, f64::INFINITY), (3.0, f64::INFINITY)] {
        assert_eq!(fps(never_ends), Err(Stop::Shaders), "{never_ends:?}");
    }
    assert!(Stop::Shaders.says().contains("shaders"));
}

#[test]
fn the_option_that_was_not_taken_is_the_one_named() {
    let preset = Change { id: SettingId::DlssPreset, back: 0, shown: 0, to: 2 };
    let sharpen = Change { id: SHARPEN, back: 0, shown: 0, to: 10 };
    let (end, _, game) = run(Script::stuck(), vec![sharpen, preset]);
    assert_eq!(end.err(), Some(Stop::NotTaken(SettingId::DlssPreset)));
    assert!(is_home(&game) && game.current(SettingId::DlssPreset) == Some(0));
}

#[test]
fn a_change_without_a_size_waits_for_none_and_textures_wait_longer() {
    let sharpen = vec![Change { id: SHARPEN, back: 0, shown: 0, to: 10 }];
    let (end, soon, _) = run(Script { never_takes: true, ..Script::default() }, sharpen.clone());
    assert_eq!(end.unwrap().len(), 2, "nothing about the size is asked of it");
    let textures = [sharpen, vec![Change { id: SettingId::TextureDetail, back: 0, shown: 0, to: 1 }]].concat();
    let (end, late, _) = run(Script::default(), textures);
    assert_eq!(end.unwrap().len(), 2);
    assert!(late - soon > 2.5, "{soon} {late}");
}

#[test]
fn every_option_goes_back_whatever_becomes_of_the_others() {
    let game = Fake::new(Script { refuses: Some(MODE), ..Script::default() }, &[(MODE, 2), (SHARPEN, 10)], (SHARPEN, 10));
    // Refused once: what it had is tried again after the others.
    assert!(bring_back(&game, &pair()).is_empty());
    assert!(is_home(&game));
    // What nobody chose goes back to no choice; where the title then shows something else, to what was shown.
    let game = Fake::new(Script::default(), &[(SHARPEN, 10)], (SHARPEN, 10));
    assert!(bring_back(&game, &[Change { id: SHARPEN, back: 0, shown: 4, to: 10 }]).is_empty());
    assert_eq!(game.current(SHARPEN), Some(4));
}

// ---- In the menu, with the engine's own settings and file ------------------------------

impl Rig {
    /// The menu over a title that runs in simulated time and has the engine's settings; its pictures go to the test's
    /// folder.
    pub(in crate::settings::menu) fn playing(&mut self, script: Script) -> Fake {
        let game = Fake::new(script, &[], (SHARPEN, 5));
        game.pc().saved = Some(self.dir.join("picture.png"));
        self.menu.compare.game = Box::new(game.clone());
        game
    }

    fn at_the_row(&mut self) {
        self.menu.page = Page::Bench;
        self.menu.set_cursor(0);
    }

    /// Polls until the comparison is over and its picture written, if there is one.
    fn until_over(&mut self, game: &Fake) {
        while is_running(&self.menu) {
            game.pass(0.05);
            self.menu.poll(&super::super::tests::NOTHING);
        }
        for _ in 0..400 {
            self.menu.poll(&super::super::tests::NOTHING);
            if self.menu.compare.saving.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("the picture is never written");
    }

    pub(in crate::settings::menu) fn press_the_key(&mut self) {
        key(true);
        self.menu.poll(&super::super::tests::NOTHING);
        key(true);
        self.menu.poll(&super::super::tests::NOTHING);
        key(false);
    }

    fn card(&self) -> &str {
        self.menu.compare.card.as_ref().map_or("", |card| card.title.as_str())
    }

    pub(in crate::settings::menu) fn bytes(&self) -> Vec<u8> {
        crate::settings::unified_config::flush_unified_writes_sync().unwrap();
        std::fs::read(&self.file).unwrap()
    }
}

#[test]
fn a_comparison_leaves_the_file_as_it_was_and_what_is_prepared_prepared() {
    let Some(mut rig) = alone("settings::menu::compare::tests::a_comparison_leaves_the_file_as_it_was_and_what_is_prepared_prepared") else { return };
    let game = rig.playing(Script { empty: Some(0.0), ..Script::default() });
    let file = rig.bytes();
    rig.at_the_row();
    rig.tap(CONFIRM);
    assert!(rig.note().starts_with("Prepare a change of the picture first"), "{}", rig.note());

    // An option that waits for the next start, frame generation and one of Suspect's own are named and left out.
    rig.menu.set(engine(SettingId::Resolution), 3);
    rig.at_the_row();
    rig.tap(CONFIRM);
    assert_eq!(rig.note(), "Nothing prepared can be compared: Resolution (needs a restart).");
    rig.menu.set(engine(SettingId::FrameGen), 1);
    rig.menu.set(own_row("monitor_opacity").unwrap(), 1);
    rig.menu.set(engine(SHARPEN), 5);
    rig.menu.set(engine(SettingId::TextureDetail), 1);
    let prepared = rig.menu.draft.clone();
    let text = text_of(&mut rig.menu);
    for word in ["Before and after", "Comparison picture", "Sharpening", "\u{203A} 0.5", "Needs a restart", "Not in a picture", "Cannot be tried", "F3 swaps the two"] {
        assert!(text.contains(word), "{word}: {text}");
    }
    let (changes, left) = sides(&rig.menu);
    assert_eq!(changes.iter().map(|c| c.id).collect::<Vec<_>>(), [SHARPEN, SettingId::TextureDetail]);
    assert_eq!(left.len(), 3, "{left:?}");

    rig.tap(CONFIRM);
    assert_eq!(rig.note(), "The game is not drawing the world now.");
    game.pc().script.empty = None;
    rig.tap(CONFIRM);
    assert!(is_running(&rig.menu) && rig.note().starts_with("1 of 2: your settings."), "{}", rig.note());
    assert!(text_of(&mut rig.menu).contains("cancel"));
    // Nothing else is taken while it runs, and the values of the second side are in force for a while.
    let mut tried = 0;
    while is_running(&rig.menu) {
        game.pass(0.05);
        rig.tap(DISCARD);
        if OverlaySettings.current(SHARPEN) == Some(5) {
            assert!(is_trying(&rig.menu) && rig.note().starts_with("2 of 2: the prepared settings."), "{}", rig.note());
            tried += 1;
        }
    }
    assert!(tried > 60, "{tried}");
    rig.until_over(&game);
    assert_eq!(rig.note(), "Saved as compare-1.png with the screenshots. F3 swaps the two while you play.");
    assert!(std::fs::read(rig.dir.join("picture.png")).unwrap().starts_with(b"\x89PNG"));
    assert_eq!((OverlaySettings.current(SHARPEN), OverlaySettings.current(SettingId::TextureDetail)), (Some(0), Some(0)));
    assert_eq!(rig.menu.held.value(engine(SHARPEN)), Some(0));
    assert_eq!((rig.menu.draft.clone(), rig.bytes()), (prepared, file.clone()));
    assert!(rig.menu.open && !is_trying(&rig.menu));

    // The engine's record of what waits for a restart has nothing of it, and what is applied then is what is saved.
    rig.menu.draft.retain(|&(row, _)| row == engine(SHARPEN));
    assert!(!rig.menu.held.pending(engine(SHARPEN)));
    rig.tap(APPLY);
    assert_eq!(rig.saved("graphics", "sharpening").as_deref(), Some("0.5"));
    assert_eq!(rig.saved("graphics", "texture_detail"), None);
}

/// A preset or a picture mode is written for the next start, and the game goes on with what it had: that is not the
/// value the rows show, so neither the picture nor the key may take the one for the other.
#[test]
fn what_a_preset_wrote_for_the_next_start_is_left_out_and_what_runs_stays() {
    let Some(mut rig) = alone("settings::menu::compare::tests::what_a_preset_wrote_for_the_next_start_is_left_out_and_what_runs_stays") else { return };
    let game = rig.playing(Script::default());
    let (sharpen, depth) = (engine(SHARPEN), engine(SettingId::DepthOfField));
    let now = || OverlaySettings.current(SHARPEN);
    // The last pair has it, from before the preset.
    rig.choose(sharpen, 3);
    rig.menu.set(sharpen, 5);
    rig.menu.set(depth, 0);
    rig.at_the_row();
    rig.tap(CONFIRM);
    rig.until_over(&game);
    assert_eq!((now(), rig.menu.compare.pair.as_ref().map(|pair| pair.changes.len())), (Some(3), Some(2)));
    rig.tap(DISCARD);

    rig.choose(engine(SettingId::GraphicsPreset), 2);
    assert_eq!((rig.menu.held.value(sharpen), now()), (Some(0), Some(3)), "saved for the next start, and what runs");
    let file = rig.bytes();
    rig.menu.set(sharpen, 7);
    rig.at_the_row();
    rig.tap(CONFIRM);
    assert_eq!((rig.note(), now()), ("Nothing prepared can be compared: Sharpening (needs a restart).", Some(3)));
    rig.menu.set(depth, 0);
    rig.at_the_row();
    rig.tap(CONFIRM);
    assert!(is_running(&rig.menu), "{}", rig.note());
    rig.until_over(&game);
    assert!(rig.note().starts_with("Saved as compare-1.png"), "{}", rig.note());
    let compared = |rig: &Rig| rig.menu.compare.pair.as_ref().map(|pair| pair.changes.iter().map(|c| c.id).collect::<Vec<_>>());
    assert_eq!((now(), compared(&rig)), (Some(3), Some(vec![SettingId::DepthOfField])));

    // The key leaves out what a preset wrote since: all of the pair, or a part of it.
    for (changes, title) in [
        (vec![Change { id: SHARPEN, back: 3, shown: 3, to: 5 }], "Nothing to swap yet"),
        (vec![Change { id: SHARPEN, back: 3, shown: 3, to: 5 }, Change { id: SettingId::DepthOfField, back: 1, shown: 1, to: 0 }], "B: Depth of field Off"),
    ] {
        rig.tap(DISCARD);
        rig.menu.compare.pair = Some(Pair { changes, resets: false });
        rig.tap(TOGGLE);
        game.pass(3.0);
        rig.press_the_key();
        assert_eq!((rig.card(), now()), (title, Some(3)));
        game.pass(3.0);
        if is_trying(&rig.menu) {
            rig.press_the_key();
            assert_eq!((rig.card(), now()), ("A: your settings", Some(3)));
        }
        rig.tap(TOGGLE);
        assert!(rig.menu.open);
    }
    assert_eq!(rig.bytes(), file);
}

#[test]
fn escape_and_the_menus_key_stop_it_with_the_menu_still_open() {
    let Some(mut rig) = alone("settings::menu::compare::tests::escape_and_the_menus_key_stop_it_with_the_menu_still_open") else { return };
    let file = rig.bytes();
    for (press, after) in [(BACK, 1.0), (TOGGLE, 4.0)] {
        let game = rig.playing(Script::default());
        rig.menu.set(engine(SHARPEN), 5);
        rig.at_the_row();
        rig.tap(CONFIRM);
        while game.pc().at < after {
            game.pass(0.05);
            rig.tap(0);
        }
        assert_eq!(OverlaySettings.current(SHARPEN), Some(if after > 3.0 { 5 } else { 0 }));
        rig.tap(press);
        assert_eq!(rig.note(), "Comparison cancelled: your settings are back.");
        assert!(rig.menu.open && !is_running(&rig.menu) && rig.menu.dialog.is_none());
        assert_eq!((OverlaySettings.current(SHARPEN), rig.menu.draft.len()), (Some(0), 1));
        assert!(rig.menu.compare.pair.is_none(), "there is nothing to swap");
    }
    assert_eq!(rig.bytes(), file);
}

#[test]
fn the_key_goes_from_one_side_to_the_other_and_the_menu_opens_with_the_players() {
    let Some(mut rig) = alone("settings::menu::compare::tests::the_key_goes_from_one_side_to_the_other_and_the_menu_opens_with_the_players") else { return };
    let game = rig.playing(Script::default());
    let file = rig.bytes();
    let now = || OverlaySettings.current(SHARPEN);
    rig.tap(TOGGLE);
    rig.press_the_key();
    assert_eq!((rig.card(), now()), ("Nothing to swap yet", Some(0)));
    game.pass(10.0);
    rig.tap(0);
    assert_eq!(rig.card(), "", "it goes");

    // In the menu the key is the row's.
    rig.tap(TOGGLE);
    rig.press_the_key();
    assert!(rig.note().starts_with("Prepare a change"), "{}", rig.note());
    go_to(&mut rig.menu, engine(SHARPEN));
    rig.menu.set(engine(SHARPEN), 5);
    rig.press_the_key();
    assert!(is_running(&rig.menu));
    rig.until_over(&game);
    rig.tap(DISCARD);
    rig.tap(TOGGLE);
    assert!(!rig.menu.open);

    game.pass(10.0);
    rig.press_the_key();
    assert_eq!((rig.card(), now()), ("B: Sharpening 0.5", Some(5)));
    assert!(is_trying(&rig.menu));
    rig.press_the_key();
    assert_eq!(now(), Some(5), "too soon after the last");
    game.pass(0.6);
    rig.press_the_key();
    assert_eq!((rig.card(), now(), is_trying(&rig.menu)), ("A: your settings", Some(0), false));
    // Fifty times over: it ends where it began, with nothing written.
    for i in 1..=50 {
        game.pass(0.6);
        rig.press_the_key();
        assert_eq!(now(), Some(if i % 2 == 0 { 0 } else { 5 }), "{i}");
    }
    assert_eq!(rig.bytes(), file);
    // The card says the rate once a second of it was counted, and goes.
    game.pass(0.6);
    rig.press_the_key();
    game.pass(2.4);
    rig.tap(0);
    assert!(rig.menu.compare.card.as_ref().is_some_and(|card| card.counted));
    game.pass(2.1);
    rig.tap(0);
    assert!(rig.menu.compare.card.is_none() && is_trying(&rig.menu));

    // The menu has the player's settings, and what is saved from it too.
    rig.tap(TOGGLE);
    assert!(rig.menu.open && !is_trying(&rig.menu));
    assert_eq!((now(), rig.menu.held.value(engine(SHARPEN))), (Some(0), Some(0)));
    rig.choose(engine(SettingId::TextureDetail), 1);
    assert_eq!(rig.saved("graphics", "sharpening"), None);

    // Of depth of field, as of DLSS's model, the engine tells what was saved and not what is tried.
    let depth = engine(SettingId::DepthOfField);
    let last = rig.menu.compare.pair.take();
    for (saved, first, second) in [(1, "B: Depth of field Off", "A: your settings"), (0, "A: Depth of field On", "B: your settings")] {
        rig.choose(depth, saved);
        let changes = vec![Change { id: SettingId::DepthOfField, back: 1, shown: 1, to: 0 }];
        rig.menu.compare.pair = Some(Pair { changes, resets: false });
        rig.tap(TOGGLE);
        for title in [first, second] {
            game.pass(1.0);
            rig.press_the_key();
            assert_eq!(rig.card(), title);
        }
        assert_eq!(game.in_force(SettingId::DepthOfField), Some(saved));
        rig.tap(TOGGLE);
    }
    rig.choose(depth, 1);
    rig.menu.compare.pair = last;

    // Once the second side is applied it is home, and the first is what one tries.
    rig.choose(engine(SHARPEN), 5);
    rig.tap(TOGGLE);
    game.pass(1.0);
    rig.press_the_key();
    assert_eq!((rig.card(), now()), ("A: Sharpening Off", Some(0)));
    game.pass(1.0);
    rig.press_the_key();
    assert_eq!((rig.card(), now()), ("B: your settings", Some(5)));
    assert_eq!(rig.saved("graphics", "sharpening").as_deref(), Some("0.5"));

    // Not on a loading screen.
    game.pc().script.state = Some((0.0, GamePauseState::Loading));
    game.pass(1.0);
    rig.press_the_key();
    assert_eq!(now(), Some(5));
}

/// With the other side in force the game still saves: the camera's key, the monitor's, Alt+Enter and the controls each
/// write their own. Nothing of what is tried goes with them, for a game that ends there starts with that file.
#[test]
fn what_is_saved_with_the_other_side_in_force_has_nothing_of_it() {
    let text = "[graphics]\nupscaler = \"dlss\"\n\n[display]\nwindow_mode = \"windowed\"\n";
    let Some(mut rig) = alone_with("settings::menu::compare::tests::what_is_saved_with_the_other_side_in_force_has_nothing_of_it", text) else { return };
    use SettingId as S;
    let game = rig.playing(Script::default());
    // The title takes changes while it runs.
    crate::settings::hooked(&crate::settings::own_fields::tests::TEST_MANAGER, true);
    rig.menu.held.read();
    // Every option that is compared, but those of the upscaler that need its files.
    let to_another = |id: &SettingId| {
        let to = (rig.menu.held.value(engine(*id))? + 1) % id.spec().options.len() as u16;
        change_of(&rig.menu.held, *id, to).filter(|_| OverlaySettings.timing(*id) != When::Start)
    };
    let needs_files = [S::Upscaler, S::RayReconstruction, S::RrMode, S::RrPreset, S::DlssPreset];
    let changes: Vec<Change> = S::ALL.iter().filter(|id| is_seen(**id) && !needs_files.contains(id)).filter_map(to_another).collect();
    assert!(changes.len() > 30 && [S::Gamma, S::MotionBlur, S::DepthOfField, S::HdrPeak, S::Taa].iter().all(|id| changes.iter().any(|c| c.id == *id)), "{changes:?}");
    let file = |rig: &Rig| UnifiedDoc::parse(&String::from_utf8(rig.bytes()).unwrap());
    let before = file(&rig);
    rig.menu.compare.pair = Some(Pair { changes: changes.clone(), resets: false });
    rig.tap(TOGGLE);
    game.pass(3.0);
    rig.press_the_key();
    assert!(is_trying(&rig.menu), "{}", rig.card());

    crate::settings::store::first_person_key(true, false);
    crate::settings::store::first_person_key(false, false);
    assert!(own::set("monitor", "developer"));
    crate::settings::alt_enter_switched(true);
    crate::modules::gameinput::mouse::set_wheel_invert(true).unwrap();
    let after = file(&rig);
    let saved = |section: &str, key: &str| after.get(section, key).and_then(|value| value.scalar_text()).unwrap_or_default();
    let theirs = [("controls", "first_person"), ("suspect", "monitor"), ("display", "window_mode"), ("controls", "wheel_invert")];
    assert_eq!(theirs.map(|(section, key)| saved(section, key)), ["true", "developer", "borderless", "true"]);
    for row in changes.iter().map(|c| engine(c.id)) {
        assert_eq!((saved::value_in(&after, row), saved::loose(&after, row)), (saved::value_in(&before, row), saved::loose(&before, row)), "{row:?}");
    }
    assert!(is_trying(&rig.menu), "and it is in force all the while");
    game.pass(3.0);
    rig.press_the_key();
    for c in &changes {
        assert_eq!(OverlaySettings.current(c.id), Some(c.shown), "{:?}", c.id);
    }
    assert_eq!((is_trying(&rig.menu), file(&rig).to_toml()), (false, after.to_toml()));
}

/// A code gave the one option of the pair a number that is none of the menu's choices: the key has nothing to swap, and
/// does not say that the other side is in force.
#[test]
fn the_key_says_so_where_nothing_of_the_pair_can_be_put_back() {
    let Some(mut rig) = alone("settings::menu::compare::tests::the_key_says_so_where_nothing_of_the_pair_can_be_put_back") else { return };
    let game = rig.playing(Script::default());
    rig.menu.compare.pair = Some(Pair { changes: vec![Change::test(SettingId::HdrPeak, 97, 0)], resets: false });
    saved::write(&[("display", "hdr_peak_nits", Some(UnifiedValue::Int(1234)))]).unwrap();
    let file = rig.bytes();
    rig.tap(TOGGLE);
    game.pass(3.0);
    rig.press_the_key();
    assert_eq!((rig.card(), is_trying(&rig.menu), rig.menu.held.value(engine(SettingId::HdrPeak))), ("Nothing to swap yet", false, None));
    assert!(rig.menu.compare.card.as_ref().unwrap().line.ends_with("(cannot be tried)"));
    assert_eq!((game.touched().len(), rig.bytes()), (0, file));
}

#[test]
fn the_comparisons_key_is_nobody_elses() {
    let Some(mut rig) = alone("settings::menu::compare::tests::the_comparisons_key_is_nobody_elses") else { return };
    let [compare, menu_key, monitor] = ["compare_key", "menu_key", "monitor_key"].map(|key| own_row(key).unwrap());
    let word = |row: Row, word: &str| {
        let Row::Own(i) = row else { unreachable!() };
        super::super::words::own_words(&OWN[i]).iter().position(|w| *w == word).and_then(|i| u16::try_from(i).ok()).unwrap()
    };
    let now = || (own::get("compare_key"), monitor::compare_key());
    assert_eq!(now(), ("F3", 0x72));
    assert!(super::super::reserved(0x72));
    // Their lists are not in the same order: it is the key that is told.
    for row in [menu_key, monitor] {
        rig.menu.set(row, word(row, "F3"));
        assert!(rig.menu.draft.is_empty() && rig.note().contains("Compare key"), "{}", rig.note());
    }
    rig.choose(menu_key, word(menu_key, "Insert"));
    rig.menu.set(compare, word(compare, "Insert"));
    assert!(rig.menu.draft.is_empty() && rig.note().contains("Menu key"), "{}", rig.note());
    rig.choose(compare, word(compare, "off"));
    assert_eq!(now(), ("off", 0));
    rig.at_the_row();
    rig.menu.set(engine(SHARPEN), 5);
    assert!(!super::super::reserved(0x72) && !text_of(&mut rig.menu).contains("swaps the two"));
    rig.tap(DISCARD);
    rig.choose(monitor, word(monitor, "F3"));
    rig.choose(compare, word(compare, "Home"));
    assert_eq!(now(), ("Home", 0x24));
    // All three back at their defaults together, though the monitor has the comparison's now.
    rig.reset_everything();
    rig.apply();
    assert_eq!((now(), own::get("menu_key"), own::get("monitor_key")), (("F3", 0x72), "F10", "F9"));
    // An action of the player's that has the key keeps it, and gives it back.
    for (bound, vk) in [(Some(0x72), 0), (None, 0x72)] {
        rebind::bind("horn", bound).unwrap();
        rig.tap(TOGGLE);
        assert_eq!((rig.menu.open, monitor::compare_key()), (false, vk));
        monitor::follow_compare_key();
        assert_eq!(monitor::compare_key(), vk, "at the start too");
        rig.tap(TOGGLE);
        assert!(rig.menu.open && super::super::reserved(0x72) == (vk != 0));
    }
}

/// The two keys are taken before the menu's poll, but not while it waits for one: it says there that they are not free.
#[test]
fn a_key_of_the_engines_own_pressed_for_an_action_is_said_to_be_taken() {
    use crate::modules::gameinput::after_own_keys;
    let Some(mut rig) = alone("settings::menu::compare::tests::a_key_of_the_engines_own_pressed_for_an_action_is_said_to_be_taken") else { return };
    let game = rig.playing(Script::default());
    let nothing = super::super::tests::NOTHING;
    let bind = Row::Bind(rebind::binds().iter().position(|key| *key == "horn").unwrap());
    let before = rebind::keys_of("horn");
    // As `input` does with a poll.
    let poll = |rig: &mut Rig, held: &[u8], actions: u32| {
        let keys = after_own_keys(held);
        rig.menu.poll(&super::super::Poll { held: actions, anything: !keys.is_empty(), keys: &keys, ..nothing });
        super::super::CAPTURING.store(rig.menu.rebind.is_some(), Ordering::Release);
        keys.len()
    };
    for (vk, name) in [(monitor::compare_key(), "F3"), (suspect_gpu::overlay::perf::key_code(), "F9")] {
        go_to(&mut rig.menu, bind);
        rig.menu.set(engine(SHARPEN), 5);
        poll(&mut rig, &[0x0D], CONFIRM);
        poll(&mut rig, &[], 0);
        assert!(rig.menu.rebind.is_some());
        assert_eq!(poll(&mut rig, &[vk], 0), 1);
        assert_eq!((rig.note(), rig.menu.rebind.is_none()), (format!("{name} is one of the engine's own keys.").as_str(), true));
        // Held on, and pressed again: the key's own use, and nobody else's.
        for _ in 0..3 {
            assert_eq!(poll(&mut rig, &[vk], 0), 0);
        }
        assert!(!is_running(&rig.menu), "the press was the answer");
        poll(&mut rig, &[], 0);
        rig.tap(DISCARD);
    }
    assert_eq!(rebind::keys_of("horn"), before);
    game.pass(1.0);
    go_to(&mut rig.menu, bind);
    rig.menu.set(engine(SHARPEN), 5);
    assert_eq!(poll(&mut rig, &[monitor::compare_key()], 0), 0);
    assert!(is_running(&rig.menu), "{}", rig.note());
}

#[test]
fn only_what_is_seen_and_not_written_at_once_is_compared() {
    for id in [SettingId::Resolution, SettingId::WindowMode, SettingId::Vsync, SettingId::Refresh, SettingId::Hdr, SettingId::HdrAuto, SettingId::ControlPreset, SettingId::KbmEnabled, SettingId::GraphicsPreset, SettingId::FrameGen, SettingId::Language, SettingId::FirstPersonFov] {
        assert!(!is_seen(id), "{id:?}");
    }
    for id in [SettingId::HdrContrast, SettingId::HdrRenodxUpgrade, SettingId::HdrExposure, SettingId::Vignette, SettingId::RrPreset, SettingId::DlssNrTone] {
        assert!(is_seen(id), "{id:?}");
    }
    assert!(shortened(&"x".repeat(60)).chars().count() <= 40 && shortened("B: Sharpening") == "B: Sharpening");
}
