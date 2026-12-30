//! What a code can carry: the numbers of the options, of their words and of the starting points. Written by
//!
//! ```text
//! cargo test --locked -p suspect-settings-core --lib share::tool::write_the_table -- --ignored --exact
//! ```
//!
//! from the option tables; only what `tool.rs` says is decided by hand here.

use super::{Clear, Needs::*, Part::*, Row, Start, row};

/// Codes made with this table are out there: from here on it only grows.
#[cfg(test)]
pub const FROZEN: bool = true;
/// Ids of options that went, never given to another.
#[cfg(test)]
pub const GONE: &[u32] = &[];

#[rustfmt::skip]
pub const ROWS: &[Row] = &[
    row(1, "graphics", "upscaler_mode", Look, Any, "quality", &["balanced", "perf", "native", "ultra-quality", "70%", "ultra-perf", "quality"]),
    row(2, "graphics", "upscaler", Look, Any, "dlss", &["fsr", "off", "xess", "dlss"]),
    row(3, "graphics", "fg_multiplier", Look, Any, "off", &["2x", "4x", "3x", "5x", "6x", "off"]),
    row(4, "suspect", "ray_tracing", Look, Rays, "full", &["lite", "off", "full"]),
    row(5, "graphics", "ray_reconstruction", Look, Rtx, "off", &["on", "off"]),
    row(6, "graphics", "texture_detail", Look, Any, "full", &["1 level down", "2 levels down", "full"]),
    row(7, "suspect", "fps_mode", Look, Any, "off", &["on", "max", "off"]),
    row(8, "suspect", "draw_scale", Look, Any, "100%", &["80%", "60%", "125%", "50%", "70%", "150%", "90%", "20%", "30%", "40%", "100%"]),
    row(9, "graphics", "motion_blur", Look, Any, "on", &["off", "on"]),
    row(10, "graphics", "latency_mode", Look, Any, "reflex", &["reflex_boost", "off", "frame_warp", "reflex"]),
    row(11, "suspect", "crowd_density", Look, Any, "100%", &["75%", "50%", "65%", "25%", "85%", "40%", "0%", "10%", "125%", "150%", "100%"]),
    row(12, "suspect", "traffic_density", Look, Any, "100%", &["75%", "50%", "65%", "25%", "85%", "40%", "0%", "10%", "125%", "150%", "100%"]),
    row(13, "graphics", "vignette", Look, Any, "on", &["off", "on"]),
    row(14, "graphics", "depth_of_field", Look, Any, "on", &["off", "on"]),
    row(15, "graphics", "sharpening", Look, Any, "0", &["0.3", "0.2", "0.5", "0.4", "0.1", "0.6", "0.7", "0.8", "0.9", "1", "0"]),
    row(16, "graphics", "fg_backend", Look, Any, "auto", &["off", "dlss_streamline", "dlss_ngx", "fsr", "xess", "mvfg", "auto"]),
    row(17, "suspect", "host_ray_tracing", Look, Rays, "hardware", &["off", "hardware"]),
    row(18, "graphics", "dlss_preset", Look, Rtx, "default", &["k", "j", "l", "m", "default"]),
    row(19, "suspect", "dark_edges", Look, Any, "default", &["off", "on", "default"]),
    row(20, "graphics", "rr_mode", Look, Rtx, "default", &["native", "quality", "balanced", "perf", "ultra-perf", "default"]),
    row(21, "graphics", "aim_vignette", Look, Any, "on", &["off", "on"]),
    row(22, "suspect", "anisotropy", Look, Any, "default", &["16x", "8x", "4x", "2x", "default"]),
    row(23, "suspect", "picture_mode", Look, Any, "custom", &["series-s-upscaled", "series-s", "1080p-to-1440p", "1080p-upscaled", "native-1440p", "series-x", "ps5-pro", "custom"]),
    row(24, "meta", "console", Look, Any, "series-x", &["series-s", "series-x"]),
    row(25, "graphics", "rt_ultra", Look, Rays, "off", &["crisp", "auto", "max", "raw", "rr", "off"]),
    row(26, "graphics", "view_distance", Look, Any, "1", &["0.75", "1.25", "1.5", "1"]),
    row(27, "graphics", "heatwave", Look, Any, "on", &["off", "on"]),
    row(28, "graphics", "texture_bias", Look, Any, "auto", &["nyquist", "crisp", "0", "0.25", "0.5", "0.75", "1", "1.25", "1.5", "2", "auto"]),
    row(29, "suspect", "monitor", Monitor, Any, "off", &["compact", "advanced", "developer", "off"]),
    row(30, "graphics", "directional_shadow_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(31, "graphics", "local_shadow_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(32, "graphics", "reflection_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(33, "graphics", "volumetrics_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(34, "graphics", "water_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(35, "graphics", "soft_shadows", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(36, "graphics", "lod_scale", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(37, "graphics", "sharpen_mode", Look, Any, "cas", &["nis", "rcas", "cas"]),
    row(38, "graphics", "motion_blur_scale", Look, Any, "1", &["0.25", "0.5", "0.75", "1.5", "2", "1"]),
    row(39, "display", "exposure", Look, Any, "default", &["-2.0", "-1.5", "-1.0", "-0.75", "-0.5", "-0.25", "0.0", "+0.25", "+0.5", "+0.75", "+1.0", "+1.5", "+2.0", "default"]),
    row(40, "graphics.game", "rr_preset", Look, Rtx, "default", &["auto", "d", "e", "f", "default"]),
    row(41, "graphics", "rr_raw", Look, Rtx, "off", &["on", "off"]),
    row(42, "graphics", "taa", Look, Any, "default", &["0", "1", "2", "default"]),
    row(43, "graphics", "scaling_mode", Look, Any, "default", &["1/1", "1/2", "2/3", "3/4", "4/5", "5/6", "7/8", "9/10", "11/12", "14/15", "29/30", "default"]),
    row(44, "suspect", "monitor_corner", Monitor, Any, "top-left", &["top-center", "top-right", "bottom-left", "bottom-right", "top-left"]),
    row(45, "suspect", "monitor_scale", Monitor, Any, "100%", &["75%", "125%", "150%", "200%", "100%"]),
    row(46, "suspect", "monitor_opacity", Monitor, Any, "85%", &["50%", "60%", "70%", "95%", "100%", "85%"]),
    row(47, "graphics.game", "hud_scale", Hud, Any, "default", &["50%", "75%", "100%", "125%", "150%", "default"]),
    row(48, "graphics.game", "hud_placement", Hud, Any, "default", &["centered", "screen edges", "default"]),
    row(49, "graphics", "ui_half", Hud, Any, "default", &["off", "default"]),
    row(50, "graphics", "fg_camera", Look, Rtx, "projection", &["synced", "real", "projection"]),
    row(51, "graphics", "aniso_16", Look, Any, "on", &["off", "on"]),
    row(52, "graphics", "hair_tile_shadows", Look, Any, "on", &["off", "on"]),
    row(53, "graphics", "tree_tessellation", Look, Any, "off", &["on", "off"]),
    row(54, "graphics", "motion_blur_limit", Look, Any, "16", &["4", "8", "12", "24", "32", "16"]),
    row(55, "graphics", "rt_gi_ultra", Look, Rays, "off", &["on", "off"]),
    row(56, "graphics", "frame_warp_with_fg", Look, Any, "off", &["on", "off"]),
    row(57, "graphics", "weather_fix", Look, Any, "on", &["off", "on"]),
    row(58, "graphics", "rain_fix", Look, Any, "on", &["off", "on"]),
    row(59, "graphics", "water_disturber_order", Look, Any, "on", &["off", "on"]),
    row(60, "suspect", "frame_warp_reach", Look, Any, "1.9", &["1.0", "1.5", "2.5", "3.0", "4.0", "1.9"]),
    row(61, "suspect", "monitor_gpu", Monitor, Any, "on", &["off", "on"]),
    row(62, "suspect", "monitor_cpu", Monitor, Any, "on", &["off", "on"]),
    row(63, "suspect", "monitor_memory", Monitor, Any, "on", &["off", "on"]),
    row(64, "suspect", "monitor_sensors", Monitor, Any, "on", &["off", "on"]),
    row(65, "suspect", "monitor_graph", Monitor, Any, "on", &["off", "on"]),
    row(66, "suspect", "monitor_modes", Monitor, Any, "on", &["off", "on"]),
    row(67, "raw_block", "ambient_lighting_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(68, "raw_block", "global_illumination_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(69, "raw_block", "lighting_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(70, "raw_block", "mirror_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(71, "raw_block", "particle_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(72, "raw_block", "subsurface_scatter_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(73, "raw_block", "tessellation", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(74, "raw_block", "texture_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(75, "raw_block", "async_compute_enabled", Look, Any, "default", &["off", "on", "default"]),
    row(76, "raw_block", "alpha_transmission", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(77, "raw_block", "bvh_quality", Look, Rays, "default", &["low", "medium", "high", "ultra", "ultra+", "default"]),
    row(78, "raw_block", "damage_models_enabled", Look, Any, "default", &["off", "on", "default"]),
    row(79, "raw_block", "decal_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(80, "raw_block", "decoration_resolution_shift", Look, Any, "default", &["0", "1", "2", "3", "default"]),
    row(81, "raw_block", "deepsurface_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(82, "raw_block", "directional_screen_space_shadow_quality", Look, Any, "default", &["0", "1", "2", "3", "default"]),
    row(83, "raw_block", "fur_display_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(84, "raw_block", "grass_lod", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(85, "raw_block", "hair_gpu_memory_budget", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(86, "raw_block", "hair_simulation_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(87, "raw_block", "tex_lod_scale_global", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(88, "raw_block", "tex_lod_scale_mat_high", Look, Any, "default", &["0.0625", "0.125", "0.1875", "0.25", "0.375", "0.5", "1", "default"]),
    row(89, "raw_block", "tex_lod_scale_mat_med", Look, Any, "default", &["0.125", "0.25", "0.375", "0.5", "0.75", "1", "2", "default"]),
    row(90, "raw_block", "tex_lod_scale_mat_low", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(91, "raw_block", "tex_lod_scale_buildings", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(92, "raw_block", "tex_lod_scale_objects", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(93, "raw_block", "tex_lod_scale_hd", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(94, "raw_block", "tex_lod_scale_orphan_hd", Look, Any, "default", &["0.25", "0.5", "0.75", "1", "1.5", "2", "4", "default"]),
    row(95, "raw_block", "tex_lod_scale_lod", Look, Any, "default", &["0.5", "1", "1.5", "2", "3", "4", "8", "default"]),
    row(96, "raw_block", "tex_lod_scale_slod1", Look, Any, "default", &["1", "2", "3", "4", "6", "8", "16", "default"]),
    row(97, "raw_block", "tex_lod_scale_slod2", Look, Any, "default", &["2", "4", "6", "8", "12", "16", "32", "default"]),
    row(98, "raw_block", "tex_lod_scale_slod3", Look, Any, "default", &["4", "8", "12", "16", "24", "32", "64", "default"]),
    row(99, "raw_block", "tex_lod_scale_slod4", Look, Any, "default", &["8", "16", "24", "32", "48", "64", "128", "default"]),
    row(100, "raw_block", "small_cull_threshold", Look, Any, "default", &["0", "0.5", "1", "2", "4", "default"]),
    row(101, "raw_block", "max_tex_upgrades_per_frame", Look, Any, "default", &["1", "2", "5", "10", "20", "40", "default"]),
    row(102, "raw_block", "texture_streaming_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(103, "raw_block", "lens_flares_screen_res_div_exponent", Look, Any, "default", &["0", "1", "2", "3", "4", "default"]),
    row(104, "raw_block", "particle_lighting_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(105, "raw_block", "ped_max_texture_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(106, "raw_block", "ped_prop_max_texture_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(107, "raw_block", "pom_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(108, "raw_block", "rt_directional_shadows", Look, Rays, "default", &["low", "medium", "high", "ultra", "default"]),
    row(109, "raw_block", "rt_local_shadows", Look, Rays, "default", &["low", "medium", "high", "ultra", "default"]),
    row(110, "raw_block", "rt_lod_light_shadows", Look, Rays, "default", &["off", "on", "default"]),
    row(111, "raw_block", "rt_dynamic_shadows", Look, Rays, "default", &["off", "on", "default"]),
    row(112, "raw_block", "shadow_alpha_shadow_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(113, "raw_block", "shadow_alpha_tinted_shadows", Look, Any, "default", &["off", "on", "default"]),
    row(114, "raw_block", "shadow_grass_shadows", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(115, "raw_block", "shadow_long_shadows", Look, Any, "default", &["off", "on", "default"]),
    row(116, "raw_block", "shadow_particle_shadows", Look, Any, "default", &["off", "on", "default"]),
    row(117, "raw_block", "ssro_sample_count", Look, Any, "default", &["1", "2", "4", "8", "default"]),
    row(118, "raw_block", "transfer_queues_enabled", Look, Any, "default", &["off", "on", "default"]),
    row(119, "raw_block", "tree_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(120, "raw_block", "imposter_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(121, "raw_block", "vehicle_lod_bias", Look, Any, "default", &["-1", "-0.5", "0", "0.5", "1", "default"]),
    row(122, "raw_block", "vehicle_max_texture_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(123, "raw_block", "vehicle_hd_count", Look, Any, "default", &["0", "1", "2", "3", "4", "6", "8", "default"]),
    row(124, "raw_block", "volumetrics_lighting_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(125, "raw_block", "volumetrics_raymarch_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(126, "raw_block", "volumetrics_raymarch_resolution_unclamped", Look, Any, "default", &["off", "on", "default"]),
    row(127, "raw_block", "water_lighting_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(128, "raw_block", "water_reflection_res_x", Look, Any, "default", &["256", "512", "1024", "2048", "default"]),
    row(129, "raw_block", "water_reflection_res_y", Look, Any, "default", &["128", "256", "512", "1024", "default"]),
    row(130, "raw_block", "water_reflection_ssr", Look, Any, "default", &["off", "on", "default"]),
    row(131, "raw_block", "water_simulation_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(132, "raw_block", "water_surface_wave_sim_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(133, "raw_block", "water_tessellation_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(134, "raw_block", "weapon_max_texture_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(135, "raw_block", "world_height_shadow_quality", Look, Any, "default", &["0", "1", "2", "3", "default"]),
    row(136, "raw_block", "map_msaa", Look, Any, "default", &["off", "on", "default"]),
    row(137, "raw_block", "vrs_enabled", Look, Any, "default", &["off", "on", "default"]),
    row(138, "raw_block", "timecycle_quality", Look, Any, "default", &["low", "medium", "high", "ultra", "default"]),
    row(139, "raw_block", "manual_mip_bias", Look, Any, "default", &["-2", "-1", "-0.5", "0", "0.5", "1", "default"]),
];

#[rustfmt::skip]
pub const STARTS: &[Start] = &[
    // 0
    ("defaults", &[]),
    // 1
    ("ps5_pro", &[(1, "balanced"), (3, "2x"), (5, "on"), (10, "reflex_boost"), (25, "crisp"), (30, "high"), (31, "medium"), (32, "high"), (33, "high"), (34, "high"), (35, "high"), (41, "on"), (68, "high"), (69, "high"), (70, "high"), (71, "high"), (72, "high"), (73, "high"), (74, "high"), (75, "off"), (77, "ultra"), (78, "on"), (79, "high"), (80, "0"), (81, "high"), (82, "2"), (83, "high"), (85, "high"), (86, "high"), (101, "20"), (102, "high"), (105, "ultra"), (106, "ultra"), (107, "high"), (108, "low"), (110, "on"), (111, "on"), (112, "high"), (113, "on"), (114, "high"), (115, "on"), (116, "on"), (122, "ultra"), (123, "2"), (124, "medium"), (126, "on"), (127, "high"), (131, "high"), (132, "high"), (134, "high"), (136, "on"), (137, "off"), (138, "medium")]),
    // 2
    ("series_x", &[(3, "2x"), (10, "reflex_boost")]),
    // 3
    ("series_s", &[(1, "balanced"), (3, "2x"), (24, "series-s")]),
    // 4
    ("low_spec_8gb", &[(3, "2x"), (24, "series-s")]),
    // 5
    ("high_end_pc", &[(1, "balanced"), (3, "2x"), (5, "on"), (10, "reflex_boost"), (25, "crisp"), (30, "ultra"), (31, "ultra"), (32, "ultra"), (33, "ultra"), (34, "high"), (35, "ultra"), (41, "on"), (68, "high"), (69, "ultra"), (70, "ultra"), (71, "ultra"), (72, "ultra"), (73, "ultra"), (74, "ultra"), (75, "off"), (77, "ultra+"), (78, "on"), (79, "ultra"), (80, "0"), (81, "high"), (82, "3"), (83, "ultra"), (85, "ultra"), (86, "ultra"), (87, "4"), (88, "1"), (89, "2"), (90, "2"), (91, "2"), (92, "2"), (93, "4"), (94, "4"), (95, "8"), (96, "16"), (97, "32"), (98, "64"), (99, "128"), (100, "4"), (101, "40"), (102, "ultra"), (105, "ultra"), (106, "ultra"), (107, "ultra"), (108, "low"), (110, "on"), (111, "on"), (112, "high"), (113, "on"), (114, "ultra"), (115, "on"), (116, "on"), (117, "8"), (121, "-0.5"), (122, "ultra"), (123, "8"), (124, "ultra"), (126, "on"), (127, "ultra"), (131, "ultra"), (132, "ultra"), (133, "ultra"), (134, "ultra"), (136, "on"), (137, "off"), (138, "ultra"), (139, "0")]),
    // 6
    ("series-s-upscaled", &[(23, "series-s-upscaled"), (24, "series-s")]),
    // 7
    ("series-s", &[(2, "off"), (23, "series-s"), (24, "series-s")]),
    // 8
    ("1080p-to-1440p", &[(2, "off"), (23, "1080p-to-1440p"), (43, "3/4")]),
    // 9
    ("1080p-upscaled", &[(1, "ultra-quality"), (23, "1080p-upscaled")]),
    // 10
    ("native-1440p", &[(2, "off"), (23, "native-1440p"), (43, "1/1")]),
    // 11
    ("series-x", &[(2, "off"), (23, "series-x")]),
    // 12
    ("ps5-pro", &[(23, "ps5-pro"), (68, "high"), (77, "ultra"), (108, "high"), (109, "high"), (110, "on"), (112, "high")]),
    // 13
    ("high_end_pc", &[(1, "balanced"), (3, "2x"), (5, "on"), (10, "reflex_boost"), (25, "crisp"), (30, "ultra"), (31, "ultra"), (32, "ultra"), (33, "ultra"), (34, "high"), (35, "ultra"), (41, "on"), (68, "high"), (69, "ultra"), (70, "ultra"), (71, "ultra"), (72, "ultra"), (73, "ultra"), (74, "ultra"), (75, "off"), (77, "ultra+"), (78, "on"), (79, "ultra"), (80, "0"), (81, "high"), (82, "3"), (83, "ultra"), (85, "ultra"), (86, "ultra"), (87, "4"), (88, "1"), (89, "2"), (90, "2"), (91, "2"), (92, "2"), (93, "4"), (94, "4"), (95, "8"), (96, "16"), (97, "32"), (98, "64"), (99, "128"), (101, "40"), (102, "ultra"), (105, "ultra"), (106, "ultra"), (107, "ultra"), (108, "low"), (110, "on"), (111, "on"), (112, "high"), (113, "on"), (114, "ultra"), (115, "on"), (116, "on"), (117, "8"), (121, "-0.5"), (122, "ultra"), (123, "8"), (124, "ultra"), (126, "on"), (127, "ultra"), (131, "ultra"), (132, "ultra"), (133, "ultra"), (134, "ultra"), (136, "on"), (137, "off"), (138, "ultra")]),
    // 14
    ("best_picture", &[(5, "on"), (10, "reflex_boost"), (25, "crisp"), (30, "high"), (31, "medium"), (32, "high"), (35, "high"), (67, "high"), (68, "high"), (69, "high"), (70, "high"), (71, "high"), (72, "high"), (73, "high"), (77, "high"), (78, "on"), (79, "high"), (80, "0"), (81, "high"), (82, "2"), (83, "high"), (85, "high"), (86, "high"), (101, "20"), (102, "high"), (104, "medium"), (106, "ultra"), (108, "low"), (109, "high"), (110, "on"), (111, "on"), (112, "high"), (113, "on"), (114, "high"), (116, "on"), (119, "high"), (120, "high"), (122, "ultra"), (123, "2"), (124, "high"), (125, "high"), (126, "off"), (127, "high"), (131, "high"), (132, "high"), (133, "high"), (134, "high"), (137, "off"), (138, "high")]),
    // 15
    ("best_picture_10gb", &[(3, "2x"), (5, "on"), (10, "reflex_boost"), (25, "crisp"), (26, "1.25"), (30, "ultra"), (31, "ultra"), (32, "ultra"), (35, "ultra"), (41, "on"), (67, "ultra"), (68, "high"), (69, "ultra"), (70, "ultra"), (71, "ultra"), (72, "ultra"), (73, "ultra"), (77, "ultra"), (78, "on"), (79, "ultra"), (80, "0"), (81, "high"), (82, "3"), (83, "ultra"), (85, "ultra"), (86, "ultra"), (88, "0.5"), (89, "1"), (90, "2"), (91, "2"), (92, "2"), (93, "2"), (94, "2"), (95, "4"), (96, "8"), (97, "16"), (98, "32"), (99, "64"), (101, "40"), (102, "ultra"), (104, "high"), (106, "ultra"), (108, "low"), (109, "high"), (110, "on"), (111, "on"), (112, "high"), (113, "on"), (114, "ultra"), (116, "on"), (119, "ultra"), (120, "ultra"), (121, "-0.5"), (122, "ultra"), (123, "4"), (124, "ultra"), (125, "ultra"), (126, "on"), (127, "ultra"), (131, "ultra"), (132, "ultra"), (133, "ultra"), (134, "ultra"), (137, "off"), (138, "ultra")]),
    // 16
    ("best_picture_16gb", &[(3, "2x"), (5, "on"), (10, "reflex_boost"), (25, "crisp"), (26, "1.5"), (30, "ultra"), (31, "ultra"), (32, "ultra"), (35, "ultra"), (41, "on"), (55, "on"), (67, "ultra"), (68, "ultra"), (69, "ultra"), (70, "ultra"), (71, "ultra"), (72, "ultra"), (73, "ultra"), (77, "ultra+"), (78, "on"), (79, "ultra"), (80, "0"), (81, "high"), (82, "3"), (83, "ultra"), (85, "ultra"), (86, "ultra"), (88, "1"), (89, "2"), (90, "4"), (91, "4"), (92, "4"), (93, "4"), (94, "4"), (95, "8"), (96, "16"), (97, "32"), (98, "64"), (99, "128"), (101, "40"), (102, "ultra"), (104, "ultra"), (106, "ultra"), (108, "low"), (109, "high"), (110, "on"), (111, "on"), (112, "high"), (113, "on"), (114, "ultra"), (116, "on"), (119, "ultra"), (120, "ultra"), (121, "-0.5"), (122, "ultra"), (123, "8"), (124, "ultra"), (125, "ultra"), (126, "on"), (127, "ultra"), (131, "ultra"), (132, "ultra"), (133, "ultra"), (134, "ultra"), (137, "off"), (138, "ultra")]),
];

pub const CLEARS: &[Clear] = &[
    // suspect.ray_tracing = lite or off: rt_directional_shadows, rt_local_shadows, rt_lod_light_shadows, rt_dynamic_shadows, bvh_quality
    (4, &[0, 1], &[108, 109, 110, 111, 77]),
    // suspect.fps_mode = on or max: local_shadow_quality, reflection_quality, mirror_quality
    (7, &[0, 1], &[31, 32, 70]),
];

/// The options no code carries, by the reason. Every option is in `ROWS` or here.
#[rustfmt::skip]
pub const NOT_SHARED: &[(&str, &[&str])] = &[
    ("derived after applying (detect_active_preset)", &[
        "meta.profile",
    ]),
    ("names a screen of this PC", &[
        "display.monitor",
    ]),
    ("what the player owns and has installed", &[
        "addons.ultimate_edition", "addons.vice_city_pack",
    ]),
    ("free text; what is installed", &[
        "addons.extra_ids",
    ]),
    ("the player's language", &[
        "ui.language",
    ]),
    ("the launcher's own update settings", &[
        "updates.check_on_startup", "updates.channel",
    ]),
    ("megabytes of this PC's card", &[
        "graphics.card_budget", "suspect.kept_textures_mb",
    ]),
    ("megabytes of this PC's RAM", &[
        "suspect.inflate_cache_mb",
    ]),
    ("goes by this PC's card and firmware (Resizable BAR)", &[
        "graphics.nvapi_cvv",
    ]),
    ("goes with a DLL and a card of this PC", &[
        "graphics.mfg_unlocker",
    ]),
    ("goes by the card generation", &[
        "graphics.dlss_nr_build",
    ]),
    ("needs files beside the program that others may not have", &[
        "suspect.neural_rendering_route",
    ]),
    ("taste of the start, not of the picture", &[
        "graphics.movies",
    ]),
    ("how long this PC may take to start", &[
        "graphics.prewarm_tier",
    ]),
    ("a workaround for faults of one PC", &[
        "graphics.shader_replace",
    ]),
    ("publishes on Discord what is played: the player decides", &[
        "suspect.discord_presence",
    ]),
    ("a sound output is personal", &[
        "suspect.audio_output",
    ]),
    ("key binding; the menu would stop opening where the player expects", &[
        "suspect.menu_key",
    ]),
    ("key binding", &[
        "suspect.monitor_key", "suspect.compare_key", "suspect.native_shoulder_key", "suspect.native_dive_key", "suspect.native_throw_key",
        "suspect.native_vehicle_aim_key",
    ]),
    ("key bindings; custom ones live in [controls.bindings]", &[
        "controls.preset",
    ]),
    ("could leave the receiver without keyboard and mouse", &[
        "controls.kbm_enabled",
    ]),
    ("an accessibility need of the player", &[
        "ui.reduce_motion",
    ]),
    ("not drawn any more", &[
        "ui.perf_overlay", "ui.perf_overlay_style", "ui.panel_corner", "ui.hud_specs",
    ]),
    ("a hint shown once", &[
        "ui.boot_hint",
    ]),
    ("notices are personal", &[
        "achievements.enabled",
    ]),
    ("retired: one value", &[
        "graphics.rr_rt_blend",
    ]),
    ("changes nothing in this engine", &[
        "ui.shader_toast",
    ]),
    ("how this PC's memory is managed", &[
        "graphics.stream_budget", "graphics.low_memory", "graphics.vram_limit", "suspect.vram_zones", "suspect.texture_thinning",
    ]),
    ("DLSS 5: needs files of this PC and is not right for everybody yet", &[
        "graphics.dlss_nr", "graphics.dlss_nr_intensity", "graphics.dlss_nr_structure", "graphics.dlss_nr_tone", "graphics.dlss_nr_skin",
        "suspect.neural_rendering_scale", "suspect.neural_rendering_place", "suspect.neural_rendering_style",
    ]),
    ("the title has no reader for it", &[
        "raw_block.desired_fps", "raw_block.graphics_quality_preset", "raw_block.sharpen_intensity",
    ]),
    ("follows the screen of this PC (later version)", &[
        "display.resolution", "display.window_mode", "display.frame_rate", "display.vsync", "display.hdr",
        "suspect.ultrawide", "display.gamma", "display.frame_pacing", "display.no_tearing", "display.sync_interval",
        "display.background_fps", "display.hdr_auto", "display.hdr_tonemap", "display.hdr_peak_nits", "display.hdr_paper_white",
        "display.hdr_brightness", "suspect.hdr_with_windows", "suspect.game_hdr_peak", "suspect.game_hdr_black_level", "suspect.game_hdr_brightness",
    ]),
    ("the controller is personal (later version)", &[
        "controls.keyboard_driving", "controls.mixed_input", "controls.prompts", "controls.first_person", "controls.pad_first_person",
        "controls.ds_haptics", "controls.ds_ps5_feel", "controls.ds_haptics_gain", "controls.ds_triggers", "controls.ds_trigger_strength",
        "controls.ds_trigger_rumble", "controls.ds_speaker", "controls.ds_speaker_gain", "controls.ds_police_radio", "controls.ds_lightbar",
        "controls.ds_touchpad_map", "ui.pad_chord", "controls.first_person_fov", "suspect.ds_effects", "suspect.ds_lightbar_color",
        "suspect.ds_strength_left", "suspect.ds_strength_right", "suspect.left_stick_sensitivity", "suspect.left_stick_curve", "suspect.right_stick_sensitivity",
        "suspect.right_stick_curve", "suspect.pad_a", "suspect.pad_b", "suspect.pad_x", "suspect.pad_y",
        "suspect.pad_lb", "suspect.pad_rb", "suspect.pad_ls", "suspect.pad_rs", "suspect.pad_view",
        "suspect.pad_menu", "suspect.pad_up", "suspect.pad_down", "suspect.pad_left", "suspect.pad_right",
        "suspect.native_actions", "suspect.native_wheel",
    ]),
];
