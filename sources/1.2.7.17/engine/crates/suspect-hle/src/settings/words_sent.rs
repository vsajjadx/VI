//! Every word of the option tables, followed to the variable the start sends for it and to what reads that variable.
//!
//! An option whose word its reader does not know does nothing, or something else: "on" for the shader replacements was
//! sent as `1`, which its reader took for the name of a folder, and the game did not start. This goes over all of them,
//! so a new option or a new word has to say who reads it.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::Path;

use suspect_game::settings::SETTINGS;
use suspect_gpu::shader_replace::{Asked, asked};
use suspect_settings_core::offered;

use super::contract::Row;
use super::unified_config::{UnifiedDocument, build_startup_plan};

/// The values one reader takes.
enum Takes {
    /// The usual words for on and off.
    Switch,
    Words(&'static [&'static str]),
    Number(f64, f64),
    /// The reader itself.
    Checked(fn(&str) -> bool),
}

use Takes::{Checked, Number, Switch, Words};

const DRAWN: &str = "crates/suspect-gpu/src/pipeline/make.rs";
const HAPTICS: &str = "crates/suspect-hle/src/modules/gameinput/haptics.rs";
const PLAYSTATION: &str = "crates/suspect-hle/src/modules/gameinput/playstation.rs";
const STARTS: &str = "crates/suspect-hle/src/settings/extra.rs";
const OVERLAY: &str = "crates/suspect-hle/src/settings/overlay.rs";

/// The variables of the start, the file (under `engine/`) that reads each one, and what it takes. The words are those
/// of the reader's own `match`: `the_table_of_readers_is_what_the_readers_have` looks for them there.
const READERS: &[(&str, &str, Takes)] = &[
    ("SUSPECT_CACHE_DIR", "crates/suspect-core/src/config.rs", Checked(|text| !text.is_empty())),
    ("SUSPECT_MONITOR", "crates/suspect-gpu/src/monitor.rs", Checked(|text| !text.is_empty())),
    // Any other word is a window there.
    ("SUSPECT_DISPLAY_MODE", "crates/suspect-gpu/src/host.rs", Checked(|text| matches!(text, "windowed" | "borderless" | "fullscreen"))),
    ("SUSPECT_VSYNC", "crates/suspect-gpu/src/host.rs", Switch),
    ("SUSPECT_SYNC_INTERVAL", "crates/suspect-gpu/src/host.rs", Number(0.0, 4.0)),
    ("SUSPECT_NO_TEARING", "crates/suspect-gpu/src/host.rs", Switch),
    ("SUSPECT_HDR", "crates/suspect-gpu/src/hdr.rs", Switch),
    ("SUSPECT_HDR_AUTO", "crates/suspect-gpu/src/hdrauto.rs", Switch),
    ("SUSPECT_HDR_TONEMAP", "crates/suspect-gpu/src/tonemap.rs", Checked(|text| text == "off" || suspect_gpu::tonemap::tone_mapper_of(text).is_some())),
    ("SUSPECT_HDR_PAPER_WHITE", "crates/suspect-gpu/src/hdr.rs", Number(80.0, 500.0)),
    ("SUSPECT_HDR_GAME_NITS", "crates/suspect-gpu/src/tonemap.rs", Number(40.0, 1000.0)),
    // Under 100 it is taken as 100.
    ("SUSPECT_HDR_PEAK_NITS", "crates/suspect-gpu/src/hdr.rs", Number(1.0, 10_000.0)),
    ("SUSPECT_HDR_BRIGHTNESS", "crates/suspect-gpu/src/tonemap.rs", Number(0.25, 4.0)),
    ("SUSPECT_HDR_VIGNETTE", "crates/suspect-gpu/src/tonemap.rs", Number(0.0, 2.0)),
    (suspect_gpu::frame::UNFOCUSED_FPS_VAR, "crates/suspect-gpu/src/frame.rs", Checked(|text| text == "0" || suspect_gpu::frame::parse_unfocused_fps(Some(text)).is_some())),
    ("SUSPECT_STRETCH", "crates/suspect-gpu/src/planes.rs", Words(&["1"])),
    ("SUSPECT_DLSS_PRESET", "crates/suspect-gpu/src/dlss.rs", Checked(|text| suspect_gpu::dlss::parse_sr_preset(Some(text)) != suspect_gpu::dlss::parse_sr_preset(None))),
    ("SUSPECT_FRAME_WARP", "crates/suspect-gpu/src/framewarp.rs", Words(&["on"])),
    ("SUSPECT_FRAME_WARP_WITH_FG", "crates/suspect-gpu/src/framewarp.rs", Switch),
    ("SUSPECT_RT_ULTRA", "crates/suspect-hle/src/rtultra.rs", Checked(|text| crate::rtultra::parse_mode(Some(text)) != 0)),
    ("SUSPECT_DLSS_NR", "crates/suspect-gpu/src/nr.rs", Switch),
    ("SUSPECT_DLSS_NR_BUILD", "crates/suspect-gpu/src/nr.rs", Words(&["fp8", "fp16", "standard"])),
    ("SUSPECT_DLSS_NR_INTENSITY", "crates/suspect-gpu/src/nr.rs", Number(0.0, 1.0)),
    ("SUSPECT_DLSS_NR_STRUCTURE", "crates/suspect-gpu/src/nr.rs", Number(0.0, 1.0)),
    ("SUSPECT_DLSS_NR_TONE", "crates/suspect-gpu/src/nr.rs", Number(0.0, 1.0)),
    ("SUSPECT_DLSS_NR_SKIN", "crates/suspect-gpu/src/nr.rs", Number(0.0, 1.0)),
    ("SUSPECT_FG_CAMERA", "crates/suspect-gpu/src/dlssfg.rs", Words(&["auto", "projection", "synced", "real"])),
    ("SUSPECT_FG_BACKEND", "crates/suspect-gpu/src/slfg.rs", Words(&["ngx", "streamline"])),
    ("SUSPECT_MFG_UNLOCKER", "crates/suspect-gpu/src/mfg.rs", Switch),
    ("SUSPECT_XESS_FG", "crates/suspect-gpu/src/xefg.rs", Number(0.0, 4.0)),
    ("SUSPECT_SHARPEN_MODE", "crates/suspect-gpu/src/sharpen.rs", Words(&["cas", "nis", "rcas"])),
    ("SUSPECT_RT_GI_ULTRA", "crates/suspect-hle/src/settings.rs", Checked(|text| super::gi_ultra_allowed(Some(text)))),
    ("SUSPECT_DOF", "crates/suspect-hle/src/settings.rs", Checked(|text| super::parse_dof_value(text).is_some())),
    ("SUSPECT_VIGNETTE", "crates/suspect-gpu/src/hdr.rs", Switch),
    ("SUSPECT_AIM_VIGNETTE", "apps/suspect/src/hooks.rs", Switch),
    ("SUSPECT_WATER_DISTURBER_ORDER", "crates/suspect-hle/src/water_order.rs", Switch),
    ("SUSPECT_LOD_SCALE_DEFAULT", "crates/suspect-hle/src/settings.rs", Number(0.01, 8.0)),
    ("SUSPECT_SKIP_INTRO", "crates/suspect-hle/src/modules/bink.rs", Words(&["1"])),
    ("SUSPECT_SKIP_BINK", "crates/suspect-hle/src/modules/bink.rs", Words(&["1", "all"])),
    ("SUSPECT_HAIR_TILE_SHADOWS", "apps/suspect/src/hair.rs", Switch),
    ("SUSPECT_ANISO_16", "crates/suspect-gpu/src/pipeline/samplers.rs", Switch),
    ("SUSPECT_WEATHER_FIX", "apps/suspect/src/weather.rs", Switch),
    ("SUSPECT_RAIN_FIX", "apps/suspect/src/rain.rs", Switch),
    ("SUSPECT_UI_HALF", "crates/suspect-gpu/src/ui_half.rs", Switch),
    ("SUSPECT_LOW_MEMORY", "crates/suspect-gpu/src/dlss.rs", Switch),
    ("SUSPECT_KEEP_DRAWN_PIPELINES", DRAWN, Switch),
    ("SUSPECT_KEEP_LASTING_PIPELINES", DRAWN, Switch),
    ("SUSPECT_SHED_DXIL", "crates/suspect-gpu/src/pipeline.rs", Switch),
    ("SUSPECT_INFLATE_CACHE_MB", "crates/suspect-hle/src/modules/dstorage/inflate_cache.rs", Number(0.0, 4096.0)),
    ("SUSPECT_TEX_UPLOAD_BOUND_MB", "crates/suspect-gpu/src/texevents.rs", Number(1.0, 4096.0)),
    ("SUSPECT_COPY_SLABS_MB", "crates/suspect-gpu/src/copyslab.rs", Number(1.0, 4096.0)),
    ("SUSPECT_WC_KEEP", "crates/suspect-gpu/src/wcdemand.rs", Number(0.0, 4096.0)),
    ("SUSPECT_PREWARM_TIER", DRAWN, Words(&["essential", "fast", "off", "full"])),
    ("SUSPECT_SHADER_REPLACE", "crates/suspect-gpu/src/shader_replace.rs", Checked(|text| !matches!(asked(Some(OsStr::new(text))), Asked::Folder(_)))),
    ("SUSPECT_MIXED_INPUT", "crates/suspect-hle/src/modules/gameinput.rs", Switch),
    ("SUSPECT_PROMPTS", "apps/suspect/src/run.rs", Words(&["xbox", "playstation", "keys", "steam"])),
    ("SUSPECT_DS_TOUCHPAD_MAP", "crates/suspect-hle/src/modules/gameinput/touchpad.rs", Switch),
    (
        "SUSPECT_PAD_FIRST_PERSON",
        "crates/suspect-hle/src/modules/gameinput/pad_camera.rs",
        Words(&["off", "square_dpad_down", "stick_clicks", "steam_grip"]),
    ),
    ("SUSPECT_DS_HAPTICS", HAPTICS, Switch),
    ("SUSPECT_DS_PS5_FEEL", HAPTICS, Switch),
    ("SUSPECT_HAPTICS_GAIN_DB", HAPTICS, Number(-60.0, 24.0)),
    ("SUSPECT_DS_SPEAKER", HAPTICS, Switch),
    ("SUSPECT_DS_SPEAKER_GAIN_DB", HAPTICS, Number(-24.0, 24.0)),
    ("SUSPECT_DS_POLICE_RADIO", HAPTICS, Switch),
    ("SUSPECT_DS_TRIGGERS", PLAYSTATION, Switch),
    ("SUSPECT_DS_TRIGGER_STRENGTH", PLAYSTATION, Number(0.0, 100.0)),
    ("SUSPECT_DS_TRIGGER_RUMBLE", PLAYSTATION, Words(&["0"])),
    ("SUSPECT_DS_LIGHTBAR", PLAYSTATION, Words(&["off"])),
    (
        "SUSPECT_OWNED",
        "crates/suspect-hle/src/modules/xstore.rs",
        Checked(|text| text.split(',').all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))),
    ),
    ("SUSPECT_PERF_OVERLAY", "crates/suspect-gpu/src/overlay/perf.rs", Words(&["0", "off", "mini", "medium"])),
    ("SUSPECT_PERF_OVERLAY_STYLE", STARTS, Words(&["modern", "classic"])),
    ("SUSPECT_OVERLAY_PAD_CHORD", OVERLAY, Switch),
    ("SUSPECT_HUD_SPECS", "crates/suspect-gpu/src/overlay/ingame.rs", Words(&["1"])),
    ("SUSPECT_SHADER_TOAST", "crates/suspect-gpu/src/overlay/perf.rs", Switch),
    ("SUSPECT_PANEL_CORNER", STARTS, Words(&["top-left", "top-center", "top-right", "bottom-left", "bottom-right"])),
    ("SUSPECT_PANEL_OPACITY", STARTS, Words(&["0", "25", "50", "75", "100"])),
    ("SUSPECT_PANEL_SCALE", STARTS, Words(&["50", "60", "70", "80", "90", "100", "110", "120", "130", "140", "150"])),
    (
        "SUSPECT_PANEL_COLOR",
        STARTS,
        Words(&["graphite", "navy", "plum", "petrol", "forest", "wine", "violet", "brown", "midnight"]),
    ),
    ("SUSPECT_NO_ADVISOR", "apps/suspect/src/advisor.rs", Words(&["1"])),
    ("SUSPECT_OVERLAY_HINT", "crates/suspect-gpu/src/overlay/ingame.rs", Words(&["0"])),
];

/// Words that do reach a reader that does not know them, and change nothing. Only for options that are not offered.
const DEAD: &[(&str, &str, &str)] = &[
    // The pacing of `frame.rs` is `cap`, `smooth` or `static`; for anything else it is the default one, `cap`.
    ("SUSPECT_FRAME_PACING", "auto", "display.frame_pacing"),
];

fn takes(var: &str, value: &str) -> Result<(), String> {
    let of_the_title = SETTINGS.iter().find(|def| def.env == Some(var));
    let reader = READERS.iter().find(|(name, ..)| *name == var);
    if of_the_title.is_none() && reader.is_none() {
        return Err("who reads it is not in READERS".to_owned());
    }
    // (`settings.rs` reads the title's options from their variables too, whoever else does.)
    if of_the_title.is_some_and(|def| reader.is_none() && super::env_value(def, value).is_none()) {
        return Err("the option of the title it seeds does not take it".to_owned());
    }
    let known = reader.is_none_or(|(.., takes)| match takes {
        Switch => matches!(value, "0" | "1" | "on" | "off"),
        Words(words) => words.contains(&value),
        Number(from, to) => value.parse::<f64>().is_ok_and(|n| (*from..=*to).contains(&n)),
        Checked(reads) => reads(value),
    });
    if known { Ok(()) } else { Err("its reader does not know it".to_owned()) }
}

/// What the file would have besides the option, so that options that need another one send theirs too.
const WITH: &[&str] = &[
    "",
    "[display]\nhdr = true\n",
    "[graphics]\ndlss_nr = true\n",
    "[graphics]\nframe_warp = \"on\"\n",
    "[graphics]\nlow_memory = \"on\"\n",
    "[graphics]\nframe_generation = \"4x\"\nframe_generator = \"xess\"\n",
];

/// Every variable the start sends for `text`, as the real path does it: the file's text, its defaults filled in, the
/// plan.
fn sent(text: &str) -> BTreeMap<&'static str, String> {
    build_startup_plan(&UnifiedDocument::from_file_text(text), false).menu_vars.into_iter().collect()
}

#[test]
fn every_word_of_an_option_is_one_its_reader_knows() {
    let mut wrong = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut words = 0;
    for with in WITH {
        for row in Row::all() {
            for word in row.variants().into_iter().chain([String::new()]) {
                let mut doc = suspect_settings_core::toml::UnifiedDoc::parse(with);
                if !word.is_empty() {
                    doc.set(row.section(), row.key(), row.typed(&word).expect("a word of the table"));
                }
                words += 1;
                for (var, value) in sent(&doc.to_toml()) {
                    seen.insert(var);
                    let dead = DEAD.iter().any(|(name, text, _)| (*name, *text) == (var, value.as_str()));
                    if let Err(why) = takes(var, &value)
                        && !dead
                    {
                        wrong.insert(format!("{} = {word:?} sends {var}={value}: {why}", row.location()));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{:#?}", wrong);
    assert!(words > 3000, "{words}");
    let never: Vec<&str> = READERS.iter().map(|(var, ..)| *var).filter(|var| !seen.contains(var)).collect();
    // Keys the start reads and no table has.
    let by_hand = ["SUSPECT_CACHE_DIR", "SUSPECT_STRETCH", "SUSPECT_PANEL_OPACITY", "SUSPECT_PANEL_SCALE", "SUSPECT_PANEL_COLOR", "SUSPECT_NO_ADVISOR"];
    assert_eq!(never, by_hand, "in READERS, and no option sends them");
}

#[test]
fn the_table_of_readers_is_what_the_readers_have() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for (var, file, takes) in READERS {
        let text = std::fs::read_to_string(engine.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(text.contains(&format!("\"{var}\"")), "{file} does not read {var}");
        if let Words(words) = takes {
            for word in *words {
                assert!(text.contains(&format!("\"{word}\"")), "{file} has no {word:?} for {var}");
            }
        }
    }
    for (_, _, option) in DEAD {
        let (section, key) = option.split_once('.').unwrap();
        assert!(!offered::option(section, key), "{option} is offered, and one of its words does nothing");
    }
}

/// The word in the file, the plan, and what `shader_replace` would open. "on" and "auto" are the folder beside the
/// program, where there may be none; neither names one that has to be there.
#[test]
fn no_word_for_the_shader_replacements_names_a_folder() {
    const VAR: &str = "SUSPECT_SHADER_REPLACE";
    let word = |word: &str| sent(&format!("[graphics]\nshader_replace = {word}\n")).get(VAR).cloned();
    let opens = |value: Option<String>| asked(value.as_deref().map(OsStr::new));
    for on in ["\"on\"", "\"auto\"", "\"1\"", "\"true\"", "\"default\"", "\"\"", "true", "1"] {
        let value = word(on);
        assert_eq!(value, None, "shader_replace = {on} is as if it was not in the file");
        assert_eq!(opens(value), Asked::BesideTheProgram, "{on}");
    }
    for off in ["\"off\"", "\"0\"", "false", "0"] {
        assert_eq!(opens(word(off)), Asked::Off, "{off}");
    }
    assert_eq!(sent("").get(VAR), None);
}

/// Without the variable the runtime takes it for allowed, so the option's "off" has to be said.
#[test]
fn frame_warp_with_frame_generation_is_sent_both_ways() {
    const VAR: &str = "SUSPECT_FRAME_WARP_WITH_FG";
    assert_eq!(sent("").get(VAR).map(String::as_str), Some("0"));
    assert_eq!(sent("[graphics]\nframe_warp = \"on\"\n").get(VAR).map(String::as_str), Some("0"));
    assert_eq!(sent("[graphics]\nframe_warp_with_fg = true\n").get(VAR).map(String::as_str), Some("1"));
}

/// `SUSPECT_HDR_MAX_NITS` locks the peak for the whole run: F10 could not go back to the display's own.
#[test]
fn the_peak_brightness_of_the_file_does_not_lock_it() {
    let vars = sent("[display]\nhdr = true\nhdr_peak_nits = 800\n");
    assert_eq!(vars.get("SUSPECT_HDR_PEAK_NITS").map(String::as_str), Some("800"));
    assert_eq!(vars.get("SUSPECT_HDR_MAX_NITS"), None);
}
