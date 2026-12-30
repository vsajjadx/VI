use suspect_game::settings::{Target, When};
use suspect_ingame_ui::settings::value;
use suspect_ingame_ui::{BundleNotice, DisplayInfo, HostError, OverlayHost, SettingId, Settings, ToastKind, When as Takes};

use suspect_ingame_ui::host::LockReason;
use suspect_ingame_ui::Canon;
use suspect_settings_core::presets::{self as templates, BUILTIN_PRESETS, Preset as Template};
use suspect_settings_core::registry::{Backend, BlockKind, Kind, RAW_BLOCK_REGISTRY, REGISTRY, RawBlockDef, SettingDef};
use suspect_settings_core::toml::{self as core, UnifiedDoc};

use super::unified_config::{self, UnifiedDocument};
use super::{Opt, Pick, State, extra, state, store};

#[cfg(test)]
mod contract;

enum Link {
    Opt { key: &'static str, picks: &'static [&'static str] },
    Kept { key: &'static str, var: Option<&'static str>, values: &'static [&'static str], takes: Takes },
    Start { key: &'static str, picks: &'static [&'static str] },
    Upscaler,
    RayReconstruction,
    MotionBlur,
    KbmEnabled,
    KeyboardDriving,
    Achievements,
    Canon,
    Latency,
    Session,
    Template,
}

const REFLEX: &str = "reflex";
const REFLEX_PICKS: [&str; 3] = ["off", "on", "boost"];
const FRAME_WARP_CHOICE: u16 = 3;
const LATENCY_TOKENS: [&str; 4] = ["off", "reflex", "reflex_boost", "frame_warp"];

const UPSCALERS: [&str; 6] = ["dlss", "fsr", "xess", "off", "dlss-rr", "dittosr"];
const DLSS: &str = "dlss";
const DLSS_RR: &str = "dlss-rr";
const UPSCALER: &str = "upscaler";
const PAD_CHORD: &str = "overlay_pad_chord";
const DLSS_PRESET: &str = "dlss_preset";
const RT_ULTRA: &str = "rt_ultra";
const MOTION_BLUR: &str = "motion_blur";
const MOTION_BLUR_SCALE: &str = "motion_blur_scale";
const BLUR_STEPS: [&str; 7] = ["off", "0.25", "0.5", "0.75", "1", "1.5", "2"];
const FIRST_PERSON_FOV_PICKS: [&str; 62] = ["", "60", "61", "62", "63", "64", "65", "66", "67", "68", "69", "70", "71", "72", "73", "74", "75", "76", "77", "78", "79", "80", "81", "82", "83", "84", "85", "86", "87", "88", "89", "90", "91", "92", "93", "94", "95", "96", "97", "98", "99", "100", "101", "102", "103", "104", "105", "106", "107", "108", "109", "110", "111", "112", "113", "114", "115", "116", "117", "118", "119", "120"];
const HDR_BRIGHTNESS: &str = "hdr_brightness";
pub(super) const HDR_BRIGHTNESS_STEPS: [&str; 35] = [
    "0.50", "0.55", "0.60", "0.65", "0.70", "0.75", "0.80", "0.85", "0.90", "0.95", "1.00", "1.05", "1.10", "1.15", "1.20",
    "1.25", "1.30", "1.35", "1.40", "1.45", "1.50", "1.55", "1.60", "1.65", "1.70", "1.75", "1.80", "1.85", "1.90", "1.95",
    "2.00", "0.25", "2.50", "3.00", "4.00",
];
const SHARPEN_MODES: [&str; 3] = ["nis", "cas", "rcas"];

fn link(id: SettingId) -> Link {
    let original = standard_link(id);
    if matches!(original, Link::Canon) && super::vi_limits().is_some() && unified_config::active_path().is_none()
        && let Some(canon) = id.canon()
    {
        let key = match id {
            SettingId::SoftShadows => "shadow_soft_shadows",
            _ => canon.key,
        };
        // Only expose a native row when every choice maps to a title value.
        if let Some(def) = suspect_game::settings::SETTINGS.iter().find(|def| def.key == key)
            && canon.tokens.len() > 1 && canon.tokens.len() == id.spec().options.len()
            && canon.tokens.iter().all(|&v| matches!(v, "" | "default") || def.choices.iter().any(|c| c.text == v))
        {
            return Link::Opt { key, picks: canon.tokens };
        }
    }
    original
}

pub(super) fn vi_unavailable(id: SettingId) -> bool {
    unified_config::active_path().is_none() && matches!(link(id), Link::Canon | Link::Template)
}

fn standard_link(id: SettingId) -> Link {
    match id {
        SettingId::Upscaler => Link::Upscaler,
        SettingId::RayReconstruction => Link::RayReconstruction,
        SettingId::DlssPreset => Link::Kept {
            key: DLSS_PRESET,
            var: Some("SUSPECT_DLSS_PRESET"),
            values: &["", "j", "k", "l", "m"],
            takes: Takes::Reset,
        },
        SettingId::RrMode => Link::Opt {
            key: "rr_mode",
            picks: &["", "native", "quality", "balanced", "performance", "ultra performance"],
        },
        SettingId::UpscaleQuality => {
            Link::Opt { key: "upscaler_mode", picks: &["performance", "balanced", "quality", "ultra quality", "native", "ultra performance", "70%"] }
        }
        SettingId::FrameGen => {
            Link::Opt { key: "frame_generation", picks: &["off", "2x", "3x", "4x", "5x", "6x"] }
        }
        SettingId::FgCamera if unified_config::active_path().is_some() => Link::Canon,
        SettingId::FgCamera => Link::Kept {
            key: "fg_camera",
            var: Some("SUSPECT_FG_CAMERA"),
            values: &["projection", "synced", "real"],
            takes: Takes::Start,
        },
        // VI reads frame_generator from settings.ini on the next launch.
        // menu_style.ini's fg_backend only chooses an NVIDIA integration.
        SettingId::StreamlineFg if super::vi_limits().is_some() => Link::Opt {
            key: "frame_generator", picks: &["", "", "", "dlss", "fsr", "xess", "mvfg"],
        },
        SettingId::StreamlineFg if unified_config::active_path().is_some() => Link::Canon,
        SettingId::StreamlineFg => Link::Kept {
            key: "fg_backend",
            var: Some("SUSPECT_FG_BACKEND"),
            values: &["", "off", "streamline", "ngx", "fsr", "xess", "mvfg"],
            takes: Takes::Start,
        },
        SettingId::Reflex => Link::Latency,
        SettingId::Refresh => Link::Opt { key: "frame_rate", picks: &["unlimited", "30", "40", "60", "120", "240"] },
        SettingId::TextureDetail => {
            Link::Opt { key: "texture_detail", picks: &["full", "1 level down", "2 levels down"] }
        }
        SettingId::MotionBlur => Link::MotionBlur,
        SettingId::HdrPeak => Link::Opt {
            key: "hdr_peak_nits",
            picks: &[
                "400", "500", "600", "700", "800", "900", "1000", "1100", "1200", "1300", "1400", "1500",
                "1600", "1700", "1800", "1900", "2000", "2100", "2200", "2300", "2400", "2500", "2600", "2700",
                "2800", "2900", "3000", "3100", "3200", "3300", "3400", "3500", "3600", "3700", "3800", "3900",
                "4000", "4100", "4200", "4300", "4400", "4500", "4600", "4700", "4800", "4900", "5000", "5100",
                "5200", "5300", "5400", "5500", "5600", "5700", "5800", "5900", "6000", "6100", "6200", "6300",
                "6400", "6500", "6600", "6700", "6800", "6900", "7000", "7100", "7200", "7300", "7400", "7500",
                "7600", "7700", "7800", "7900", "8000", "8100", "8200", "8300", "8400", "8500", "8600", "8700",
                "8800", "8900", "9000", "9100", "9200", "9300", "9400", "9500", "9600", "9700", "9800", "9900",
                "10000", HDR_PEAK_DISPLAY,
            ],
        },
        SettingId::Sharpening => Link::Opt {
            key: "upscaler_sharpening",
            picks: &["off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1"],
        },
        SettingId::RtQuality => {
            Link::Kept { key: RT_ULTRA, var: Some("SUSPECT_RT_ULTRA"), values: &["", "crisp", "max", "auto", "raw", "rr"], takes: Takes::Start }
        }
        SettingId::Hdr => Link::Kept { key: "hdr", var: Some("SUSPECT_HDR"), values: &["", "1"], takes: Takes::Start },
        SettingId::Prompts => Link::Kept {
            key: "prompts",
            var: Some("SUSPECT_PROMPTS"),
            values: &["", "xbox", "playstation", "keys", "steam"],
            takes: Takes::Now,
        },
        SettingId::PerfHud => {
            Link::Kept { key: "overlay_hud", var: None, values: &["off", "compact", "expanded"], takes: Takes::Now }
        }
        SettingId::ReduceMotion => {
            Link::Kept { key: "overlay_reduce_motion", var: None, values: &["", "1"], takes: Takes::Now }
        }
        SettingId::BootHint => Link::Kept { key: "overlay_hint", var: Some("SUSPECT_OVERLAY_HINT"), values: &["0", ""], takes: Takes::Now },
        SettingId::PadChord => Link::Kept {
            key: PAD_CHORD,
            var: Some("SUSPECT_OVERLAY_PAD_CHORD"),
            values: &["0", "1"],
            takes: Takes::Now,
        },
        SettingId::FrameWarp => Link::Kept {
            key: "frame_warp",
            var: Some("SUSPECT_FRAME_WARP"),
            values: &["", "on"],
            takes: Takes::Start,
        },
        SettingId::DlssNr => Link::Kept {
            key: "dlss_nr",
            var: Some("SUSPECT_DLSS_NR"),
            values: &["", "1"],
            takes: Takes::Start,
        },
        SettingId::HdrPaperWhite => Link::Opt {
            key: "hdr_game_nits",
            picks: &["80", "100", "120", "150", "180", "200", "203", "220", "250", "300", "350", "400", "450", "500"],
        },
        SettingId::KbmEnabled => Link::KbmEnabled,
        SettingId::KeyboardDriving => Link::KeyboardDriving,
        SettingId::HeatHaze => Link::Kept { key: "heatwave", var: None, values: &["0", "1"], takes: Takes::Start },
        SettingId::DepthOfField => Link::Kept { key: "depth_of_field", var: Some("SUSPECT_DOF"), values: &["off", "on"], takes: Takes::Now },
        SettingId::Vignette => Link::Kept { key: "vignette", var: Some("SUSPECT_VIGNETTE"), values: &["0", "1"], takes: Takes::Start },
        SettingId::Resolution => Link::Opt {
            key: "resolution",
            picks: &["", "5120x2160", "3840x2160", "5120x1440", "3840x1600", "3440x1440", "2560x1600", "2560x1440", "2560x1080", "1920x1200", "1920x1080", "1664x936", "1280x720", "3840x2400", "1680x1050", "1280x800", "3840x1080"],
        },
        SettingId::Vsync => Link::Kept { key: "vsync", var: Some("SUSPECT_VSYNC"), values: &["0", "1"], takes: Takes::Now },
        SettingId::RtGiUltra => Link::Kept { key: "rt_gi_ultra", var: Some("SUSPECT_RT_GI_ULTRA"), values: &["0", "1"], takes: Takes::Start },
        SettingId::ControlPreset => Link::Kept { key: "preset", var: None, values: &["default", "vodka", "classic", "custom"], takes: Takes::Now },
        SettingId::FirstPerson => Link::Opt { key: "first_person", picks: &["off", "on"] },
        SettingId::TouchpadMap => Link::Kept { key: "ds_touchpad_map", var: Some("SUSPECT_DS_TOUCHPAD_MAP"), values: &["0", "1"], takes: Takes::Now },
        SettingId::PadFirstPerson => Link::Kept {
            key: "pad_first_person", var: Some("SUSPECT_PAD_FIRST_PERSON"), values: &["off", "square_dpad_down", "stick_clicks", "steam_grip"], takes: Takes::Now,
        },
        SettingId::WindowMode => Link::Kept {
            key: "display_mode", var: Some("SUSPECT_DISPLAY_MODE"), values: &["borderless", "fullscreen", "windowed"], takes: Takes::Now,
        },
        SettingId::HdrBrightness => Link::Kept {
            key: HDR_BRIGHTNESS, var: Some("SUSPECT_HDR_BRIGHTNESS"), values: &HDR_BRIGHTNESS_STEPS, takes: Takes::Now,
        },
        SettingId::SharpenMode => Link::Kept {
            key: "sharpen_mode", var: Some("SUSPECT_SHARPEN_MODE"), values: &SHARPEN_MODES, takes: Takes::Now,
        },
        SettingId::DsTriggers => Link::Kept { key: "ds_triggers", var: Some("SUSPECT_DS_TRIGGERS"), values: &["0", "1"], takes: Takes::Now },
        SettingId::DsHaptics => Link::Kept { key: "ds_haptics", var: Some("SUSPECT_DS_HAPTICS"), values: &["0", "1"], takes: Takes::Now },
        SettingId::DsPs5Feel => Link::Kept {
            key: "ds_ps5_feel", var: Some("SUSPECT_DS_PS5_FEEL"), values: &["auto", "on", "off"], takes: Takes::Start,
        },
        SettingId::Achievements => Link::Achievements,
        SettingId::AimVignette => Link::Kept { key: "aim_vignette", var: Some("SUSPECT_AIM_VIGNETTE"), values: &["0", "1"], takes: Takes::Start },
        SettingId::PerfOverlayStyle => Link::Kept {
            key: "perf_overlay_style", var: Some("SUSPECT_PERF_OVERLAY_STYLE"), values: &["modern", "classic"], takes: Takes::Now,
        },
        SettingId::PerfCorner => Link::Kept {
            key: "panel_corner", var: Some("SUSPECT_PANEL_CORNER"), values: &["top-right", "top-center", "top-left", "bottom-right", "bottom-left"], takes: Takes::Now,
        },
        SettingId::ShaderToast => Link::Kept {
            key: "shader_toast", var: Some("SUSPECT_SHADER_TOAST"), values: &["0", "1"], takes: Takes::Now,
        },
        SettingId::WeatherFix => Link::Kept { key: "weather_fix", var: Some("SUSPECT_WEATHER_FIX"), values: &["0", "1"], takes: Takes::Start },
        SettingId::RainFix => Link::Kept { key: "rain_fix", var: Some("SUSPECT_RAIN_FIX"), values: &["0", "1"], takes: Takes::Now },
        SettingId::FirstPersonFov => Link::Opt { key: "first_person_fov", picks: &FIRST_PERSON_FOV_PICKS },
        SettingId::LookSensitivity => {
            Link::Start { key: "sensitivity", picks: &["0.25", "0.5", "0.75", "1", "1.25", "1.5", "2", "3"] }
        }
        SettingId::InvertY => Link::Start { key: "invert_y", picks: &["0", "1"] },
        SettingId::WheelInvert => Link::Start { key: "wheel_invert", picks: &["0", "1"] },
        SettingId::VehicleAutoCenter => Link::Start { key: "vehicle_auto_center", picks: &["1", "auto", "0"] },
        SettingId::MixedInput => Link::Start { key: "mixed_input", picks: &["off", "on"] },
        SettingId::TextureBias => Link::Opt { key: "texture_bias", picks: &["auto", "0", "0.25", "0.5", "0.75", "1", "1.25", "1.5", "2", "nyquist", "crisp"] },
        SettingId::CardBudget if unified_config::active_path().is_some() => Link::Canon,
        SettingId::CardBudget => Link::Start { key: "card_budget", picks: &["", "4096", "6144", "8192", "10240", "12288"] },
        SettingId::ScalingMode => Link::Opt { key: "scaling_mode", picks: &["", "1/1", "1/2", "2/3", "3/4", "4/5", "5/6", "7/8", "9/10", "11/12", "14/15", "29/30"] },
        SettingId::Taa => Link::Opt { key: "taa", picks: &["", "0", "1", "2"] },
        SettingId::Gamma => Link::Opt { key: "gamma", picks: &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30"] },
        SettingId::StreamBudget if unified_config::active_path().is_some() => Link::Canon,
        SettingId::StreamBudget => Link::Start { key: "stream_budget", picks: &["", "2000", "3000", "4000", "5000", "6000"] },
        SettingId::MotionBlurLimit => Link::Opt { key: "motion_blur_limit", picks: &["4", "8", "12", "16", "24", "32"] },
        SettingId::SyncInterval => Link::Opt { key: "sync_interval", picks: &["", "1", "2", "3", "4"] },
        SettingId::HdrTonemap => Link::Opt { key: "hdr_tonemap", picks: &["game", "off", "renodrt", "renodx", "psychov", "aces", "dice", "reinhard"] },
        SettingId::MfgUnlocker => Link::Start { key: "mfg_unlocker", picks: &["auto", "0"] },
        SettingId::ViewDistance
        | SettingId::SoftShadows
        | SettingId::LodScale
        | SettingId::Aniso16
        | SettingId::HairTileShadows
        | SettingId::TreeTessellation
        | SettingId::RrRtBlend
        | SettingId::DirectionalShadowQuality
        | SettingId::LocalShadowQuality
        | SettingId::VolumetricsQuality
        | SettingId::ReflectionQuality
        | SettingId::WaterQuality
        | SettingId::FramePacing
        | SettingId::NoTearing
        | SettingId::BackgroundFps
        | SettingId::HdrAuto
        | SettingId::DsHapticsGain
        | SettingId::DsTriggerStrength
        | SettingId::DsTriggerRumble
        | SettingId::DsSpeaker
        | SettingId::DsSpeakerGain
        | SettingId::DsPoliceRadio
        | SettingId::DsLightbar
        | SettingId::HudSpecs
        | SettingId::DlssNrIntensity
        | SettingId::DlssNrStructure
        | SettingId::DlssNrTone
        | SettingId::DlssNrSkin
        | SettingId::DlssNrBuild
        | SettingId::FrameWarpWithFg
        | SettingId::WaterDisturberOrder => Link::Canon,
        SettingId::GraphicsPreset => Link::Template,
        SettingId::RawTweaks => Link::Session,
        SettingId::RawAmbientLightingQuality
        | SettingId::RawDesiredFps
        | SettingId::RawGlobalIlluminationQuality
        | SettingId::RawGraphicsQualityPreset
        | SettingId::RawLightingQuality
        | SettingId::RawMirrorQuality
        | SettingId::RawParticleQuality
        | SettingId::RawSubsurfaceScatterQuality
        | SettingId::RawTessellation
        | SettingId::RawTextureQuality
        | SettingId::RawAsyncComputeEnabled
        | SettingId::RawAlphaTransmission
        | SettingId::RawBvhQuality
        | SettingId::RawDamageModelsEnabled
        | SettingId::RawDecalQuality
        | SettingId::RawDecorationResolutionShift
        | SettingId::RawDeepsurfaceQuality
        | SettingId::RawDirectionalScreenSpaceShadowQuality
        | SettingId::RawFurDisplayQuality
        | SettingId::RawGrassLod
        | SettingId::RawHairGpuMemoryBudget
        | SettingId::RawHairSimulationQuality
        | SettingId::RawTexLodScaleGlobal
        | SettingId::RawTexLodScaleMatHigh
        | SettingId::RawTexLodScaleMatMed
        | SettingId::RawTexLodScaleMatLow
        | SettingId::RawTexLodScaleBuildings
        | SettingId::RawTexLodScaleObjects
        | SettingId::RawTexLodScaleHd
        | SettingId::RawTexLodScaleOrphanHd
        | SettingId::RawTexLodScaleLod
        | SettingId::RawTexLodScaleSlod1
        | SettingId::RawTexLodScaleSlod2
        | SettingId::RawTexLodScaleSlod3
        | SettingId::RawTexLodScaleSlod4
        | SettingId::RawSmallCullThreshold
        | SettingId::RawMaxTexUpgradesPerFrame
        | SettingId::RawTextureStreamingQuality
        | SettingId::RawLensFlaresScreenResDivExponent
        | SettingId::RawParticleLightingQuality
        | SettingId::RawPedMaxTextureQuality
        | SettingId::RawPedPropMaxTextureQuality
        | SettingId::RawPomQuality
        | SettingId::RawRtDirectionalShadows
        | SettingId::RawRtLocalShadows
        | SettingId::RawRtLodLightShadows
        | SettingId::RawRtDynamicShadows
        | SettingId::RawShadowAlphaShadowQuality
        | SettingId::RawShadowAlphaTintedShadows
        | SettingId::RawShadowGrassShadows
        | SettingId::RawShadowLongShadows
        | SettingId::RawShadowParticleShadows
        | SettingId::RawSharpenIntensity
        | SettingId::RawSsroSampleCount
        | SettingId::RawTransferQueuesEnabled
        | SettingId::RawTreeQuality
        | SettingId::RawImposterQuality
        | SettingId::RawVehicleLodBias
        | SettingId::RawVehicleMaxTextureQuality
        | SettingId::RawVehicleHdCount
        | SettingId::RawVolumetricsLightingQuality
        | SettingId::RawVolumetricsRaymarchQuality
        | SettingId::RawVolumetricsRaymarchResolutionUnclamped
        | SettingId::RawWaterLightingQuality
        | SettingId::RawWaterReflectionResX
        | SettingId::RawWaterReflectionResY
        | SettingId::RawWaterReflectionSsr
        | SettingId::RawWaterSimulationQuality
        | SettingId::RawWaterSurfaceWaveSimQuality
        | SettingId::RawWaterTessellationQuality
        | SettingId::RawWeaponMaxTextureQuality
        | SettingId::RawWorldHeightShadowQuality
        | SettingId::RawMapMsaa
        | SettingId::RawVrsEnabled
        | SettingId::RawTimecycleQuality
        | SettingId::RawManualMipBias
        | SettingId::RrRaw => Link::Canon,
        SettingId::RrPreset
        | SettingId::Exposure
        | SettingId::HudPlacement
        | SettingId::HudScale
        | SettingId::VramLimit
        | SettingId::NvapiCvv
        | SettingId::Language
        | SettingId::HdrExposure
        | SettingId::HdrHighlights
        | SettingId::HdrShadows
        | SettingId::HdrContrast
        | SettingId::HdrSaturation
        | SettingId::HdrHighlightSaturation
        | SettingId::HdrBlowout
        | SettingId::HdrBlackFloor
        | SettingId::HdrVignette
        | SettingId::HdrDither
        | SettingId::HdrHueCorrection
        | SettingId::HdrGradeStrength
        | SettingId::HdrWhiteClip
        | SettingId::HdrGammaCorrection
        | SettingId::HdrHueProcessor
        | SettingId::HdrPerChannel
        | SettingId::HdrBlowoutRestoration
        | SettingId::HdrSaturationCorrection
        | SettingId::HdrGradeHueCorrection
        | SettingId::HdrRenodxUpgrade => Link::Opt {
            key: id.game_key().expect("game setting key"),
            picks: id.spec().options,
        },
        SettingId::MotionBlurScale => Link::Opt {
            key: MOTION_BLUR_SCALE,
            picks: &["0.25", "0.5", "0.75", "1", "1.5", "2"],
        },
    }
}

fn takes(when: When) -> Takes {
    match when {
        When::Now => Takes::Now,
        When::Reset => Takes::Reset,
        When::Start(_) => Takes::Start,
    }
}

pub(super) fn opt(s: &State, key: &str) -> Result<usize, HostError> {
    s.opts.iter().position(|o| o.def.key == key).ok_or(HostError::Unavailable)
}

fn pick_of(s: &State, o: usize, text: Option<&str>) -> Result<Pick, HostError> {
    match text {
        None => Ok(None),
        Some(t) => s.opts[o].def.choices.iter().position(|c| c.text == t).map(Some).ok_or(HostError::Unavailable),
    }
}

pub(super) fn chosen(o: &Opt) -> Option<&str> {
    match &o.env {
        Some((text, number)) => o.def.choices.iter().find(|c| c.value == *number).map_or(Some(text.trim()), |c| Some(c.text)),
        None => o.wanted.map(|i| o.def.choices[i].text),
    }
}

pub(super) fn effective(o: &Opt) -> Option<&str> {
    if o.def.key == "frame_rate"
        && chosen(o).is_none()
        && let Some(cap) = o.launch_value
    {
        return o.def.choices.iter().find(|c| c.text != "unlimited" && c.value == cap).map(|c| c.text);
    }
    chosen(o)
        .or_else(|| o.title.and_then(|v| o.def.choices.iter().find(|c| c.value == v)).map(|c| c.text))
        .or_else(|| match o.def.target {
            Target::HudPlacement if suspect_gpu::hud_layout::edges_by_default() => Some("screen edges"),
            target => target.layer_default(),
        })
}

pub(super) fn set_pick(s: &mut State, o: usize, text: Option<&str>) -> Result<Takes, HostError> {
    if store::opt_lock(s, o).is_some() {
        return Err(HostError::Rejected);
    }
    let pick = pick_of(s, o, text)?;
    if s.opts[o].env.is_none() && s.opts[o].wanted == pick {
        return Ok(takes(s.opts[o].when(s.live)));
    }
    Ok(takes(store::apply_pick(s, o, pick)))
}

/// Whether nobody chose a value for `id`: what it shows is the title's own or the engine's.
pub(super) fn unchosen(id: SettingId) -> bool {
    let Link::Opt { key, .. } = link(id) else { return false };
    state().as_ref().is_some_and(|s| opt(s, key).is_ok_and(|o| chosen(&s.opts[o]).is_none() && s.opts[o].launch_value.is_none()))
}

/// The settings file has `number` for `id`, which none of its choices is (a frame limit of 144): in force now where the
/// option takes one while the game runs.
pub(super) fn put_number(id: SettingId, number: f64) {
    let Link::Opt { key: key @ ("frame_rate" | "hdr_peak_nits" | "hdr_game_nits"), .. } = link(id) else { return };
    if let Some(s) = state().as_mut()
        && let Ok(o) = opt(s, key)
    {
        store::apply_continuous(s, o, number);
    }
    super::audit::changed();
}

fn upscaler_text(_s: &State, v: u16) -> Result<&'static str, HostError> {
    match UPSCALERS.get(usize::from(v)) {
        Some(t) => Ok(*t),
        None => Err(HostError::Rejected),
    }
}

pub(super) fn rr_text(s: &State, v: u16) -> Result<Option<&'static str>, HostError> {
    let o = opt(s, UPSCALER)?;
    let now = chosen(&s.opts[o]);
    let dlss = matches!(now, Some(DLSS | DLSS_RR));
    match (v, now) {
        (value::OFF, Some(DLSS_RR)) => Ok(Some(DLSS)),
        (value::OFF, _) => Ok(None),
        (value::ON, None) => Ok(Some(DLSS_RR)),
        (value::ON, _) if dlss => Ok(Some(DLSS_RR)),
        _ => Err(HostError::Rejected),
    }
}

fn blur_choice(v: usize) -> Option<(&'static str, Option<&'static str>)> {
    BLUR_STEPS.get(v).map(|&step| if step == "off" { ("off", None) } else { ("on", Some(step)) })
}

fn apply_blur(s: &mut State, v: u16) -> Result<Takes, HostError> {
    let (enabled, scale) = blur_choice(usize::from(v)).ok_or(HostError::Rejected)?;
    let blur = opt(s, MOTION_BLUR)?;
    let strength = opt(s, MOTION_BLUR_SCALE)?;
    if fixed(s, SettingId::MotionBlur) {
        return Err(HostError::Rejected);
    }

    // Resolve both picks before changing either. Off retains the saved strength.
    let enabled = pick_of(s, blur, Some(enabled))?;
    if let Some(scale) = scale {
        let scale = pick_of(s, strength, Some(scale))?;
        if s.opts[strength].env.is_some() || s.opts[strength].wanted != scale {
            s.store.ephemeral_opts.remove(MOTION_BLUR_SCALE);
            store::apply_pick(s, strength, scale);
        }
    }
    if s.opts[blur].env.is_some() || s.opts[blur].wanted != enabled {
        store::apply_pick(s, blur, enabled);
    }
    Ok(takes(s.opts[blur].when(s.live)))
}

fn shown_blur(s: &State) -> Option<u16> {
    let blur = &s.opts[opt(s, MOTION_BLUR).ok()?];
    let enabled = chosen(blur).map_or_else(
        || blur.title.is_none_or(|v| v != 0.0),
        |text| text.eq_ignore_ascii_case("on"),
    );
    if !enabled {
        return Some(value::OFF);
    }
    let strength = &s.opts[opt(s, MOTION_BLUR_SCALE).ok()?];
    let scale = match chosen(strength) {
        Some(text) => text.parse::<f64>().ok()?,
        None => strength.title.unwrap_or(1.0),
    };
    BLUR_STEPS[1..].iter()
        .position(|text| text.parse::<f64>().is_ok_and(|step| (step - scale).abs() < 0.001))
        .map(|i| i as u16 + 1)
}

fn start_row(key: &str) -> Result<(usize, &'static extra::Start), HostError> {
    let i = extra::start(key).ok_or(HostError::Unavailable)?;
    Ok((i, &extra::STARTS[i]))
}

fn apply_start(
    s: &mut State,
    id: SettingId,
    key: &str,
    picks: &[&str],
    v: u16,
) -> Result<Takes, HostError> {
    let (i, row) = start_row(key)?;
    let pick = *picks.get(usize::from(v)).ok_or(HostError::Rejected)?;
    let to = row.values.iter().position(|(value, _)| *value == pick).ok_or(HostError::Rejected)?;
    if extra::fixed(i) {
        return Err(HostError::Rejected);
    }
    extra::set(s, i, to).map_err(|_| HostError::Io)?;
    Ok(id.spec().when)
}

fn shown_start(s: &State, key: &str, picks: &[&str]) -> Option<u16> {
    let (i, row) = start_row(key).ok()?;
    let value = row.values[extra::current(s, i)].0;
    picks
        .iter()
        .position(|p| *p == value)
        .and_then(|i| u16::try_from(i).ok())
}

#[derive(Clone, Copy)]
enum Field {
    Setting(&'static SettingDef),
    Raw(&'static RawBlockDef),
}

fn canon_of(id: SettingId) -> Result<(&'static Canon, Field), HostError> {
    let canon = id.canon().ok_or(HostError::Unavailable)?;
    let field = if canon.section == "raw_block" {
        RAW_BLOCK_REGISTRY.iter().find(|raw| raw.key == canon.key).map(Field::Raw)
    } else {
        REGISTRY.iter().find(|d| d.section == canon.section && d.key == canon.key).map(Field::Setting)
    };
    Ok((canon, field.ok_or(HostError::Unavailable)?))
}

fn typed(field: Field, token: &str) -> Option<core::UnifiedValue> {
    match field {
        Field::Setting(def) => typed_setting(def, token),
        Field::Raw(raw) if !raw.accepts(token) => None,
        Field::Raw(raw) if raw.kind == BlockKind::Bool => core::parse_tolerant_bool(token).map(core::UnifiedValue::Bool),
        Field::Raw(_) => Some(core::UnifiedValue::from(token)),
    }
}

fn typed_setting(def: &SettingDef, token: &str) -> Option<core::UnifiedValue> {
    if !def.accepts(token) {
        return None;
    }
    match def.kind {
        Kind::Bool => core::parse_tolerant_bool(token).map(core::UnifiedValue::Bool),
        Kind::IntRange { .. } => token.parse().ok().map(core::UnifiedValue::Int),
        Kind::FloatStep { .. } => token.parse().ok().map(core::UnifiedValue::Float),
        Kind::Enum(_) | Kind::Text => Some(core::UnifiedValue::from(token)),
    }
}

pub(super) fn token_index(canon: &Canon, value: &core::UnifiedValue) -> Option<usize> {
    let number = match value {
        core::UnifiedValue::Bool(on) => return canon.tokens.iter().position(|t| *t == if *on { "on" } else { "off" }),
        core::UnifiedValue::Str(text) => {
            if let Some(i) = canon.tokens.iter().position(|t| t.eq_ignore_ascii_case(text.trim())) {
                return Some(i);
            }
            text.trim().parse::<f64>().ok()?
        }
        core::UnifiedValue::Int(n) => *n as f64,
        core::UnifiedValue::Float(f) => *f,
        _ => return None,
    };
    canon.tokens.iter().position(|t| t.parse::<f64>().is_ok_and(|stop| (stop - number).abs() < 1e-6))
}

fn reread_canon(s: &mut State) {
    s.store.canon_doc = std::cell::OnceCell::new();
    s.store.canon_edits.clear();
}

fn canon_doc(s: &State) -> &UnifiedDoc {
    s.store.canon_doc.get_or_init(|| {
        unified_config::active_path().and_then(|path| unified_config::canonical_snapshot(&path).ok()).unwrap_or_default()
    })
}

fn shown_canon(s: &State, id: SettingId) -> Option<u16> {
    if let Some(&v) = s.store.canon_edits.get(&id.index()) {
        return Some(v);
    }
    let (canon, _) = canon_of(id).ok()?;
    match canon_doc(s).get(canon.section, canon.key) {
        Some(value) => token_index(canon, value).and_then(|i| u16::try_from(i).ok()),
        None => Some(id.spec().default),
    }
}

/// Where `id` is in `suspect.toml` and what choosing `v` keeps there; no value for the title's own.
pub(super) fn canon_entry(id: SettingId, v: u16) -> Result<(&'static Canon, Option<core::UnifiedValue>), HostError> {
    let (canon, field) = canon_of(id)?;
    let token = *canon.tokens.get(usize::from(v)).ok_or(HostError::Rejected)?;
    let value = match token {
        "" => None,
        token => Some(typed(field, token).ok_or(HostError::Rejected)?),
    };
    Ok((canon, value))
}

/// Which of DLSS 5's strengths `id` is, as [`suspect_gpu::nr::ask`] counts them.
fn nr_field(id: SettingId) -> Option<u8> {
    match id {
        SettingId::DlssNrIntensity => Some(0),
        SettingId::DlssNrStructure => Some(1),
        SettingId::DlssNrTone => Some(2),
        SettingId::DlssNrSkin => Some(3),
        _ => None,
    }
}

/// Whether a strength of DLSS 5 is the model's as it changes; `SUSPECT_DLSS_NR_LIVE=0` leaves it for the next start, as
/// it was up to 2.1.0.
fn nr_live() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("SUSPECT_DLSS_NR_LIVE").is_ok_and(|v| core::parse_tolerant_bool(&v) == Some(false)))
}

fn percent(id: SettingId, v: u16) -> Option<f64> {
    id.canon()?.tokens.get(usize::from(v))?.parse().ok()
}

/// Gives the model a strength in percent; `false` where that is for the next start, or `id` is none of them.
pub(super) fn tell_nr(id: SettingId, percent: Option<f64>) -> bool {
    let (Some(field), Some(percent), true) = (nr_field(id), percent, nr_live()) else { return false };
    suspect_gpu::nr::ask(field, Some(percent / 100.0));
    true
}

fn canon_edit(id: SettingId, v: u16) -> Result<PendingUnifiedEdit, HostError> {
    let (canon, value) = canon_entry(id, v)?;
    Ok(PendingUnifiedEdit::Canonical { section: canon.section, key: canon.key, value })
}

const SAVED_TEMPLATE_SLOTS: usize = suspect_ingame_ui::host::SAVED_PRESET_SLOTS;

fn templates(s: &State) -> &[Template] {
    s.store.templates.get_or_init(|| {
        let saved = unified_config::active_path().map(|path| saved_templates(&presets_dir(&path))).unwrap_or_default();
        BUILTIN_PRESETS.iter().cloned().chain(saved).collect()
    })
}

fn presets_dir(unified: &std::path::Path) -> std::path::PathBuf {
    unified.parent().unwrap_or(std::path::Path::new(".")).join("presets")
}

fn saved_templates(dir: &std::path::Path) -> Vec<Template> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<std::path::PathBuf> =
        entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).filter(|path| path.extension().is_some_and(|ext| ext == "toml")).collect();
    files.sort();
    files
        .iter()
        .filter_map(|path| templates::import_preset(&std::fs::read_to_string(path).ok()?).ok())
        .map(|imported| imported.preset)
        .take(SAVED_TEMPLATE_SLOTS)
        .collect()
}

fn template_choice(all: &[Template], name: &str) -> u16 {
    all.iter()
        .position(|template| template.name == name)
        .and_then(|i| u16::try_from(i + 1).ok())
        .unwrap_or(0)
}

fn detect_template(all: &[Template], doc: &UnifiedDoc) -> u16 {
    template_choice(all, templates::detect_active_preset(doc, all))
}

fn shown_template(s: &State) -> u16 {
    s.store.template.unwrap_or_else(|| detect_template(templates(s), canon_doc(s)))
}

/// The memory of the card the game runs on, 0 when nothing says it: what Best picture goes by.
pub(super) fn card_memory_mb() -> u64 {
    suspect_gpu::adapter_info().map_or(0, |(_, bytes)| bytes >> 20)
}

fn template_edit(s: &State, v: u16) -> Result<PendingUnifiedEdit, HostError> {
    let all = templates(s);
    let template = match usize::from(v).checked_sub(1) {
        None => None,
        Some(i) => Some(all.get(i).ok_or(HostError::Rejected)?.for_card(templates::memory_asked(canon_doc(s), card_memory_mb())).clone()),
    };
    let builtin = template.as_ref().filter(|t| BUILTIN_PRESETS.iter().any(|b| b.name == t.name));
    let profile = builtin.map_or_else(|| "custom".to_owned(), |t| t.name.clone());
    Ok(PendingUnifiedEdit::Template { template, profile })
}

/// The saved templates' names for the sheet's Graphics Preset slots after those built in.
pub(super) fn saved_template_names(s: &State) -> Vec<String> {
    templates(s).iter().skip(BUILTIN_PRESETS.len()).map(|t| t.name.clone()).collect()
}

pub(super) fn frame_warp_on(s: &State) -> bool {
    shown(s, SettingId::FrameWarp) == Some(value::ON)
}

fn apply_latency(s: &mut State, v: u16) -> Result<Takes, HostError> {
    let reflex = match v {
        FRAME_WARP_CHOICE => "on",
        _ => *REFLEX_PICKS.get(usize::from(v)).ok_or(HostError::Rejected)?,
    };
    let warp = v == FRAME_WARP_CHOICE;
    let warp_changes = warp != frame_warp_on(s);
    if warp_changes && fixed(s, SettingId::FrameWarp) {
        return Err(HostError::Rejected);
    }
    let o = opt(s, REFLEX)?;
    let takes = set_pick(s, o, Some(reflex))?;
    if !warp_changes {
        return Ok(takes);
    }
    apply(s, SettingId::FrameWarp, u16::from(warp))?;
    Ok(Takes::Start)
}

fn shown_opt(s: &State, id: SettingId, key: &str, picks: &[&str]) -> Option<u16> {
    let o = &s.opts[opt(s, key).ok()?];
    // The title's own field of these says nothing of what runs: the engine makes the output and the presents.
    if matches!(id, SettingId::Resolution | SettingId::SyncInterval) && chosen(o).is_none() {
        return Some(id.spec().default);
    }
    let text = effective(o).unwrap_or("");
    let unset = chosen(o).is_none() && o.launch_value.is_none() && o.title.is_none();
    picks
        .iter()
        .position(|p| p.eq_ignore_ascii_case(text))
        .or_else(|| picks.iter().position(|p| p.is_empty() || *p == "default").filter(|_| unset))
        .and_then(|i| u16::try_from(i).ok())
}

fn profile_index(profile: crate::modules::gameinput::mouse::Profile) -> u16 {
    use crate::modules::gameinput::mouse::Profile;
    match profile {
        Profile::Modern => 0,
        Profile::Vodka => 1,
        Profile::Classic => 2,
        Profile::Custom => 3,
    }
}

pub(super) fn apply(s: &mut State, id: SettingId, v: u16) -> Result<Takes, HostError> {
    if fixed(s, id) {
        return Err(HostError::Rejected);
    }
    match link(id) {
        Link::Opt { key, picks } => {
            let o = opt(s, key)?;
            let text = *picks.get(usize::from(v)).ok_or(HostError::Rejected)?;
            set_pick(s, o, Some(text).filter(|t| !t.is_empty() && *t != "default"))
        }
        Link::MotionBlur => apply_blur(s, v),
        Link::Start { key, picks } => apply_start(s, id, key, picks, v),
        Link::Upscaler => {
            let o = opt(s, UPSCALER)?;
            let text = upscaler_text(s, v)?;
            set_pick(s, o, Some(text))
        }
        Link::RayReconstruction => {
            let o = opt(s, UPSCALER)?;
            match rr_text(s, v)? {
                Some(text) => set_pick(s, o, Some(text)),
                None => Ok(takes(s.opts[o].when(s.live))),
            }
        }
        Link::Kept { key, values, takes, .. } => {
            let kept = values.get(usize::from(v)).ok_or(HostError::Rejected)?;
            match id {
                SettingId::WindowMode => {
                    if !suspect_gpu::set_borderless(matches!(v, 0 | 1)) {
                        s.store.edited.insert(key);
                        return Ok(Takes::Start);
                    }
                }
                SettingId::PerfHud => {
                    suspect_gpu::overlay::ingame::set_hud_mode(v as u8);
                    suspect_gpu::overlay::perf::set_size(suspect_gpu::overlay::perf::Size::of(u32::from(v)));
                }
                SettingId::PerfOverlayStyle => {
                    let style = suspect_gpu::overlay::perf::Style::from_choice(v as u8);
                    suspect_gpu::overlay::perf::set_style(style);
                }
                SettingId::PerfCorner => {
                    let _ = suspect_gpu::overlay::panels::set("panel_corner", kept);
                }
                SettingId::ShaderToast => {
                    suspect_gpu::overlay::perf::set_shader_toast(v == value::ON);
                }
                SettingId::Vsync => suspect_gpu::set_vsync(v == value::ON),
                SettingId::DlssPreset => suspect_gpu::dlss::set_sr_preset(kept),
                SettingId::ControlPreset => {
                    use crate::modules::gameinput::mouse::{Profile, set_profile};
                    set_profile(Profile::parse(kept).ok_or(HostError::Rejected)?).map_err(|_| HostError::Io)?;
                }
                SettingId::Prompts => suspect_game::prompts::hook::set_mode(v as u8),
                SettingId::DsTriggers => crate::modules::gameinput::set_adaptive_triggers(v == value::ON),
                SettingId::DsHaptics => crate::modules::gameinput::set_haptics(v == value::ON),
                SettingId::DepthOfField => super::set_dof_enabled(v == value::ON),
                SettingId::RainFix => super::set_rain_fix_enabled(v == value::ON),
                SettingId::TouchpadMap => crate::modules::gameinput::set_touchpad_map(v == value::ON),
                SettingId::PadFirstPerson => crate::modules::gameinput::set_pad_first_person(v as u8),
                SettingId::Vignette if vignette_live() => suspect_gpu::tonemap::set_vignette_off(v == value::OFF),
                SettingId::HdrBrightness => {
                    suspect_gpu::tonemap::set_brightness(kept.parse().map_err(|_| HostError::Rejected)?);
                }
                SettingId::SharpenMode => {
                    suspect_gpu::sharpen::set_mode(sharpen_mode(v).ok_or(HostError::Rejected)?)
                }
                _ => {}
            }
            s.store.edited.insert(key);
            Ok(kept_timing(id, takes))
        }
        Link::KbmEnabled => match v {
            value::OFF | value::ON => {
                use crate::modules::gameinput::mouse;
                if mouse::controls_mode() == mouse::ControlsMode::Pad {
                    Err(HostError::Rejected)
                } else {
                    mouse::set_live_enabled(v == value::ON)
                        .map(|_| Takes::Now)
                        .map_err(|_| HostError::Io)
                }
            }
            _ => Err(HostError::Rejected),
        },
        Link::KeyboardDriving => match v {
            value::OFF | value::ON => {
                crate::modules::gameinput::mouse::set_keyboard_driving(v == value::ON)
                    .map(|_| Takes::Now)
                    .map_err(|_| HostError::Io)
            }
            _ => Err(HostError::Rejected),
        },
        Link::Achievements => match v {
            value::OFF | value::ON => {
                if lock_reason(s, id).is_some() {
                    return Err(HostError::Rejected);
                }
                let mut cfg = crate::achievements::config();
                cfg.enabled = v == value::ON;
                crate::achievements::set_config(cfg);
                Ok(Takes::Now)
            }
            _ => Err(HostError::Rejected),
        },
        Link::Latency => apply_latency(s, v),
        Link::Canon => {
            canon_edit(id, v)?;
            if unified_config::active_path().is_none() {
                return Err(HostError::Unavailable);
            }
            if id == SettingId::RrRaw && v == value::ON {
                let crisp_needed = shown(s, SettingId::RtQuality) == Some(value::RT_STOCK);
                if crisp_needed && fixed(s, SettingId::RtQuality) {
                    return Err(HostError::Rejected);
                }
                let upscaler = opt(s, UPSCALER)?;
                if chosen(&s.opts[upscaler]) != Some(DLSS_RR) {
                    set_pick(s, upscaler, Some(DLSS_RR))?;
                }
                if crisp_needed {
                    s.store.edited.insert(RT_ULTRA);
                    store::set_cached_value(s, RT_ULTRA, Some("crisp"));
                }
            }
            s.store.canon_edits.insert(id.index(), v);
            Ok(if tell_nr(id, percent(id, v)) { Takes::Now } else { Takes::Start })
        }
        Link::Session => {
            s.store.raw_tweaks = v == value::ON;
            Ok(Takes::Now)
        }
        Link::Template => {
            template_edit(s, v)?;
            if unified_config::active_path().is_none() {
                return Err(HostError::Unavailable);
            }
            s.store.template = Some(v);
            Ok(Takes::Start)
        }
    }
}

fn persist(s: &mut State, id: SettingId, v: u16) -> Result<(), HostError> {
    let o = match link(id) {
        Link::Kept { key, values, .. } => {
            let kept = values.get(usize::from(v)).ok_or(HostError::Rejected)?;
            return store::write_value(s, key, (!kept.is_empty()).then_some(*kept)).map_err(|_| HostError::Io);
        }
        Link::KbmEnabled | Link::KeyboardDriving | Link::Start { .. } => return Ok(()),
        Link::Canon | Link::Template => return Err(HostError::Unavailable),
        Link::Session => return Ok(()),
        Link::Latency => {
            store::persist_pick(s, opt(s, REFLEX)?).map_err(|_| HostError::Io)?;
            return persist(s, SettingId::FrameWarp, u16::from(v == FRAME_WARP_CHOICE));
        }
        Link::Achievements => {
            let mut cfg = crate::achievements::config();
            cfg.enabled = v == value::ON;
            return crate::achievements::update_config(cfg).map_err(|_| HostError::Io);
        }
        Link::MotionBlur => {
            let (_, scale) = blur_choice(usize::from(v)).ok_or(HostError::Rejected)?;
            let blur = opt(s, MOTION_BLUR)?;
            let result = if scale.is_some() && !s.store.ephemeral_opts.contains(MOTION_BLUR_SCALE) {
                store::persist_picks(s, &[blur, opt(s, MOTION_BLUR_SCALE)?])
            } else {
                store::persist_pick(s, blur)
            };
            return result.map_err(|_| HostError::Io);
        }
        Link::Opt { key, .. } => opt(s, key)?,
        Link::Upscaler | Link::RayReconstruction => opt(s, UPSCALER)?,
    };
    store::persist_pick(s, o).map_err(|_| HostError::Io)
}

const HDR_PEAK_DISPLAY: &str = "display";

/// Baseline for settings whose files describe the next launch. Sample the same switches
/// their consumers read, before a native edit can change the saved value.
pub(super) struct StartupSwitches {
    hdr: bool,
    frame_warp: bool,
    neural_rendering: bool,
    gi_ultra: bool,
}

impl StartupSwitches {
    pub(super) fn read() -> Self {
        Self {
            hdr: suspect_gpu::hdr::hdr_enabled(),
            frame_warp: suspect_gpu::framewarp::wanted(),
            neural_rendering: suspect_gpu::nr::wanted(),
            gi_ultra: super::gi_ultra_allowed(std::env::var("SUSPECT_RT_GI_ULTRA").ok().as_deref()),
        }
    }

    fn choice(&self, id: SettingId) -> Option<u16> {
        Some(u16::from(match id {
            SettingId::Hdr => self.hdr,
            SettingId::FrameWarp => self.frame_warp,
            SettingId::DlssNr => self.neural_rendering,
            SettingId::RtGiUltra => self.gi_ultra,
            _ => return None,
        }))
    }
}

pub(super) fn shown(s: &State, id: SettingId) -> Option<u16> {
    let index = |i: usize| u16::try_from(i).ok();
    match link(id) {
        Link::Opt { key, picks } => shown_opt(s, id, key, picks),
        Link::Latency if frame_warp_on(s) => Some(FRAME_WARP_CHOICE),
        Link::Latency => shown_opt(s, id, REFLEX, &REFLEX_PICKS),
        Link::Upscaler => {
            let o = opt(s, UPSCALER).ok()?;
            // Show the user's selection in the editor. The performance panel separately
            // reports what the current device can actually run.
            match chosen(&s.opts[o]) {
                Some(selection) => upscaler_row(selection),
                None => upscaler_index(suspect_gpu::dlss::effective_upscaler()),
            }
        }
        Link::RayReconstruction => {
            let text = chosen(&s.opts[opt(s, UPSCALER).ok()?]);
            Some(u16::from(
                text.is_some_and(|t| t.eq_ignore_ascii_case(DLSS_RR)),
            ))
        }
        Link::MotionBlur => shown_blur(s),
        Link::Start { key, picks } => shown_start(s, key, picks),
        Link::KbmEnabled => Some(u16::from(crate::modules::gameinput::mouse::live_enabled())),
        Link::KeyboardDriving => Some(u16::from(
            crate::modules::gameinput::mouse::keyboard_driving_wanted(),
        )),
        Link::Achievements => Some(u16::from(crate::achievements::config().enabled)),
        Link::Canon => shown_canon(s, id),
        Link::Session => Some(u16::from(s.store.raw_tweaks)),
        Link::Template => Some(shown_template(s)),
        Link::Kept { key, var, values, .. } => {
            if !s.store.edited.contains(key) && let Some(v) = s.store.startup_switches.as_ref().and_then(|boot| boot.choice(id)) {
                return Some(v);
            }
            if id == SettingId::FrameWarp && !s.store.edited.contains(key) && unified_config::active_path().is_some() {
                if let Some(mode) = canon_doc(s).get("graphics", "latency_mode").and_then(core::UnifiedValue::as_str) {
                    return match mode.trim().to_ascii_lowercase().as_str() {
                        "frame_warp" => Some(value::ON),
                        "reflex" => Some(value::OFF),
                        _ => None,
                    };
                }
            }
            if id == SettingId::PerfHud && !s.store.edited.contains(key) && extra::launch_seed("SUSPECT_PERF_OVERLAY") {
                return Some(inherited_hud(std::env::var("SUSPECT_PERF_OVERLAY").ok().as_deref()));
            }
            let env = var.filter(|v| !s.store.edited.contains(key) && (extra::launch_seed(v) || extra::explicit_override(v))).map(|var| std::env::var(var).ok());
            let kept = kept_text(key, env, store::value(s, key));
            // Inherit the former F9 counter until the user chooses a HUD mode.
            // An explicit off must survive the next settings snapshot.
            if id == SettingId::PerfHud && kept.is_none() {
                let legacy = std::env::var("SUSPECT_PERF_OVERLAY").ok().or_else(|| store::value(s, "perf_overlay"));
                return Some(inherited_hud(legacy.as_deref()));
            }
            match kept.as_deref() {
                Some(text) if key == HDR_BRIGHTNESS => brightness_index(text).and_then(index),
                Some(text) => {
                    let text = if key == "fg_backend" { text.trim() } else { env_alias(key, text.trim()) };
                    kept_index(key, values, text).and_then(index)
                }
                None if id == SettingId::SharpenMode => Some(sharpen_index(suspect_gpu::sharpen::mode())),
                None if id == SettingId::ControlPreset => Some(profile_index(crate::modules::gameinput::mouse::profile())),
                None => Some(id.spec().default),
            }
        }
    }
}

pub(super) fn brightness_index(text: &str) -> Option<usize> {
    let wanted: f64 = text.trim().parse().ok()?;
    HDR_BRIGHTNESS_STEPS
        .iter()
        .position(|step| step.parse::<f64>().is_ok_and(|step| (step - wanted).abs() < 0.001))
}

pub(super) fn sharpen_mode(v: u16) -> Option<suspect_gpu::sharpen::Mode> {
    use suspect_gpu::sharpen::Mode;
    match v {
        value::SHARPEN_NIS => Some(Mode::Nis),
        value::SHARPEN_CAS => Some(Mode::Cas),
        value::SHARPEN_RCAS => Some(Mode::Rcas),
        _ => None,
    }
}

fn sharpen_index(mode: suspect_gpu::sharpen::Mode) -> u16 {
    match mode {
        suspect_gpu::sharpen::Mode::Nis => value::SHARPEN_NIS,
        suspect_gpu::sharpen::Mode::Cas => value::SHARPEN_CAS,
        suspect_gpu::sharpen::Mode::Rcas => value::SHARPEN_RCAS,
    }
}

fn inherited_hud(legacy: Option<&str>) -> u16 {
    use suspect_gpu::overlay::perf::Size;
    match legacy.map(Size::from_setting) {
        Some(Size::Off) => value::HUD_OFF,
        None | Some(Size::Small) => value::HUD_COMPACT,
        Some(Size::Medium) => value::HUD_EXPANDED,
    }
}

fn upscaler_index(upscaler: u32) -> Option<u16> {
    use suspect_gpu::dlss;
    let text = match upscaler {
        dlss::DLSS => DLSS,
        dlss::DLSS_RR => DLSS_RR,
        dlss::FSR => "fsr",
        dlss::XESS => "xess",
        dlss::OWN => "off",
        dlss::DITTO => "dittosr",
        _ => return None,
    };
    upscaler_row(text)
}

fn upscaler_row(text: &str) -> Option<u16> {
    UPSCALERS
        .iter()
        .position(|u| u.eq_ignore_ascii_case(text))
        .and_then(|i| u16::try_from(i).ok())
}

fn kept_text(key: &str, env: Option<Option<String>>, saved: Option<String>) -> Option<String> {
    match env {
        Some(env) => env.map(|v| env_alias(key, v.trim()).to_owned()),
        None => saved,
    }
}

fn env_alias<'a>(key: &str, kept: &'a str) -> &'a str {
    match key {
        "fg_backend" if kept.eq_ignore_ascii_case("auto") => "",
        "fg_backend" if kept.eq_ignore_ascii_case("sl") => "streamline",
        RT_ULTRA if kept.eq_ignore_ascii_case("off") => "",
        "ds_triggers" | "ds_haptics" if kept.eq_ignore_ascii_case("auto") => "1",
        "ds_ps5_feel" => crate::modules::gameinput::ps5_feel_choice(kept),
        "vsync" | "rt_gi_ultra" | "vignette" | "aim_vignette" | "heatwave" | "weather_fix" | "rain_fix" | "ds_touchpad_map" | "ds_triggers" | "ds_haptics" | "shader_toast" => {
            match super::unified_config::parse_tolerant_bool(kept) {
                Some(true) => "1",
                Some(false) => "0",
                None => kept,
            }
        }
        "depth_of_field" => match super::unified_config::parse_tolerant_bool(kept) {
            Some(true) => "on",
            Some(false) => "off",
            None => kept,
        },
        "prompts" => super::unified_config::prompt_choice(kept).unwrap_or(kept),
        "overlay_reduce_motion" => match super::unified_config::parse_tolerant_bool(kept) {
            Some(true) => "1",
            Some(false) => "",
            None => kept,
        },
        "frame_warp" => match kept.to_ascii_lowercase().as_str() {
            "1" | "on" | "true" | "native" | "ngx" | "yes" | "reflex2" => "on",
            "0" | "off" | "false" | "no" => "",
            _ => kept,
        },
        "hdr" | "dlss_nr" => match kept.to_ascii_lowercase().as_str() {
            "1" | "on" | "true" | "yes" => "1",
            "0" | "off" | "false" | "no" => "",
            _ => kept,
        },
        "pad_first_person" => match kept.to_ascii_lowercase().as_str() {
            "square+dpad_down" | "x_dpad_down" | "3" => "square_dpad_down",
            "" | "default" | "0" | "false" | "no" | "none" => "off",
            "1" => "stick_clicks",
            "2" => "steam_grip",
            _ => kept,
        },
        "overlay_hud" => super::unified_config::hud_mode(kept).unwrap_or(kept),
        "perf_overlay_style" => super::unified_config::perf_overlay_style_choice(kept).unwrap_or(kept),
        "panel_corner" => super::unified_config::panel_corner_choice(kept).unwrap_or(kept),
        "sharpen_mode" => super::unified_config::sharpen_mode_choice(kept).unwrap_or(kept),
        "display_mode" if kept.eq_ignore_ascii_case("exclusive") => "fullscreen",
        DLSS_PRESET => super::unified_config::dlss_preset_choice(kept).unwrap_or(kept),
        _ => kept,
    }
}

fn fixed(s: &State, id: SettingId) -> bool {
    lock_reason(s, id).is_some()
}

pub(super) fn lock_reason(s: &State, id: SettingId) -> Option<LockReason> {
    let by_env = |key| opt(s, key).ok().and_then(|o| store::opt_lock(s, o));
    let by_var = |var: &str| s.store.lock_policy.reason(var, extra::launch_seed(var));
    match link(id) {
        Link::Kept { .. } if id == SettingId::PerfHud => by_var("SUSPECT_PERF_OVERLAY"),
        Link::Kept { var, .. } => var.and_then(by_var),
        Link::Opt { key, .. } => by_env(key),
        Link::MotionBlur => by_env(MOTION_BLUR).or_else(|| by_env(MOTION_BLUR_SCALE)),
        Link::Upscaler | Link::RayReconstruction => by_env(UPSCALER),
        Link::KbmEnabled => (crate::modules::gameinput::mouse::controls_mode() == crate::modules::gameinput::mouse::ControlsMode::Pad).then_some(LockReason::Launch),
        Link::KeyboardDriving => None,
        Link::Start { key, .. } => start_row(key).ok().and_then(|(_, row)| extra::variable(row)).and_then(by_var),
        Link::Achievements => by_var("SUSPECT_ACHIEVEMENTS"),
        Link::Latency => by_env(REFLEX),
        Link::Canon => match canon_of(id) {
            Ok((_, Field::Setting(def))) => match def.backend {
                Backend::Engine(var) if var.starts_with("SUSPECT_") => by_var(var),
                _ => None,
            },
            _ => None,
        },
        Link::Session | Link::Template => None,
    }
}

fn hinted(settings: Settings) -> Settings {
    static HINT_DISABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let disabled = *HINT_DISABLED.get_or_init(|| {
        suspect_gpu::overlay::ingame::hint_disabled(std::env::vars())
    });
    if disabled {
        settings.with(SettingId::BootHint, value::OFF)
    } else {
        settings
    }
}

fn kept_index(key: &str, values: &[&str], kept: &str) -> Option<usize> {
    values.iter().position(|v| v.eq_ignore_ascii_case(kept)).or_else(|| {
        let start = extra::STARTS.iter().find(|st| st.key == key)?;
        let default = start.values.first()?.0;
        if default.eq_ignore_ascii_case(kept) { values.iter().position(|v| v.is_empty()) } else { None }
    })
}

fn boot_from(s: &State) -> Settings {
    SettingId::ALL.into_iter().fold(Settings::defaults(), |settings, id| match shown(s, id) {
        Some(v) => settings.with(id, v),
        None => settings.with_unknown(id),
    })
}

pub(super) fn vignette_live() -> bool {
    suspect_gpu::tonemap::vignette_switchable_at_runtime()
}

fn kept_timing(id: SettingId, takes: Takes) -> Takes {
    if id == SettingId::Vignette && vignette_live() {
        Takes::Now
    } else if id == SettingId::DlssPreset && !suspect_gpu::dlss::live() {
        // As the upscaler and its mode (`Opt::when_for`): nothing takes it but the title's frame reset.
        Takes::Start
    } else { takes }
}

fn timing(s: &State, id: SettingId) -> Takes {
    if id == SettingId::FrameGen
        && (super::vi_pending_generator(s) || super::frame_generation_needs_streamline_restart() || super::frame_generator_awaits_restart())
    {
        return Takes::Start;
    }
    match link(id) {
        Link::Kept { takes, .. } => kept_timing(id, takes),
        Link::KbmEnabled | Link::KeyboardDriving | Link::Achievements | Link::Session => Takes::Now,
        Link::Canon if nr_field(id).is_some() && !nr_live() => Takes::Start,
        Link::Start { .. } | Link::Canon | Link::Template => id.spec().when,
        Link::Opt { key, .. } => opt(s, key).map_or(id.spec().when, |o| takes(s.opts[o].when(s.live))),
        Link::Latency if frame_warp_on(s) => Takes::Start,
        Link::Latency => opt(s, REFLEX).map_or(id.spec().when, |o| takes(s.opts[o].when(s.live))),
        Link::MotionBlur => opt(s, MOTION_BLUR).map_or(id.spec().when, |o| takes(s.opts[o].when(s.live))),
        Link::Upscaler | Link::RayReconstruction => opt(s, UPSCALER).map_or(id.spec().when, |o| takes(s.opts[o].when(s.live))),
    }
}

/// When choosing `v` for `id` would take effect, told before it is applied; [`timing`] is of the choice in force.
pub(super) fn timing_for(id: SettingId, v: u16) -> Takes {
    let guard = state();
    let Some(s) = guard.as_ref() else { return id.spec().when };
    let picked = |key: &str, text: Option<&str>| {
        let o = opt(s, key).ok()?;
        Some(takes(s.opts[o].when_for(s.live, pick_of(s, o, text).ok()?)))
    };
    let choice = usize::from(v);
    let told = match link(id) {
        Link::Opt { key, picks } => picks.get(choice).and_then(|text| picked(key, Some(*text).filter(|t| !t.is_empty()))),
        Link::Upscaler => UPSCALERS.get(choice).and_then(|text| picked(UPSCALER, Some(text))),
        Link::RayReconstruction => rr_text(s, v).ok().flatten().and_then(|text| picked(UPSCALER, Some(text))),
        Link::Latency if v == FRAME_WARP_CHOICE || frame_warp_on(s) => Some(Takes::Start),
        Link::Latency => REFLEX_PICKS.get(choice).and_then(|text| picked(REFLEX, Some(text))),
        _ => None,
    };
    told.unwrap_or_else(|| timing(s, id))
}

/// The overlay's settings as the settings file, the menu's own file and the
/// environment have them; the catalog's defaults before the file is read.
pub fn overlay_boot() -> Settings {
    let picked = hinted(state().as_ref().map_or_else(Settings::defaults, boot_from));
    match std::env::var("VI_HUD_START") {
        Ok(v) => picked.with(SettingId::PerfHud, inherited_hud(Some(&v))),
        Err(_) => picked,
    }
}

const PRESET_SETTINGS: [SettingId; 8] = [
    SettingId::Upscaler,
    SettingId::UpscaleQuality,
    SettingId::FrameGen,
    SettingId::Reflex,
    SettingId::RayReconstruction,
    SettingId::DlssPreset,
    SettingId::RtQuality,
    SettingId::RtGiUltra,
];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Preset {
    choice: u16,
}

impl Preset {
    pub(super) fn read(doc: &UnifiedDocument) -> Self {
        Self { choice: detect_template(&*BUILTIN_PRESETS, &doc.canonical_doc()) }
    }
}

enum PendingUnifiedEdit {
    MenuValue { key: &'static str, value: Option<&'static str> },
    GameSettings(Vec<(&'static str, &'static str)>),
    Achievements(crate::achievements::AchievementsConfig),
    Canonical { section: &'static str, key: &'static str, value: Option<core::UnifiedValue> },
    BeerRr { crisp: bool },
    Template { template: Option<Template>, profile: String },
}

fn apply_pending_unified_edit(doc: &mut UnifiedDocument, edit: Option<PendingUnifiedEdit>, mark_custom: bool) {
    match edit {
        Some(PendingUnifiedEdit::MenuValue { key, value }) => {
            unified_config::set_menu_value(doc, key, value);
        }
        Some(PendingUnifiedEdit::GameSettings(entries)) => {
            for (key, text) in entries {
                unified_config::set_game_setting(doc, key, text);
            }
        }
        Some(PendingUnifiedEdit::Achievements(cfg)) => {
            unified_config::write_achievements_config(doc, &cfg);
        }
        Some(PendingUnifiedEdit::Canonical { section, key, value }) => {
            let mut canonical = doc.canonical_doc();
            match value {
                Some(value) => canonical.set(section, key, value),
                None => drop(canonical.remove(section, key)),
            }
            *doc = UnifiedDocument::from_file_text(&canonical.to_toml());
        }
        Some(PendingUnifiedEdit::BeerRr { crisp }) => {
            let mut canonical = doc.canonical_doc();
            canonical.set("graphics", "rr_raw", core::UnifiedValue::Bool(true));
            canonical.set("graphics", "rr_rt_blend", "off");
            canonical.set("graphics", UPSCALER, DLSS);
            canonical.set("graphics", "ray_reconstruction", core::UnifiedValue::Bool(true));
            if crisp
                && canonical
                    .get("graphics", RT_ULTRA)
                    .and_then(core::UnifiedValue::as_str)
                    .is_none_or(|mode| mode == "off")
            {
                canonical.set("graphics", RT_ULTRA, "crisp");
            }
            *doc = UnifiedDocument::from_file_text(&canonical.to_toml());
        }
        Some(PendingUnifiedEdit::Template { template, profile }) => {
            let mut canonical = doc.canonical_doc();
            if let Some(template) = &template {
                templates::apply_preset(&mut canonical, template);
            }
            canonical.set("meta", "profile", profile.as_str());
            *doc = UnifiedDocument::from_file_text(&canonical.to_toml());
        }
        None => {}
    }
    if mark_custom {
        doc.set("meta", "profile", unified_config::UnifiedValue::Str("custom".to_owned()));
    }
}

fn settle_template(doc: &mut UnifiedDocument, all: &[Template], before: u16) -> u16 {
    let mut canonical = doc.canonical_doc();
    let after = detect_template(all, &canonical);
    if before != 0 && after == 0 {
        canonical.set("meta", "profile", "custom");
        *doc = UnifiedDocument::from_file_text(&canonical.to_toml());
    }
    after
}

fn should_leave_preset(s: &State, id: SettingId) -> bool {
    (PRESET_SETTINGS.contains(&id) || id == SettingId::RrMode)
        && s.store.preset.as_ref().is_some_and(|preset| preset.choice != 0)
}

fn stage_unified_persist(
    s: &mut State,
    id: SettingId,
    v: u16,
) -> Result<Option<PendingUnifiedEdit>, HostError> {
    let picks: Vec<usize> = match link(id) {
        Link::Kept { key, values, .. } => {
            let kept = values.get(usize::from(v)).ok_or(HostError::Rejected)?;
            let to = (!kept.is_empty()).then_some(*kept);
            store::set_cached_value(s, key, to);
            return Ok(Some(PendingUnifiedEdit::MenuValue { key, value: to }));
        }
        Link::KbmEnabled | Link::KeyboardDriving | Link::Start { .. } | Link::Session => return Ok(None),
        Link::Canon if id == SettingId::RrRaw && v == value::ON => {
            let upscaler = opt(s, UPSCALER)?;
            s.file.set(UPSCALER, DLSS_RR, s.opts[upscaler].def.page);
            let crisp = shown(s, SettingId::RtQuality) == Some(value::RT_CRISP);
            return Ok(Some(PendingUnifiedEdit::BeerRr { crisp }));
        }
        Link::Canon => return canon_edit(id, v).map(Some),
        Link::Template => return template_edit(s, v).map(Some),
        Link::Latency => {
            let token = *LATENCY_TOKENS.get(usize::from(v)).ok_or(HostError::Rejected)?;
            let o = opt(s, REFLEX)?;
            let reflex = s.opts[o].wanted.map_or("default", |i| s.opts[o].def.choices[i].text);
            s.file.set(REFLEX, reflex, s.opts[o].def.page);
            store::set_cached_value(s, "frame_warp", (v == FRAME_WARP_CHOICE).then_some("on"));
            return Ok(Some(PendingUnifiedEdit::Canonical { section: "graphics", key: "latency_mode", value: Some(core::UnifiedValue::from(token)) }));
        }
        Link::Achievements => {
            let mut cfg = crate::achievements::config();
            cfg.enabled = v == value::ON;
            return Ok(Some(PendingUnifiedEdit::Achievements(cfg)));
        }
        Link::MotionBlur => {
            let (_, scale) = blur_choice(usize::from(v)).ok_or(HostError::Rejected)?;
            let blur = opt(s, MOTION_BLUR)?;
            if scale.is_some() && !s.store.ephemeral_opts.contains(MOTION_BLUR_SCALE) {
                vec![blur, opt(s, MOTION_BLUR_SCALE)?]
            } else {
                vec![blur]
            }
        }
        Link::Opt { key, .. } => vec![opt(s, key)?],
        Link::Upscaler | Link::RayReconstruction => vec![opt(s, UPSCALER)?],
    };
    let mut entries = Vec::with_capacity(picks.len());
    for o in picks {
        let opt = &s.opts[o];
        let unset = if opt.def.key == "resolution" { "match_monitor" } else { "default" };
        let text = opt.wanted.map_or(unset, |i| opt.def.choices[i].text);
        s.file.set(opt.def.key, text, opt.def.page);
        entries.push((opt.def.key, text));
    }
    Ok(Some(PendingUnifiedEdit::GameSettings(entries)))
}

/// The in-game overlay's view of the layer's settings: changes go through
/// the same paths as the menu and are kept in the same files.
pub struct OverlaySettings;

impl OverlayHost for OverlaySettings {
    fn apply_live_setting(
        &mut self,
        id: SettingId,
        value: u16,
        _when: Takes,
    ) -> Result<Takes, HostError> {
        let result = {
            let mut guard = state();
            let s = guard.as_mut().ok_or(HostError::Unavailable)?;
            let result = apply(s, id, value);
            if let Err(e) = result {
                tracing::warn!(?id, value, ?e, "in-game overlay: setting not applied");
            }
            result
        };
        super::audit::changed();
        result
    }

    fn persist_setting(&mut self, id: SettingId, value: u16) -> Result<(), HostError> {
        let unified = unified_config::active_path();
        if let Some(unified) = unified {
            let staged = {
                let mut guard = state();
                let s = guard.as_mut().ok_or(HostError::Unavailable)?;
                match stage_unified_persist(s, id, value) {
                    Ok(edit) => {
                        let leave = should_leave_preset(s, id);
                        if leave {
                            s.store.preset.iter_mut().for_each(|preset| preset.choice = 0);
                        }
                        Ok((edit, leave, templates(s).to_vec()))
                    }
                    Err(e) => Err(e),
                }
            };
            return match staged {
                Ok((edit, leave, all)) => {
                    if edit.is_none() && !leave {
                        return Ok(());
                    }
                    let picked = matches!(edit, Some(PendingUnifiedEdit::Template { .. }));
                    let settled = unified_config::update_async_returning(&unified, |doc| {
                        let before = detect_template(&all, &doc.canonical_doc());
                        apply_pending_unified_edit(doc, edit, leave);
                        settle_template(doc, &all, before)
                    });
                    let detected = match settled {
                        Ok(detected) => detected,
                        Err(e) => {
                            tracing::warn!(?id, value, %e, "in-game overlay: setting not saved");
                            return Err(HostError::Io);
                        }
                    };
                    if let Some(s) = state().as_mut() {
                        if picked {
                            s.store.template = Some(value);
                            s.store.canon_edits.clear();
                        } else {
                            s.store.template = Some(detected);
                        }
                        s.store.canon_doc = std::cell::OnceCell::new();
                    }
                    Ok(())
                }
                Err(e) => {
                    tracing::warn!(?id, value, ?e, "in-game overlay: setting not saved");
                    Err(e)
                }
            };
        }
        let mut guard = state();
        let s = guard.as_mut().ok_or(HostError::Unavailable)?;
        let result = persist(s, id, value);
        if let Err(e) = result {
            tracing::warn!(?id, value, ?e, "in-game overlay: setting not saved");
        }
        result
    }

    fn undo_last(&mut self, restored: &[(SettingId, u16)]) {
        println!("settings       overlay: undid {} change(s)", restored.len());
    }

    fn current_display_info(&self) -> DisplayInfo {
        let (width, height) = super::requested_resolution().unwrap_or((1920, 1080));
        let hdr = suspect_gpu::hdr::hdr_active();
        let peak_nits = suspect_gpu::tonemap::explicit_peak_nits()
            .or_else(|| suspect_gpu::hdr::display_info().map(|[_, max, _]| max))
            .map_or(0, |max| max.clamp(0.0, f32::from(u16::MAX)) as u16);
        DisplayInfo {
            width,
            height,
            refresh_hz: refresh_hz(),
            vrr: suspect_gpu::overlay::ingame::variable_refresh(),
            hdr,
            peak_nits,
        }
    }

    fn trigger_toast(&mut self, kind: ToastKind) {
        tracing::debug!(?kind, "in-game overlay: toast");
    }

    fn timing(&self, id: SettingId) -> Takes {
        state().as_ref().map_or(id.spec().when, |s| timing(s, id))
    }

    fn current(&self, id: SettingId) -> Option<u16> {
        state().as_ref().and_then(|s| shown(s, id))
    }

    fn custom_label(&self, id: SettingId) -> Option<suspect_ingame_ui::line::Line<32>> {
        state().as_ref().and_then(|s| custom_label(s, id))
    }

    fn snapshot(&self) -> Option<Settings> {
        let mut guard = state();
        let s = guard.as_mut()?;
        reread_canon(s);
        Some(hinted(boot_from(s)))
    }

    fn saved_preset_names(&self) -> [Option<suspect_ingame_ui::line::Line<32>>; suspect_ingame_ui::host::SAVED_PRESET_SLOTS] {
        let mut names = [None; suspect_ingame_ui::host::SAVED_PRESET_SLOTS];
        if let Some(s) = state().as_ref() {
            for (slot, name) in names.iter_mut().zip(saved_template_names(s)) {
                *slot = Some(suspect_ingame_ui::line::Line::format(format_args!("{name}")));
            }
        }
        names
    }

    fn export_preset(&mut self) -> Result<suspect_ingame_ui::line::Line<192>, HostError> {
        let path = unified_config::active_path().ok_or(HostError::Unavailable)?;
        let doc = unified_config::canonical_snapshot(&path).map_err(|_| HostError::Io)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let name = format!("exported-{}", crate::achievements::format_local_stamp(now).as_str());
        let file = presets_dir(&path).join(format!("{name}.toml"));
        unified_config::write_atomic_bytes(&file, templates::export_preset(&doc, &name).as_bytes()).map_err(|e| {
            tracing::warn!(%e, file = %file.display(), "in-game overlay: preset not exported");
            HostError::Io
        })?;
        Ok(suspect_ingame_ui::line::Line::format(format_args!("{name}.toml")))
    }

    fn pipeline_base(&self) -> Option<suspect_ingame_ui::PipelineBase> {
        super::boot::boot_pipeline().map(|(intent, caps)| suspect_ingame_ui::PipelineBase { intent, caps })
    }

    fn fixed(&self, id: SettingId) -> bool {
        state().as_ref().is_some_and(|s| fixed(s, id))
    }

    fn lock_reason(&self, id: SettingId) -> Option<LockReason> {
        state().as_ref().and_then(|s| lock_reason(s, id))
    }

    fn request_bug_bundle(&mut self) -> Result<(), HostError> {
        if suspect_gpu::bug_bundle::request() { Ok(()) } else { Err(HostError::Rejected) }
    }

    fn poll_bundle_toast(&mut self) -> Option<BundleNotice> {
        suspect_gpu::bug_bundle::take_notice()
    }

    fn poll_screenshot_toast(&mut self) -> Option<suspect_ingame_ui::host::ScreenshotNotice> {
        suspect_gpu::hdrshot::take_notice()
    }

    fn poll_achievement_toast(&mut self) -> Option<suspect_ingame_ui::achievements::AchievementNotice> {
        crate::achievements::poll_toast()
    }

    fn achievements_snapshot(&self) -> Option<suspect_ingame_ui::achievements::AchievementsSnapshot> {
        Some(crate::achievements::ui_snapshot())
    }

    fn set_achievement_settings(
        &mut self,
        settings: suspect_ingame_ui::achievements::AchievementSettingsView,
    ) -> Result<(), HostError> {
        let cfg = crate::achievements::AchievementsConfig::from_ui_view(settings);
        crate::achievements::update_config(cfg).map_err(|e| {
            tracing::warn!(error = %e, "in-game overlay: could not persist [achievements]");
            HostError::Io
        })
    }

    fn trigger_test_achievement_toast(&mut self) -> Result<(), HostError> {
        if crate::achievements::trigger_test_toast() {
            Ok(())
        } else {
            Err(HostError::Rejected)
        }
    }

    fn clamped(&self, id: SettingId) -> bool {
        state().as_ref().is_some_and(|s| match link(id) {
            Link::Opt { key, .. } => opt(s, key).is_ok_and(|o| s.opts[o].is_clamped()),
            _ => false,
        })
    }

    fn exit_game(&mut self) -> bool {
        crate::modules::lifecycle::end_title("exit game", Box::new(|| {}));
        true
    }
}

fn refresh_hz() -> u16 {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    let read = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    if read != 0 && mode.dmDisplayFrequency > 1 { u16::try_from(mode.dmDisplayFrequency).unwrap_or(u16::MAX) } else { 0 }
}


pub(super) fn custom_label(s: &State, id: SettingId) -> Option<suspect_ingame_ui::line::Line<32>> {
    use suspect_ingame_ui::line::Line;
    if shown(s, id).is_some() {
        return None;
    }
    match id {
        SettingId::Refresh => {
            let o = &s.opts[opt(s, "frame_rate").ok()?];
            let fps = o.written().map(|v| v.round() as u32)?;
            Some(Line::format(format_args!("{fps} FPS")))
        }
        SettingId::HdrPeak => {
            let o = &s.opts[opt(s, "hdr_peak_nits").ok()?];
            let nits = o.written().map(|v| v.round() as u32)?;
            if nits == 0 {
                Some(Line::format(format_args!("Display")))
            } else {
                Some(Line::format(format_args!("{nits} nits")))
            }
        }
        SettingId::HdrPaperWhite => {
            let o = &s.opts[opt(s, "hdr_game_nits").ok()?];
            let nits = o.written().map(|v| v.round() as u32)?;
            Some(Line::format(format_args!("{nits} nits")))
        }
        SettingId::CardBudget | SettingId::StreamBudget => {
            let (canon, _) = canon_of(id).ok()?;
            let mb = canon_doc(s).get(canon.section, canon.key).and_then(|v| match v { core::UnifiedValue::Int(n) => Some(*n), _ => None })?;
            Some(Line::format(format_args!("{mb} MB")))
        }
        SettingId::BackgroundFps => {
            let fps = canon_doc(s).get("display", "background_fps").and_then(|v| match v { core::UnifiedValue::Int(n) => Some(*n), _ => None })?;
            Some(Line::format(format_args!("{fps} FPS")))
        }
        SettingId::DsTriggerStrength
        | SettingId::DlssNrIntensity
        | SettingId::DlssNrStructure
        | SettingId::DlssNrTone
        | SettingId::DlssNrSkin => {
            let (canon, _) = canon_of(id).ok()?;
            let pct = canon_doc(s).get(canon.section, canon.key).and_then(|v| match v { core::UnifiedValue::Int(n) => Some(*n), _ => None })?;
            Some(Line::format(format_args!("{pct}%")))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
