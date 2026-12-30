//! The options only VIctory Suspect has: the `[suspect]` section of `suspect.toml`.
//!
//! The rest of the settings are [`crate::registry::REGISTRY`]. Both the launcher and the F10 menu list
//! this table as they list that one, so an option added here shows in both.

use crate::registry::{Choice, Kind, When};
use crate::toml::UnifiedDoc;

pub const SECTION: &str = "suspect";
/// The option whose words are the sets of [`crate::presets::PICTURE_MODES`]: picking one writes the whole set
/// ([`crate::presets::apply_picture_mode`]).
pub const PICTURE_MODE: &str = "picture_mode";
/// The style of DLSS 5. Its variable is older than the option and also holds the style's number or letter.
const NEURAL_STYLE: &str = "neural_rendering_style";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Group {
    Monitor,
    Game,
    Performance,
    RayTracing,
    Controller,
    Picture,
    Memory,
}

#[derive(Clone, Copy, Debug)]
pub struct OwnDef {
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    pub group: Group,
    pub when: When,
    pub kind: Kind,
    /// Leaves the engine as it is without this option.
    pub default: &'static str,
    /// A variable that wins over the file and locks the option, for one start.
    pub env: Option<&'static str>,
}

const fn c(text: &'static str, value: f64) -> Choice {
    Choice { text, value }
}

/// Percentages, each with its share of one.
const DENSITY: Kind = Kind::Enum(&[
    c("0%", 0.0),
    c("10%", 0.10),
    c("25%", 0.25),
    c("40%", 0.40),
    c("50%", 0.50),
    c("65%", 0.65),
    c("75%", 0.75),
    c("85%", 0.85),
    c("100%", 1.0),
    c("125%", 1.25),
    c("150%", 1.50),
]);
const DRAW_SCALE: Kind = Kind::Enum(&[
    c("20%", 0.20),
    c("30%", 0.30),
    c("40%", 0.40),
    c("50%", 0.50),
    c("60%", 0.60),
    c("70%", 0.70),
    c("80%", 0.80),
    c("90%", 0.90),
    c("100%", 1.0),
    c("125%", 1.25),
    c("150%", 1.50),
]);
/// The title's own HDR sliders, 0 to 100 (its default is 50).
const GAME_HDR_LEVEL: Kind = Kind::Enum(&[
    c("default", -1.0),
    c("0", 0.0),
    c("5", 5.0),
    c("10", 10.0),
    c("15", 15.0),
    c("20", 20.0),
    c("25", 25.0),
    c("30", 30.0),
    c("35", 35.0),
    c("40", 40.0),
    c("45", 45.0),
    c("50", 50.0),
    c("55", 55.0),
    c("60", 60.0),
    c("65", 65.0),
    c("70", 70.0),
    c("75", 75.0),
    c("80", 80.0),
    c("85", 85.0),
    c("90", 90.0),
    c("95", 95.0),
    c("100", 100.0),
]);
/// Nits for the title's own HDR peak brightness (its default is 1000).
const GAME_HDR_PEAK: Kind = Kind::Enum(&[
    c("default", -1.0),
    c("400", 400.0),
    c("500", 500.0),
    c("600", 600.0),
    c("700", 700.0),
    c("800", 800.0),
    c("900", 900.0),
    c("1000", 1000.0),
    c("1100", 1100.0),
    c("1200", 1200.0),
    c("1300", 1300.0),
    c("1400", 1400.0),
    c("1500", 1500.0),
    c("1600", 1600.0),
    c("1700", 1700.0),
    c("1800", 1800.0),
    c("1900", 1900.0),
    c("2000", 2000.0),
    c("2500", 2500.0),
    c("3000", 3000.0),
    c("4000", 4000.0),
]);
const STICK_SCALE: Kind = Kind::Enum(&[
    c("25%", 0.25),
    c("50%", 0.50),
    c("60%", 0.60),
    c("70%", 0.70),
    c("80%", 0.80),
    c("90%", 0.90),
    c("100%", 1.0),
    c("110%", 1.10),
    c("120%", 1.20),
    c("130%", 1.30),
    c("140%", 1.40),
    c("150%", 1.50),
    c("175%", 1.75),
    c("200%", 2.0),
]);
const STICK_CURVE: Kind = Kind::Enum(&[c("linear", 0.0), c("quadratic", 1.0)]);
/// Strength of one trigger: `common` follows `[controls] ds_trigger_strength`.
const TRIGGER: Kind = Kind::Enum(&[c("common", -1.0), c("strong", 0.0), c("medium", 1.0), c("weak", 2.0), c("off", 3.0)]);
/// The keys the menu and the monitor open with, and their virtual keys. F5 to F8 and F11 have a use.
pub const KEYS: &[Choice] = &[
    c("F1", 0x70 as f64),
    c("F2", 0x71 as f64),
    c("F3", 0x72 as f64),
    c("F4", 0x73 as f64),
    c("F9", 0x78 as f64),
    c("F10", 0x79 as f64),
    c("Insert", 0x2D as f64),
    c("Home", 0x24 as f64),
];
/// The keys that go from one side of a comparison to the other, and their virtual keys; 0 for none.
pub const COMPARE_KEYS: &[Choice] = &[
    c("off", 0.0),
    c("F1", 0x70 as f64),
    c("F2", 0x71 as f64),
    c("F3", 0x72 as f64),
    c("F4", 0x73 as f64),
    c("Insert", 0x2D as f64),
    c("Home", 0x24 as f64),
];
/// The pad's buttons, in the order of the `pad_*` options.
pub const PAD_BUTTONS: &[Choice] = &[
    c("A", 0.0),
    c("B", 1.0),
    c("X", 2.0),
    c("Y", 3.0),
    c("LB", 4.0),
    c("RB", 5.0),
    c("LS", 6.0),
    c("RS", 7.0),
    c("View", 8.0),
    c("Menu", 9.0),
    c("Up", 10.0),
    c("Down", 11.0),
    c("Left", 12.0),
    c("Right", 13.0),
];
pub const PAD_KEYS: [&str; 14] = [
    "pad_a", "pad_b", "pad_x", "pad_y", "pad_lb", "pad_rb", "pad_ls", "pad_rs", "pad_view", "pad_menu", "pad_up",
    "pad_down", "pad_left", "pad_right",
];

/// The keys a native action can have, and their virtual keys.
const NATIVE_KEYS: Kind = Kind::Enum(&[
    c("none", 0.0),
    c("T", 0x54 as f64),
    c("B", 0x42 as f64),
    c("G", 0x47 as f64),
    c("H", 0x48 as f64),
    c("Y", 0x59 as f64),
    c("U", 0x55 as f64),
    c("O", 0x4F as f64),
    c("X", 0x58 as f64),
    c("Z", 0x5A as f64),
    c("E", 0x45 as f64),
    c("R", 0x52 as f64),
    c("5", 0x35 as f64),
    c("6", 0x36 as f64),
    c("7", 0x37 as f64),
    c("8", 0x38 as f64),
    c("Ctrl", 0x11 as f64),
    c("Alt", 0x12 as f64),
    c("Mouse2", 0x02 as f64),
]);

const fn own(
    group: Group,
    key: &'static str,
    label: &'static str,
    about: &'static str,
    when: When,
    kind: Kind,
    default: &'static str,
    env: Option<&'static str>,
) -> OwnDef {
    OwnDef { key, label, about, group, when, kind, default, env }
}

const fn shows(key: &'static str, label: &'static str, about: &'static str) -> OwnDef {
    own(Group::Monitor, key, label, about, When::Live, Kind::Bool, "on", None)
}

const fn pad(key: &'static str, label: &'static str, default: &'static str) -> OwnDef {
    own(
        Group::Controller,
        key,
        label,
        "The button the game sees when this one is pressed.",
        When::Live,
        Kind::Enum(PAD_BUTTONS),
        default,
        None,
    )
}

const fn native(key: &'static str, label: &'static str, about: &'static str, default: &'static str) -> OwnDef {
    own(Group::Controller, key, label, about, When::Live, NATIVE_KEYS, default, None)
}

use Group::{Controller, Game, Memory, Monitor, Performance, Picture, RayTracing};
use When::{Live, Restart};

pub const OWN: &[OwnDef] = &[
    own(
        Monitor,
        "monitor",
        "Performance monitor",
        "The F9 monitor's size; each press goes to the next one. Compact: the figures that matter. Advanced: also the frame graph, the lows and the bars. Developer: also the sensors and what the engine does inside.",
        Live,
        Kind::Enum(&[c("off", 0.0), c("compact", 1.0), c("advanced", 2.0), c("developer", 3.0)]),
        "off",
        Some("SUSPECT_F9_MODE"),
    ),
    own(
        Monitor,
        "monitor_corner",
        "Monitor position",
        "Where on the screen the monitor is.",
        Live,
        // The numbers are the places' own (`overlay::suspect::ask_monitor_corner`).
        Kind::Enum(&[c("top-left", 0.0), c("top-center", 4.0), c("top-right", 1.0), c("bottom-left", 2.0), c("bottom-right", 3.0)]),
        "top-left",
        None,
    ),
    own(
        Monitor,
        "monitor_opacity",
        "Monitor background",
        "How opaque the monitor's background is; its text always stays solid.",
        Live,
        Kind::Enum(&[c("50%", 0.5), c("60%", 0.6), c("70%", 0.7), c("85%", 0.85), c("95%", 0.95), c("100%", 1.0)]),
        "85%",
        None,
    ),
    own(
        Monitor,
        "monitor_scale",
        "Monitor size",
        "Size of the monitor and its text. Large sizes shrink to fit the screen.",
        Live,
        Kind::Enum(&[c("75%", 0.75), c("100%", 1.0), c("125%", 1.25), c("150%", 1.50), c("200%", 2.0)]),
        "100%",
        None,
    ),
    shows("monitor_gpu", "Show the GPU", "How busy the card is and the time it works on a frame."),
    shows("monitor_cpu", "Show the CPU", "The processor's use by the game and the whole PC, the busiest thread and what probably limits the rate."),
    shows("monitor_memory", "Show the memory", "VRAM used and its budget, its last two minutes, and RAM."),
    shows("monitor_sensors", "Show the sensors", "Temperature, power and clock as the driver gives them, on NVIDIA cards only. Developer only."),
    shows("monitor_graph", "Show the frame graph", "The last frames' times as a line, with a mark at 30 FPS (and at 60 in Developer). Advanced and Developer only."),
    shows("monitor_modes", "Show the active options", "The main graphics options in force, in words. Developer only."),
    own(Monitor, "monitor_key", "Monitor key", "The key that changes the monitor's size. It cannot be the menu's key.", Live, Kind::Enum(KEYS), "F9", None),
    own(Monitor, "menu_key", "Menu key", "The key that opens and closes the settings menu. It cannot be the monitor's key.", Live, Kind::Enum(KEYS), "F10", None),
    own(
        Monitor,
        "compare_key",
        "Compare key",
        "While playing, swaps your settings with the ones you last compared; nothing is saved. In the settings menu, it compares what is prepared. It cannot be the menu's key, the monitor's or one of the game's actions.",
        Live,
        Kind::Enum(COMPARE_KEYS),
        "F3",
        None,
    ),
    own(
        Game,
        "crowd_density",
        "Crowd density",
        "People in the streets. Below 100% saves processor time (game version 1.0.2.1).",
        Live,
        DENSITY,
        "100%",
        Some("SUSPECT_CROWD_DENSITY"),
    ),
    own(
        Game,
        "traffic_density",
        "Traffic density",
        "Moving and parked vehicles. Below 100% saves processor time (game version 1.0.2.1).",
        Live,
        DENSITY,
        "100%",
        Some("SUSPECT_TRAFFIC_DENSITY"),
    ),
    own(
        Game,
        "discord_presence",
        "Discord Rich Presence",
        "Shows on your Discord profile that you play Suspect. It only speaks to the Discord app on this PC (needs PowerShell 7).",
        Live,
        Kind::Bool,
        "on",
        Some("VICTORY_DISCORD_PRESENCE"),
    ),
    own(
        Game,
        "audio_output",
        "Sound output",
        "Game's own: most often only the two front channels. Surround: for 5.1 or 7.1 speakers set up in Windows; if voices are missing, there is no centre speaker: choose another. Stereo: always the two front channels (game version 1.0.2.1).",
        Restart,
        Kind::Enum(&[c("game", 0.0), c("surround", 1.0), c("stereo", 2.0)]),
        "game",
        Some("SUSPECT_AUDIO_OUTPUT"),
    ),
    own(
        Performance,
        "fps_mode",
        "FPS mode",
        "On: 60% of people and cars, cheaper local shadows, reflections and mirrors, tiny objects left out. Max: about 40%.",
        Restart,
        Kind::Enum(&[c("off", 0.0), c("on", 1.0), c("max", 2.0)]),
        "off",
        Some("SUSPECT_FPS_MODE"),
    ),
    own(
        Performance,
        "draw_scale",
        "Draw distance scale",
        "Scales the distance of object and grass detail, and below 100% leaves out more small objects, to save processor time.",
        Live,
        DRAW_SCALE,
        "100%",
        Some("SUSPECT_DRAW_SCALE"),
    ),
    own(
        RayTracing,
        "ray_tracing",
        "Ray tracing preset",
        "Off: ray-traced shadows at their lowest. Lite: ray-traced shadows low. Full: the game's own.",
        Restart,
        Kind::Enum(&[c("off", 0.0), c("lite", 1.0), c("full", 2.0)]),
        "full",
        Some("SUSPECT_RT_PRESET"),
    ),
    own(
        RayTracing,
        "host_ray_tracing",
        "Ray tracing on the card",
        "Off: rays trace an empty scene, without ray-traced shadows and with less work for card and processor.",
        Restart,
        Kind::Enum(&[c("hardware", 1.0), c("off", 0.0)]),
        "hardware",
        Some("SUSPECT_RT"),
    ),
    own(
        Picture,
        PICTURE_MODE,
        "Picture mode",
        "A named set of the options below: console, upscaler, mode, frame generation and, for PS5 Pro, ray tracing. The ones with 1440p in the name also set that resolution; the others keep the one you chose. Each option can still be changed afterwards. PS5 Pro keeps your upscaler too.",
        Restart,
        Kind::Enum(&[
            c("custom", 0.0),
            c("series-s-upscaled", 1.0),
            c("series-s", 2.0),
            c("1080p-to-1440p", 3.0),
            c("1080p-upscaled", 4.0),
            c("native-1440p", 5.0),
            c("series-x", 6.0),
            c("ps5-pro", 7.0),
        ]),
        "custom",
        None,
    ),
    own(
        Picture,
        "ultrawide",
        "Ultrawide",
        "Auto: the screen's own size when the resolution matches the monitor, and exactly the size you pick otherwise. On: a 16:9 resolution also takes the screen's shape (2560x1440 becomes 3440x1440 on a 21:9 screen). Off: a wide screen gets a 16:9 picture.",
        Restart,
        Kind::Enum(&[c("auto", 2.0), c("on", 1.0), c("off", 0.0)]),
        "auto",
        Some("SUSPECT_ULTRAWIDE"),
    ),
    own(
        Picture,
        "anisotropy",
        "Anisotropic filtering",
        "Least filtering of the ground and walls seen at an angle; it wins over the 16x switch. Default: the 16x switch decides.",
        Restart,
        Kind::Enum(&[c("default", 0.0), c("2x", 2.0), c("4x", 4.0), c("8x", 8.0), c("16x", 16.0)]),
        "default",
        Some("SUSPECT_ANISOTROPY"),
    ),
    own(
        Picture,
        "dark_edges",
        "Dark screen edges",
        "The darkened top, bottom and sides of the picture. Default: they go with the screen vignette. On keeps them without the vignette, Off removes only them.",
        Live,
        Kind::Enum(&[c("default", -1.0), c("on", 1.0), c("off", 0.0)]),
        "default",
        Some("SUSPECT_DARK_EDGES"),
    ),
    own(
        Picture,
        "hdr_with_windows",
        "HDR when Windows has it on",
        "HDR output only when Windows HDR is already on for the game's screen, and SDR otherwise. With HDR output on, that goes first and Windows HDR is turned on for the game.",
        Restart,
        Kind::Bool,
        "off",
        Some("SUSPECT_HDR_WITH_WINDOWS"),
    ),
    own(
        Picture,
        "game_hdr_peak",
        "Game HDR peak brightness",
        "The game's own HDR setting, in nits: its brightest highlights (its default is 1000). For the game's tone mapping (vanilla) with HDR output on; the engine's tone mappers have their own peak.",
        Live,
        GAME_HDR_PEAK,
        "default",
        None,
    ),
    own(
        Picture,
        "game_hdr_black_level",
        "Game HDR black level",
        "The game's own HDR setting: how dark the shadows get, lower is deeper (its default is 50). For the game's tone mapping (vanilla) with HDR output on.",
        Live,
        GAME_HDR_LEVEL,
        "default",
        None,
    ),
    own(
        Picture,
        "game_hdr_brightness",
        "Game HDR brightness",
        "The game's own HDR setting: the overall brightness, with highlights kept under the peak (its default is 50). For the game's tone mapping (vanilla) with HDR output on.",
        Live,
        GAME_HDR_LEVEL,
        "default",
        None,
    ),
    own(
        Picture,
        "frame_warp_reach",
        "Frame Warp reach",
        "Degrees Frame Warp may turn a frame. Above 1.9 the edges smear more.",
        Live,
        Kind::Enum(&[c("1.0", 1.0), c("1.5", 1.5), c("1.9", 1.9), c("2.5", 2.5), c("3.0", 3.0), c("4.0", 4.0)]),
        "1.9",
        Some("SUSPECT_FRAME_WARP_MAX_DEG"),
    ),
    own(
        Picture,
        "neural_rendering_scale",
        "Neural Rendering resolution",
        "The size the DLSS 5 model works at, as a part of the picture's. Lower costs the card less and changes less fine detail; the picture keeps its own size and detail. Needs DLSS 5 Neural Rendering on.",
        Live,
        Kind::Enum(&[c("100%", 1.0), c("75%", 0.75), c("50%", 0.5), c("25%", 0.25)]),
        "100%",
        Some("SUSPECT_DLSS_NR_SCALE"),
    ),
    own(
        Picture,
        "neural_rendering_route",
        "Neural Rendering model",
        "Experimental. NVIDIA: its own signed model, for RTX 50. openNR: the openNR build in dlss-nr-compat beside the program, for RTX 20, 30 and 40 with the driver 610.88 or newer. Needs DLSS 5 Neural Rendering on; costs FPS and video memory.",
        Restart,
        Kind::Enum(&[c("nvidia", 0.0), c("opennr", 1.0)]),
        "nvidia",
        Some("SUSPECT_DLSS_NR_ROUTE"),
    ),
    own(
        Picture,
        "neural_rendering_place",
        "Where Neural Rendering works",
        "Experimental. The game's light: before its exposure and colours. The finished picture: on the image as you see it, to try if colours or lights look wrong with Neural Rendering; it may also change the game's interface. Needs DLSS 5 Neural Rendering on.",
        Restart,
        Kind::Enum(&[c("light", 0.0), c("picture", 1.0)]),
        "light",
        Some("SUSPECT_DLSS_NR_PLACE"),
    ),
    own(
        Picture,
        NEURAL_STYLE,
        "Neural Rendering style",
        "How DLSS 5 changes the picture. Standard stays closest to the game's. Natural keeps more colour than Cinematic and darkens bright parts. Cinematic, the usual one, mutes colours and softens fine detail. If it looks too strong, try Standard, then less DLSS 5 Tone. Needs DLSS 5 Neural Rendering on.",
        Live,
        Kind::Enum(&[c("standard", 0.0), c("natural", 1.0), c("cinematic", 2.0)]),
        "cinematic",
        Some("SUSPECT_DLSS_NR_MODEL"),
    ),
    own(
        Memory,
        "kept_textures_mb",
        "Kept fine textures (MB)",
        "Card memory for fine texture levels the game let go and may ask for again. Auto goes by your card. Less saves video memory, more saves loading.",
        Restart,
        Kind::Enum(&[
            c("auto", -1.0),
            c("0", 0.0),
            c("128", 128.0),
            c("192", 192.0),
            c("256", 256.0),
            c("384", 384.0),
            c("512", 512.0),
            c("1024", 1024.0),
            c("2048", 2048.0),
        ]),
        "auto",
        Some("SUSPECT_KEPT_MIPS_MB"),
    ),
    own(
        Memory,
        "inflate_cache_mb",
        "Decompressed data cache (MB)",
        "RAM for game data already decompressed, so that it is not decompressed again. Auto goes by your RAM and keeps none with the memory mode on. A size chosen here holds all the same.",
        Restart,
        Kind::Enum(&[
            c("auto", -1.0),
            c("0", 0.0),
            c("64", 64.0),
            c("128", 128.0),
            c("192", 192.0),
            c("256", 256.0),
            c("512", 512.0),
            c("768", 768.0),
            c("1024", 1024.0),
            c("2048", 2048.0),
        ]),
        "auto",
        Some("SUSPECT_INFLATE_CACHE_MB"),
    ),
    own(
        Memory,
        "texture_thinning",
        "Automatic texture reduction",
        "While video memory runs short, far textures get smaller so that the near ones load. Off keeps the detail you chose, with more risk of stutter or a crash when the card is full.",
        Live,
        Kind::Bool,
        "on",
        Some("SUSPECT_TEXTURE_THINNING"),
    ),
    own(
        Memory,
        "vram_zones",
        "VRAM management by zones",
        "Experimental. Gives spare video memory back in steps as the card nears its budget, before the engine does it by itself; nothing you see is reduced. Standard acts from 85%, early from 78%, late from 88%.",
        Live,
        Kind::Enum(&[c("off", 0.0), c("standard", 1.0), c("early", 2.0), c("late", 3.0)]),
        "off",
        Some("SUSPECT_VRAM_ZONES"),
    ),
    own(
        Controller,
        "ds_effects",
        "DualSense effects",
        "Always: the adaptive triggers and haptics you have on are ready from the start. Auto: only while a DualSense is connected, also when it connects later.",
        Restart,
        Kind::Enum(&[c("always", 1.0), c("auto", 0.0)]),
        "always",
        Some("SUSPECT_DS_EFFECTS"),
    ),
    own(
        Controller,
        "ds_lightbar_color",
        "DualSense light bar colour",
        "One colour for the light bar in place of the game's own. The light bar switch turned off goes first.",
        Live,
        Kind::Enum(&[
            c("game", -1.0),
            c("blue", 0.0),
            c("red", 1.0),
            c("amber", 2.0),
            c("magenta", 3.0),
            c("white", 4.0),
            c("off", 5.0),
        ]),
        "game",
        Some("SUSPECT_DS_LIGHTBAR_COLOR"),
    ),
    own(Controller, "ds_strength_left", "Left trigger strength", "Strength of the left trigger's effects on a DualSense. Common: the same as the general setting.", Live, TRIGGER, "common", Some("SUSPECT_DS_TRIGGER_STRENGTH_L")),
    own(Controller, "ds_strength_right", "Right trigger strength", "Strength of the right trigger's effects on a DualSense. Common: the same as the general setting.", Live, TRIGGER, "common", Some("SUSPECT_DS_TRIGGER_STRENGTH_R")),
    own(Controller, "left_stick_sensitivity", "Left stick sensitivity", "Controller only. Below 100%, a full push reduces movement and steering (game version 1.0.2.1).", Live, STICK_SCALE, "100%", None),
    own(Controller, "left_stick_curve", "Left stick curve", "Controller only. Quadratic softens small moves and keeps the full push (game version 1.0.2.1).", Live, STICK_CURVE, "linear", None),
    own(Controller, "right_stick_sensitivity", "Right stick sensitivity", "Controller only. Below 100%, a full push turns the camera more slowly (game version 1.0.2.1).", Live, STICK_SCALE, "100%", None),
    own(Controller, "right_stick_curve", "Right stick curve", "Controller only. Quadratic softens small moves and keeps the full push (game version 1.0.2.1).", Live, STICK_CURVE, "linear", None),
    pad("pad_a", "Gamepad A", "A"),
    pad("pad_b", "Gamepad B", "B"),
    pad("pad_x", "Gamepad X", "X"),
    pad("pad_y", "Gamepad Y", "Y"),
    pad("pad_lb", "Gamepad LB", "LB"),
    pad("pad_rb", "Gamepad RB", "RB"),
    pad("pad_ls", "Gamepad left stick click", "LS"),
    pad("pad_rs", "Gamepad right stick click", "RS"),
    pad("pad_view", "Gamepad View", "View"),
    pad("pad_menu", "Gamepad Menu", "Menu"),
    pad("pad_up", "Gamepad d-pad up", "Up"),
    pad("pad_down", "Gamepad d-pad down", "Down"),
    pad("pad_left", "Gamepad d-pad left", "Left"),
    pad("pad_right", "Gamepad d-pad right", "Right"),
    own(
        Controller,
        "native_actions",
        "Native PC actions",
        "With keyboard and mouse, sends the game actions a gamepad has no button for: the keys below and the wheel (game version 1.0.2.1). A key your key bindings already use keeps its use and does nothing here.",
        Restart,
        Kind::Bool,
        "off",
        Some("SUSPECT_NATIVE_ACTIONS"),
    ),
    own(Controller, "native_wheel", "Wheel changes weapon", "With the native actions: the mouse wheel goes to the next or previous weapon on foot, and through the open weapon wheel. Off: it stays the d-pad's left and right.", Live, Kind::Bool, "on", None),
    native("native_shoulder_key", "Switch shoulder key", "With the native actions: changes the camera's shoulder while aiming on foot.", "5"),
    native("native_dive_key", "Dive key", "With the native actions: dives while swimming.", "Y"),
    native("native_throw_key", "Quick throw key", "With the native actions: throws without the weapon wheel, and sets off explosives.", "6"),
    native("native_vehicle_aim_key", "Vehicle aim key", "With the native actions and keyboard driving: aims from the driver's seat without braking.", "Mouse2"),
];

pub fn find(key: &str) -> Option<&'static OwnDef> {
    OWN.iter().find(|def| def.key == key)
}

impl OwnDef {
    /// The option's own word for `text`, or `None` when it does not take it.
    pub fn word(&self, text: &str) -> Option<&'static str> {
        let text = text.trim();
        match self.kind {
            Kind::Bool => crate::toml::parse_tolerant_bool(text).map(|on| if on { "on" } else { "off" }),
            Kind::Enum(choices) => {
                let by_letter = || ["a", "b", "c"].iter().zip(choices).find(|(letter, _)| letter.eq_ignore_ascii_case(text)).map(|(_, choice)| choice);
                let by_number = || choices.iter().find(|choice| text.parse() == Ok(choice.value));
                let known = choices.iter().find(|choice| choice.text.eq_ignore_ascii_case(text));
                known.or_else(|| (self.key == NEURAL_STYLE).then(|| by_letter().or_else(by_number)).flatten()).map(|choice| choice.text)
            }
            _ => None,
        }
    }

    /// The number behind one of the option's words.
    pub fn number(&self, word: &str) -> Option<f64> {
        match self.kind {
            Kind::Bool => self.word(word).map(|word| f64::from(u8::from(word == "on"))),
            Kind::Enum(choices) => choices.iter().find(|choice| choice.text.eq_ignore_ascii_case(word.trim())).map(|choice| choice.value),
            _ => None,
        }
    }

    /// Whether `text`, a number that is none of the option's words, is one its variable may also hold: what the part of
    /// the engine that reads the variable takes (a size, an angle, a count of samples).
    pub fn takes_number(&self, text: &str) -> bool {
        let text = text.trim();
        match self.key {
            "kept_textures_mb" | "inflate_cache_mb" => text.parse::<u64>().is_ok(),
            "frame_warp_reach" => text.parse::<f64>().is_ok_and(|degrees| (0.1..=10.0).contains(&degrees)),
            "anisotropy" => text.trim_end_matches(['x', 'X']).parse::<u32>().is_ok_and(|samples| (2..=16).contains(&samples)),
            _ => false,
        }
    }

    /// What the file says, or the default when it says nothing or something the option does not take.
    pub fn read(&self, doc: &UnifiedDoc) -> &'static str {
        if self.key == PICTURE_MODE {
            return crate::presets::picture_mode_in(doc);
        }
        doc.get(SECTION, self.key)
            .and_then(|value| value.scalar_text())
            .and_then(|text| self.word(&text))
            .unwrap_or(self.default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{Backend, REGISTRY};

    #[test]
    fn defaults_are_words_of_their_option_and_keys_are_unique() {
        for (i, def) in OWN.iter().enumerate() {
            assert_eq!(def.word(def.default), Some(def.default), "{}", def.key);
            assert!(def.number(def.default).is_some(), "{}", def.key);
            assert!(!OWN[..i].iter().any(|other| other.key == def.key), "{} twice", def.key);
            assert!(!def.label.is_empty() && !def.about.is_empty(), "{}", def.key);
        }
    }

    #[test]
    fn no_variable_has_another_meaning_in_the_registry() {
        for def in OWN.iter().filter_map(|def| def.env) {
            assert!(
                !REGISTRY.iter().any(|other| matches!(other.backend, Backend::Engine(name) if name == def)),
                "{def} already sets a registry option"
            );
        }
        // The engine's output monitor (`[display] monitor`), not the F9 monitor.
        assert!(!OWN.iter().any(|def| def.env == Some("SUSPECT_MONITOR")));
    }

    #[test]
    fn the_file_wins_over_the_default_and_a_wrong_word_does_not() {
        let doc = UnifiedDoc::parse("[suspect]\nmonitor = \"Advanced\"\nmonitor_gpu = false\ndraw_scale = \"banana\"\n");
        assert_eq!(find("monitor").unwrap().read(&doc), "advanced");
        assert_eq!(find("monitor_gpu").unwrap().read(&doc), "off");
        assert_eq!(find("draw_scale").unwrap().read(&doc), "100%");
        assert_eq!(find("crowd_density").unwrap().read(&doc), "100%");
    }

    #[test]
    fn a_variable_takes_the_numbers_its_reader_takes_and_no_others() {
        for (key, taken, refused) in [
            ("kept_textures_mb", &["300", " 0 "][..], &["many", "", "-1", "1.5"][..]),
            ("inflate_cache_mb", &["96"], &["on"]),
            ("frame_warp_reach", &["2.2", "10"], &["0", "11", "NaN", "far"]),
            ("anisotropy", &["8", "12", "12x", "6X"], &["1", "17x", "x", "high"]),
            ("crowd_density", &[], &["300", "0.5"]),
            ("texture_thinning", &[], &["1"]),
        ] {
            let def = find(key).unwrap();
            assert!(taken.iter().all(|text| def.takes_number(text)), "{key}");
            assert!(!refused.iter().any(|text| def.takes_number(text)), "{key}");
        }
    }

    #[test]
    fn an_option_for_one_game_version_says_so() {
        for key in [
            "crowd_density",
            "traffic_density",
            "native_actions",
            "left_stick_sensitivity",
            "left_stick_curve",
            "right_stick_sensitivity",
            "right_stick_curve",
        ] {
            assert!(find(key).unwrap().about.contains("(game version 1.0.2.1)"), "{key}");
        }
    }

    #[test]
    fn the_section_survives_a_save() {
        let mut doc = UnifiedDoc::parse("[graphics]\nupscaler = \"dlss\"\n");
        doc.set(SECTION, "monitor", "compact");
        assert_eq!(find("monitor").unwrap().read(&UnifiedDoc::parse(&doc.to_toml())), "compact");
    }

    #[test]
    fn pad_options_follow_the_button_list() {
        for (key, button) in PAD_KEYS.iter().zip(PAD_BUTTONS) {
            assert_eq!(find(key).unwrap().default, button.text);
        }
    }
}
