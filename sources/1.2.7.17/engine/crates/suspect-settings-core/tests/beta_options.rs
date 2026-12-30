//! Every option of VIctory Suspect 2.0.0 (its F10 table, 173 keys, with their values) and where a player finds it now:
//! in the engine's registry, among the title's raw fields, or among Suspect's own options. A key or a value that loses
//! its place fails here.

use suspect_settings_core::own;
use suspect_settings_core::registry::{BlockKind, RAW_BLOCK_REGISTRY, REGISTRY};

/// The option's key in 2.0.0, its place now (section and key), and its values there with their words now where those
/// changed: `old` or `old>new`; `old>section.key=new` for one that another option took over.
struct Was {
    key: &'static str,
    now: (&'static str, &'static str),
    values: &'static str,
}

const fn was(key: &'static str, section: &'static str, now: &'static str, values: &'static str) -> Was {
    Was { key, now: (section, now), values }
}

const LEVELS: &str = "low medium high ultra";
const SWITCH: &str = "off on";
const DISTANCE: &str = "0.25 0.5 0.75 1 1.5 2 4";
const DENSITY: &str = "0% 10% 25% 40% 50% 65% 75% 85% 100% 125% 150%";
const STICK: &str = "25% 50% 60% 70% 80% 90% 100% 110% 120% 130% 140% 150% 175% 200%";
const TRIGGER: &str = "strong medium weak off";
/// F11 takes the engine's screenshot now.
const KEYS: &str = "F1 F2 F3 F4 F9 F10 Insert Home";
const BUTTONS: &str = "A B X Y LB RB LS RS View Menu Up Down Left Right";
const HDR_LEVELS: &str = "0 5 10 15 20 25 30 35 40 45 50 55 60 65 70 75 80 85 90 95 100";

/// Values that lost their place, with the reason.
const WITHOUT_A_PLACE: &[(&str, &str, &str)] = &[
    ("menu_key", "F11", "the engine's screenshot key"),
    ("monitor_key", "F11", "the engine's screenshot key"),
];

const OPTIONS: &[Was] = &[
    was("language", "ui", "language", "en es"),
    was("picture_mode", "suspect", "picture_mode", "series-s-upscaled series-s 1080p-to-1440p 1080p-upscaled native-1440p series-x ps5-pro"),
    was("resolution", "display", "resolution", "5120x1440 3840x2400 3840x2160 3840x1600 3440x1440 2560x1600 2560x1440 2560x1080 1920x1200 1920x1080 1680x1050 1664x936 1280x800 1280x720"),
    was("ultrawide", "suspect", "ultrawide", "auto on off"),
    was("display_mode", "display", "window_mode", "borderless windowed"),
    was("hdr", "display", "hdr", "auto>suspect.hdr_with_windows=on off on"),
    was("hdr_peak_brightness", "suspect", "game_hdr_peak", "400 500 600 700 800 900 1000 1100 1200 1300 1400 1500 1600 1700 1800 1900 2000 2500 3000 4000"),
    was("hdr_black_level", "suspect", "game_hdr_black_level", HDR_LEVELS),
    was("hdr_brightness", "suspect", "game_hdr_brightness", HDR_LEVELS),
    was("hdr_paper_white", "display", "hdr_paper_white", "80 100 120 150 180 203 250 300 400 500"),
    was("frame_rate", "display", "frame_rate", "20 30 40 60 120 unlimited>0"),
    was("vsync", "display", "vsync", SWITCH),
    was("upscaler", "graphics", "upscaler", "off dlss fsr xess"),
    was("upscaler_mode", "graphics", "upscaler_mode", "native ultra_quality>ultra-quality 70% quality balanced performance>perf ultra_performance>ultra-perf"),
    was("upscaler_sharpening", "graphics", "sharpening", "off>0 0.1 0.2 0.3 0.4 0.5 0.6 0.7 0.8 0.9 1"),
    was("upscaler_sharpener", "graphics", "sharpen_mode", "cas nis rcas"),
    was("ray_reconstruction", "graphics", "ray_reconstruction", SWITCH),
    was("rr_raw", "graphics", "rr_raw", SWITCH),
    was("neural_rendering", "graphics", "dlss_nr", SWITCH),
    was("neural_rendering_scale", "suspect", "neural_rendering_scale", "100% 75% 50% 25%"),
    was("frame_generation", "graphics", "fg_multiplier", "off 2x 3x 4x 6x"),
    was("frame_generator", "graphics", "fg_backend", "auto dlss>dlss_streamline fsr xess"),
    was("reflex", "graphics", "latency_mode", "off on>reflex boost>reflex_boost"),
    was("dlss_preset", "graphics", "dlss_preset", "J K L M"),
    was("exposure", "display", "exposure", "-2.0 -1.5 -1.0 -0.75 -0.5 -0.25 0.0 +0.25 +0.5 +0.75 +1.0 +1.5 +2.0"),
    was("fps_mode", "suspect", "fps_mode", "off on max"),
    was("nvapi_cvv", "graphics", "nvapi_cvv", SWITCH),
    was("frame_warp", "graphics", "latency_mode", "off on>frame_warp"),
    was("frame_warp_reach", "suspect", "frame_warp_reach", "1.0 1.5 1.9 2.5 3.0 4.0"),
    was("texture_detail", "graphics", "texture_detail", "full 1_level_down 2_levels_down"),
    was("depth_of_field", "graphics", "depth_of_field", SWITCH),
    was("first_person", "controls", "first_person", SWITCH),
    was("first_person_fov", "controls", "first_person_fov", "70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120"),
    was("vignette", "graphics", "vignette", SWITCH),
    was("aim_vignette", "graphics", "aim_vignette", SWITCH),
    was("weather_fix", "graphics", "weather_fix", SWITCH),
    was("discord_presence", "suspect", "discord_presence", SWITCH),
    was("skip_intro", "graphics", "movies", "off>all on>intro"),
    was("dark_edges", "suspect", "dark_edges", SWITCH),
    was("heat_haze", "graphics", "heatwave", SWITCH),
    was("draw_scale", "suspect", "draw_scale", "20% 30% 40% 50% 60% 70% 80% 90% 100% 125% 150%"),
    was("crowd_density", "suspect", "crowd_density", DENSITY),
    was("traffic_density", "suspect", "traffic_density", DENSITY),
    was("scaling_mode", "graphics", "scaling_mode", "1/1 1/2 2/3 3/4 4/5 5/6 7/8 9/10 11/12 14/15 29/30"),
    was("taa", "graphics", "taa", "0 1 2"),
    was("motion_blur", "graphics", "motion_blur", SWITCH),
    was("motion_blur_limit", "graphics", "motion_blur_limit", "4 8 12 16 24 32"),
    was("motion_blur_scale", "graphics", "motion_blur_scale", "0.25 0.5 0.75 1 1.5 2"),
    was("gamma", "display", "gamma", "0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30"),
    was("sync_interval", "display", "sync_interval", "1 2 3 4"),
    was("rain_fix", "graphics", "rain_fix", SWITCH),
    was("panel_scale", "suspect", "monitor_scale", "75% 100% 125% 150% 200%"),
    was("monitor", "suspect", "monitor", "off compact advanced developer"),
    was("monitor_corner", "suspect", "monitor_corner", "top_left>top-left top_centre>top-center top_right>top-right bottom_left>bottom-left bottom_right>bottom-right"),
    was("monitor_opacity", "suspect", "monitor_opacity", "50% 60% 70% 85% 95% 100%"),
    was("monitor_gpu", "suspect", "monitor_gpu", SWITCH),
    was("monitor_cpu", "suspect", "monitor_cpu", SWITCH),
    was("monitor_memory", "suspect", "monitor_memory", SWITCH),
    was("monitor_sensors", "suspect", "monitor_sensors", SWITCH),
    was("monitor_graph", "suspect", "monitor_graph", SWITCH),
    was("monitor_modes", "suspect", "monitor_modes", SWITCH),
    was("monitor_key", "suspect", "monitor_key", KEYS),
    was("menu_key", "suspect", "menu_key", KEYS),
    was("vram_zones", "suspect", "vram_zones", "off standard early late"),
    was("texture_thinning", "suspect", "texture_thinning", SWITCH),
    was("texture_bias", "graphics", "texture_bias", "off>0 nyquist crisp"),
    was("anisotropy", "suspect", "anisotropy", "2x 4x 8x 16x"),
    // Read-only rows of the launcher's memory settings, now options.
    was("vram_target", "graphics", "vram_limit", "80 85 90 95"),
    was("kept_mips", "suspect", "kept_textures_mb", "128 256 512 1024 2048"),
    was("inflate_cache", "suspect", "inflate_cache_mb", "0 256 512 1024 2048"),
    was("ray_tracing", "suspect", "ray_tracing", "off lite full"),
    was("host_ray_tracing", "suspect", "host_ray_tracing", "hardware off"),
    was("ds_triggers", "controls", "ds_triggers", "on off auto>suspect.ds_effects=auto"),
    was("ds_haptics", "controls", "ds_haptics", "auto>suspect.ds_effects=auto on off"),
    was("ds_lightbar", "suspect", "ds_lightbar_color", "blue red amber magenta white off"),
    was("ds_strength_left", "suspect", "ds_strength_left", TRIGGER),
    was("ds_strength_right", "suspect", "ds_strength_right", TRIGGER),
    was("left_stick_sensitivity", "suspect", "left_stick_sensitivity", STICK),
    was("left_stick_curve", "suspect", "left_stick_curve", "linear quadratic"),
    was("right_stick_sensitivity", "suspect", "right_stick_sensitivity", STICK),
    was("right_stick_curve", "suspect", "right_stick_curve", "linear quadratic"),
    was("pad_a", "suspect", "pad_a", BUTTONS),
    was("pad_b", "suspect", "pad_b", BUTTONS),
    was("pad_x", "suspect", "pad_x", BUTTONS),
    was("pad_y", "suspect", "pad_y", BUTTONS),
    was("pad_lb", "suspect", "pad_lb", BUTTONS),
    was("pad_rb", "suspect", "pad_rb", BUTTONS),
    was("pad_ls", "suspect", "pad_ls", BUTTONS),
    was("pad_rs", "suspect", "pad_rs", BUTTONS),
    was("pad_view", "suspect", "pad_view", BUTTONS),
    was("pad_menu", "suspect", "pad_menu", BUTTONS),
    was("pad_up", "suspect", "pad_up", BUTTONS),
    was("pad_down", "suspect", "pad_down", BUTTONS),
    was("pad_left", "suspect", "pad_left", BUTTONS),
    was("pad_right", "suspect", "pad_right", BUTTONS),
    was("desired_fps", "raw_block", "desired_fps", "30 40 60"),
    was("directional_shadow_quality", "graphics", "directional_shadow_quality", LEVELS),
    was("global_illumination_quality", "raw_block", "global_illumination_quality", LEVELS),
    was("lighting_quality", "raw_block", "lighting_quality", LEVELS),
    was("local_shadow_quality", "graphics", "local_shadow_quality", LEVELS),
    was("mirror_quality", "raw_block", "mirror_quality", LEVELS),
    was("particle_quality", "raw_block", "particle_quality", LEVELS),
    was("reflection_quality", "graphics", "reflection_quality", LEVELS),
    was("subsurface_scatter_quality", "raw_block", "subsurface_scatter_quality", LEVELS),
    was("tessellation", "raw_block", "tessellation", LEVELS),
    was("volumetrics_quality", "graphics", "volumetrics_quality", LEVELS),
    was("water_quality", "graphics", "water_quality", LEVELS),
    was("async_compute_enabled", "raw_block", "async_compute_enabled", SWITCH),
    was("alpha_transmission", "raw_block", "alpha_transmission", LEVELS),
    was("bvh_quality", "raw_block", "bvh_quality", LEVELS),
    was("damage_models_enabled", "raw_block", "damage_models_enabled", SWITCH),
    was("decal_quality", "raw_block", "decal_quality", LEVELS),
    was("decoration_resolution_shift", "raw_block", "decoration_resolution_shift", "0 1 2 3"),
    was("deepsurface_quality", "raw_block", "deepsurface_quality", LEVELS),
    was("directional_screen_space_shadow_quality", "raw_block", "directional_screen_space_shadow_quality", "0 1 2 3"),
    was("fur_display_quality", "raw_block", "fur_display_quality", LEVELS),
    was("grass_lod", "raw_block", "grass_lod", DISTANCE),
    was("hair_gpu_memory_budget", "raw_block", "hair_gpu_memory_budget", LEVELS),
    was("hair_simulation_quality", "raw_block", "hair_simulation_quality", LEVELS),
    was("lod_scale", "graphics", "lod_scale", DISTANCE),
    was("tex_lod_scale_global", "raw_block", "tex_lod_scale_global", DISTANCE),
    was("tex_lod_scale_mat_high", "raw_block", "tex_lod_scale_mat_high", "0.0625 0.125 0.1875 0.25 0.375 0.5 1"),
    was("tex_lod_scale_mat_med", "raw_block", "tex_lod_scale_mat_med", "0.125 0.25 0.375 0.5 0.75 1 2"),
    was("tex_lod_scale_mat_low", "raw_block", "tex_lod_scale_mat_low", DISTANCE),
    was("tex_lod_scale_buildings", "raw_block", "tex_lod_scale_buildings", DISTANCE),
    was("tex_lod_scale_objects", "raw_block", "tex_lod_scale_objects", DISTANCE),
    was("tex_lod_scale_hd", "raw_block", "tex_lod_scale_hd", DISTANCE),
    was("tex_lod_scale_orphan_hd", "raw_block", "tex_lod_scale_orphan_hd", DISTANCE),
    was("tex_lod_scale_lod", "raw_block", "tex_lod_scale_lod", "0.5 1 1.5 2 3 4 8"),
    was("tex_lod_scale_slod1", "raw_block", "tex_lod_scale_slod1", "1 2 3 4 6 8 16"),
    was("tex_lod_scale_slod2", "raw_block", "tex_lod_scale_slod2", "2 4 6 8 12 16 32"),
    was("tex_lod_scale_slod3", "raw_block", "tex_lod_scale_slod3", "4 8 12 16 24 32 64"),
    was("tex_lod_scale_slod4", "raw_block", "tex_lod_scale_slod4", "8 16 24 32 48 64 128"),
    was("small_cull_threshold", "raw_block", "small_cull_threshold", "0 0.5 1 2 4"),
    was("max_tex_upgrades_per_frame", "raw_block", "max_tex_upgrades_per_frame", "1 2 5 10 20 40"),
    was("texture_streaming_quality", "raw_block", "texture_streaming_quality", LEVELS),
    was("lens_flares_screen_res_div_exponent", "raw_block", "lens_flares_screen_res_div_exponent", "0 1 2 3 4"),
    was("ped_max_texture_quality", "raw_block", "ped_max_texture_quality", LEVELS),
    was("ped_prop_max_texture_quality", "raw_block", "ped_prop_max_texture_quality", LEVELS),
    was("pom_quality", "raw_block", "pom_quality", LEVELS),
    was("rt_directional_shadows", "raw_block", "rt_directional_shadows", LEVELS),
    was("rt_local_shadows", "raw_block", "rt_local_shadows", LEVELS),
    was("rt_lod_light_shadows", "raw_block", "rt_lod_light_shadows", SWITCH),
    was("rt_dynamic_shadows", "raw_block", "rt_dynamic_shadows", SWITCH),
    was("shadow_alpha_shadow_quality", "raw_block", "shadow_alpha_shadow_quality", LEVELS),
    was("shadow_alpha_tinted_shadows", "raw_block", "shadow_alpha_tinted_shadows", SWITCH),
    was("shadow_grass_shadows", "raw_block", "shadow_grass_shadows", LEVELS),
    was("shadow_long_shadows", "raw_block", "shadow_long_shadows", SWITCH),
    was("shadow_particle_shadows", "raw_block", "shadow_particle_shadows", SWITCH),
    was("shadow_soft_shadows", "graphics", "soft_shadows", LEVELS),
    was("ssro_sample_count", "raw_block", "ssro_sample_count", "1 2 4 8"),
    was("transfer_queues_enabled", "raw_block", "transfer_queues_enabled", SWITCH),
    was("tree_quality", "raw_block", "tree_quality", LEVELS),
    was("tree_tessellation_enabled", "graphics", "tree_tessellation", SWITCH),
    was("imposter_quality", "raw_block", "imposter_quality", LEVELS),
    was("vehicle_lod_bias", "raw_block", "vehicle_lod_bias", "-1 -0.5 0 0.5 1"),
    was("vehicle_max_texture_quality", "raw_block", "vehicle_max_texture_quality", LEVELS),
    was("vehicle_hd_count", "raw_block", "vehicle_hd_count", "0 1 2 3 4 6 8"),
    was("volumetrics_lighting_quality", "raw_block", "volumetrics_lighting_quality", LEVELS),
    was("volumetrics_raymarch_resolution_unclamped", "raw_block", "volumetrics_raymarch_resolution_unclamped", SWITCH),
    was("water_lighting_quality", "raw_block", "water_lighting_quality", LEVELS),
    was("water_reflection_res_x", "raw_block", "water_reflection_res_x", "256 512 1024 2048"),
    was("water_reflection_res_y", "raw_block", "water_reflection_res_y", "128 256 512 1024"),
    was("water_reflection_ssr", "raw_block", "water_reflection_ssr", SWITCH),
    was("water_simulation_quality", "raw_block", "water_simulation_quality", LEVELS),
    was("water_surface_wave_sim_quality", "raw_block", "water_surface_wave_sim_quality", LEVELS),
    was("water_tessellation_quality", "raw_block", "water_tessellation_quality", LEVELS),
    was("weapon_max_texture_quality", "raw_block", "weapon_max_texture_quality", LEVELS),
    was("world_height_shadow_quality", "raw_block", "world_height_shadow_quality", "0 1 2 3"),
    was("map_msaa", "raw_block", "map_msaa", SWITCH),
    was("vrs_enabled", "raw_block", "vrs_enabled", SWITCH),
    was("timecycle_quality", "raw_block", "timecycle_quality", LEVELS),
    was("manual_mip_bias", "raw_block", "manual_mip_bias", "-2 -1 -0.5 0 0.5 1"),
];

/// Whether an option of that section and key takes `word`; `None` when there is no such option.
fn takes(section: &str, key: &str, word: &str) -> Option<bool> {
    match section {
        own::SECTION => own::find(key).map(|def| def.word(word).is_some()),
        "raw_block" => RAW_BLOCK_REGISTRY.iter().find(|raw| raw.key == key).map(|raw| {
            if raw.kind == BlockKind::Bool { word == "on" || word == "off" } else { raw.accepts(word) }
        }),
        _ => REGISTRY.iter().find(|def| def.section == section && def.key == key).map(|def| def.accepts(word)),
    }
}

#[test]
fn every_option_and_value_of_2_0_0_has_its_place() {
    assert_eq!(OPTIONS.len(), 173, "the keys of 2.0.0");
    let mut lost = Vec::new();
    for (i, option) in OPTIONS.iter().enumerate() {
        assert!(OPTIONS[..i].iter().all(|other| other.key != option.key), "{} twice", option.key);
        for value in option.values.split(' ') {
            let (old, new) = value.split_once('>').unwrap_or((value, value));
            let ((section, key), word) = match new.split_once('=') {
                Some((place, word)) => (place.split_once('.').expect("section.key"), word),
                None => (option.now, new),
            };
            let word = if key == "texture_detail" { word.replace('_', " ") } else { word.to_owned() };
            if takes(section, key, &word) != Some(true) {
                lost.push(format!("{} = {old}: [{section}] {key} = {word}", option.key));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn the_values_without_a_place_are_the_known_ones() {
    for &(key, value, why) in WITHOUT_A_PLACE {
        let option = OPTIONS.iter().find(|option| option.key == key).unwrap_or_else(|| panic!("{key}"));
        assert!(!option.values.split(' ').any(|v| v == value), "{key} = {value} has a place: {why}");
    }
}