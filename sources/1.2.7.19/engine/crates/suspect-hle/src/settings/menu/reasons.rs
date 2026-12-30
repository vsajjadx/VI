//! Why a row cannot be changed, or does nothing as things stand: another option, the card, its files or the
//! screen. Told from the values as the player has prepared them, so that a choice says it before it is applied.

use suspect_gpu::overlay::suspect::scene::Rgb;
use suspect_gpu::overlay::suspect::theme;
use suspect_gpu::running::{self, State, Which};
use suspect_ingame_ui::settings::{row_disabled_reason, value};
use suspect_ingame_ui::{Feature, SettingId, Settings, Truth};
use suspect_ingame_ui::host::LockReason;
use suspect_settings_core::own::{OWN, PICTURE_MODE};

use super::held::Lock;
use super::rows::{Row, own};
use super::words::{self, say, t};
use super::{Menu, draft, picture, saved};
use crate::speakers::{self, status};

pub(super) struct Reason {
    pub(super) text: String,
    /// The card, its driver, a file or the screen stands in the way, not another option.
    pub(super) cannot: bool,
    /// The row is marked for it; otherwise it is only said beside it.
    pub(super) marked: bool,
}

fn unused(key: &'static str) -> Option<Reason> {
    Some(Reason { text: t(key).to_owned(), cannot: false, marked: true })
}

fn told(key: &'static str) -> Option<Reason> {
    Some(Reason { text: t(key).to_owned(), cannot: false, marked: false })
}

/// What fixes the row for this start, in words.
pub(super) fn of_lock(lock: Lock) -> String {
    match lock {
        Lock::Reason(LockReason::Override) => t("menu.lock.override").to_owned(),
        Lock::Reason(LockReason::Benchmark) => t("menu.lock.benchmark").to_owned(),
        Lock::Reason(LockReason::Launch) => t("menu.lock.launch").to_owned(),
        Lock::Variable(name) => say("menu.lock.variable", &[&name]),
    }
}

/// The engine's values with what is prepared on top.
pub(super) fn as_prepared(menu: &Menu) -> Settings {
    menu.draft.iter().fold(*menu.held.engine(), |all, (row, v)| if let Row::Engine(id) = row { all.with(*id, *v) } else { all })
}

/// What the engine makes of the prepared values on this PC.
pub(super) fn truth(menu: &Menu) -> Option<Truth> {
    menu.held.pipeline().map(|base| Truth::resolve(&as_prepared(menu), base, menu.held.locked_rows()))
}

/// The features whose standing is a row's own.
fn features(id: SettingId, all: &Settings) -> &'static [Feature] {
    match id {
        SettingId::Upscaler => &[Feature::Upscaler],
        SettingId::RayReconstruction => &[Feature::RayReconstruction],
        SettingId::FrameGen | SettingId::StreamlineFg => &[Feature::FrameGen],
        SettingId::MfgUnlocker => &[Feature::MfgUnlocker],
        SettingId::DlssNr | SettingId::DlssNrBuild => &[Feature::Dlss5Nr],
        SettingId::FrameWarp => &[Feature::FrameWarp],
        SettingId::Reflex if all.known(SettingId::FrameWarp) == Some(value::ON) => &[Feature::FrameWarp, Feature::Latency],
        SettingId::Reflex => &[Feature::Latency],
        SettingId::Hdr => &[Feature::Hdr],
        _ => &[],
    }
}

fn of_the_engine(id: SettingId, all: &Settings, truth: Option<&Truth>) -> Option<Reason> {
    if let Some(why) = row_disabled_reason(all, id) {
        return Some(Reason { text: words::reason(why), cannot: false, marked: true });
    }
    if crate::settings::vi_limits().is_some() && matches!(id, SettingId::FrameGen | SettingId::StreamlineFg)
        && all.known(SettingId::StreamlineFg) == Some(6) {
        return None;
    }
    if matches!(id, SettingId::FrameGen | SettingId::StreamlineFg) && all.known(SettingId::Upscaler) == Some(value::UPSCALER_OFF) {
        return unused("running.why.needs_upscaler");
    }
    let truth = truth?;
    let status = features(id, all).iter().map(|&feature| truth.status(feature)).find(|status| status.is_warning())?;
    // Where the way out is another option it is that one's fault; without one, or with this row turned off, this PC's.
    let another = status.fix().is_some_and(|(fix, _)| fix != id);
    let limited = matches!(status, suspect_ingame_ui::Status::Adjusted(_));
    Some(Reason { text: words::reason(status.reason()), cannot: !another && !limited, marked: !limited })
}

/// Whether the picture goes out in HDR now.
pub(super) fn hdr_out() -> bool {
    suspect_gpu::hdr::hdr_active()
}

/// Why an option of the HDR grade does nothing with the tone mapping chosen (`shaders/hdr/join.hlsl`): the key of the
/// words, `None` where it is used.
fn not_with_this_mapping(id: SettingId, all: &Settings) -> Option<&'static str> {
    use SettingId as S;
    let said = |id: SettingId| all.known(id).and_then(|v| id.spec().options.get(usize::from(v)).copied()).unwrap_or_default();
    let mapping = said(S::HdrTonemap);
    let games = matches!(mapping, "Game" | "Off");
    let upgrade = matches!(mapping, "RenoDX" | "PsychoV");
    match id {
        S::HdrHueCorrection if mapping == "PsychoV" => Some("menu.why.hdr_not_psychov"),
        S::HdrHueCorrection | S::HdrGradeStrength if games => Some("menu.why.hdr_games_mapping"),
        S::HdrHueProcessor | S::HdrPerChannel if mapping != "RenoDX" => Some("menu.why.hdr_needs_renodx"),
        S::HdrWhiteClip | S::HdrGammaCorrection | S::HdrRenodxUpgrade if !upgrade => Some("menu.why.hdr_needs_renodx_psychov"),
        S::HdrBlowoutRestoration | S::HdrSaturationCorrection | S::HdrGradeHueCorrection if !upgrade => Some("menu.why.hdr_needs_renodx_psychov"),
        S::HdrBlowoutRestoration | S::HdrSaturationCorrection | S::HdrGradeHueCorrection if said(S::HdrRenodxUpgrade) == "off" => {
            Some("menu.why.hdr_upgrade_off")
        }
        _ => None,
    }
}

fn needs_another(id: SettingId, all: &Settings) -> Option<Reason> {
    use SettingId as S;
    let off = |id: SettingId| all.known(id) == Some(value::OFF);
    let upscaler = all.known(S::Upscaler).and_then(|v| S::Upscaler.spec().options.get(usize::from(v)).copied());
    let upscaler_off = all.known(S::Upscaler) == Some(value::UPSCALER_OFF);
    match id {
        S::UpscaleQuality if upscaler_off => unused("running.why.needs_upscaler"),
        S::ScalingMode if !upscaler_off => unused("menu.why.upscaler_sets_size"),
        S::Sharpening if upscaler_off => unused("running.why.sharpen_own"),
        S::SharpenMode if upscaler_off || off(S::Sharpening) => unused("running.why.sharpening_off"),
        S::SharpenMode if upscaler == Some("FSR") => unused("menu.why.fsr_sharpens"),
        S::ViewDistance if all.known(S::LodScale).is_some_and(|v| v != S::LodScale.spec().default) => unused("menu.why.lod_scale_first"),
        S::MotionBlurScale | S::MotionBlurLimit if off(S::MotionBlur) => unused("menu.why.motion_blur_off"),
        S::StreamlineFg | S::FgCamera | S::MfgUnlocker if off(S::FrameGen) => unused("running.why.fg_off"),
        S::FrameWarpWithFg if off(S::FrameWarp) => unused("menu.why.frame_warp_off"),
        S::RrPreset if off(S::RayReconstruction) => unused("menu.why.rr_off"),
        // Chosen, it brings Ray Reconstruction with it; it can be turned off again by itself.
        S::RrRaw if off(S::RayReconstruction) && all.known(id) == Some(value::ON) => unused("menu.why.rr_off"),
        // (`settings::floor`)
        S::ReflectionQuality if crate::rrtitle::armed() => unused("menu.why.raw_holds_reflections"),
        S::DlssNrIntensity | S::DlssNrStructure | S::DlssNrTone | S::DlssNrSkin | S::DlssNrBuild if off(S::DlssNr) => unused("running.why.nr_off"),
        S::FirstPersonFov if off(S::FirstPerson) => told("menu.why.first_person_off"),
        S::DsTriggerStrength | S::DsTriggerRumble if off(S::DsTriggers) => unused("menu.why.triggers_off"),
        // The title's colours come with the triggers' effects; one chosen for the bar is still shown.
        S::DsLightbar if off(S::DsTriggers) => told("menu.why.triggers_off"),
        S::DsHapticsGain if off(S::DsHaptics) => unused("menu.why.haptics_off"),
        S::DsSpeakerGain | S::DsPoliceRadio if off(S::DsSpeaker) => unused("menu.why.speaker_off"),
        S::DsTriggers | S::DsHaptics | S::DsPs5Feel | S::DsSpeaker | S::DsLightbar | S::TouchpadMap
            if !crate::modules::gameinput::playstation_pad_present() =>
        {
            told("menu.why.no_dualsense")
        }
        S::LookSensitivity | S::InvertY | S::WheelInvert | S::KeyboardDriving | S::VehicleAutoCenter | S::ControlPreset | S::MixedInput
            if off(S::KbmEnabled) =>
        {
            unused("menu.why.mnk_off")
        }
        S::HdrPeak | S::HdrPaperWhite | S::HdrBrightness | S::HdrTonemap if !hdr_out() => told("menu.why.hdr_off"),
        _ if id.game_key().is_some_and(|key| key.starts_with("hdr_")) && !hdr_out() => told("menu.why.hdr_off"),
        _ => not_with_this_mapping(id, all).and_then(unused),
    }
}

fn of_an_own_option(menu: &Menu, i: usize, all: &Settings) -> Option<Reason> {
    let key = OWN[i].key;
    let word = |key: &str| {
        let row = own(key)?;
        let Row::Own(i) = row else { return None };
        draft::chosen(menu, row).and_then(|v| words::own_words(&OWN[i]).get(usize::from(v)).copied())
    };
    let off = |id: SettingId| all.known(id) == Some(value::OFF);
    match key {
        PICTURE_MODE => picture::of_the_size(menu, Row::Own(i)),
        _ if key.starts_with("monitor_") && key != "monitor_key" && word("monitor") == Some("off") => told("menu.why.monitor_off"),
        "ray_tracing" if word("host_ray_tracing") == Some("off") => unused("running.why.needs_rt"),
        "fps_mode" if word(key) != Some("off") && crate::rrtitle::armed() => told("menu.why.raw_holds_reflections"),
        "neural_rendering_scale" | "neural_rendering_route" | "neural_rendering_place" | "neural_rendering_style" if off(SettingId::DlssNr) => unused("running.why.nr_off"),
        "frame_warp_reach" if off(SettingId::FrameWarp) => unused("menu.why.frame_warp_off"),
        "game_hdr_peak" | "game_hdr_black_level" | "game_hdr_brightness" if !hdr_out() => told("menu.why.hdr_off"),
        speakers::KEY if status::left_alone() => Some(Reason { text: t("menu.why.sound_left_alone").to_owned(), cannot: true, marked: true }),
        speakers::KEY if word(key) == Some("surround") && status::has_surround() == Some(false) => told("menu.why.no_surround"),
        speakers::KEY if word(key) == Some("surround") && status::falls_short() => told("menu.why.surround_failed"),
        speakers::KEY if word(key) == Some("game") && status::leaves_surround() => told("menu.why.surround_unused"),
        "ds_strength_left" | "ds_strength_right" if off(SettingId::DsTriggers) => unused("menu.why.triggers_off"),
        "ds_lightbar_color" if off(SettingId::DsLightbar) => unused("menu.why.lightbar_off"),
        _ if key.starts_with("native_") && key != "native_actions" && word("native_actions") == Some("off") => unused("menu.why.native_off"),
        _ if key.starts_with("native_") && off(SettingId::KbmEnabled) => unused("menu.why.mnk_off"),
        _ => None,
    }
}

/// Why `row` does nothing as it stands, or cannot on this PC; `None` where nothing is known against it.
pub(super) fn why_not(menu: &Menu, row: Row, all: &Settings, truth: Option<&Truth>) -> Option<Reason> {
    let known = match row {
        Row::Engine(id) => of_the_engine(id, all, truth).or_else(|| needs_another(id, all)).or_else(|| {
            // The engine holds a value below the chosen one: too much for the card or known to break the picture.
            menu.held.clamped.contains(id).then(|| Reason { text: t("menu.why.clamped").to_owned(), cannot: false, marked: false })
        }),
        Row::Own(i) => of_an_own_option(menu, i, all),
        Row::Notice(super::rows::Notice::Filter) | Row::Medal(_) => None,
        Row::Notice(_) | Row::Press(super::rows::Press::TestToast) if !menu.held.achievements.settings.enabled => unused("menu.why.achievements_off"),
        Row::Bind(_) if all.known(SettingId::KbmEnabled) == Some(value::OFF) => unused("menu.why.mnk_off"),
        _ => None,
    };
    known.or_else(|| held_back(menu, row))
}

/// The technology a row is the choice of.
fn runs_as(row: Row) -> Option<Which> {
    use SettingId as S;
    Some(match row {
        Row::Engine(S::Upscaler) => Which::Upscaler,
        Row::Engine(S::RayReconstruction) => Which::RayReconstruction,
        Row::Engine(S::RrRaw) => Which::RawReflections,
        Row::Engine(S::FrameGen) => Which::FrameGeneration,
        Row::Engine(S::Reflex) => Which::Reflex,
        Row::Engine(S::FrameWarp) => Which::FrameWarp,
        Row::Engine(S::DlssNr) => Which::NeuralRendering,
        Row::Engine(S::Sharpening) => Which::Sharpening,
        Row::Engine(S::Hdr) => Which::Hdr,
        Row::Own(i) if OWN[i].key == "host_ray_tracing" => Which::HostRayTracing,
        _ => return None,
    })
}

/// Whether the row as it runs asks for its technology.
fn asked_for(menu: &Menu, row: Row) -> bool {
    menu.held.running(row).and_then(|v| saved::word(row, v)).is_none_or(|word| !matches!(word, "off" | "0"))
}

/// How a row's technology stands now: what runs, what it waits for or that it does not; `None` for the other rows.
pub(super) fn running_now(menu: &Menu, row: Row) -> Option<(String, Rgb)> {
    if matches!(row, Row::Own(i) if OWN[i].key == speakers::KEY) {
        return status::words().map(|words| (words, if status::falls_short() { theme::WARN } else { theme::ACCENT }));
    }
    Some(match running::standing(runs_as(row)?) {
        State::On(words) => (words, theme::ACCENT),
        State::Held(_) if !asked_for(menu, row) => (t("menu.choice.off").to_owned(), theme::DIM),
        State::Held(why) if running::passing(&why) => (why, theme::WARN),
        State::Held(_) => (t("perf.not_running").to_owned(), theme::WARN),
        State::Off => (t("menu.choice.off").to_owned(), theme::DIM),
    })
}

/// Why a technology that was asked for does not run, as it says itself; not of a choice only prepared, or saved for
/// the next start.
fn held_back(menu: &Menu, row: Row) -> Option<Reason> {
    let which = runs_as(row).filter(|_| !draft::staged(menu, row) && !menu.held.pending(row) && asked_for(menu, row))?;
    match running::standing(which) {
        State::Held(why) if !running::passing(&why) => {
            let is = |keys: &[&'static str]| keys.iter().any(|key| t(key) == why);
            let cannot = is(&["running.why.rt_unsupported", "running.why.reflex_missing", "running.why.raw_memory", "running.why.raw_build"]);
            // A step of it that fails has its effect on the picture all the same.
            let marked = !(which == Which::RawReflections && is(&["running.why.raw_failed"]));
            Some(Reason { text: why, cannot, marked })
        }
        // The start did not ask the engine for them: Ray Reconstruction was not what came of the options then.
        State::Off if which == Which::RawReflections => unused("running.why.raw_needs_rr"),
        _ => None,
    }
}

/// How the engine says the part of it a row is about stands now; empty with nothing to say.
pub(super) fn standing(id: SettingId) -> String {
    use SettingId as S;
    match id {
        S::Upscaler | S::UpscaleQuality | S::RayReconstruction | S::RrRaw => suspect_gpu::dlss::status(),
        S::FrameGen | S::StreamlineFg | S::MfgUnlocker => suspect_gpu::dlssfg::status(),
        S::Reflex => suspect_gpu::reflex::status(),
        S::FrameWarp => suspect_gpu::framewarp::status().unwrap_or_default(),
        S::Sharpening | S::SharpenMode => suspect_gpu::sharpen::status(),
        S::DlssNr => suspect_gpu::nr::status(),
        S::NvapiCvv => suspect_gpu::nvapi::status(),
        S::HdrTonemap => suspect_gpu::tonemap::status(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use suspect_ingame_ui::{IdSet, PipelineBase};
    use suspect_settings_core::pipeline::{GpuVendor, NvidiaArch, PipelineIntent, SystemCaps};

    use super::*;

    fn machines() -> [SystemCaps; 5] {
        let rtx = SystemCaps {
            gpu_vendor: GpuVendor::Nvidia,
            nvidia_arch: NvidiaArch::Blackwell50,
            vram_mib: 16_384,
            hags_enabled: true,
            has_streamline_dll: true,
            has_dlssg_dll: true,
            has_mfg_unlocker_dll: true,
            has_xess_fg_dll: true,
            has_dlss5_fp8: true,
            has_dlss5_fp16: true,
            hdr_capable: true,
            vrr_capable: true,
            refresh_hz: Some(144),
        };
        [
            rtx,
            SystemCaps { gpu_vendor: GpuVendor::Amd, nvidia_arch: NvidiaArch::None, ..rtx },
            SystemCaps { nvidia_arch: NvidiaArch::Ampere30, has_mfg_unlocker_dll: false, has_xess_fg_dll: false, has_dlss5_fp16: false, ..rtx },
            SystemCaps { hdr_capable: false, has_streamline_dll: false, has_dlss5_fp8: false, ..rtx },
            SystemCaps { hdr_capable: false, has_dlssg_dll: false, has_dlss5_fp8: false, has_dlss5_fp16: false, hags_enabled: false, ..rtx },
        ]
    }

    #[test]
    fn every_reason_the_engine_gives_has_its_words() {
        use suspect_core::i18n::own;
        let axes = [
            (SettingId::Upscaler, 6),
            (SettingId::RayReconstruction, 2),
            (SettingId::FrameGen, 5),
            (SettingId::StreamlineFg, 7),
            (SettingId::Reflex, 4),
            (SettingId::DlssNr, 2),
            (SettingId::DlssNrBuild, 3),
            (SettingId::Hdr, 2),
        ];
        let mut said = std::collections::BTreeSet::new();
        let total: u32 = axes.iter().map(|(_, n)| n).product();
        for caps in machines() {
            let base = PipelineBase { intent: PipelineIntent::default(), caps };
            for mut i in 0..total {
                let mut all = Settings::defaults();
                for (id, n) in axes {
                    all = all.with(id, (i % n) as u16);
                    i /= n;
                }
                let truth = Truth::resolve(&all, &base, &IdSet::default());
                said.extend(truth.warnings().map(|(_, status)| status.reason().to_owned()));
                said.extend(SettingId::ALL.into_iter().filter_map(|id| row_disabled_reason(&all, id)).map(str::to_owned));
            }
        }
        assert!(said.len() > 15, "{said:?}");
        for text in said {
            assert!(own::lookup(&format!("truth.{}", own::slug(&text))).is_some(), "{text}");
        }
    }

    /// The mappings each option of the HDR grade is used with, as `shaders/hdr/join.hlsl` has them.
    #[test]
    fn an_option_of_the_hdr_grade_says_which_tone_mapping_it_needs() {
        use SettingId as S;
        let mapping = |name: &str| S::HdrTonemap.spec().options.iter().position(|text| *text == name).unwrap() as u16;
        let upgrade_off = S::HdrRenodxUpgrade.spec().options.iter().position(|text| *text == "off").unwrap() as u16;
        for (id, used) in [
            (S::HdrHueCorrection, &["RenoDRT", "RenoDX", "ACES", "DICE", "Reinhard"][..]),
            (S::HdrGradeStrength, &["RenoDRT", "RenoDX", "PsychoV", "ACES", "DICE", "Reinhard"]),
            (S::HdrWhiteClip, &["RenoDX", "PsychoV"]),
            (S::HdrGammaCorrection, &["RenoDX", "PsychoV"]),
            (S::HdrRenodxUpgrade, &["RenoDX", "PsychoV"]),
            (S::HdrHueProcessor, &["RenoDX"]),
            (S::HdrPerChannel, &["RenoDX"]),
            (S::HdrBlowoutRestoration, &["RenoDX", "PsychoV"]),
            (S::HdrSaturationCorrection, &["RenoDX", "PsychoV"]),
            (S::HdrGradeHueCorrection, &["RenoDX", "PsychoV"]),
        ] {
            for name in S::HdrTonemap.spec().options {
                let all = Settings::defaults().with(S::HdrTonemap, mapping(name));
                let why = not_with_this_mapping(id, &all);
                assert_eq!(why.is_none(), used.contains(name), "{id:?} with {name}: {why:?}");
                assert!(why.is_none_or(|key| t(key) != key), "{why:?} has no words");
            }
            let all = Settings::defaults().with(S::HdrTonemap, mapping("RenoDX")).with(S::HdrRenodxUpgrade, upgrade_off);
            let with_it = matches!(id, S::HdrBlowoutRestoration | S::HdrSaturationCorrection | S::HdrGradeHueCorrection);
            assert_eq!(not_with_this_mapping(id, &all).is_some(), with_it, "{id:?} without the upgrade");
        }
        assert_eq!(not_with_this_mapping(S::HdrContrast, &Settings::defaults()), None, "used with every one");
    }

    #[test]
    fn an_option_another_one_replaces_says_which() {
        use SettingId as S;
        let said = |id: SettingId, all: &Settings| needs_another(id, all).map(|why| (why.text, why.marked));
        let fsr = S::Upscaler.spec().options.iter().position(|text| *text == "FSR").unwrap() as u16;
        let sharp = Settings::defaults().with(S::Sharpening, 5);
        assert_eq!(said(S::SharpenMode, &sharp), None);
        assert_eq!(said(S::SharpenMode, &sharp.with(S::Upscaler, fsr)), Some((t("menu.why.fsr_sharpens").to_owned(), true)));
        assert_eq!(said(S::ViewDistance, &Settings::defaults()), None);
        assert_eq!(said(S::ViewDistance, &Settings::defaults().with(S::LodScale, 3)), Some((t("menu.why.lod_scale_first").to_owned(), true)));
        assert_eq!(said(S::DsLightbar, &Settings::defaults().with(S::DsTriggers, value::OFF)), Some((t("menu.why.triggers_off").to_owned(), false)));
        // The engine is always told what this one is, so the other switch does not reach it.
        assert_eq!(said(S::AimVignette, &Settings::defaults().with(S::Vignette, value::OFF)), None);
    }

    #[test]
    fn another_options_fault_is_told_from_this_pcs() {
        let [rtx, amd, ..] = machines();
        let resolve = |all: &Settings, caps| Truth::resolve(all, &PipelineBase { intent: PipelineIntent::default(), caps }, &IdSet::default());
        let fsr_with_rr = Settings::defaults().with(SettingId::Upscaler, 1).with(SettingId::RayReconstruction, value::ON);
        let why = of_the_engine(SettingId::RayReconstruction, &fsr_with_rr, Some(&resolve(&fsr_with_rr, rtx))).unwrap();
        assert!(!why.cannot && why.marked, "{}", why.text);
        let dlss = Settings::defaults();
        let why = of_the_engine(SettingId::Upscaler, &dlss, Some(&resolve(&dlss, amd))).unwrap();
        assert!(why.cannot && why.marked, "{}", why.text);
        assert!(of_the_engine(SettingId::Upscaler, &dlss, Some(&resolve(&dlss, rtx))).is_none());
    }
}
