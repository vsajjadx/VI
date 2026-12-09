// Prior modification notice in COPYING-NOTICES.txt.
//! The title's graphics settings the layer offers the player (the
//! settings file and the menu over the game, `vi_hle::settings`):
//! where each lies in the title's settings block, its type, the values
//! offered, and when a change reaches the picture.
//!
//! The block (0x6F8 bytes) is the one `frame_settings_mgr_apply` takes
//! and makes current: a profile part at +0x10 and the system part at
//! +0x450, whose graphics part is at +0x460, its advanced graphics part
//! at +0x4E0 and its video part at +0x628. Offsets here are of the
//! block, as read in the title's code.

/// The size of a settings block.
pub const BLOCK_SIZE: usize = 0x6F8;

/// How a field is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One byte, 0 or 1.
    Bool,
    U32,
    I32,
    F32,
}

/// What an option sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A field of the title's settings block, at this offset.
    Field { at: usize, kind: Kind },
    /// The render size while an upscaler of ours answers the title's, as
    /// a part of the output size (`apps/vi` `fsr_render_size`).
    UpscalerScale,
    /// The driver's low latency mode (`vi_gpu::reflex`): 0 off, 1 on,
    /// 2 on with boost.
    Reflex,
    /// What answers the title's upscaler (`vi_gpu::dlss`): 0 the
    /// title's own, 1 DLSS, 2 FSR.
    Upscaler,
    /// The upscaled picture's sharpening (`vi_gpu::sharpen`): 0 off
    /// to 1.
    Sharpening,
    /// The title's first-person view.
    FirstPerson,
    /// Live exposure brightness offset in EV (`vi_gpu::planes`): -2.0 to +2.0.
    Exposure,
    /// The pictures frame generation makes to each of the title's frames
    /// (`vi_gpu::dlssfg`): 0 none, 1 to 3.
    FrameGeneration,
    /// What generates them (`vi_gpu::dlssfg`): 1 DLSS, 2 FSR.
    FrameGenerator,
    /// Vi: the title's ray-traced shadows and lighting: 0 off, 1 reduced (shadows off), 2 full.
    RayTracing,
    /// Vi: every quality setting of the title at its highest: 0 default, 1 ultra.
    Graphics,
    /// Vi: borderless fullscreen window.
    Fullscreen,
    /// Vi: DLSS multi frame generation unlock on RTX 40.
    MfgUnlock,
    /// Vi: load bin/mfg/MFGUnlocker.dll.
    MfgUnlocker,
    /// Vi: lone bright or dark pixels cleaned from the picture (`vi_gpu::planes`): 0 off, 1 on.
    Speckle,
    /// The panels' background (0) or colour (1).
    Theme(u8),
    /// Most megabytes of old textures kept on the card (0: no cap).
    TextureCache,
    /// Vi: release unused system memory sooner: 0 auto, 1 off, 2 on.
    MemorySaver,
    /// Vi: keyboard key caps in place of the gamepad button pictures (0 off, 1 on).
    KeyIcons,
    /// Vi: the driving camera's re-centring: 0 title's own, 1 auto, 2 off.
    VehicleCamera,
    /// Vi: a `VI_*` switch set for this run from the file (read at start): the variable, and
    /// what each choice (by its number) sets it to.
    Switch(&'static str, &'static [&'static str], &'static str),
    /// The levels below the title's choice every streamed texture is asked
    /// for (`vi_gpu::cardmem` `ask_texture_drop`): 0 to 2.
    TextureDetail,
    /// A size, two u32 fields of the title's settings block: the width at
    /// `width_at`, the height at `height_at`. Its choices' values are
    /// [`size`]'s.
    OutputSize { width_at: usize, height_at: usize },
}

impl Target {
    /// The text of what the layer does with one of its own options left
    /// at default; `None` for a field of the title's, whose default is the
    /// title's value.
    pub const fn layer_default(self) -> Option<&'static str> {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => None,
            Target::Upscaler => Some("DLSS where the card has it, else FSR"),
            Target::UpscalerScale => Some("performance"),
            Target::Sharpening => Some("off"),
            Target::Exposure => Some("0.0 EV"),
            Target::Reflex => Some("off; on with frame generation"),
            Target::FrameGeneration => Some("off"),
            Target::FrameGenerator => Some("DLSS where the card has it, else FSR"),
            Target::RayTracing => Some("full"),
            Target::Graphics => Some("default"),
            Target::Fullscreen => Some("off"),
            Target::MfgUnlock => Some("off"),
            Target::MfgUnlocker => Some("on where bin/mfg/MFGUnlocker.dll is there"),
            Target::MemorySaver => Some("auto"),
            Target::Speckle => Some("on"),
            Target::TextureCache => Some("no cap"),
            Target::Theme(0) => Some("dark"),
            Target::Theme(_) => Some("magenta"),
            Target::FirstPerson => Some("off"),
            Target::KeyIcons => Some("keyboard"),
            Target::Switch(_, _, shown) => Some(shown),
            Target::VehicleCamera => Some("auto"),
            Target::TextureDetail => Some("full"),
        }
    }

    /// Whether it sets fields of the title's settings block (else it is one
    /// of the layer's own options).
    pub const fn in_block(self) -> bool {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => true,
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::Exposure
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::RayTracing
            | Target::Graphics
            | Target::Fullscreen
            | Target::MfgUnlock
            | Target::MfgUnlocker
            | Target::MemorySaver
            | Target::Speckle
            | Target::Theme(_)
            | Target::TextureCache
            | Target::FirstPerson
            | Target::KeyIcons
            | Target::VehicleCamera
            | Target::Switch(..)
            | Target::TextureDetail => false,
        }
    }
}

/// A size as one number, a [`Choice`]'s value for [`Target::OutputSize`]:
/// width x 65536 + height. Both sides are below 65536, so the number is
/// below 2^32 and an f64 holds it exactly; [`size_of`] gives the two back.
pub const fn size(width: u32, height: u32) -> f64 {
    (width as u64 * 65536 + height as u64) as f64
}

/// The width and the height of a number made by [`size`].
pub fn size_of(v: f64) -> (u32, u32) {
    let n = v as u64;
    ((n >> 16) as u32, (n & 0xFFFF) as u32)
}

/// When a changed value reaches the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// While it runs: the title does not list the field among those
    /// whose change needs a restart (`frame_settings_needs_restart_cmp`),
    /// and the change goes the way the title's own changes go (its
    /// settings manager's set, then its commit at the manager's update).
    Now,
    /// While it runs, by the title's frame reset: the title lists the
    /// field among those whose change it keeps apart
    /// (`frame_settings_needs_restart_cmp`). Its settings manager's set
    /// puts such a change into its restart-pending block and asks for a
    /// frame reset; at the next frame boundary the render thread commits
    /// the block, gives the alias pool back, runs the 48 callbacks that
    /// make the targets, pools and passes again from the current
    /// settings, and builds the pool anew (the frame reset).
    /// The change goes to the same set as one that takes
    /// effect at once.
    Reset,
    /// At the next start, for the reason given: the field's only reader
    /// runs once. An option declared so is given at the launch alone
    /// ([`Setting::at_launch`]).
    Start(&'static str),
}

/// The page of the menu and the section of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Vi: keyboard, controller and driving options.
    Controls,
    /// Vi: switches that are off unless turned on here; read at the next start.
    Extras,
    /// Vi: odds and ends.
    Misc,
    /// Vi: the keys of bindings.ini; no settings of its own.
    Keybinds,
    /// Fields whose effect was read in the title's code, and the layer's
    /// own option.
    Picture,
    /// Fields the title reads whose effect on this host is not known.
    Untested,
    /// The layer's own looks.
    Settings,
}

/// One value offered: its text in the file and the menu, and the number
/// stored (as the field's kind; for one of the layer's own options, as its
/// [`Target`] says).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub text: &'static str,
    pub value: f64,
}

/// One option: of the file and the menu, or given at the launch alone
/// ([`Setting::at_launch`]).
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// The file's key (ours, not the title's); the option's name in the log.
    pub key: &'static str,
    pub page: Page,
    pub label: &'static str,
    /// What it does, in one line.
    pub about: &'static str,
    pub target: Target,
    pub choices: &'static [Choice],
    pub when: When,
    /// An environment variable that sets the same thing and wins over
    /// the file.
    pub env: Option<&'static str>,
}

impl Setting {
    /// Whether the option is given at the launch alone, by its environment
    /// variable: one the title takes only at its start ([`When::Start`]).
    /// It is in neither the file nor the menu, where a choice would do
    /// nothing until the game is started again; what starts the game names
    /// it.
    pub const fn at_launch(&self) -> bool {
        matches!(self.when, When::Start(_))
    }
}

/// An option given at the launch alone has a variable to be given by.
const _: () = {
    let mut i = 0;
    while i < SETTINGS.len() {
        assert!(!SETTINGS[i].at_launch() || SETTINGS[i].env.is_some());
        i += 1;
    }
};

const fn c(text: &'static str, value: f64) -> Choice {
    Choice { text, value }
}

const SWITCH: &[Choice] = &[c("off", 0.0), c("on", 1.0)];
/// The title's quality levels (its enum table 0x146D70D18 also has
/// Custom 4 and Special 5, which are not offered).
const QUALITY: &[Choice] = &[c("low", 0.0), c("medium", 1.0), c("high", 2.0), c("ultra", 3.0)];

const fn field(at: usize, kind: Kind) -> Target {
    Target::Field { at, kind }
}

const fn untested(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    at: usize,
    kind: Kind,
    choices: &'static [Choice],
    when: When,
) -> Setting {
    Setting { key, page: Page::Untested, label, about, target: field(at, kind), choices, when, env: None }
}

/// Every option: those of the file and the menu in their order there, and
/// the one given at the launch alone. Left out of the
/// title's graphics, advanced graphics and video parts: what the layer's
/// presentation decides on this host (adapter and output, the other
/// resolutions, refresh rate, the window, triple buffering) and the HDR
/// fields (the layer's swap chain is not an HDR one).
pub const RENAMED_KEYS: &[(&str, &str)] = &[
    ("lod_scale", "object_detail_distance"),
    ("tex_lod_scale_global", "texture_distance_all"),
    ("tex_lod_scale_mat_high", "texture_distance_high_mat"),
    ("tex_lod_scale_mat_med", "texture_distance_medium_mat"),
    ("tex_lod_scale_mat_low", "texture_distance_low_mat"),
    ("tex_lod_scale_buildings", "texture_distance_buildings"),
    ("tex_lod_scale_objects", "texture_distance_objects"),
    ("tex_lod_scale_hd", "texture_distance_hd_models"),
    ("tex_lod_scale_orphan_hd", "texture_distance_lone_hd"),
    ("tex_lod_scale_lod", "texture_distance_distant"),
    ("tex_lod_scale_slod1", "texture_distance_far_1"),
    ("tex_lod_scale_slod2", "texture_distance_far_2"),
    ("tex_lod_scale_slod3", "texture_distance_far_3"),
    ("tex_lod_scale_slod4", "texture_distance_far_4"),
    ("max_tex_upgrades_per_frame", "texture_upgrades_a_frame"),
    ("decoration_resolution_shift", "decoration_texture_shift"),
    ("manual_mip_bias", "texture_level_bias"),
    ("ped_max_texture_quality", "people_texture_limit"),
    ("ped_prop_max_texture_quality", "people_props_texture_limit"),
    ("vehicle_max_texture_quality", "vehicle_texture_limit"),
    ("weapon_max_texture_quality", "weapon_texture_limit"),
];

/// The current key of a renamed option's old key; none for any other key.
pub fn renamed_key(key: &str) -> Option<&'static str> {
    RENAMED_KEYS.iter().find(|(old, _)| *old == key).map(|&(_, new)| new)
}

pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "resolution",
        page: Page::Picture,
        label: "Resolution",
        about: "Output size the title renders at: its window, its back buffers and the targets sized from the output (the render size is a part of it).",
        // video.resolutionFullscreen: frame_settings_fill_device_cfg copies
        // it into the device config and takes the mode of that size from
        // the title's own fixed list (these five sizes; one not in it
        // becomes a listed one there, while the frame resets take the
        // setting as it is). rdev_init makes the window and the back
        // buffers at the config's size, once; nothing makes the back
        // buffers again for a changed size.
        target: Target::OutputSize { width_at: 0x654, height_at: 0x658 },
        choices: &[
            c("3840x2160", size(3840, 2160)),
            c("2560x1440", size(2560, 1440)),
            c("1920x1080", size(1920, 1080)),
            c("1664x936", size(1664, 936)),
            c("1280x720", size(1280, 720)),
        ],
        when: When::Start("the title makes its window and back buffers at this size once, at start"),
        env: Some("VI_RESOLUTION"),
    },
    Setting {
        key: "frame_rate",
        page: Page::Picture,
        label: "Frame-rate cap",
        about: "Frames a second the title aims for: the frame interval it asks for and the least step of its game clock.",
        // video.frameRateLimit: frame_settings_apply_display_q makes the
        // target interval and the game timer's least step from it at
        // every apply.
        target: field(0x660, Kind::U32),
        choices: &[c("0",0.0),c("30",30.0),c("40",40.0),c("60",60.0),c("75",75.0),c("90",90.0),c("120",120.0),c("144",144.0),c("165",165.0),c("180",180.0),c("240",240.0),c("360",360.0),c("1000",1000.0)],
        when: When::Now,
        env: Some("VI_FRAME_RATE"),
    },
    Setting {
        key: "upscaler",
        page: Page::Picture,
        label: "Upscaler",
        about: "What upscales the picture: NVIDIA DLSS, or AMD FSR (FSR 4 on the AMD cards that have it, else FSR 3.1), in place of the title's own, which renders at two thirds of the output size (off). dlss-rr: DLSS Ray Reconstruction (denoises and upscales from the G-buffer's guides; Super Resolution stands in where they or the camera are missing).",
        target: Target::Upscaler,
        choices: &[c("off", 0.0), c("dlss", 1.0), c("fsr", 2.0), c("dlss-rr", 3.0)],
        when: When::Reset,
        env: Some("VI_UPSCALER"),
    },
    Setting {
        key: "upscaler_mode",
        page: Page::Picture,
        label: "Upscaler mode",
        about: "Render size while DLSS or FSR upscales, each side as a part of the output's: quality 0.667, balanced 0.58, performance 0.5, ultra performance 0.333, to the nearest multiple of 16 pixels.",
        target: Target::UpscalerScale,
        choices: &[
            c("native",1.0),
            c("ultra quality",0.77),
            c("quality", 2.0 / 3.0),
            c("balanced", 0.58),
            c("performance", 0.5),
            c("ultra performance", 1.0 / 3.0),
        ],
        when: When::Reset,
        env: Some("VI_UPSCALER_SCALE"),
    },
    Setting {
        key: "upscaler_sharpening",
        page: Page::Picture,
        label: "Upscaler sharpening",
        about: "Sharpening of the upscaled picture: FSR's own under FSR, NVIDIA Image Scaling's under DLSS, none with the title's own upscaler. The title's own sharpening never runs with an upscaler.",
        target: Target::Sharpening,
        choices: &[
            c("off", 0.0),
            c("0.1", 0.1),
            c("0.2", 0.2),
            c("0.3", 0.3),
            c("0.4", 0.4),
            c("0.5", 0.5),
            c("0.6", 0.6),
            c("0.7", 0.7),
            c("0.8", 0.8),
            c("0.9", 0.9),
            c("1", 1.0),
        ],
        when: When::Now,
        env: Some("VI_SHARPENING"),
    },
    Setting {
        key: "exposure",
        page: Page::Picture,
        label: "Exposure (EV)",
        about: "Live brightness offset in EV for the finished picture (-2.0 to +2.0 EV). Works immediately without restarting.",
        target: Target::Exposure,
        choices: &[
            c("-2.0", -2.0),
            c("-1.5", -1.5),
            c("-1.0", -1.0),
            c("-0.75", -0.75),
            c("-0.5", -0.5),
            c("-0.25", -0.25),
            c("0.0", 0.0),
            c("+0.25", 0.25),
            c("+0.5", 0.5),
            c("+0.75", 0.75),
            c("+1.0", 1.0),
            c("+1.5", 1.5),
            c("+2.0", 2.0),
        ],
        when: When::Now,
        env: Some("VI_EXPOSURE"),
    },
    Setting {
        key: "frame_generation",
        page: Page::Picture,
        label: "Frame generation",
        about: "Pictures generated between the title's frames: one to five to each (2x to 6x; FSR makes one, DLSS past 2x needs an RTX 50 card and is held to what the driver gives). Needs DLSS or FSR upscaling.",
        target: Target::FrameGeneration,
        choices: &[c("off", 0.0), c("2x", 1.0), c("3x", 2.0), c("4x", 3.0), c("5x", 4.0), c("6x", 5.0)],
        when: When::Now,
        env: Some("VI_FRAME_GENERATION"),
    },
    Setting {
        key: "frame_generator",
        page: Page::Picture,
        label: "Frame generator",
        about: "What generates the pictures between the title's frames: NVIDIA DLSS frame generation (through NVIDIA Streamline, which shows and paces them; RTX 40 and 50 cards) or Vi Fg X2 (independent FSR 3.1.6 optical flow, SDR, 2x); or ViStreamline: DLSS frame generation as the vi-framegen build drives Streamline (RTX 40 and 50; try it if DLSS misbehaves; taken at the next start). Each works with either upscaler.",
        target: Target::FrameGenerator,
        choices: &[c("dlss", 1.0), c("fsr", 2.0), c("streamline", 3.0)],
        when: When::Now,
        env: Some("VI_FRAME_GENERATOR"),
    },
    Setting {
        key: "ray_tracing",
        page: Page::Picture,
        label: "Ray tracing",
        about: "The title's ray-traced shadows and lighting: full as the console preset has it; reduced turns its ray-traced shadows off; off turns every ray-traced switch off (faster, flatter lighting).",
        target: Target::RayTracing,
        choices: &[c("off", 0.0), c("reduced", 1.0), c("full", 2.0)],
        when: When::Reset,
        env: Some("VI_RAY_TRACING"),
    },
    Setting {
        key: "graphics",
        page: Page::Picture,
        label: "Graphics",
        about: "Ultra holds every quality setting of the title that has an ultra level at ultra, and its ray-traced switches on, whatever the Untested page says. Costs frame rate.",
        target: Target::Graphics,
        choices: &[c("default", 0.0), c("ultra", 1.0)],
        when: When::Reset,
        env: Some("VI_GRAPHICS"),
    },
    Setting {
        key: "fullscreen",
        page: Page::Picture,
        label: "Fullscreen",
        about: "A borderless window over the whole monitor. Alt+Enter also switches the window, without changing this setting.",
        target: Target::Fullscreen,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: Some("VI_FULLSCREEN"),
    },
    Setting {
        key: "mfg_unlocker",
        page: Page::Picture,
        label: "MFG Unlocker",
        about: "Someone else's mod (github.com/dashdogy/MFG-Unlocker, MIT), not included: put its release's MFGUnlocker.dll in bin/mfg. It brings DLSS multi frame generation to RTX 40, DLSS frame generation to RTX 30 and 20, and XeSS multi frame generation to other cards, through Streamline (Frame generator: dlss). Loaded at the start, before the game's device, so a change here takes effect at the next start; its own menu opens with F7. Loaded, the layer's own RTX 40 unlock stands aside. NVIDIA does not support what it does.",
        target: Target::MfgUnlocker,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: Some("VI_MFG_UNLOCKER"),
    },
    Setting {
        key: "dlss_mfg_unlock",
        page: Page::Picture,
        label: "DLSS multi frame generation",
        about: "On an RTX 40 card: lets DLSS frame generation make 3x to 6x, as the MFG Unlocker does (Streamline's maximum and one check of NVIDIA's model changed in memory; nothing changes if their versions do not match). Turning it on takes effect at the next start, as Streamline reads its maximum when it starts; turned off, frame generation stays at 2x for the rest of the run. RTX 40 has no hardware pacing for more than 2x: pacing and latency may be worse. RTX 50 cards have it already.",
        target: Target::MfgUnlock,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: Some("VI_DLSSG_UNLOCK"),
    },
    Setting {
        key: "memory_saver",
        page: Page::Picture,
        label: "Memory Saver",
        about: "Releases unused system memory sooner. Auto turns it on with 32 GB of installed RAM or less. From StarRock.",
        target: Target::MemorySaver,
        choices: &[c("auto", 0.0), c("off", 1.0), c("on", 2.0)],
        when: When::Now,
        env: Some("VI_MEMORY_SAVER"),
    },
    Setting {
        key: "speckle_filter",
        page: Page::Picture,
        label: "Speckle filter",
        about: "Cleans lone white or black dots (in dark rooms, reflections, glass) by comparing each pixel with those around it. Costs a little GPU and can remove or soften fine bright detail.",
        target: Target::Speckle,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: Some("VI_SPECKLE_FILTER"),
    },
    Setting {
        key: "vehicle_camera",
        page: Page::Controls,
        label: "Driving camera",
        about: "The camera in a vehicle: auto stays where you put it for 1.5 s after you move the mouse, then centres smoothly; off never re-centres; on is the title's own. Build 1.0.2.1 only.",
        target: Target::VehicleCamera,
        choices: &[c("on", 0.0), c("auto", 1.0), c("off", 2.0)],
        when: When::Now,
        env: Some("VI_VEHICLE_AUTO_CENTER"),
    },
    Setting {
        key: "key_icons",
        page: Page::Controls,
        label: "Button icons",
        about: "Which button pictures the game shows: your keys (bindings.ini), PlayStation symbols, or off for the game's own Xbox ones. Switching between keyboard and PlayStation takes effect at the next start.",
        target: Target::KeyIcons,
        choices: &[c("keyboard", 1.0), c("playstation", 2.0), c("off", 0.0)],
        when: When::Now,
        env: Some("VI_KEY_ICONS"),
    },
    Setting {
        key: "ds_triggers",
        page: Page::Controls,
        label: "DualSense triggers",
        about: "The PlayStation version's trigger effects, vehicle notch, light bar and rumble on a DualSense. Takes effect at the next start.",
        target: Target::Switch("VI_DS_TRIGGERS", &["0", "1"], "on"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "ds_lightbar",
        page: Page::Controls,
        label: "DualSense light bar",
        about: "The colour of a DualSense light bar. Takes effect at the next start.",
        target: Target::Switch("VI_DS_LIGHTBAR", &["ff0090", "0040ff", "ff0000", "00ff40", "ffffff", "off"], "magenta"),
        choices: &[c("magenta", 0.0), c("blue", 1.0), c("red", 2.0), c("green", 3.0), c("white", 4.0), c("off", 5.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "mouse_capture",
        page: Page::Controls,
        label: "Mouse capture",
        about: "Holds the cursor inside the game while you play (F2 also frees it). Takes effect at the next start.",
        target: Target::Switch("VI_MOUSE_CAPTURE", &["0", "1"], "on"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "compile_async",
        page: Page::Extras,
        label: "Draw while shaders build",
        about: "Skips a thing until its shader is built instead of waiting for it: fewer stalls, brief pop-in. Takes effect at the next start.",
        target: Target::Switch("VI_COMPILE_ASYNC", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "heap_ahead",
        page: Page::Extras,
        label: "Make GPU heaps ahead",
        about: "Fewer hitches, but memory use grows over a long session. Takes effect at the next start.",
        target: Target::Switch("VI_HEAP_AHEAD", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "bulk_cores",
        page: Page::Extras,
        label: "Background work on spare cores",
        about: "Moves shader and storage work to other cores after warm-up. Tuned on one CPU. Takes effect at the next start.",
        target: Target::Switch("VI_BULK_CORES", &["off", "after_warm"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "core_reserve",
        page: Page::Extras,
        label: "Reserve cores for rendering",
        about: "Keeps cores for the render threads. Made stutter worse on some CPUs. Takes effect at the next start.",
        target: Target::Switch("VI_RECORD_SIDE_PARTS", &["priority", "priority,reserve"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "kept_mips",
        page: Page::Extras,
        label: "Kept texture limit",
        about: "Caps the textures kept after use. A low cap can flicker ground black. Takes effect at the next start.",
        target: Target::Switch("VI_KEPT_MIPS_MB", &["0", "1024", "2048", "4096"], "none"),
        choices: &[c("none", 0.0), c("1 GB", 1.0), c("2 GB", 2.0), c("4 GB", 3.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "fg_dilated",
        page: Page::Extras,
        label: "Frame gen: dilated motion",
        about: "A motion flag to try against frame generation ghosting. Takes effect at the next start.",
        target: Target::Switch("VI_SLFG_DILATED", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "fg_jittered",
        page: Page::Extras,
        label: "Frame gen: jittered motion",
        about: "Another motion flag to try against ghosting. Takes effect at the next start.",
        target: Target::Switch("VI_SLFG_JITTERED", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "hdr",
        page: Page::Extras,
        label: "HDR10",
        about: "HDR output on an HDR display with Windows HDR on. Takes effect at the next start.",
        target: Target::Switch("VI_HDR", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "intro_video",
        page: Page::Misc,
        label: "Intro video",
        about: "Plays the Rockstar intro at the start instead of skipping it. Takes effect at the next start.",
        target: Target::Switch("VI_INTRO", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "texture_cache",
        page: Page::Picture,
        label: "Texture cache cap",
        about: "Most video memory kept for textures not on screen any more. Lower frees memory; textures may load in again when you come back. no cap: the card's room decides.",
        target: Target::TextureCache,
        choices: &[c("no cap", 0.0), c("2gb", 2048.0), c("3gb", 3072.0), c("4gb", 4096.0), c("6gb", 6144.0)],
        when: When::Now,
        env: Some("VI_KEPT_MIPS_MB"),
    },
    Setting {
        key: "menu_background",
        page: Page::Settings,
        label: "Menu background",
        about: "Background of the F10 menu, the compiling screen and the F9 panel. picture: opens a window to pick your own picture, any size.",
        target: Target::Theme(0),
        choices: &[c("dark", 0.0), c("black", 1.0), c("navy", 2.0), c("purple", 3.0), c("green", 4.0), c("red", 5.0), c("gray", 6.0), c("picture", 7.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "menu_color",
        page: Page::Settings,
        label: "Menu color",
        about: "Colour of the tabs, bars and values in the F10 menu, the compiling screen and the F9 panel.",
        target: Target::Theme(1),
        choices: &[c("magenta", 0.0), c("blue", 1.0), c("cyan", 2.0), c("green", 3.0), c("red", 4.0), c("orange", 5.0), c("purple", 6.0), c("white", 7.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "lens_flare",
        page: Page::Picture,
        label: "Lens flare",
        about: "Turns the lens flare off. Takes effect at the next start.",
        target: Target::Switch("VI_NO_LENS_FLARE", &["0", "1"], "on"),
        choices: &[c("on", 0.0), c("off", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "aim_vignette",
        page: Page::Picture,
        label: "Aiming vignette",
        about: "Turns off the dark edges when aiming or moving fast. Takes effect at the next start.",
        target: Target::Switch("VI_NO_AIM_VIGNETTE", &["0", "1"], "on"),
        choices: &[c("on", 0.0), c("off", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "even_pacing",
        page: Page::Picture,
        label: "Even frame pacing",
        about: "Never starts a frame early to catch up: less judder with frame generation. Takes effect at the next start.",
        target: Target::Switch("VI_EVEN_PACING", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "reflex_limit",
        page: Page::Picture,
        label: "Reflex frame limit",
        about: "Reflex holds the frame-rate cap, as NVIDIA asks with frame generation. Takes effect at the next start.",
        target: Target::Switch("VI_REFLEX_LIMIT", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "luma_sharpen",
        page: Page::Picture,
        label: "Extra sharpening",
        about: "Sharpens the finished picture, under the interface. Takes effect at the next start.",
        target: Target::Switch("VI_LUMASHARPEN", &["0", "0.4", "0.8", "1.4"], "off"),
        choices: &[c("off", 0.0), c("low", 1.0), c("medium", 2.0), c("high", 3.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "vibrance",
        page: Page::Picture,
        label: "Colour boost",
        about: "Vibrance: dull colours get stronger. Takes effect at the next start.",
        target: Target::Switch("VI_VIBRANCE", &["0", "0.15", "0.3", "0.5"], "off"),
        choices: &[c("off", 0.0), c("low", 1.0), c("medium", 2.0), c("high", 3.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "first_person",
        page: Page::Controls,
        label: "First-person view",
        about: "The view from the character's eyes, on foot and driving. F6 switches it too.",
        target: Target::FirstPerson,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: Some("VI_FIRST_PERSON"),
    },
    Setting {
        key: "weather_fix",
        page: Page::Extras,
        label: "Weather fix",
        about: "Releases stuck weather and keeps seasons in step with the story. Takes effect at the next start.",
        target: Target::Switch("VI_WEATHER_FIX", &["off", "1"], "on"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "dlss_model",
        page: Page::Extras,
        label: "DLSS model",
        about: "Which DLSS model upscales. Try another if thin wires glow or smear. Takes effect at the next start.",
        target: Target::Switch("VI_DLSS_PRESET", &["M", "K", "J", "L"], "M"),
        choices: &[c("M", 0.0), c("K", 1.0), c("J", 2.0), c("L", 3.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "skip_game_taa",
        page: Page::Extras,
        label: "Skip the game's TAA",
        about: "Turns the game's own anti-aliasing off while DLSS or FSR upscales. May sharpen thin wires. Takes effect at the next start.",
        target: Target::Switch("VI_BYPASS_GAME_TAA", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "no_vignette",
        page: Page::Extras,
        label: "Remove vignette",
        about: "No darkened screen corners. Takes effect at the next start.",
        target: Target::Switch("VI_NO_VIGNETTE", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "rt_fast_trace",
        page: Page::Extras,
        label: "RT structures built for tracing",
        about: "Slower to build, faster to trace. Takes effect at the next start.",
        target: Target::Switch("VI_RT_FAST_TRACE", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "rt_struct_cache",
        page: Page::Extras,
        label: "Reuse ray-tracing structures",
        about: "Reuses structures the game loads again. Takes effect at the next start.",
        target: Target::Switch("VI_RT_STRUCT_CACHE", &["0", "1"], "off"),
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "reflex",
        page: Page::Picture,
        label: "NVIDIA Reflex",
        about: "The driver starts each frame's game tick as late as the card can take the frame, so what the pad does shows sooner. Boost also holds the card at its highest clock. NVIDIA cards.",
        target: Target::Reflex,
        choices: &[c("off", 0.0), c("on", 1.0), c("boost", 2.0)],
        when: When::Now,
        env: Some("VI_REFLEX"),
    },
    Setting {
        key: "texture_detail",
        page: Page::Picture,
        label: "Texture detail",
        about: "Streamed textures one or two levels coarser than the title asks for, at every distance: each level down takes about three quarters off the nearest textures' memory on the card. For a card whose memory fills (the VRAM row of the panel, F9).",
        target: Target::TextureDetail,
        choices: &[c("full", 0.0), c("1 level down", 1.0), c("2 levels down", 2.0)],
        when: When::Now,
        env: Some("VI_TEXTURE_DETAIL"),
    },
    Setting {
        key: "scaling_mode",
        page: Page::Picture,
        label: "Render scale (title's)",
        about: "The title's own render size as a part of the output size; while DLSS or FSR upscales its size is used instead.",
        // advancedGraphics.scalingMode: frame_render_ratio_by_mode_q.
        target: field(0x594, Kind::I32),
        choices: &[
            c("1/1", 0.0),
            c("1/2", 1.0),
            c("2/3", 2.0),
            c("3/4", 3.0),
            c("4/5", 4.0),
            c("5/6", 5.0),
            c("7/8", 6.0),
            c("9/10", 7.0),
            c("11/12", 8.0),
            c("14/15", 9.0),
            c("29/30", 10.0),
        ],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "taa",
        page: Page::Picture,
        label: "Temporal anti-aliasing",
        about: "The title's temporal anti-aliasing: 0 turns it off, above 0 on (1 is the title's default).",
        // graphics.taa: frame_settings_apply_sharpen_taa_fsr (> 0, == 1).
        target: field(0x4CC, Kind::I32),
        choices: &[c("0", 0.0), c("1", 1.0), c("2", 2.0)],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur",
        page: Page::Picture,
        label: "Motion blur",
        about: "The title's motion blur.",
        // advancedGraphics.motionBlur: frame_settings_apply_motion_blur.
        target: field(0x56C, Kind::Bool),
        choices: SWITCH,
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur_limit",
        page: Page::Picture,
        label: "Motion blur limit",
        about: "Longest blur, the limit of the motion blur's length (the title's default is 16).",
        // advancedGraphics.motionBlurLimit: read every frame by
        // frame_settings_apply_motion_blur.
        target: field(0x570, Kind::F32),
        choices: &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "motion_blur_scale",
        page: Page::Picture,
        label: "Motion blur scale",
        about: "Strength of the motion blur, a factor on its length (the title's default is 1).",
        target: field(0x574, Kind::F32),
        choices: &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "gamma",
        page: Page::Picture,
        label: "Gamma",
        about: "The picture's gamma, 2.4 at the title's default of 15 (gamma x 0.0533 + 1.6).",
        // graphics.gamma: frame_render_settings_init_q at the renderer's
        // start, and frame_settings_listener_gamma_q, a listener of the
        // settings manager's, at every apply that changes it.
        target: field(0x490, Kind::U32),
        choices: &[
            c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("5", 5.0), c("6", 6.0), c("7", 7.0),
            c("8", 8.0), c("9", 9.0), c("10", 10.0), c("11", 11.0), c("12", 12.0), c("13", 13.0), c("14", 14.0),
            c("15", 15.0), c("16", 16.0), c("17", 17.0), c("18", 18.0), c("19", 19.0), c("20", 20.0), c("21", 21.0),
            c("22", 22.0), c("23", 23.0), c("24", 24.0), c("25", 25.0), c("26", 26.0), c("27", 27.0), c("28", 28.0),
            c("29", 29.0), c("30", 30.0),
        ],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "sync_interval",
        page: Page::Picture,
        label: "Sync interval",
        about: "Display refreshes a frame; it sets the frame rate only while the frame-rate cap is 0.",
        // video.vSync: frame_settings_target_fps.
        target: field(0x664, Kind::U32),
        choices: &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)],
        when: When::Reset,
        env: None,
    },
    untested("desired_fps", "Desired frame rate", "A frame rate the title keeps beside the cap; no reader of it was found.", 0x49c, Kind::U32, &[c("30", 30.0), c("40", 40.0), c("60", 60.0)], When::Now),
    untested("directional_shadow_quality", "Sun shadow quality", "Quality of the sun's shadows.", 0x4a0, Kind::I32, QUALITY, When::Reset),
    untested("global_illumination_quality", "Global illumination quality", "Quality of the global illumination.", 0x4a8, Kind::I32, QUALITY, When::Reset),
    untested("graphics_quality_preset", "Graphics quality preset", "The title's graphics preset number; no reader of it was found.", 0x4ac, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("lighting_quality", "Lighting quality", "Quality of the lighting.", 0x4b4, Kind::I32, QUALITY, When::Now),
    untested("local_shadow_quality", "Local shadow quality", "Quality of the shadows of local lights.", 0x4b8, Kind::I32, QUALITY, When::Reset),
    untested("mirror_quality", "Mirror quality", "Quality of mirror reflections.", 0x4bc, Kind::I32, QUALITY, When::Reset),
    untested("particle_quality", "Particle quality", "Quality of particles.", 0x4c0, Kind::I32, QUALITY, When::Now),
    untested("reflection_quality", "Reflection quality", "Quality of reflections.", 0x4c4, Kind::I32, QUALITY, When::Reset),
    untested("subsurface_scatter_quality", "Subsurface scattering", "Quality of subsurface scattering (skin and the like).", 0x4c8, Kind::I32, QUALITY, When::Reset),
    untested("tessellation", "Tessellation", "Tessellation level.", 0x4d0, Kind::I32, QUALITY, When::Now),
    untested("texture_quality", "Texture quality", "Texture quality; no reader of it was found.", 0x4d4, Kind::I32, QUALITY, When::Now),
    untested("volumetrics_quality", "Volumetrics quality", "Quality of volumetric effects (fog, light shafts).", 0x4d8, Kind::I32, QUALITY, When::Now),
    untested("water_quality", "Water quality", "Quality of water.", 0x4dc, Kind::I32, QUALITY, When::Now),
    untested("async_compute_enabled", "Asynchronous compute", "Lets the title run work on its asynchronous compute queue.", 0x4f0, Kind::Bool, SWITCH, When::Now),
    untested("alpha_transmission", "Light through thin surfaces", "Quality of light through thin surfaces (leaves, cloth).", 0x4f4, Kind::I32, QUALITY, When::Now),
    untested("bvh_quality", "Ray-tracing structure quality", "Quality of the ray-tracing structures.", 0x4f8, Kind::I32, QUALITY, When::Now),
    untested("damage_models_enabled", "Damage models", "Damage models of vehicles and objects.", 0x4fc, Kind::Bool, SWITCH, When::Now),
    untested("decal_quality", "Decal quality", "Quality of decals.", 0x500, Kind::I32, QUALITY, When::Now),
    untested("decoration_texture_shift", "Decoration texture shift", "Resolution of decoration textures, as a power-of-two shift down.", 0x504, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Reset),
    untested("deepsurface_quality", "Deep surface quality", "Quality of deep surfaces (snow, mud, sand that deforms).", 0x508, Kind::I32, QUALITY, When::Reset),
    untested("directional_screen_space_shadow_quality", "Sun screen-space shadows", "Quality of the sun's screen-space shadows.", 0x50c, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("fur_display_quality", "Fur display quality", "Quality of fur.", 0x514, Kind::I32, QUALITY, When::Now),
    untested("grass_lod", "Grass detail distance", "Distance scale of grass detail.", 0x518, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("hair_gpu_memory_budget", "Hair memory budget", "Memory budget of hair on the card.", 0x51c, Kind::I32, QUALITY, When::Now),
    untested("hair_simulation_quality", "Hair simulation quality", "Quality of the hair simulation.", 0x520, Kind::I32, QUALITY, When::Now),
    untested("object_detail_distance", "Object detail distance", "Distance scale of object detail.", 0x524, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_all", "Texture distance, all", "Texture detail distance scale, all textures.", 0x528, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_high_mat", "Texture distance, high mat.", "Texture detail distance scale, high-detail materials.", 0x52c, Kind::F32, &[c("0.0625", 0.0625), c("0.125", 0.125), c("0.1875", 0.1875), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("1", 1.0)], When::Now),
    untested("texture_distance_medium_mat", "Texture distance, medium mat.", "Texture detail distance scale, medium-detail materials.", 0x530, Kind::F32, &[c("0.125", 0.125), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("2", 2.0)], When::Now),
    untested("texture_distance_low_mat", "Texture distance, low mat.", "Texture detail distance scale, low-detail materials.", 0x534, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_buildings", "Texture distance, buildings", "Texture detail distance scale, buildings.", 0x538, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_objects", "Texture distance, objects", "Texture detail distance scale, objects.", 0x53c, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_hd_models", "Texture distance, HD models", "Texture detail distance scale, high-detail models.", 0x540, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_lone_hd", "Texture distance, lone HD", "Texture detail distance scale, high-detail models without a parent.", 0x544, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_distance_distant", "Texture distance, distant", "Texture detail distance scale, distant models.", 0x548, Kind::F32, &[c("0.5", 0.5), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("8", 8.0)], When::Now),
    untested("texture_distance_far_1", "Texture distance, far 1", "Texture detail distance scale, far models, level 1.", 0x54c, Kind::F32, &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("16", 16.0)], When::Now),
    untested("texture_distance_far_2", "Texture distance, far 2", "Texture detail distance scale, far models, level 2.", 0x550, Kind::F32, &[c("2", 2.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("32", 32.0)], When::Now),
    untested("texture_distance_far_3", "Texture distance, far 3", "Texture detail distance scale, far models, level 3.", 0x554, Kind::F32, &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("64", 64.0)], When::Now),
    untested("texture_distance_far_4", "Texture distance, far 4", "Texture detail distance scale, far models, level 4.", 0x558, Kind::F32, &[c("8", 8.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("48", 48.0), c("64", 64.0), c("128", 128.0)], When::Now),
    untested("small_cull_threshold", "Small object cull size", "Size under which small objects are not drawn.", 0x55c, Kind::F32, &[c("0", 0.0), c("0.5", 0.5), c("1", 1.0), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("texture_upgrades_a_frame", "Texture upgrades a frame", "Texture detail upgrades the streamer makes a frame at most.", 0x560, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("5", 5.0), c("10", 10.0), c("20", 20.0), c("40", 40.0)], When::Now),
    untested("texture_streaming_quality", "Texture streaming quality", "Quality of texture streaming.", 0x564, Kind::I32, QUALITY, When::Now),
    untested("lens_flares_screen_res_div_exponent", "Lens flare resolution shift", "Resolution of lens flares, as a power-of-two division of the screen.", 0x568, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)], When::Now),
    untested("people_texture_limit", "People texture limit", "Highest texture quality of people.", 0x57c, Kind::I32, QUALITY, When::Now),
    untested("people_props_texture_limit", "People props texture limit", "Highest texture quality of people's props.", 0x580, Kind::I32, QUALITY, When::Now),
    untested("pom_quality", "Parallax occlusion quality", "Quality of parallax occlusion mapping.", 0x584, Kind::I32, QUALITY, When::Now),
    untested("rt_directional_shadows", "Ray-traced sun shadows", "Ray-traced shadows of the sun. Medium at least: Low draws blocky tiles.", 0x588, Kind::I32, &[c("medium", 1.0), c("high", 2.0), c("ultra", 3.0)], When::Now),
    untested("rt_local_shadows", "Ray-traced local shadows", "Ray-traced shadows of local lights.", 0x58c, Kind::I32, QUALITY, When::Now),
    untested("rt_lod_light_shadows", "Ray-traced distant lights", "Ray-traced shadows of distant lights.", 0x590, Kind::Bool, SWITCH, When::Now),
    untested("rt_dynamic_shadows", "Ray-traced moving shadows", "Ray-traced shadows of moving objects.", 0x591, Kind::Bool, SWITCH, When::Now),
    untested("shadow_alpha_shadow_quality", "See-through shadow quality", "Quality of shadows of see-through surfaces.", 0x59c, Kind::I32, QUALITY, When::Now),
    untested("shadow_alpha_tinted_shadows", "Tinted see-through shadows", "Tinted shadows of see-through surfaces.", 0x5a0, Kind::Bool, SWITCH, When::Now),
    untested("shadow_grass_shadows", "Grass shadows", "Quality of grass shadows.", 0x5a4, Kind::I32, QUALITY, When::Now),
    untested("shadow_long_shadows", "Long shadows", "Long shadows.", 0x5a8, Kind::Bool, SWITCH, When::Now),
    untested("shadow_particle_shadows", "Particle shadows", "Shadows of particles.", 0x5a9, Kind::Bool, SWITCH, When::Now),
    untested("shadow_soft_shadows", "Soft shadows", "Soft shadows.", 0x5ac, Kind::I32, QUALITY, When::Reset),
    untested("sharpen_intensity", "Sharpening strength (adv.)", "A second sharpening strength, of the advanced part; no reader of it was found.", 0x5b4, Kind::F32, &[c("0", 0.0), c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.25", 1.25), c("1.5", 1.5), c("2", 2.0)], When::Now),
    untested("ssro_sample_count", "Screen-space samples", "Samples of the screen-space reflection and occlusion.", 0x5b8, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("4", 4.0), c("8", 8.0)], When::Now),
    untested("transfer_queues_enabled", "Transfer queues", "Lets the title use its transfer queues.", 0x5c4, Kind::Bool, SWITCH, When::Now),
    untested("tree_quality", "Tree quality", "Quality of trees.", 0x5c8, Kind::I32, QUALITY, When::Now),
    untested("tree_tessellation_enabled", "Tree tessellation", "Tessellation of trees.", 0x5cc, Kind::Bool, SWITCH, When::Now),
    untested("imposter_quality", "Imposter quality", "Quality of imposters (flat stand-ins for distant objects).", 0x5d0, Kind::I32, QUALITY, When::Now),
    untested("vehicle_lod_bias", "Vehicle detail bias", "Detail bias of vehicles.", 0x5d4, Kind::F32, &[c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
    untested("vehicle_texture_limit", "Vehicle texture limit", "Highest texture quality of vehicles.", 0x5d8, Kind::I32, QUALITY, When::Now),
    untested("vehicle_hd_count", "High-detail vehicles", "Vehicles in high detail at once.", 0x5dc, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0)], When::Now),
    untested("volumetrics_lighting_quality", "Volumetric lighting quality", "Quality of the lighting of volumetric effects.", 0x5e0, Kind::I32, QUALITY, When::Reset),
    untested("volumetrics_raymarch_resolution_unclamped", "Volumetric full resolution", "Ray marching of volumetric effects at an unclamped resolution.", 0x5e8, Kind::Bool, SWITCH, When::Reset),
    untested("water_lighting_quality", "Water lighting quality", "Quality of the lighting of water.", 0x5ec, Kind::I32, QUALITY, When::Reset),
    untested("water_reflection_res_x", "Water reflection width", "Width of the water reflection.", 0x5f0, Kind::I32, &[c("256", 256.0), c("512", 512.0), c("1024", 1024.0), c("2048", 2048.0)], When::Now),
    untested("water_reflection_res_y", "Water reflection height", "Height of the water reflection.", 0x5f4, Kind::I32, &[c("128", 128.0), c("256", 256.0), c("512", 512.0), c("1024", 1024.0)], When::Now),
    untested("water_reflection_ssr", "Water screen-space reflection", "Screen-space reflections on water.", 0x5f8, Kind::Bool, SWITCH, When::Now),
    untested("water_simulation_quality", "Water simulation quality", "Quality of the water simulation.", 0x604, Kind::I32, QUALITY, When::Reset),
    untested("water_surface_wave_sim_quality", "Water wave simulation", "Quality of the water surface wave simulation.", 0x608, Kind::I32, QUALITY, When::Now),
    untested("water_tessellation_quality", "Water tessellation", "Tessellation of water.", 0x60c, Kind::I32, QUALITY, When::Now),
    untested("weapon_texture_limit", "Weapon texture limit", "Highest texture quality of weapons.", 0x610, Kind::I32, QUALITY, When::Now),
    untested("world_height_shadow_quality", "Height-map shadow quality", "Quality of the world height-map shadows.", 0x614, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("map_msaa", "Map multisampling", "Multisampling of the map.", 0x618, Kind::Bool, SWITCH, When::Now),
    untested("vrs_enabled", "Variable-rate shading", "Variable-rate shading.", 0x619, Kind::Bool, SWITCH, When::Now),
    untested("timecycle_quality", "Time-of-day quality", "Quality of the time-of-day effects.", 0x61c, Kind::I32, QUALITY, When::Now),
    untested("texture_level_bias", "Texture level bias", "Texture level bias added by hand (below 0 sharper, above 0 blurrier).", 0x620, Kind::F32, &[c("-2", -2.0), c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
];

#[cfg(test)]
#[test]
fn vi_advanced_aliases_match_native_fields(){
    for &(old,new) in RENAMED_KEYS{
        assert_eq!(renamed_key(old),Some(new));
        assert!(SETTINGS.iter().any(|d|d.key==new));
        assert!(!SETTINGS.iter().any(|d|d.key==old));
    }
}
