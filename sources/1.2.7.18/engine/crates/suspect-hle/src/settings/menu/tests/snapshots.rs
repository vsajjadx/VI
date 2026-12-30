//! The menu as pictures, to look at: every category, a row whose choices are gone through, a question and the list of
//! achievements, in English and in Spanish. `SUSPECT_UI_SNAPSHOT` says where they are written:
//! `f10-<what>-<language>.png` as a 1080p output shows them, and `f10-<what>-<language>@<lines>.png` for some of them
//! on the other outputs. Without it the scenes are only made. Written or not, nothing the menu says may lack room on
//! any of those outputs, whichever row the keys are on.

use suspect_gpu::overlay::suspect::scene::{Scene, cut_words, snapshot};
use suspect_ingame_ui::line::Line;
use suspect_ingame_ui::{AchievementRowView, AchievementTier};

use super::*;

/// The language of the process that draws, in the one the test starts for it.
const CHILD: &str = "SUSPECT_TEST_MENU_SNAPSHOT";
/// Pixels to a unit on a 720p output, a 1080p one, a 1440p one (3440x1440 too: the menu goes by the height) and 4K.
const OUTPUTS: [(&str, f32); 4] = [("720", 2.0 / 3.0), ("1080", 1.0), ("1440", 4.0 / 3.0), ("2160", 2.0)];
/// The pictures that are written for every output.
const EVERYWHERE: [&str; 5] = ["optimize", "display", "question", "medals", "culprit-ask"];

#[test]
fn snapshots_of_the_menu() {
    let Ok(language) = std::env::var(CHILD) else {
        // The texts' language, the settings and the menu are the process's: one of its own for each language.
        let start = |language: &'static str| {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "settings::menu::tests::snapshots::snapshots_of_the_menu", "--nocapture"])
                .env(CHILD, language)
                .env("SUSPECT_CONTROLS", "mnk")
                .env("SUSPECT_LANGUAGE", language)
                .env_remove("SUSPECT_LOCK_ENV")
                .env_remove("SUSPECT_BENCH_PROFILE")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            (language, child)
        };
        let drawn = |(language, child): (&str, std::process::Child)| {
            let output = child.wait_with_output().unwrap();
            let said = String::from_utf8_lossy(&output.stdout);
            (!output.status.success() || !said.contains("1 passed")).then(|| format!("{language}: {said}{}", String::from_utf8_lossy(&output.stderr)))
        };
        // Both at once: measuring every row takes each a while.
        let failed: Vec<String> = ["en", "es"].map(start).into_iter().filter_map(drawn).collect();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
        return;
    };
    let home = std::env::temp_dir().join(format!("suspect-menu-snapshots-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("suspect.toml");
    std::fs::write(&file, "[graphics]\nupscaler = \"dlss\"\n").unwrap();
    suspect_core::i18n::initialize(Some(&language));
    assert_eq!(suspect_core::i18n::language(), language);
    unified_config::set_active_path(Some(file.clone()));
    crate::settings::own::start(&UnifiedDoc::new());
    crate::settings::load(file.with_extension("ini"));
    follow_keys();
    let mut menu = Menu::at_start();
    menu.open();
    menu.held.output = (1920, 1080);
    menu.has_stable = true;
    optimize::pretend(this_pc());
    medals(&mut menu);

    // Everything that lacks room is said at the end, not the first of it alone.
    let cramped = std::cell::RefCell::new(Vec::new());
    let seen = std::cell::RefCell::new(std::collections::HashSet::new());
    let fits = |scene: &Scene, what: &str| {
        // What a scene before this one had the same is not measured again: most of the menu, from row to row.
        let mut new = Scene::new(scene.width, scene.height);
        new.items = scene.items.iter().filter(|item| seen.borrow_mut().insert(format!("{item:?}"))).cloned().collect();
        for (output, s) in OUTPUTS {
            let cut = cut_words(&new, s);
            if !cut.is_empty() {
                cramped.borrow_mut().push(format!("{what} at {output}p: {cut:?}"));
            }
        }
    };
    let dir = std::env::var_os("SUSPECT_UI_SNAPSHOT").map(PathBuf::from);
    let write = |scene: &Scene, name: &str| {
        fits(scene, name);
        let Some(dir) = &dir else { return };
        std::fs::create_dir_all(dir).unwrap();
        for (output, s) in OUTPUTS.into_iter().filter(|(output, _)| *output == "1080" || EVERYWHERE.contains(&name)) {
            let at = if output == "1080" { String::new() } else { format!("@{output}") };
            std::fs::write(dir.join(format!("f10-{name}-{language}{at}.png")), snapshot(scene, s)).unwrap();
        }
    };
    let picture = |menu: &mut Menu, name: &str, word: &str| {
        let scene = pages::scene(menu);
        let text = scene.texts();
        assert!(text.contains(word), "{name} in {language}: {word:?} is not in {text}");
        write(&scene, name);
    };
    for def in &PAGES {
        menu.page = def.page;
        menu.set_cursor(2);
        picture(&mut menu, &format!("{:?}", def.page).to_lowercase(), t(def.name));
    }
    // The keys on each row in turn: what is said under the rows changes with it.
    for def in &PAGES {
        menu.page = def.page;
        for at in 0..menu.rows().len() {
            menu.set_cursor(at);
            fits(&pages::scene(&mut menu), &format!("{:?}, row {at}", def.page));
        }
    }
    let category = |menu: &Menu| t(PAGES.iter().find(|def| def.page == menu.page).unwrap().name);
    // The list of achievements, on one that is not out yet.
    go_to(&mut menu, Row::Medal(2));
    let word = category(&menu);
    picture(&mut menu, "medals", word);
    // A row whose choices are gone through.
    let quality = engine(SettingId::UpscaleQuality);
    go_to(&mut menu, quality);
    menu.confirm();
    assert!(menu.edit.is_some(), "{:?}", menu.note);
    let word = category(&menu);
    picture(&mut menu, "edit", word);
    menu.edit = None;
    // The cards that ask which of what was prepared spoils the picture.
    // With something prepared the foot has the most keys there are.
    menu.set(engine(SettingId::Sharpening), 6);
    let word = category(&menu);
    picture(&mut menu, "prepared", word);
    menu.draft.clear();
    assert!(draft::keep(&mut menu, &[(engine(SettingId::TextureBias), 3), (engine(SettingId::TextureDetail), 1)]));
    for (name, scene) in culprit::tests::cards(&menu) {
        write(&scene, name);
    }
    menu.draft.clear();
    // A question: what was prepared needs the game started again.
    go_to(&mut menu, engine(SettingId::Resolution));
    menu.step_row(true);
    draft::request_apply(&mut menu);
    assert!(menu.dialog.is_some(), "{:?}", menu.note);
    let word = category(&menu);
    picture(&mut menu, "question", word);
    let _ = std::fs::remove_dir_all(home);
    let cramped = cramped.into_inner();
    assert!(cramped.is_empty(), "in {language} there is no room for:\n{}", cramped.join("\n"));
}

/// Achievements of every kind in the list: out with and without its day, part of the way, not begun, secret, and
/// one with a name and words as long as what the game hands over has room for.
fn medals(menu: &mut Menu) {
    let all = &mut menu.held.achievements;
    all.settings.enabled = true;
    let kinds = [
        ("Welcome to Vice City", "Reach the city for the first time.", 100, 1, "2026-12-24", false, AchievementTier::Bronze),
        ("Off the Boat", "Complete the first mission.", 100, 1, "", false, AchievementTier::Bronze),
        ("Collector", "Find 100 hidden packages.", 37, 100, "", false, AchievementTier::Silver),
        ("Cleaning the Streets", "Complete 12 levels of the vigilante missions.", 0, 12, "", false, AchievementTier::Gold),
        ("Secret one", "Nobody is told what this one asks for.", 0, 1, "", true, AchievementTier::Mythic),
        ("The Longest Name an Achievement May Have in Here", "", 100, 1, "2026-12-25", false, AchievementTier::Gold),
    ];
    for (i, (title, about, percent, max_value, date, hidden, tier)) in kinds.into_iter().enumerate() {
        let about = if about.is_empty() { "words ".repeat(16) } else { about.to_owned() };
        all.rows[i] = AchievementRowView {
            id: i as u32 + 1,
            title: Line::format(format_args!("{title}")),
            description: Line::format(format_args!("{}", about.trim_end())),
            gamerscore: 10 * (i as u16 + 1),
            tier,
            percent,
            max_value,
            hidden,
            imported: i == 1,
            unlocked_date: Line::format(format_args!("{date}")),
        };
    }
    (all.len, all.unlocked_base, all.total_base, all.earned_gamerscore, all.total_gamerscore) = (kinds.len(), 3, 6, 90, 210);
}
