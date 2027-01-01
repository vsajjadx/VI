//! What the menu lists and where. The rows are the engine's own tables ([`SettingId`],
//! `suspect_settings_core::own::OWN`), so an option added to one of them shows here by itself: the lists below
//! only put rows in an order and in Suspect's categories, and a row none of them names goes by its table's
//! own tab or group.

use suspect_ingame_ui::{SettingId, Tab};
use suspect_settings_core::offered;
use suspect_settings_core::own::{Group, OWN, PICTURE_MODE};

use super::{bench, mods, optimize, saved, tuner};
use crate::modules::gameinput::mouse::rebind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    /// A row of the engine's own menu.
    Engine(SettingId),
    /// An option of `[suspect]`, by its place in the table.
    Own(usize),
    /// A setting of the achievements' notices.
    Notice(Notice),
    /// An achievement, by its place among those the filter leaves.
    Medal(usize),
    /// What a key or a mouse button does, by its place in [`rebind::binds`].
    Bind(usize),
    /// Something to press.
    Press(Press),
    /// A line of the page of recommendations and profiles.
    Tune(optimize::Line),
    /// A line of the benchmark's page.
    Bench(bench::Line),
    /// A browser row, distinct from the engine graphics options.
    Mod(mods::Line),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    Toasts,
    Progress,
    Sound,
    Volume,
    Position,
    HideSecrets,
    Filter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Press {
    SavePreset,
    ShareCopy,
    SharePaste,
    Bundle,
    ExitGame,
    TestToast,
    ResetKeys,
    /// The search for the option that spoils the picture.
    Culprit,
}

impl Press {
    pub(super) const ALL: [Press; 8] =
        [Press::SavePreset, Press::ShareCopy, Press::SharePaste, Press::Bundle, Press::ExitGame, Press::TestToast, Press::ResetKeys, Press::Culprit];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum Page {
    Optimize,
    Display,
    Upscaling,
    Performance,
    Image,
    RayTracing,
    Textures,
    Game,
    Mods,
    Controller,
    Controls,
    Monitor,
    Achievements,
    Bench,
    Advanced,
}

/// A category: its glyph in Windows' icon font, and the keys of its name and of the line under it.
pub(super) struct PageDef {
    pub(super) page: Page,
    pub(super) icon: char,
    pub(super) name: &'static str,
    pub(super) about: &'static str,
}

const fn page(page: Page, icon: char, name: &'static str, about: &'static str) -> PageDef {
    PageDef { page, icon, name, about }
}

/// The side bar, in its order. The bar has no room for more.
pub(super) const PAGES: [PageDef; 15] = [
    page(Page::Optimize, '\u{E945}', "menu.page.optimize", "menu.page_about.optimize"),
    page(Page::Display, '\u{E7F4}', "menu.cat.display", "menu.about.display"),
    page(Page::Upscaling, '\u{E740}', "menu.cat.upscaling", "menu.about.upscaling"),
    page(Page::Performance, '\u{EC4A}', "menu.cat.performance", "menu.about.performance"),
    page(Page::Image, '\u{E91B}', "menu.cat.image", "menu.about.image"),
    page(Page::RayTracing, '\u{E706}', "menu.page.ray_tracing", "menu.page_about.ray_tracing"),
    page(Page::Textures, '\u{E81E}', "menu.page.textures", "menu.page_about.textures"),
    page(Page::Game, '\u{E768}', "menu.cat.game", "menu.about.game"),
    page(Page::Mods, '\u{E8B7}', "menu.page.mods", "menu.page_about.mods"),
    page(Page::Controller, '\u{E7FC}', "menu.page.controller", "menu.page_about.controller"),
    page(Page::Controls, '\u{E765}', "menu.page.controls", "menu.page_about.controls"),
    page(Page::Monitor, '\u{E9D9}', "menu.page.monitor", "menu.page_about.monitor"),
    page(Page::Achievements, '\u{E734}', "menu.page.achievements", "menu.page_about.achievements"),
    page(Page::Bench, '\u{E916}', "menu.page.bench", "menu.page_about.bench"),
    page(Page::Advanced, '\u{E713}', "menu.page.untested", "menu.page_about.advanced"),
];

pub(super) fn def_of(page: Page) -> &'static PageDef {
    PAGES.iter().find(|def| def.page == page).unwrap_or(&PAGES[0])
}

/// The engine's rows that only described its first performance HUD and the hint of its first menu, which are
/// never drawn: the monitor (F9) has its own page.
const FIRST_HUD: [SettingId; 5] = [
    SettingId::PerfHud,
    SettingId::PerfOverlayStyle,
    SettingId::PerfCorner,
    SettingId::HudSpecs,
    SettingId::BootHint,
];

/// Whether the menu has no line for the engine's row: one of its first HUD, or an option that is not offered
/// ([`offered`]). The file's value of it is read and kept.
pub(super) fn left_out(id: SettingId) -> bool {
    if crate::settings::vi_limits().is_some() && (crate::settings::overlay::vi_unavailable(id) || matches!(id,
        SettingId::KeyboardDriving | SettingId::VehicleAutoCenter | SettingId::RawTreeQuality |
        SettingId::RawRtDirectionalShadows | SettingId::MfgUnlocker)) {
        return true;
    }
    FIRST_HUD.contains(&id) || saved::place(Row::Engine(id)).is_some_and(|(section, key)| !offered::option(section, key))
}

/// A row as the tables below name it.
#[derive(Clone, Copy, PartialEq)]
enum Name {
    E(SettingId),
    O(&'static str),
    P(Press),
}

use Name::{E, O, P};

/// The rows of each category in the menu's order. A name no table has (an option of another version) is passed
/// over.
const ORDER: [(Page, &[Name]); 10] = [
    (
        Page::Display,
        &[
            E(SettingId::GraphicsPreset),
            P(Press::SavePreset),
            P(Press::ShareCopy),
            P(Press::SharePaste),
            O("picture_mode"),
            E(SettingId::Resolution),
            O("ultrawide"),
            E(SettingId::WindowMode),
            E(SettingId::Refresh),
            E(SettingId::Vsync),
            E(SettingId::NoTearing),
            E(SettingId::SyncInterval),
            E(SettingId::BackgroundFps),
            E(SettingId::Language),
            E(SettingId::Hdr),
            E(SettingId::HdrAuto),
            O("hdr_with_windows"),
            E(SettingId::HdrTonemap),
            E(SettingId::HdrPeak),
            E(SettingId::HdrPaperWhite),
            E(SettingId::HdrBrightness),
            O("game_hdr_peak"),
            O("game_hdr_black_level"),
            O("game_hdr_brightness"),
        ],
    ),
    (
        Page::Upscaling,
        &[
            E(SettingId::Upscaler),
            E(SettingId::UpscaleQuality),
            E(SettingId::DlssPreset),
            E(SettingId::ScalingMode),
            E(SettingId::Sharpening),
            E(SettingId::SharpenMode),
            E(SettingId::StreamlineFg),
            E(SettingId::FrameGen),
            E(SettingId::FgCamera),
            E(SettingId::MfgUnlocker),
            E(SettingId::Reflex),
            E(SettingId::FrameWarp),
            E(SettingId::FrameWarpWithFg),
            O("frame_warp_reach"),
            E(SettingId::RayReconstruction),
            E(SettingId::RrMode),
            E(SettingId::RrPreset),
            E(SettingId::RrRaw),
            E(SettingId::DlssNr),
            O("neural_rendering_route"),
            O("neural_rendering_place"),
            O("neural_rendering_scale"),
            E(SettingId::DlssNrBuild),
            O("neural_rendering_style"),
            E(SettingId::DlssNrIntensity),
            E(SettingId::DlssNrStructure),
            E(SettingId::DlssNrTone),
            E(SettingId::DlssNrSkin),
        ],
    ),
    (
        Page::Performance,
        &[
            O("fps_mode"),
            O("draw_scale"),
            O("crowd_density"),
            O("traffic_density"),
            E(SettingId::ViewDistance),
            E(SettingId::LodScale),
        ],
    ),
    (
        Page::Image,
        &[
            P(Press::Culprit),
            E(SettingId::Exposure),
            E(SettingId::Gamma),
            E(SettingId::Taa),
            E(SettingId::MotionBlur),
            E(SettingId::MotionBlurScale),
            E(SettingId::MotionBlurLimit),
            E(SettingId::DepthOfField),
            E(SettingId::Vignette),
            E(SettingId::AimVignette),
            O("dark_edges"),
            E(SettingId::HeatHaze),
            E(SettingId::DirectionalShadowQuality),
            E(SettingId::LocalShadowQuality),
            E(SettingId::SoftShadows),
            E(SettingId::HairTileShadows),
            E(SettingId::VolumetricsQuality),
            E(SettingId::ReflectionQuality),
            E(SettingId::WaterQuality),
        ],
    ),
    (
        Page::RayTracing,
        &[O("ray_tracing"), O("host_ray_tracing"), E(SettingId::RtQuality), E(SettingId::RtGiUltra)],
    ),
    (
        Page::Textures,
        &[
            E(SettingId::TextureDetail),
            E(SettingId::TextureBias),
            E(SettingId::Aniso16),
            O("anisotropy"),
            E(SettingId::VramLimit),
            E(SettingId::CardBudget),
            E(SettingId::StreamBudget),
            E(SettingId::NvapiCvv),
            O("kept_textures_mb"),
            O("inflate_cache_mb"),
            O("texture_thinning"),
            O("vram_zones"),
        ],
    ),
    (
        Page::Game,
        &[
            E(SettingId::FirstPerson),
            E(SettingId::FirstPersonFov),
            E(SettingId::HudPlacement),
            E(SettingId::HudScale),
            E(SettingId::WeatherFix),
            E(SettingId::RainFix),
            E(SettingId::WaterDisturberOrder),
            O("audio_output"),
            O("discord_presence"),
            P(Press::Bundle),
            P(Press::ExitGame),
        ],
    ),
    (
        Page::Controller,
        &[
            E(SettingId::Prompts),
            E(SettingId::PadChord),
            E(SettingId::PadFirstPerson),
            E(SettingId::DsTriggers),
            E(SettingId::DsTriggerStrength),
            O("ds_strength_left"),
            O("ds_strength_right"),
            E(SettingId::DsTriggerRumble),
            E(SettingId::DsHaptics),
            E(SettingId::DsHapticsGain),
            E(SettingId::DsPs5Feel),
            O("ds_effects"),
            E(SettingId::DsSpeaker),
            E(SettingId::DsSpeakerGain),
            E(SettingId::DsPoliceRadio),
            E(SettingId::DsLightbar),
            O("ds_lightbar_color"),
            E(SettingId::TouchpadMap),
            O("left_stick_sensitivity"),
            O("left_stick_curve"),
            O("right_stick_sensitivity"),
            O("right_stick_curve"),
        ],
    ),
    (
        Page::Controls,
        &[
            E(SettingId::KbmEnabled),
            E(SettingId::MixedInput),
            E(SettingId::LookSensitivity),
            E(SettingId::InvertY),
            E(SettingId::WheelInvert),
            E(SettingId::KeyboardDriving),
            E(SettingId::VehicleAutoCenter),
            O("native_actions"),
            O("native_wheel"),
            O("native_shoulder_key"),
            O("native_dive_key"),
            O("native_throw_key"),
            O("native_vehicle_aim_key"),
            E(SettingId::ControlPreset),
        ],
    ),
    (Page::Monitor, &[E(SettingId::ReduceMotion)]),
];

/// The rows a group starts at within its category, with the key of the group's name.
const GROUPS: &[(Name, &str)] = &[
    (E(SettingId::GraphicsPreset), "menu.group.presets"),
    (E(SettingId::Resolution), "menu.group.output"),
    (E(SettingId::Refresh), "menu.group.rate"),
    (E(SettingId::Language), "menu.group.language"),
    (E(SettingId::Hdr), "menu.group.hdr"),
    (E(SettingId::HdrExposure), "menu.group.hdr_grade"),
    (E(SettingId::Upscaler), "menu.group.upscaler"),
    (E(SettingId::Sharpening), "menu.group.sharpening"),
    (E(SettingId::FrameGen), "menu.group.generation"),
    (E(SettingId::Reflex), "menu.group.latency"),
    (E(SettingId::RayReconstruction), "menu.group.neural"),
    (E(SettingId::DlssNr), "menu.group.dlss5"),
    (P(Press::Culprit), "menu.group.culprit"),
    (E(SettingId::Exposure), "menu.group.look"),
    (E(SettingId::DirectionalShadowQuality), "menu.group.quality"),
    (E(SettingId::VramLimit), "menu.group.memory"),
    (P(Press::Bundle), "menu.group.session"),
    (E(SettingId::DsTriggers), "menu.group.dualsense"),
    (O("left_stick_sensitivity"), "menu.group.sticks"),
    (O("pad_a"), "menu.group.buttons"),
    (O("native_actions"), "menu.group.native"),
    (E(SettingId::ControlPreset), "menu.group.keys"),
    (O("monitor"), "menu.group.panel"),
    (O("monitor_gpu"), "menu.group.shown"),
    (O("monitor_key"), "menu.group.keys"),
    (E(SettingId::ReduceMotion), "menu.group.notices"),
];

fn name_of(row: Row) -> Option<Name> {
    match row {
        Row::Engine(id) => Some(E(id)),
        Row::Own(i) => OWN.get(i).map(|def| O(def.key)),
        Row::Press(press) => Some(P(press)),
        Row::Notice(_) | Row::Medal(_) | Row::Bind(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => None,
    }
}

/// The key of the name of the group that starts at `row`.
pub(super) fn group_of(row: Row) -> Option<&'static str> {
    if row == Row::Bind(0) {
        return Some("menu.group.binds");
    }
    let name = name_of(row)?;
    GROUPS.iter().find(|(first, _)| *first == name).map(|&(_, key)| key)
}

fn placed(name: Name) -> Option<(Page, usize)> {
    ORDER.iter().find_map(|(page, names)| Some((*page, names.iter().position(|n| *n == name)?)))
}

/// The category `row` is in; `None` for the engine's rows that are [`left_out`].
pub(super) fn page_of(row: Row) -> Option<Page> {
    if let Row::Own(i) = row && crate::settings::vi_limits().is_some()
        && matches!(OWN[i].key, "crowd_density" | "traffic_density") {
        return None;
    }
    if let Row::Engine(id) = row
        && left_out(id)
    {
        return None;
    }
    if let Some((page, _)) = name_of(row).and_then(placed) {
        return Some(page);
    }
    Some(match row {
        Row::Engine(id) if id == SettingId::RawTweaks || id.is_raw() => Page::Advanced,
        Row::Engine(SettingId::Achievements) => Page::Achievements,
        Row::Engine(id) => match id.spec().home {
            Tab::Graphics => Page::Image,
            Tab::DisplayHdr => Page::Display,
            Tab::Controls => Page::Controller,
            Tab::OverlayHud => Page::Monitor,
            Tab::Experimental => Page::Advanced,
            Tab::Achievements => Page::Achievements,
        },
        Row::Own(i) => match OWN[i].group {
            Group::Monitor => Page::Monitor,
            Group::Controller => Page::Controller,
            Group::Performance => Page::Performance,
            Group::RayTracing => Page::RayTracing,
            #[allow(unreachable_patterns, reason = "groups other tables add")]
            Group::Game | _ => Page::Game,
        },
        Row::Notice(_) | Row::Medal(_) | Row::Press(Press::TestToast) => Page::Achievements,
        Row::Bind(_) | Row::Press(Press::ResetKeys) => Page::Controls,
        Row::Press(_) => Page::Game,
        Row::Tune(_) => Page::Optimize,
        Row::Bench(_) => Page::Bench,
        Row::Mod(_) => Page::Mods,
    })
}

/// Every option of the two tables that has a category, in the tables' order.
pub(super) fn options() -> impl Iterator<Item = Row> {
    let engine = SettingId::ALL.into_iter().map(Row::Engine);
    engine.chain((0..OWN.len()).map(Row::Own)).filter(|&row| page_of(row).is_some())
}

/// The options that are not offered and have a row: no line of the menu's, but part of what a copy of the settings
/// holds, a preset's values among them.
pub(super) fn unlisted() -> impl Iterator<Item = Row> {
    offered::OPTIONS.iter().filter_map(|(section, key)| saved::row_of(section, key))
}

/// The rows of `page` from top to bottom. The fields of the game's settings block (`raw`) are listed only while
/// the player has asked for them. The two pages that are no list of options have here the lines that are always on
/// them: the menu lists the rest ([`optimize::lines`], [`bench::lines`]).
pub(super) fn on_page(page: Page, raw: bool, medals: usize) -> Vec<Row> {
    let mut list: Vec<Row> = match page {
        Page::Optimize => {
            use optimize::Line::{Auto, Profile};
            return [Auto(tuner::Line::Target), Auto(tuner::Line::Measure), Profile].map(Row::Tune).into();
        }
        Page::Bench => return [bench::Line::Compare, bench::Line::Scene, bench::Line::Start].map(Row::Bench).into(),
        Page::Mods => return [mods::Line::Category, mods::Line::Filter, mods::Line::Search].map(Row::Mod).into(),
        Page::Achievements => vec![Row::Engine(SettingId::Achievements)],
        _ => {
            let shown = |row: &Row| page_of(*row) == Some(page) && (raw || !matches!(row, Row::Engine(id) if id.is_raw()));
            options().chain(Press::ALL.map(Row::Press)).filter(shown).collect()
        }
    };
    // The monitor's own options go before the engine's notices, whatever their tables' order.
    let at = |row: &Row| {
        let place = name_of(*row).and_then(placed).map(|(_, at)| at);
        match (page, row) {
            (Page::Monitor, Row::Own(_)) => 0,
            (Page::Advanced, Row::Engine(SettingId::RawTweaks)) => 0,
            (Page::Controls, Row::Press(_)) => usize::MAX,
            _ => place.map_or(1000, |at| at + 1),
        }
    };
    list.sort_by_key(at);
    match page {
        Page::Achievements => {
            use Notice::{Filter, HideSecrets, Position, Progress, Sound, Toasts, Volume};
            list.extend([Toasts, Position, Sound, Volume, Progress, HideSecrets].map(Row::Notice));
            list.extend([Row::Press(Press::TestToast), Row::Notice(Filter)]);
            list.extend((0..medals).map(Row::Medal));
        }
        Page::Controls => {
            let last = list.pop();
            list.extend((0..rebind::binds().len()).map(Row::Bind));
            list.extend(last);
        }
        _ => {}
    }
    list
}

/// Whether a change of `row` is in force as soon as it is made, as one tries it: the keys and the mouse, the
/// achievements, the field of view and the switch that lists the game's fields. The rest is prepared first and
/// applied together.
pub(super) fn at_once(row: Row) -> bool {
    matches!(row, Row::Engine(SettingId::FirstPersonFov | SettingId::RawTweaks))
        || matches!(page_of(row), Some(Page::Controls | Page::Achievements))
}

/// The rows that can leave the player without a picture.
pub(super) fn of_the_screen(row: Row) -> bool {
    use SettingId::{Hdr, HdrAuto, NoTearing, Resolution, Vsync, WindowMode};
    match row {
        Row::Engine(id) => matches!(id, WindowMode | Hdr | HdrAuto | Vsync | NoTearing | Resolution),
        Row::Own(i) => matches!(OWN[i].key, "ultrawide" | "hdr_with_windows"),
        _ => false,
    }
}

/// Whether `row` sets other options in the file, for the next start.
pub(super) fn is_a_set(row: Row) -> bool {
    match row {
        Row::Engine(id) => id == SettingId::GraphicsPreset,
        Row::Own(i) => OWN[i].key == PICTURE_MODE,
        _ => false,
    }
}

pub(super) fn own(key: &str) -> Option<Row> {
    OWN.iter().position(|def| def.key == key).map(Row::Own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_of_the_engines_menu_is_on_one_page_but_those_left_out() {
        for id in SettingId::ALL {
            let row = Row::Engine(id);
            let pages: Vec<Page> = PAGES.iter().map(|def| def.page).filter(|&page| on_page(page, true, 0).contains(&row)).collect();
            if left_out(id) {
                assert!(pages.is_empty(), "{id:?} is on {pages:?}");
            } else {
                assert_eq!(pages, [page_of(row).unwrap()], "{id:?}");
            }
        }
    }

    #[test]
    fn every_option_of_the_suspect_section_is_on_one_page() {
        for (i, def) in OWN.iter().enumerate() {
            let pages = PAGES.iter().filter(|page| on_page(page.page, false, 0).contains(&Row::Own(i))).count();
            assert_eq!(pages, 1, "{}", def.key);
        }
    }

    #[test]
    fn everything_to_press_is_on_one_page_and_no_page_lists_a_row_twice() {
        for press in Press::ALL {
            let pages = PAGES.iter().filter(|page| on_page(page.page, true, 0).contains(&Row::Press(press))).count();
            assert_eq!(pages, 1, "{press:?}");
        }
        for page in &PAGES {
            let rows = on_page(page.page, true, 9);
            assert!(!rows.is_empty(), "{:?}", page.page);
            for (i, row) in rows.iter().enumerate() {
                assert!(!rows[..i].contains(row), "{:?} lists {row:?} twice", page.page);
            }
        }
    }

    #[test]
    fn the_games_own_fields_show_only_when_asked_for_below_their_switch() {
        use suspect_settings_core::registry::RAW_BLOCK_REGISTRY;
        let raw = |rows: &[Row]| rows.iter().filter(|row| matches!(row, Row::Engine(id) if id.is_raw())).count();
        assert_eq!(raw(&on_page(Page::Advanced, false, 0)), 0);
        let rows = on_page(Page::Advanced, true, 0);
        assert_eq!(rows[0], Row::Engine(SettingId::RawTweaks));
        let listed: Vec<&str> =
            rows.iter().filter_map(|row| if let Row::Engine(id) = row { id.canon() } else { None }).filter(|c| c.section == "raw_block").map(|c| c.key).collect();
        assert_eq!(listed.len(), raw(&rows));
        assert_eq!(listed.len(), RAW_BLOCK_REGISTRY.iter().filter(|raw| offered::option("raw_block", raw.key)).count());
        for key in listed {
            assert!(RAW_BLOCK_REGISTRY.iter().any(|raw| raw.key == key), "{key}");
        }
    }

    #[test]
    fn the_order_names_each_row_once_and_none_that_is_left_out() {
        let names: Vec<Name> = ORDER.iter().flat_map(|(_, names)| names.iter().copied()).collect();
        for (i, name) in names.iter().enumerate() {
            assert!(!names[..i].contains(name), "name {i}");
        }
        let groups = GROUPS.iter().map(|&(name, _)| name);
        for id in names.iter().copied().chain(groups).filter_map(|name| if let E(id) = name { Some(id) } else { None }) {
            assert!(!left_out(id), "{id:?}");
        }
    }

    /// What changes nothing has no line on any page, and the file's reader still finds its row.
    #[test]
    fn an_option_that_is_not_offered_has_no_line() {
        use suspect_settings_core::registry::{REGISTRY, Surface};
        for &(section, key) in offered::OPTIONS {
            let def = REGISTRY.iter().find(|def| (def.section, def.key) == (section, key));
            let Some(row) = saved::row_of(section, key) else {
                assert!(def.is_some_and(|def| def.surface == Surface::LauncherOnly), "[{section}] {key}");
                continue;
            };
            assert_eq!(page_of(row), None, "[{section}] {key}");
            assert!(PAGES.iter().all(|def| !on_page(def.page, true, 0).contains(&row)), "[{section}] {key}");
            assert_eq!(super::super::words::option_name(key), Some(super::super::words::label(row)), "{key}: a result of an earlier run names it");
        }
    }

    #[test]
    fn pages_are_listed_once_and_have_room_in_the_side_bar() {
        for (i, def) in PAGES.iter().enumerate() {
            assert!(!PAGES[..i].iter().any(|other| other.page == def.page));
        }
    }
}
