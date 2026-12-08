using System.IO.Compression;
using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Management;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;


// Startup-only choices removed from F1. Every key here is consumed by the
// released engine; the menu and the argument builder share this whitelist.
internal sealed class ViOptionSpec
{
    internal readonly string Key, Label, Group, Default, LegacyEmpty, Help;
    internal readonly string[] Values, Labels;
    internal ViOptionSpec(string key, string label, string group, string initial, string empty,
        string help, params string[] choices)
    {
        Key = key; Label = label; Group = group; Default = initial; LegacyEmpty = empty; Help = help;
        Values = new string[choices.Length / 2]; Labels = new string[Values.Length];
        for (int i = 0; i < Values.Length; ++i) { Values[i] = choices[i * 2]; Labels[i] = choices[i * 2 + 1]; }
    }
    internal string Normalize(string value, bool legacy)
    {
        if (value == null) return Default;
        if (legacy && value.Length == 0) value = LegacyEmpty;
        return Array.IndexOf(Values, value) >= 0 ? value : Default;
    }
    private static ViOptionSpec Toggle(string key, string label, string group, bool initial, bool empty, string help)
    {
        return new ViOptionSpec(key, label, group, initial ? "1" : "0", empty ? "1" : "0", help,
            "1", "On", "0", "Off");
    }
    private static ViOptionSpec Stage(string key, string label, string help)
    {
        return new ViOptionSpec(key, label, "Performance", "2", "0", help,
            "2", "Stage 2 (default)", "1", "Stage 1", "0", "Off");
    }
    internal static readonly ViOptionSpec[] All = {
        new ViOptionSpec("VI_NATIVE_lighting_quality","Lighting quality","Lighting & reflections","high","default","Quality of the lighting. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_alpha_transmission","Light through thin surfaces","Lighting & reflections","low","default","Quality of light through thin surfaces (leaves, cloth). Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_timecycle_quality","Time-of-day quality","Lighting & reflections","low","default","Quality of the time-of-day effects. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_ssro_sample_count","Screen-space samples","Lighting & reflections","1","default","Samples of the screen-space reflection and occlusion. Native experimental graphics setting; changes take effect on next launch.","default","Game default","1","1","2","2","4","4","8","8"),
        new ViOptionSpec("VI_NATIVE_directional_screen_space_shadow_quality","Sun screen-space shadows","Shadows & ray tracing","0","default","Quality of the sun's screen-space shadows. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0","0","1","1","2","2","3","3"),
        new ViOptionSpec("VI_NATIVE_shadow_alpha_shadow_quality","See-through shadow quality","Shadows & ray tracing","low","default","Quality of shadows of see-through surfaces. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_shadow_alpha_tinted_shadows","Tinted see-through shadows","Shadows & ray tracing","default","default","Tinted shadows of see-through surfaces. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_shadow_grass_shadows","Grass shadows","Shadows & ray tracing","low","default","Quality of grass shadows. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_shadow_long_shadows","Long shadows","Shadows & ray tracing","off","default","Long shadows. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_shadow_particle_shadows","Particle shadows","Shadows & ray tracing","default","default","Shadows of particles. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_world_height_shadow_quality","Height-map shadow quality","Shadows & ray tracing","0","default","Quality of the world height-map shadows. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0","0","1","1","2","2","3","3"),
        new ViOptionSpec("VI_NATIVE_bvh_quality","Ray-tracing structure quality","Shadows & ray tracing","low","default","Quality of the ray-tracing structures. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_rt_directional_shadows","Ray-traced sun shadows","Shadows & ray tracing","low","default","Ray-traced shadows of the sun. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_rt_local_shadows","Ray-traced local shadows","Shadows & ray tracing","low","default","Ray-traced shadows of local lights. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_rt_lod_light_shadows","Ray-traced distant lights","Shadows & ray tracing","off","default","Ray-traced shadows of distant lights. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_rt_dynamic_shadows","Ray-traced moving shadows","Shadows & ray tracing","on","default","Ray-traced shadows of moving objects. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_texture_streaming_quality","Texture streaming quality","Textures & streaming","default","default","Quality of texture streaming. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_texture_upgrades_a_frame","Texture upgrades a frame","Textures & streaming","default","default","Texture detail upgrades the streamer makes a frame at most. Native experimental graphics setting; changes take effect on next launch.","default","Game default","1","1","2","2","5","5","10","10","20","20","40","40"),
        new ViOptionSpec("VI_NATIVE_people_texture_limit","People texture limit","Textures & streaming","default","default","Highest texture quality of people. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_people_props_texture_limit","People props texture limit","Textures & streaming","default","default","Highest texture quality of people's props. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_vehicle_texture_limit","Vehicle texture limit","Textures & streaming","default","default","Highest texture quality of vehicles. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_weapon_texture_limit","Weapon texture limit","Textures & streaming","default","default","Highest texture quality of weapons. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_texture_distance_all","Texture distance, all","Textures & streaming","default","default","Texture detail distance scale, all textures. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_texture_distance_high_mat","Texture distance, high mat.","Textures & streaming","default","default","Texture detail distance scale, high-detail materials. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.0625","0.0625","0.125","0.125","0.1875","0.1875","0.25","0.25","0.375","0.375","0.5","0.5","1","1"),
        new ViOptionSpec("VI_NATIVE_texture_distance_medium_mat","Texture distance, medium mat.","Textures & streaming","default","default","Texture detail distance scale, medium-detail materials. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.125","0.125","0.25","0.25","0.375","0.375","0.5","0.5","0.75","0.75","1","1","2","2"),
        new ViOptionSpec("VI_NATIVE_texture_distance_low_mat","Texture distance, low mat.","Textures & streaming","default","default","Texture detail distance scale, low-detail materials. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_texture_distance_buildings","Texture distance, buildings","Textures & streaming","default","default","Texture detail distance scale, buildings. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_texture_distance_objects","Texture distance, objects","Textures & streaming","default","default","Texture detail distance scale, objects. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_texture_distance_hd_models","Texture distance, HD models","Textures & streaming","default","default","Texture detail distance scale, high-detail models. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_texture_distance_lone_hd","Texture distance, lone HD","Textures & streaming","default","default","Texture detail distance scale, high-detail models without a parent. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_texture_distance_distant","Texture distance, distant","Textures & streaming","default","default","Texture detail distance scale, distant models. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.5","0.5","1","1","1.5","1.5","2","2","3","3","4","4","8","8"),
        new ViOptionSpec("VI_NATIVE_texture_distance_far_1","Texture distance, far 1","Textures & streaming","default","default","Texture detail distance scale, far models, level 1. Native experimental graphics setting; changes take effect on next launch.","default","Game default","1","1","2","2","3","3","4","4","6","6","8","8","16","16"),
        new ViOptionSpec("VI_NATIVE_texture_distance_far_2","Texture distance, far 2","Textures & streaming","default","default","Texture detail distance scale, far models, level 2. Native experimental graphics setting; changes take effect on next launch.","default","Game default","2","2","4","4","6","6","8","8","12","12","16","16","32","32"),
        new ViOptionSpec("VI_NATIVE_texture_distance_far_3","Texture distance, far 3","Textures & streaming","default","default","Texture detail distance scale, far models, level 3. Native experimental graphics setting; changes take effect on next launch.","default","Game default","4","4","8","8","12","12","16","16","24","24","32","32","64","64"),
        new ViOptionSpec("VI_NATIVE_texture_distance_far_4","Texture distance, far 4","Textures & streaming","default","default","Texture detail distance scale, far models, level 4. Native experimental graphics setting; changes take effect on next launch.","default","Game default","8","8","16","16","24","24","32","32","48","48","64","64","128","128"),
        new ViOptionSpec("VI_NATIVE_tessellation","Tessellation","Geometry & detail","low","default","Tessellation level. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_grass_lod","Grass detail distance","Geometry & detail","0.5","default","Distance scale of grass detail. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_object_detail_distance","Object detail distance","Geometry & detail","0.5","default","Distance scale of object detail. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_small_cull_threshold","Small object cull size","Geometry & detail","2","default","Size under which small objects are not drawn. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0","0","0.5","0.5","1","1","2","2","4","4"),
        new ViOptionSpec("VI_NATIVE_tree_quality","Tree quality","Geometry & detail","low","default","Quality of trees. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_tree_tessellation_enabled","Tree tessellation","Geometry & detail","off","default","Tessellation of trees. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_imposter_quality","Imposter quality","Geometry & detail","low","default","Quality of imposters (flat stand-ins for distant objects). Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_vehicle_lod_bias","Vehicle detail bias","Geometry & detail","default","default","Detail bias of vehicles. Native experimental graphics setting; changes take effect on next launch.","default","Game default","-1","-1","-0.5","-0.5","0","0","0.5","0.5","1","1"),
        new ViOptionSpec("VI_NATIVE_vehicle_hd_count","High-detail vehicles","Geometry & detail","default","default","Vehicles in high detail at once. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0","0","1","1","2","2","3","3","4","4","6","6","8","8"),
        new ViOptionSpec("VI_NATIVE_pom_quality","Parallax occlusion quality","Geometry & detail","low","default","Quality of parallax occlusion mapping. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_decal_quality","Decal quality","Geometry & detail","low","default","Quality of decals. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_fur_display_quality","Fur display quality","Geometry & detail","low","default","Quality of fur. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_hair_gpu_memory_budget","Hair memory budget","Geometry & detail","low","default","Memory budget of hair on the card. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_hair_simulation_quality","Hair simulation quality","Geometry & detail","low","default","Quality of the hair simulation. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_particle_quality","Particle quality","Water & effects","low","default","Quality of particles. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_volumetrics_quality","Volumetrics quality","Water & effects","low","default","Quality of volumetric effects (fog, light shafts). Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_water_quality","Water quality","Water & effects","low","default","Quality of water. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_water_reflection_res_x","Water reflection width","Water & effects","256","default","Width of the water reflection. Native experimental graphics setting; changes take effect on next launch.","default","Game default","256","256","512","512","1024","1024","2048","2048"),
        new ViOptionSpec("VI_NATIVE_water_reflection_res_y","Water reflection height","Water & effects","128","default","Height of the water reflection. Native experimental graphics setting; changes take effect on next launch.","default","Game default","128","128","256","256","512","512","1024","1024"),
        new ViOptionSpec("VI_NATIVE_water_reflection_ssr","Water screen-space reflection","Water & effects","on","default","Screen-space reflections on water. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_water_surface_wave_sim_quality","Water wave simulation","Water & effects","low","default","Quality of the water surface wave simulation. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_water_tessellation_quality","Water tessellation","Water & effects","low","default","Tessellation of water. Native experimental graphics setting; changes take effect on next launch.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_lens_flares_screen_res_div_exponent","Lens flare resolution shift","Water & effects","default","default","Resolution of lens flares, as a power-of-two division of the screen. Native experimental graphics setting; changes take effect on next launch.","default","Game default","0","0","1","1","2","2","3","3","4","4"),
        new ViOptionSpec("VI_NATIVE_map_msaa","Map multisampling","Water & effects","off","default","Multisampling of the map. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_vrs_enabled","Variable-rate shading","Water & effects","on","default","Variable-rate shading. Native experimental graphics setting; changes take effect on next launch.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_gamma","Gamma","Display","default","default","The picture's gamma, 2.4 at the title's default of 15 (gamma x 0.0533 + 1.6).","default","Game default","0","0","1","1","2","2","3","3","4","4","5","5","6","6","7","7","8","8","9","9","10","10","11","11","12","12","13","13","14","14","15","15","16","16","17","17","18","18","19","19","20","20","21","21","22","22","23","23","24","24","25","25","26","26","27","27","28","28","29","29","30","30"),
        new ViOptionSpec("VI_NATIVE_language","Language","Display","default","default","Display language for the menu, performance overlay and advisor. Takes effect immediately.","default","Game default","en","en","de","de","fr","fr","pl","pl","tr","tr","zh-CN","zh-CN","zh-TW","zh-TW","es","es","pt-BR","pt-BR","ru","ru","it","Italiano"),
        new ViOptionSpec("VI_NATIVE_upscaler_sharpening","Upscaler sharpening","Display","0.2","default","Sharpening of the upscaled picture: FSR's own under FSR, NVIDIA Image Scaling's under DLSS, none with the title's own upscaler. DittoSR sharpens by its own dittosr.ini (sharpness). The title's own sharpening never runs with an upscaler.","default","Game default","off","off","0.1","0.1","0.2","0.2","0.3","0.3","0.4","0.4","0.5","0.5","0.6","0.6","0.7","0.7","0.8","0.8","0.9","0.9","1","1"),
        new ViOptionSpec("VI_NATIVE_motion_blur_limit","Motion blur limit","Effects","default","default","Longest blur, the limit of the motion blur's length (the title's default is 16).","default","Game default","4","4","8","8","12","12","16","16","24","24","32","32"),
        new ViOptionSpec("VI_NATIVE_motion_blur_scale","Motion blur scale","Effects","default","default","Strength of the motion blur, a factor on its length (the title's default is 1).","default","Game default","0.25","0.25","0.5","0.5","0.75","0.75","1","1","1.5","1.5","2","2"),
        new ViOptionSpec("VI_NATIVE_texture_level_bias","Texture level bias","Textures & streaming","default","default","Texture level bias added by hand (below 0 sharper, above 0 blurrier).","default","Game default","-2","-2","-1","-1","-0.5","-0.5","0","0","0.5","0.5","1","1"),
        new ViOptionSpec("VI_NATIVE_first_person","First-person view","Controller","off","default","The view from the character's eyes, on foot and driving (the title has it, no control of its reaches it). F7 switches it too. Game build 1.0.2.1 only.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_async_compute_enabled","Asynchronous compute","Performance","on","default","Lets the title run work on its asynchronous compute queue.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_transfer_queues_enabled","Transfer queues","Performance","default","default","Lets the title use its transfer queues.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_damage_models_enabled","Damage models","Geometry & detail","default","default","Damage models of vehicles and objects.","default","Game default","off","off","on","on"),
        new ViOptionSpec("LARP_PANEL_CORNER","Performance overlay position","Display","default","default","Performance panel position; also editable in F1.","default","Game default","top-left","Top left","top-right","Top right","bottom-left","Bottom left","bottom-right","Bottom right"),
        new ViOptionSpec("LARP_PANEL_SCALE","Performance overlay scale","Display","default","default","Panel size in percent.","default","Game default","50","50%","60","60%","70","70%","80","80%","90","90%","100","100%","110","110%","120","120%","130","130%","140","140%","150","150%"),
        new ViOptionSpec("LARP_PANEL_OPACITY","Performance overlay opacity","Display","default","default","Panel background opacity.","default","Game default","0","0%","25","25%","50","50%","75","75%","100","100%"),
        new ViOptionSpec("LARP_PANEL_COLOR","Performance overlay color","Display","default","default","Panel background theme.","default","Game default","black","Black","plum","Plum","graphite","Graphite","navy","Navy","petrol","Petrol","forest","Forest","wine","Wine","violet","Violet","brown","Brown","midnight","Midnight"),
        new ViOptionSpec("LARP_PANEL_SMALL_DETAIL","Compact overlay detail","Display","default","default","Include frame-time details in the small overlay.","default","Game default","0","Off","1","On"),
        new ViOptionSpec("LARP_HDR_PAPER_WHITE","HDR paper white","Display","150","150","SDR UI luminance in HDR mode. Requires Windows HDR.","80","80 nits","100","100 nits","150","150 nits","200","200 nits","250","250 nits","300","300 nits","400","400 nits","500","500 nits"),
        new ViOptionSpec("LARP_HDR_MAX_NITS","HDR peak brightness","Display","default","default","Override peak luminance; default uses the display report.","default","Display default","200","200 nits","400","400 nits","600","600 nits","800","800 nits","1000","1000 nits","1500","1500 nits","2000","2000 nits","4000","4000 nits","10000","10000 nits"),
        Toggle("VI_FULLSCREEN","Borderless fullscreen","Display",true,false,"Native display mode."),
        new ViOptionSpec("VI_DLSS_PRESET","DLSS model","Display","default","default","Native NGX preset.","default","Default","k","K","j","J","m","M","l","L"),
        new ViOptionSpec("VI_MOUSE_CAPTURE","Input source","Input","auto","auto","Select native automatic input, mouse and keyboard, or controller.","auto","Auto","1","Mouse + keyboard","0","Controller"),
        new ViOptionSpec("VI_WHEEL_MODE","Mouse wheel","Input","weapon","weapon","VI scroll opens the weapon wheel; Native uses original cycling.","weapon","VI weapon wheel","native","Native cycling"),
        new ViOptionSpec("LARP_EXPOSURE","Exposure","Lighting","0.0","0.0","Native exposure; no extra lighting effect.","-2.0","-2 EV","-1.5","-1.5 EV","-1.0","-1 EV","-0.75","-0.75 EV","-0.5","-0.5 EV","-0.25","-0.25 EV","0.0","Default","+0.25","+0.25 EV","+0.5","+0.5 EV","+0.75","+0.75 EV","+1.0","+1 EV","+1.5","+1.5 EV","+2.0","+2 EV","default","Game default"),
        new ViOptionSpec("LARP_TEXTURE_DETAIL","Texture detail","Lighting","full","full","Native streamed texture detail.","full","Full","1 level down","One level down","2 levels down","Two levels down","default","Game default"),
        new ViOptionSpec("LARP_REFLEX","NVIDIA Reflex","Performance","boost","on","Native NVIDIA latency mode.","off","Off","on","On","boost","Boost","default","Game default"),
        new ViOptionSpec("LARP_MOUSE_CAMERA","Mouse camera","Compatibility","direct","direct","Native direct camera or right stick.","direct","Direct 1:1","stick","Right stick"),
        new ViOptionSpec("LARP_MAP_MOUSE","World map mouse","Compatibility","default","default","Native map wheel zoom or normal pointer.","default","Pointer","wheel","Wheel zoom"),
        new ViOptionSpec("VI_CONTROL_LAYOUT","Key bindings","Compatibility","vi","vi","VI uses the controller diagram; F1 can edit both the active VI and native layouts.","vi","VI custom mapping","native","Native controls"),
        new ViOptionSpec("VI_NATIVE_hud_placement","HUD placement","Restart rendering","default","default","Experimental radar placement on native ultrawide output. Applied on next launch; no in-game frame reset.","default","Game default","centered","centered","screen edges","screen edges"),
        new ViOptionSpec("VI_NATIVE_hud_scale","HUD scale","Restart rendering","default","default","Experimental radar size, anchored at the bottom left. Applied on next launch; no in-game frame reset.","default","Game default","50%","50%","75%","75%","100%","100%","125%","125%","150%","150%"),
        new ViOptionSpec("VI_NATIVE_nvapi_cvv","NVAPI CPU-Visible VRAM (CVV)","Restart rendering","default","default","Opt-in NVIDIA NVAPI CPU-visible VRAM for NVIDIA GPUs with Resizable BAR / expanded BAR1 (> 256 MiB) when D3D12 GPU_UPLOAD is unavailable (e.g. RTX 20 Turing or Windows 10 / pre-24H2 RTX 30/40/50). Off by default; takes effect on next start. Applied on next launch; no in-game frame reset.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_scaling_mode","Render scale (title's)","Restart rendering","default","default","The title's own render size as a part of the output size; while DLSS or FSR upscales its size is used instead. Applied on next launch; no in-game frame reset.","default","Game default","1/1","1/1","1/2","1/2","2/3","2/3","3/4","3/4","4/5","4/5","5/6","5/6","7/8","7/8","9/10","9/10","11/12","11/12","14/15","14/15","29/30","29/30"),
        new ViOptionSpec("VI_NATIVE_taa","Temporal anti-aliasing","Restart rendering","2","default","The title's temporal anti-aliasing: 0 turns it off, above 0 on. Under DLSS, FSR and DittoSR the title already runs its FidelityFX path instead of its own TAA2 pass, so leave it at default (the title's own value). Applied on next launch; no in-game frame reset.","default","Game default","0","0","1","1","2","2"),
        new ViOptionSpec("VI_NATIVE_motion_blur","Motion blur","Restart rendering","on","default","The title's motion blur. Applied on next launch; no in-game frame reset.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_sync_interval","Sync interval","Restart rendering","1","default","Display refreshes a frame; it sets the frame rate only while the frame-rate cap is 0. Applied on next launch; no in-game frame reset.","default","Game default","1","1","2","2","3","3","4","4"),
        new ViOptionSpec("VI_NATIVE_directional_shadow_quality","Sun shadow quality","Restart rendering","low","default","Quality of the sun's shadows. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_global_illumination_quality","Global illumination quality","Restart rendering","high","default","Quality of the global illumination. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_local_shadow_quality","Local shadow quality","Restart rendering","low","default","Quality of the shadows of local lights. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_mirror_quality","Mirror quality","Restart rendering","low","default","Quality of mirror reflections. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_reflection_quality","Reflection quality","Restart rendering","low","default","Quality of reflections. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_subsurface_scatter_quality","Subsurface scattering","Restart rendering","low","default","Quality of subsurface scattering (skin and the like). Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_decoration_texture_shift","Decoration texture shift","Restart rendering","default","default","Resolution of decoration textures, as a power-of-two shift down. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","0","0","1","1","2","2","3","3"),
        new ViOptionSpec("VI_NATIVE_deepsurface_quality","Deep surface quality","Restart rendering","low","default","Quality of deep surfaces (snow, mud, sand that deforms). Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_shadow_soft_shadows","Soft shadows","Restart rendering","low","default","Soft shadows. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_volumetrics_lighting_quality","Volumetric lighting quality","Restart rendering","low","default","Quality of the lighting of volumetric effects. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_volumetrics_raymarch_resolution_unclamped","Volumetric full resolution","Restart rendering","off","default","Ray marching of volumetric effects at an unclamped resolution. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_water_lighting_quality","Water lighting quality","Restart rendering","low","default","Quality of the lighting of water. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_water_simulation_quality","Water simulation quality","Restart rendering","low","default","Quality of the water simulation. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_CONTROL_vehicle_auto_center","Vehicle auto-center","Controller","1","1","Camera preference on launch; F1 can change it when the live hook exists.","1","On","auto","Auto","0","Off"),
        Toggle("VI_NATIVE_CONTROL_keyboard_driving","Keyboard driving hook","Controller",false,false,"Requires a new game process."),
        new ViOptionSpec("LARP_FG_BACKEND","DLSS FG integration","Performance","ngx","ngx","Select NGX or Streamline before starting.","ngx","NGX","streamline","Streamline"),
        Toggle("LARP_MFG_UNLOCKER","Optional MFG integration","Compatibility",false,false,"Existing optional engine integration. Does not install third-party files."),
        Toggle("LARP_NO_ADVISOR","Disable advisor","Compatibility",false,false,"Controls startup advisor."),
        Toggle("LARP_STRETCH","Stretch output","Compatibility",false,false,"Apply display stretching at startup."),
        Toggle("LARP_HEAP_AHEAD","Heap ahead","Performance",false,false,"Preallocate GPU heaps ahead of demand. Experimental."),
        Toggle("LARP_COPY_SLABS","Copy slabs","Performance",false,false,"Reuse small buffer allocations. Experimental."),
        Toggle("LARP_ONE_MAKER","Single copy maker","Performance",false,false,"Avoid duplicate concurrent copy creation."),
        Toggle("LARP_BUFFER_AHEAD","Buffer ahead","Performance",false,false,"Prepare small buffers ahead of use. Experimental."),
        Toggle("LARP_TEXTURE_AT_CACHE","Texture lookup cache","Performance",false,false,"Cache repeat texture lookups."),
        Toggle("LARP_COPY_MEMO","Copy memo","Performance",false,false,"Reuse resolved buffer copy lookups."),
        Toggle("LARP_DYNAMIC_DEPTH_BIAS","Dynamic depth bias","Performance",false,false,"Share shadow PSOs when host support is verified."),
        Toggle("LARP_TILE_ALLOC_PATCH","Wave32 tile allocation","Lighting",false,false,"NVIDIA Wave32 exact-pattern shader correction."),
        Toggle("LARP_DLSS_RR","Ray Reconstruction","Lighting",false,false,"Experimental NVIDIA denoiser; DLSS fallback if unavailable."),
        new ViOptionSpec("LARP_DRIVER_CACHE_TRIM","Driver cache trim","Performance","0","0","Release stale mapped NVIDIA cache pages after startup.","0","Off","60","60 seconds","120","120 seconds"),
        new ViOptionSpec("LARP_GPU_TIMING","GPU submission diagnostic","Performance","default","default","Temporary synchronous submission test. Slower; not a normal performance option.","default","Off","1","On"),
        Toggle("LARP_SETTLE_AT_PRESENT","Present synchronization","Performance",false,false,"Experimental lighting/texture stability workaround. Complete outstanding GPU flights at each Present. May reduce FPS; applies on next launch."),
        Toggle("LARP_CULL_FIRST","Protect culling pipelines","Performance",true,true,"Do not skip required visibility or depth pyramid work."),
        new ViOptionSpec("LARP_PIPELINE_WAIT_MS","Late graphics wait budget","Performance","8","0","Original engine wait policy; 0 uses native default.","0","Native default","2","2 ms","4","4 ms","8","8 ms","16","16 ms"),
        new ViOptionSpec("LARP_PRELOAD_THREADS","Startup compile workers","Performance","default","max","Native prewarm workers; Auto respects installed RAM. Explicit worker counts can consume more RAM.","default","Auto (memory-aware)","low","Low","medium","Medium","high","High","max","Maximum","1","1","2","2","4","4","6","6","8","8","12","12","16","16","20","20","24","24","32","32"),
        new ViOptionSpec("VI_PERF_SIZE","Startup performance panel","Performance","1","1","Change it live using F1, F9 or F10.","0","Off","1","Compact FPS","2","Detailed"),
        Toggle("LARP_KEEP_WORLD_LOAD","Keep world-load pipelines","Performance",false,false,"Retain up to 256 additional world-load pipelines under the upstream memory guard."),
        Toggle("LARP_QUAD_PREWARM","Prewarm all quad variants","Performance",false,false,"Optional; can increase first-start compilation and memory use."),
        new ViOptionSpec("LARP_KEPT_MIPS_MB","Retained mip cache","Memory","default","default","Override unused texture mip cache budget.","default","Auto","0","Off","128","128 MB","256","256 MB","512","512 MB","1024","1 GiB"),
        Toggle("LARP_KEEP_DRAWN_PIPELINES","Keep drawn pipelines","Performance",true,true,"Original hot drawn PSO residency."),
        new ViOptionSpec("LARP_SUBRENDER_WORKERS","Recording threads","Performance","default","default","Original engine option.","default","Default","5","5","6","6","7","7","8","8"),
        new ViOptionSpec("VI_STREAM_BUDGET_MB","Streamed texture/geometry budget","Memory","5000","2500","Native streaming budget, MB.","default","Game default","1000","1000 MB","1500","1500 MB","2000","2000 MB","2500","2500 MB","3000","3000 MB","3500","3500 MB","4000","4000 MB","4500","4500 MB","5000","5000 MB","6000","6000 MB","7000","7000 MB","8000","8000 MB","10000","10000 MB","12000","12000 MB"),
        new ViOptionSpec("VI_CARD_BUDGET_MB","VRAM budget","Memory","default","default","Native host budget, MB.","default","System budget","2048","2 GiB","3072","3 GiB","4096","4 GiB","5120","5 GiB","6144","6 GiB","7168","7 GiB","8192","8 GiB","9216","9 GiB","10240","10 GiB","12288","12 GiB","16384","16 GiB","20480","20 GiB","24576","24 GiB","32768","32 GiB","49152","48 GiB"),
        Toggle("VI_ADAPTIVE_MEMORY","Automatic NVIDIA memory protection","Memory",true,true,"Select conservative effective memory budgets from detected VRAM and console profile. Lower limits and saved preferences are preserved. Off permits manual tuning."),
        Toggle("VI_AUTO_CRASH_DIAGNOSTICS","Automatic GPU crash diagnostics","Compatibility",true,true,"Enable DRED on the next launch after a recorded device-removed error. May reduce performance on that diagnostic run."),
        Toggle("LARP_D3D12_DRED","D3D12 crash diagnostics","Compatibility",false,false,"Collect device-removed breadcrumbs and fault addresses for this launch."),
        Toggle("LARP_HDR","HDR10","Compatibility",false,false,"Enable only on compatible displays."),
        new ViOptionSpec("LARP_DS_TRIGGERS","Adaptive triggers (DualSense)","Controller","auto","0","Native HID adaptive trigger effects; Auto also supports a controller connected after launch.","auto","Auto","1","On","0","Off"),
        new ViOptionSpec("LARP_DS_LIGHTBAR","Controller lightbar","Controller","default","default","Native DualSense/DualShock lightbar.","default","Game color","dynamic","Dynamic","off","Off","blue","Blue","red","Red","amber","Amber","magenta","Magenta","white","White"),
        new ViOptionSpec("LARP_DS_TRIGGER_STRENGTH","Adaptive trigger strength","Controller","strong","strong","Adjustable in F1.","strong","Strong","medium","Medium","weak","Weak","off","Off"),
        new ViOptionSpec("LARP_DS_HAPTICS","DualSense USB haptics","Controller","auto","auto","Native USB haptics; hook must be installed before live toggling.","auto","Auto","1","On","0","Off"),
        new ViOptionSpec("LARP_HAPTICS_GAIN_DB","Haptics gain (dB)","Controller","8","8","USB actuator gain; adjustable in F1.","0","0 dB","4","+4 dB","6","+6 dB","8","+8 dB","10","+10 dB","12","+12 dB","14","+14 dB"),
        new ViOptionSpec("LARP_DS_TOUCHPAD","Controller touchpad","Controller","auto","auto","Native HID gesture mapping; applies at launch.","auto","Map and swipes","map","Map only","split","Map, swipes and split click","0","Off"),
        new ViOptionSpec("LARP_PROMPTS","Button prompts","Controller","playstation","playstation","PlayStation symbols by default, independent of input device.","auto","Auto","playstation","PlayStation","xbox","Xbox","keyboard","Keyboard"),
        Toggle("LARP_MOUSE_INVERT_Y","Invert mouse Y","Compatibility",false,false,"Native mouse inversion."),
        Toggle("LARP_WHEEL_SCROLL_INVERT","Invert mouse wheel","Compatibility",false,false,"Native wheel inversion.")
    };
}


internal static class ViQuality {
    internal sealed class Row {
        internal readonly string Key, Group, Selected;
        internal readonly string[] Tiers;
        internal Row(string key,string group,string selected,params string[] tiers){Key=key;Group=group;Selected=selected;Tiers=tiers;}
    }
    internal static readonly string[] Names={"optimized","low","medium","high","ultra"};
    internal static readonly Row[] Rows={
        new Row("LARP_TEXTURE_DETAIL","Textures & streaming","full","2 levels down","1 level down","full","full"),
        new Row("VI_NATIVE_lighting_quality","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_global_illumination_quality","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_reflection_quality","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_mirror_quality","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_subsurface_scatter_quality","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_alpha_transmission","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_timecycle_quality","Lighting & reflections","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_ssro_sample_count","Lighting & reflections","1","1","2","4","8"),
        new Row("VI_NATIVE_directional_shadow_quality","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_local_shadow_quality","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_directional_screen_space_shadow_quality","Shadows & ray tracing","0","0","1","2","3"),
        new Row("VI_NATIVE_shadow_alpha_shadow_quality","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_shadow_alpha_tinted_shadows","Shadows & ray tracing","default","off","off","on","on"),
        new Row("VI_NATIVE_shadow_grass_shadows","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_shadow_long_shadows","Shadows & ray tracing","off","off","off","on","on"),
        new Row("VI_NATIVE_shadow_particle_shadows","Shadows & ray tracing","default","off","off","on","on"),
        new Row("VI_NATIVE_shadow_soft_shadows","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_world_height_shadow_quality","Shadows & ray tracing","0","0","1","2","3"),
        new Row("VI_NATIVE_bvh_quality","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_rt_directional_shadows","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_rt_local_shadows","Shadows & ray tracing","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_rt_lod_light_shadows","Shadows & ray tracing","off","off","off","on","on"),
        new Row("VI_NATIVE_rt_dynamic_shadows","Shadows & ray tracing","on","on","on","on","on"),
        new Row("VI_NATIVE_texture_streaming_quality","Textures & streaming","default","low","medium","high","ultra"),
        new Row("VI_NATIVE_decoration_texture_shift","Textures & streaming","default","3","2","1","0"),
        new Row("VI_NATIVE_texture_upgrades_a_frame","Textures & streaming","default","2","5","10","20"),
        new Row("VI_NATIVE_people_texture_limit","Textures & streaming","default","low","medium","high","ultra"),
        new Row("VI_NATIVE_people_props_texture_limit","Textures & streaming","default","low","medium","high","ultra"),
        new Row("VI_NATIVE_vehicle_texture_limit","Textures & streaming","default","low","medium","high","ultra"),
        new Row("VI_NATIVE_weapon_texture_limit","Textures & streaming","default","low","medium","high","ultra"),
        new Row("VI_NATIVE_texture_distance_all","Textures & streaming","default","0.5","0.75","1","2"),
        new Row("VI_NATIVE_texture_distance_high_mat","Textures & streaming","default","0.125","0.1875","0.25","0.5"),
        new Row("VI_NATIVE_texture_distance_medium_mat","Textures & streaming","default","0.25","0.375","0.5","1"),
        new Row("VI_NATIVE_texture_distance_low_mat","Textures & streaming","default","0.5","0.75","1","2"),
        new Row("VI_NATIVE_texture_distance_buildings","Textures & streaming","default","0.5","0.75","1","2"),
        new Row("VI_NATIVE_texture_distance_objects","Textures & streaming","default","0.5","0.75","1","2"),
        new Row("VI_NATIVE_texture_distance_hd_models","Textures & streaming","default","0.5","0.75","1","2"),
        new Row("VI_NATIVE_texture_distance_lone_hd","Textures & streaming","default","0.5","0.75","1","2"),
        new Row("VI_NATIVE_texture_distance_distant","Textures & streaming","default","1","1.5","2","4"),
        new Row("VI_NATIVE_texture_distance_far_1","Textures & streaming","default","2","3","4","8"),
        new Row("VI_NATIVE_texture_distance_far_2","Textures & streaming","default","4","6","8","16"),
        new Row("VI_NATIVE_texture_distance_far_3","Textures & streaming","default","8","12","16","32"),
        new Row("VI_NATIVE_texture_distance_far_4","Textures & streaming","default","16","24","32","64"),
        new Row("VI_NATIVE_tessellation","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_grass_lod","Geometry & detail","0.5","0.5","0.75","1","2"),
        new Row("VI_NATIVE_object_detail_distance","Geometry & detail","0.5","0.5","0.75","1","2"),
        new Row("VI_NATIVE_small_cull_threshold","Geometry & detail","2","2","1","0.5","0"),
        new Row("VI_NATIVE_tree_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_tree_tessellation_enabled","Geometry & detail","off","off","off","on","on"),
        new Row("VI_NATIVE_imposter_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_vehicle_lod_bias","Geometry & detail","default","-0.5","0","0.5","1"),
        new Row("VI_NATIVE_vehicle_hd_count","Geometry & detail","default","1","2","4","8"),
        new Row("VI_NATIVE_pom_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_decal_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_deepsurface_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_fur_display_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_hair_gpu_memory_budget","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_hair_simulation_quality","Geometry & detail","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_particle_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_volumetrics_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_volumetrics_lighting_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_volumetrics_raymarch_resolution_unclamped","Water & effects","off","off","off","on","on"),
        new Row("VI_NATIVE_water_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_water_lighting_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_water_simulation_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_water_reflection_res_x","Water & effects","256","256","512","1024","2048"),
        new Row("VI_NATIVE_water_reflection_res_y","Water & effects","128","128","256","512","1024"),
        new Row("VI_NATIVE_water_reflection_ssr","Water & effects","on","on","on","on","on"),
        new Row("VI_NATIVE_water_surface_wave_sim_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_water_tessellation_quality","Water & effects","low","low","medium","high","ultra"),
        new Row("VI_NATIVE_lens_flares_screen_res_div_exponent","Water & effects","default","3","2","1","0"),
        new Row("VI_NATIVE_map_msaa","Water & effects","off","off","off","on","on"),
        new Row("VI_NATIVE_vrs_enabled","Water & effects","on","on","on","off","off"),
    };
    internal static string Value(Row row,string preset){
        int n=Array.IndexOf(Names,preset);
        if(n<0)throw new ArgumentException("Unknown graphics quality preset.");
        return n==0?row.Selected:row.Tiers[n-1];
    }
    internal static void Apply(Dictionary<string,string> settings,string preset){
        foreach(var row in Rows)settings[row.Key]=Value(row,preset);
    }
    internal static string Detect(IDictionary<string,string> settings){
        foreach(string preset in Names){
            bool matches=true;
            foreach(var row in Rows){string v;if(!settings.TryGetValue(row.Key,out v)||v!=Value(row,preset)){matches=false;break;}}
            if(matches)return preset;
        }
        return "custom";
    }
    internal static string[] Groups={"Lighting & reflections","Shadows & ray tracing","Textures & streaming","Geometry & detail","Water & effects"};
}


// Generated from gameinput/mouse.rs CONTROLS and {"move_up","W"},{"move_down","S"},{"move_left","A"},{"move_right","D"},{"walk","G"},{"sprint","SPACE"},{"jump","MOUSE3, B"},{"crouch","SHIFT"},{"reload","CTRL"},{"enter_vehicle","F, E"},{"interact","none"},{"weapon_wheel","TAB"},{"cover","Q"},{"look_behind","C"},{"focus","CAPSLOCK"},{"confirm","ENTER"},{"cancel","BACKSPACE"},{"view","V, M"},{"menu","ESC"},{"pause","P"},{"map","none"},{"dpad_up","UP, T"},{"dpad_down","DOWN"},{"dpad_left","LEFT"},{"dpad_right","RIGHT"},{"aim_key","Z"},{"shoot_key","X"},{"handbrake","SPACE"},{"right_stick_mouse","ALT"},{"horn","G"},{"radio_wheel","Q"},{"headlights","H"},{"left_stick_drag","MOUSE4"},{"right_stick_drag","MOUSE5"},{"flight_throttle_up","NUMADD"},{"flight_throttle_down","NUMSUBTRACT"},{"flight_yaw_left","Q, NUM7"},{"flight_yaw_right","E, NUM9"},{"flight_pitch_down","W, NUM8"},{"flight_pitch_up","S, NUM5"},{"flight_roll_left","A, NUM4"},{"flight_roll_right","D, NUM6"},{"flight_fire","SPACE, NUM0"},{"flight_gear","G"}_PRESET. Native
// bindings and VI pad-slot bindings remain independent, as in F1.
internal static class ViNativeControls {
    internal sealed class Row {
        internal readonly string Key, Label, Help, Default;
        internal readonly string[] Aliases;
        internal Row(string key,string label,string help,string initial,params string[] aliases){Key=key;Label=label;Help=help;Default=initial;Aliases=aliases;}
    }
    internal static readonly Row[] Rows={
        new Row("move_up","Move forward / Gas","Move forward on foot. Gas in a vehicle only with Keyboard driving on (Vehicle section; applies after a restart); otherwise LMB.","W","moveup"),
        new Row("move_down","Move backward / Brake","Move backward on foot. Brake/reverse in a vehicle only with Keyboard driving on (Vehicle section; applies after a restart); otherwise RMB.","S","movedown"),
        new Row("move_left","Move left / Steer left","Strafe left on foot, or steer left in a vehicle.","A","moveleft"),
        new Row("move_right","Move right / Steer right","Strafe right on foot, or steer right in a vehicle.","D","moveright"),
        new Row("sprint","Jump / Confirm (A)","Default game layout: jump on foot, confirm in menus, handbrake in vehicles.","Shift","a"),
        new Row("jump","Melee (X)","Default game layout: melee on foot and contextual actions.","Space","x"),
        new Row("reload","Crouch / Back (B)","Default game layout: crouch on foot and go back in menus.","R","b"),
        new Row("enter_vehicle","Enter / Hijack (Y)","Xbox Y: enter, hijack, or exit vehicles.","F","y"),
        new Row("interact","Interact (D-pad Right)","Context interact action (also drives D-pad Right).","E"),
        new Row("weapon_wheel","Weapon wheel (LB)","Left bumper: hold to open the weapon/item wheel.","Tab","lb"),
        new Row("cover","Cover / Next inventory (RB)","Take cover on foot, switch inventory panels while holding the wheel key, fire from vehicles.","Q","rb"),
        new Row("crouch","Sprint / Horn (LS)","Default game layout: sprint on foot, horn in vehicles.","Ctrl","ls"),
        new Row("look_behind","Look behind (RS)","Right stick click: look behind you. An unassigned middle click also sends this input.","C","rs"),
        new Row("focus","Focus / Special (LS+RS)","Presses LS + RS together in one button (CapsLock, Mouse4, Mouse5, or any key).","CapsLock"),
        new Row("menu","Pause / Menu (Start)","Open the pause menu.","Esc","start"),
        new Row("view","Camera / View (Back)","Cycle camera distance or view mode.","V","back","select"),
        new Row("dpad_up","D-pad Up (Phone)","D-pad Up: phone / menu up.","Up","dpadup"),
        new Row("dpad_down","D-pad Down","D-pad Down: character switch / menu down.","Down","dpaddown"),
        new Row("dpad_left","D-pad Left","D-pad Left: context action / menu left.","Left","dpadleft"),
        new Row("dpad_right","D-pad Right","D-pad Right: interact / menu right.","Right","dpadright"),
        new Row("shoot_key","Shoot fallback (RT)","Keyboard fallback for Right Trigger (LMB always fires/accelerates).","X","rt"),
        new Row("aim_key","Aim fallback (LT)","Keyboard fallback for Left Trigger (RMB always aims/brakes).","Z","lt"),
        new Row("handbrake","Driving handbrake (A)","Vehicle handbrake when keyboard_driving=1 (yields to X in Cinematic Camera for Auto Drive).","Space"),
        new Row("right_stick_mouse","Mouse -> Right stick","Hold under LARP_MOUSE_CAMERA=direct to steer the 360-degree Right Stick with mouse (minigames).","Alt","rightstickmouse"),
        new Row("walk","Walk (hold)","Hold to walk slowly: the left stick is shortened to walk_scale (LARP_WALK_SCALE, 0.4). Unbound unless set here or by LARP_WALK_KEY.","none"),
        new Row("horn","Horn (in vehicle)","Hold to sound the horn while driving (presses LS; needs keyboard_driving). Replaces that key's on-foot action in a vehicle. Unbound by default.","none"),
        new Row("radio_wheel","Radio / vehicle menu (in vehicle)","While driving (keyboard_driving): D-pad Left, which is radio on foot and the indicator / vehicle menu at the wheel. Replaces that key's on-foot action in a vehicle. Unbound by default.","none"),
        new Row("headlights","Headlights (in vehicle)","While driving (keyboard_driving): toggles headlights (presses B; also duck if held). Replaces that key's on-foot action in a vehicle. Unbound by default.","none"),
        new Row("left_stick_drag","Puzzle drag: left stick (hold)","For left-stick puzzles, hold the binding and move the mouse. Releasing it centers the stick. Classic PC uses Mouse4.","none"),
        new Row("right_stick_drag","Puzzle drag: right stick (R icon)","When a puzzle shows the R stick icon, hold R or Mouse5 and move the mouse. Releasing it centers the stick. The binding can be changed here.","none"),
        new Row("flight_throttle_up","Aircraft: throttle up / climb","Pilot seat only: plane throttle, helicopter climb (Right Trigger). Replaces the key's normal action while flying. Unbound by default (Classic PC profile: Num+).","none","flightthrottleup"),
        new Row("flight_throttle_down","Aircraft: throttle down / descend","Pilot seat only: plane brake / reverse, helicopter descend (Left Trigger). Unbound by default (Classic PC profile: Num-).","none","flightthrottledown"),
        new Row("flight_yaw_left","Aircraft: yaw left (X)","Pilot seat only: yaw / rudder left (sends X, the game's aircraft scheme). Unbound by default (Classic PC profile: Q, Num7).","none","flightyawleft"),
        new Row("flight_yaw_right","Aircraft: yaw right (B)","Pilot seat only: yaw / rudder right (sends B, the game's aircraft scheme). Unbound by default (Classic PC profile: E, Num9).","none","flightyawright"),
        new Row("flight_pitch_down","Aircraft: pitch forward (nose down)","Pilot seat only: left stick forward. Unbound by default (Classic PC profile: W, Num8).","none","flightpitchdown"),
        new Row("flight_pitch_up","Aircraft: pitch back (nose up)","Pilot seat only: left stick back (lift off / climb). Unbound by default (Classic PC profile: S, Num5).","none","flightpitchup"),
        new Row("flight_roll_left","Aircraft: roll left","Pilot seat only: left stick left. Unbound by default (Classic PC profile: A, Num4).","none","flightrollleft"),
        new Row("flight_roll_right","Aircraft: roll right","Pilot seat only: left stick right. Unbound by default (Classic PC profile: D, Num6).","none","flightrollright"),
        new Row("flight_fire","Aircraft: fire (RB)","Pilot seat only: fire the aircraft's weapons (sends RB, the game's aircraft scheme). Unbound by default (Classic PC profile: Space, Num0).","none","flightfire"),
        new Row("flight_gear","Aircraft: landing gear (L3)","Pilot seat only: landing gear (sends Left Stick click). Unbound by default (Classic PC profile: G).","none","flightgear"),
    };
    private static readonly Dictionary<string,string> Classic=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase){{"move_up","W"},{"move_down","S"},{"move_left","A"},{"move_right","D"},{"walk","G"},{"sprint","SPACE"},{"jump","B"},{"crouch","SHIFT"},{"reload","CTRL"},{"enter_vehicle","F, E"},{"interact","none"},{"weapon_wheel","TAB"},{"cover","Q, MOUSE3"},{"look_behind","C"},{"focus","CAPSLOCK"},{"confirm","ENTER"},{"cancel","BACKSPACE"},{"view","V, M"},{"menu","ESC"},{"pause","P"},{"map","none"},{"dpad_up","UP, T"},{"dpad_down","DOWN"},{"dpad_left","LEFT"},{"dpad_right","RIGHT"},{"aim_key","Z"},{"shoot_key","X"},{"handbrake","SPACE"},{"right_stick_mouse","ALT"},{"horn","G"},{"radio_wheel","Q"},{"headlights","H"},{"left_stick_drag","MOUSE4"},{"right_stick_drag","R, MOUSE5"},{"flight_throttle_up","NUMADD"},{"flight_throttle_down","NUMSUBTRACT"},{"flight_yaw_left","Q, NUM7"},{"flight_yaw_right","E, NUM9"},{"flight_pitch_down","W, NUM8"},{"flight_pitch_up","S, NUM5"},{"flight_roll_left","A, NUM4"},{"flight_roll_right","D, NUM6"},{"flight_fire","SPACE, NUM0"},{"flight_gear","G"}};
    private static readonly Dictionary<string,string> ExtraDefaults=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase){{"melee","none"},{"confirm","Enter"},{"cancel","Backspace"},{"pause","P"},{"map","M"}};
    internal static readonly string[] BindingKeys=Rows.SelectMany(r=>new[]{r.Key}.Concat(r.Aliases)).Concat(ExtraDefaults.Keys).Concat(new[]{"profile"}).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
    internal static Dictionary<string,string> Copy(IDictionary<string,string> source){
        var result=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        if(source!=null)foreach(var pair in source)if(BindingKeys.Contains(pair.Key,StringComparer.OrdinalIgnoreCase))result[pair.Key]=pair.Value;
        return result;
    }
    internal static string Value(Row row,IDictionary<string,string> values){
        string v;
        if(values.TryGetValue(row.Key,out v))return v;
        foreach(string alias in row.Aliases)if(values.TryGetValue(alias,out v))return v;
        string profile;
        if(values.TryGetValue("profile",out profile)&&profile=="classic"&&(row.Key.StartsWith("flight_")||row.Key=="left_stick_drag"||row.Key=="right_stick_drag")&&Classic.TryGetValue(row.Key,out v))return v;
        return row.Default;
    }
    internal static string Profile(IDictionary<string,string> values){
        if(values==null)return "modern";
        string p;
        if(values.TryGetValue("profile",out p)&&new[]{"modern","classic","custom"}.Contains(p))return p;
        return values.Count==0?"modern":"custom";
    }
    internal static void ApplyProfile(Dictionary<string,string> values,string profile){
        if(profile!="modern"&&profile!="classic"&&profile!="custom")throw new ArgumentException("Unknown native profile.");
        if(profile!="custom"){
            values.Clear();
            if(profile=="classic")foreach(var pair in Classic)values[pair.Key]=pair.Value;
        }
        values["profile"]=profile;
    }
    internal static void Reset(Dictionary<string,string> values,bool standardFps){
        ApplyProfile(values,"modern");
        if(standardFps){values["crouch"]="Shift";values["sprint"]="Ctrl";values["profile"]="custom";}
    }
    internal static bool Reserved(int key){return key<=0||key>255||new[]{0x70,0x71,0x72,0x74,0x75,0x76,0x77,0x78,0x79,0x7a}.Contains(key);}
    internal static void Bind(Dictionary<string,string> values,Row row,int? key){
        if(key.HasValue&&Reserved(key.Value))throw new ArgumentException("Reserved VI hotkey.");
        foreach(string alias in row.Aliases)values.Remove(alias);
        values[row.Key]=key.HasValue?"0x"+key.Value.ToString("X2",CultureInfo.InvariantCulture):"none";
        values["profile"]="custom";
    }
}

internal sealed class ViSettings
{
    public string GamePath { get; set; }
    public string Profile { get; set; }
    public string Resolution { get; set; }
    public string Dlss { get; set; }
    public string FramegenType { get; set; }
    public string CacheDirectory { get; set; }
    public string[] PreviousCacheDirectories { get; set; }
    public int Framegen { get; set; }
    public bool FramegenReady { get; set; }
    public bool MouseKeyboard { get; set; }
    public Dictionary<string, int[]> MouseBindings { get; set; }
    public Dictionary<string,string> NativeBindings { get; set; }
    public int? MouseSensitivity { get; set; }
    public int? MouseAimSensitivity { get; set; }
    public bool NightFill { get; set; }
    public Dictionary<string, string> AdvancedOptions { get; set; }
    public int Fps { get; set; }
    public int PrestartVersion { get; set; }
    public bool FpsHud { get; set; }
    public bool CloseOnLaunch { get; set; }
    public bool FocusPlayOnStart { get; set; }
    public bool RevalidateGameDirectory { get; set; }
    public bool BoosterEnabled { get; set; }
    public bool BoosterBrowsers { get; set; }
    public bool BoosterMedia { get; set; }
    public bool BoosterLaunchers { get; set; }

    public ViSettings()
    {
        Profile = "series-x";
        Resolution = "1080";
        Dlss = "dlaa";
        FramegenType = "fsr";
        Framegen = 2;
        MouseKeyboard = true;
        MouseSensitivity = 467;
        MouseAimSensitivity = 150;
        NightFill = false;
        Fps = 1000;
        CloseOnLaunch = true;
        FocusPlayOnStart = true;
        RevalidateGameDirectory = true;
        BoosterEnabled = false;
        FpsHud = true;
        FramegenReady = true;
        BoosterBrowsers = true;
        BoosterMedia = true;
        BoosterLaunchers = true;
    }
}



internal static class ViRuntime {
    private const string TitleExe="game_scarlett_master.exe";
    private static readonly string Root=AppDomain.CurrentDomain.BaseDirectory;
    internal static string ProfileOverride;
    internal static bool KeepIntro;
    private static readonly string Data=Path.Combine(Root,"data");
    private static readonly string Config=Path.Combine(Root,"vi-launcher.json");
    private static readonly string Legacy=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),"VI","vi-launcher.json");
    private static string TitleData {get{return Path.Combine(Data,"7952987A");}}
    private static string LiveIni {get{return Path.Combine(TitleData,"settings.ini");}}
    private static string Controls {get{return Path.Combine(Data,"vi-controls.ini");}}
    private static string PanelFile {get{return Path.Combine(Data,"vi-live-settings.txt");}}
    internal static readonly Regex PreparationProgress=new Regex(@"^\s*(\d+)\s+of\s+(\d+)",RegexOptions.CultureInvariant);
    public static string EnginePath {get{return Path.Combine(Root,"bin","VI-Engine.exe");}}
    public static string LogsDirectory {get{return Path.Combine(Root,"logs");}}
    internal sealed class HardwareCaps {
        internal bool Known;
        internal uint Vendor;
        internal long VramMiB;
        internal bool Dxr, Vrs, Wave32, Upload, DepthBias;
        internal int Hdr=-1;
        internal string Name="Automatic DXGI adapter";
        internal bool Nvidia{get{return Vendor==0x10de;}}
        internal bool Rtx{get{return Nvidia&&Regex.IsMatch(Name,@"\bRTX\b",RegexOptions.IgnoreCase);}}
        internal bool OldRtx{get{return Rtx&&Regex.IsMatch(Name,@"\bRTX\s+(20|30)\d{2}\b",RegexOptions.IgnoreCase);}}
        internal bool Ada{get{return Rtx&&Regex.IsMatch(Name,@"\bRTX\s+40\d{2}\b",RegexOptions.IgnoreCase);}}
        internal bool Blackwell{get{return Rtx&&Regex.IsMatch(Name,@"\bRTX\s+50\d{2}\b",RegexOptions.IgnoreCase);}}
        // Future and workstation RTX model names are not denied solely
        // because they do not follow the consumer GeForce numbering.
        internal bool CanTryDlssFg{get{return Rtx&&!OldRtx;}}
    }
    internal static HardwareCaps ParseHardwareInfo(string line){
        if(String.IsNullOrEmpty(line)||!line.StartsWith("VI_HW ",StringComparison.Ordinal))return null;
        int split=line.IndexOf('\t');if(split<0)return null;
        var fields=line.Substring(6,split-6).Split(' ').Select(x=>x.Split('=')).Where(x=>x.Length==2).ToDictionary(x=>x[0],x=>x[1]);
        uint vendor;long vram;int hdr;
        if(!fields.ContainsKey("vendor")||!UInt32.TryParse(fields["vendor"],out vendor)||vendor==0||
           !fields.ContainsKey("vram")||!Int64.TryParse(fields["vram"],out vram)||vram<0)return null;
        if(!fields.ContainsKey("hdr")||!Int32.TryParse(fields["hdr"],out hdr))hdr=-1;
        Func<string,bool> flag=k=>fields.ContainsKey(k)&&fields[k]=="1";
        return new HardwareCaps{Known=true,Vendor=vendor,VramMiB=vram,Name=line.Substring(split+1).Trim(),Dxr=flag("dxr"),Vrs=flag("vrs"),Wave32=flag("wave32"),Upload=flag("upload"),DepthBias=flag("depthbias"),Hdr=hdr};
    }
    private static HardwareCaps DetectHardware(){
        // This command creates only a temporary host device and queries its
        // features. Never launches a title or touches saves/caches.
        if(File.Exists(EnginePath)){
            try{
                var info=new ProcessStartInfo(EnginePath,"hardware-info"){WorkingDirectory=Path.GetDirectoryName(EnginePath),UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true};
                foreach(string k in info.EnvironmentVariables.Keys.Cast<string>().Where(k=>k.StartsWith("LARP_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("VI_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("DARNER_",StringComparison.OrdinalIgnoreCase)).ToArray())info.EnvironmentVariables.Remove(k);
                using(var p=new Process{StartInfo=info}){
                    var found=new List<string>();
                    p.OutputDataReceived+=(o,e)=>{if(e.Data!=null&&e.Data.StartsWith("VI_HW ",StringComparison.Ordinal))lock(found)found.Add(e.Data);};
                    p.ErrorDataReceived+=(o,e)=>{};
                    p.Start();p.BeginOutputReadLine();p.BeginErrorReadLine();
                    if(p.WaitForExit(6000)){
                        p.WaitForExit();
                        if(p.ExitCode==0)lock(found){foreach(string line in found){var c=ParseHardwareInfo(line);if(c!=null)return c;}}
                    }else{try{p.Kill();p.WaitForExit(1000);}catch{}}
                }
            }catch{}
        }
        // Unknown does not mean unsupported. WMI is only used for a label.
        var unknown=new HardwareCaps();
        try{
            var names=new List<string>();
            using(var q=new ManagementObjectSearcher("SELECT Name FROM Win32_VideoController")){
                q.Options.Timeout=TimeSpan.FromSeconds(2);
                using(var all=q.Get())foreach(ManagementObject item in all)using(item){string n=item["Name"] as string;if(!String.IsNullOrWhiteSpace(n))names.Add(n);}
            }
            if(names.Count>0)unknown.Name=String.Join(" / ",names.Distinct());
        }catch{}
        return unknown;
    }
    private static readonly Lazy<HardwareCaps> DetectedHardware=new Lazy<HardwareCaps>(DetectHardware);
    internal static HardwareCaps Hardware{get{return DetectedHardware.Value;}}
    internal static string GpuName{get{return Hardware.Name;}}
    internal static bool HasRtx{get{return !Hardware.Known||Hardware.Rtx;}}
    internal static bool HasNvidia{get{return !Hardware.Known||Hardware.Nvidia;}}
    internal static bool HasDitto{get{return File.Exists(Path.Combine(Root,"bin","dittosr","amd_fidelityfx_dx12.dll"));}}
    internal static bool HasDlss{get{return File.Exists(Path.Combine(Root,"bin","dlss","nvngx_dlss.dll"));}}
    internal static bool HasDlssFg{get{return File.Exists(Path.Combine(Root,"bin","dlss","nvngx_dlssg.dll"));}}
    internal static bool HasRayReconstruction{get{return File.Exists(Path.Combine(Root,"bin","dlss","nvngx_dlssd.dll"));}}
    internal static bool HasFsr{get{return File.Exists(Path.Combine(Root,"bin","fsr","amd_fidelityfx_upscaler_dx12.dll"))&&File.Exists(Path.Combine(Root,"bin","fsr","amd_fidelityfx_loader_dx12.dll"));}}
    internal static bool HasFsrFg{get{return File.Exists(Path.Combine(Root,"bin","fsr","amd_fidelityfx_framegeneration_dx12.dll"))&&File.Exists(Path.Combine(Root,"bin","fsr","amd_fidelityfx_loader_dx12.dll"));}}
    internal static bool IsDlss(string mode){return !String.IsNullOrEmpty(mode)&&mode!="off"&&!mode.StartsWith("fsr-")&&!mode.StartsWith("ditto-");}
    internal static bool UpscalerAllowed(HardwareCaps h,string mode,bool dlss,bool fsr,bool ditto){
        return mode=="off"||IsDlss(mode)&&dlss&&(!h.Known||h.Rtx)||mode.StartsWith("fsr-")&&fsr||mode.StartsWith("ditto-")&&ditto;
    }
    internal static bool GeneratorAllowed(HardwareCaps h,string mode,bool dlss,bool fsr,bool ditto){
        return mode=="auto"||mode=="dlss"&&dlss&&(!h.Known||h.CanTryDlssFg)||mode=="fsr"&&fsr;
    }
    internal static bool UpscalerAvailable(string mode){return UpscalerAllowed(Hardware,mode,HasDlss,HasFsr,HasDitto);}
    internal static bool FgAvailable(string mode){return GeneratorAllowed(Hardware,mode,HasDlssFg,HasFsrFg,HasDitto);}
    internal static bool OlderRtx{get{return Hardware.Known&&Hardware.OldRtx;}}
    internal static bool NativeDlssFg{get{return HasDlssFg&&(!Hardware.Known||Hardware.CanTryDlssFg);}}
    internal static bool MultiFrameGpu{get{return Hardware.Known&&Hardware.Blackwell;}}
    internal static int MaxFgFor(HardwareCaps h,string backend,bool fsr,bool dlss,bool experimental=false){
        if(backend=="mvfg"||backend=="ditto")backend="fsr";
        if(backend=="auto"){
            if((!h.Known||h.CanTryDlssFg)&&dlss)backend="dlss";
            else if(fsr)backend="fsr";else return 1; // Off only, no legacy fallback
        }
        if(backend=="fsr")return fsr?2:1;
        if(backend!="dlss"||!dlss||h.Known&&!h.CanTryDlssFg)return 1;
        return !h.Known||h.Blackwell?6:2;
    }
    internal static int MaxFg(string backend,bool experimental=false){return MaxFgFor(Hardware,backend,HasFsrFg,HasDlssFg,experimental);}
    internal static bool SupportsFramegen(string res,string upscaler){return upscaler!="off";}
    internal static string CompatibleUpscaler(string mode){
        if(UpscalerAvailable(mode))return mode;
        if(UpscalerAvailable("fsr-native"))return "fsr-native";
        if(UpscalerAvailable("dlaa"))return "dlaa";
        if(UpscalerAvailable("ditto-native"))return "ditto-native";
        return "off";
    }
    internal static string SelectCacheLocation(string folder){
        string f=LocalPath(folder);
        if(ViCacheReuse.HasCatalog(f)||Path.GetFileName(f.TrimEnd('\\')).Equals("VI-cache",StringComparison.OrdinalIgnoreCase)
            ||Path.GetFileName(f.TrimEnd('\\')).Equals("VI-1.2.3-cache",StringComparison.OrdinalIgnoreCase))return f;
        string stable=Path.Combine(f,"VI-cache");
        string legacy=Path.Combine(f,"VI-1.2.3-cache");
        if(!Directory.Exists(stable)&&ViCacheReuse.HasCatalog(legacy))return LocalPath(legacy);
        return stable;
    }
    internal static string LocalPath(string p){
        if(String.IsNullOrWhiteSpace(p))throw new IOException("Missing local path.");
        string f=Path.GetFullPath(p);
        if(f.StartsWith(@"\\",StringComparison.Ordinal))throw new IOException("Select local storage.");
        for(string cur=f;!String.IsNullOrEmpty(cur);cur=Path.GetDirectoryName(cur)){
            if((File.Exists(cur)||Directory.Exists(cur))&&(File.GetAttributes(cur)&FileAttributes.ReparsePoint)!=0)throw new IOException("Redirected storage is not supported: "+cur);
            if(cur==Path.GetPathRoot(cur))break;
        }
        return f;
    }
    private static string Game(ViSettings s){
        string p=LocalPath(s.GamePath);
        if(Directory.Exists(p))p=Path.Combine(p,TitleExe);
        if(!File.Exists(p)||!String.Equals(Path.GetFileName(p),TitleExe,StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("Select the folder containing "+TitleExe);
        return p;
    }
    private static string Cache(ViSettings s){
        return String.IsNullOrWhiteSpace(s.CacheDirectory)?Path.Combine(Root,"cache"):LocalPath(s.CacheDirectory);
    }
    // Upstream 1.2.4 renamed these fields. Use one canonical name in
    // JSON, Quality, native INI and F1, while accepting every legacy key.
    internal static readonly Dictionary<string,string> RenamedNativeKeys=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase){{"lod_scale","object_detail_distance"},{"tex_lod_scale_global","texture_distance_all"},{"tex_lod_scale_mat_high","texture_distance_high_mat"},{"tex_lod_scale_mat_med","texture_distance_medium_mat"},{"tex_lod_scale_mat_low","texture_distance_low_mat"},{"tex_lod_scale_buildings","texture_distance_buildings"},{"tex_lod_scale_objects","texture_distance_objects"},{"tex_lod_scale_hd","texture_distance_hd_models"},{"tex_lod_scale_orphan_hd","texture_distance_lone_hd"},{"tex_lod_scale_lod","texture_distance_distant"},{"tex_lod_scale_slod1","texture_distance_far_1"},{"tex_lod_scale_slod2","texture_distance_far_2"},{"tex_lod_scale_slod3","texture_distance_far_3"},{"tex_lod_scale_slod4","texture_distance_far_4"},{"max_tex_upgrades_per_frame","texture_upgrades_a_frame"},{"decoration_resolution_shift","decoration_texture_shift"},{"manual_mip_bias","texture_level_bias"},{"ped_max_texture_quality","people_texture_limit"},{"ped_prop_max_texture_quality","people_props_texture_limit"},{"vehicle_max_texture_quality","vehicle_texture_limit"},{"weapon_max_texture_quality","weapon_texture_limit"}};
    internal static string NativeKey(string k){
        string v;return RenamedNativeKeys.TryGetValue(k,out v)?v:k;
    }
    private static Dictionary<string,string> ReadIni(string path){
        var r=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        if(File.Exists(path))foreach(string line in File.ReadAllLines(path)){
            string t=line.Trim();int i=t.IndexOf('=');
            if(i>0&&!t.StartsWith("#")&&!t.StartsWith(";")){
                string k=t.Substring(0,i).Trim();
                if(String.Equals(path,LiveIni,StringComparison.OrdinalIgnoreCase))k=NativeKey(k);
                r[k]=t.Substring(i+1).Split(';','#')[0].Trim();
            }
        }
        return r;
    }
    private static void WriteIni(string path,Dictionary<string,string> values,IEnumerable<string> remove=null){
        var removing=new HashSet<string>(remove??new string[0],StringComparer.OrdinalIgnoreCase);
        var lines=File.Exists(path)?File.ReadAllLines(path).ToList():new List<string>();
        var next=new List<string>();var done=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(string line in lines){
            string t=line.Trim();int i=t.IndexOf('=');string value;
            string key=i>0?t.Substring(0,i).Trim():String.Empty;
            if(String.Equals(path,LiveIni,StringComparison.OrdinalIgnoreCase))key=NativeKey(key);
            if(i>0&&!t.StartsWith("#")&&!t.StartsWith(";")&&values.TryGetValue(key,out value)){
                if(done.Add(key)){int c=t.IndexOfAny(new[]{';','#'},i+1);next.Add(key+" = "+value+(c>=0?" "+t.Substring(c):""));}
            }else if(i<=0||t.StartsWith("#")||t.StartsWith(";")||!removing.Contains(t.Substring(0,i).Trim()))next.Add(line);
        }
        foreach(var kv in values)if(done.Add(kv.Key))next.Add(kv.Key+" = "+kv.Value);
        WriteAtomic(path,String.Join("\r\n",next)+"\r\n");
    }
    private static void WriteAtomic(string path,string content){
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        string tmp=path+"."+Guid.NewGuid().ToString("N")+".tmp";
        try{File.WriteAllText(tmp,content,new UTF8Encoding(false));if(File.Exists(path))File.Replace(tmp,path,null);else File.Move(tmp,path);}
        finally{if(File.Exists(tmp))File.Delete(tmp);}
    }
    internal static Dictionary<string,string> NormalizeAdvanced(Dictionary<string,string> a,Dictionary<string,string> legacy=null){
        var old=new Dictionary<string,string>(a??legacy??new Dictionary<string,string>(),StringComparer.Ordinal);
        foreach(var pair in RenamedNativeKeys){
            string value;
            if(!old.ContainsKey("VI_NATIVE_"+pair.Value)&&old.TryGetValue("VI_NATIVE_"+pair.Key,out value))old["VI_NATIVE_"+pair.Value]=value;
        }
        var result=new Dictionary<string,string>(StringComparer.Ordinal);
        foreach(var spec in ViOptionSpec.All){
            string value;
            if(!old.TryGetValue(spec.Key,out value)){
                if(spec.Key=="VI_FULLSCREEN")old.TryGetValue("VICTORY_FULLSCREEN",out value);
                else if(spec.Key=="VI_DLSS_PRESET")old.TryGetValue("VICTORY_DLSS_PRESET",out value);
                else if(spec.Key=="VI_MOUSE_CAPTURE")old.TryGetValue("VICTORY_MOUSE_CAPTURE",out value);
            }
            if(spec.Key=="LARP_EXPOSURE"&&(value=="0.5"||value=="1.0"))value="+"+value;
            result[spec.Key]=spec.Normalize(value,false);
        }
        return result;
    }
    internal static Dictionary<string,string> ViCompatibilityProfile(){
        return new Dictionary<string,string>{{"VI_STREAM_BUDGET_MB","2500"},{"VI_CARD_BUDGET_MB","default"},{"LARP_PIPELINE_WAIT_MS","0"},{"LARP_KEEP_DRAWN_PIPELINES","1"},{"LARP_TEXTURE_DETAIL","full"},{"LARP_EXPOSURE","0.0"}};
    }
    private static void Normalize(ViSettings s){
        s.Profile=s.Profile=="series-x"?"series-x":"series-s";
        s.Resolution=ResolutionKey(s.Resolution);
        if(!new[]{"off","dlaa","ultra quality","quality","balanced","performance","ultra performance","fsr-native","fsr-ultra quality","fsr-quality","fsr-balanced","fsr-performance","fsr-ultra performance","ditto-native","ditto-ultra quality","ditto-quality","ditto-balanced","ditto-performance","ditto-ultra performance"}.Contains(s.Dlss))s.Dlss="quality";
        if(s.FramegenType=="mvfg"||s.FramegenType=="ditto")s.FramegenType="fsr";
        if(!new[]{"auto","dlss","fsr"}.Contains(s.FramegenType))s.FramegenType="auto";
        if(File.Exists(EnginePath)&&Hardware.Known){
            s.Dlss=CompatibleUpscaler(s.Dlss);
            if(!FgAvailable(s.FramegenType))s.FramegenType="auto";
        }
        bool experimental=s.AdvancedOptions!=null&&s.AdvancedOptions.ContainsKey("LARP_MFG_UNLOCKER")&&s.AdvancedOptions["LARP_MFG_UNLOCKER"]=="1";
        int fgMax=MaxFg(s.FramegenType,experimental);
        s.Framegen=s.Framegen<2||s.Dlss=="off"||fgMax<2?0:Math.Min(s.Framegen,fgMax);
        s.Fps=Math.Max(0,Math.Min(1000,s.Fps));
        s.MouseSensitivity=Math.Max(25,Math.Min(650,s.MouseSensitivity??100));
        s.MouseAimSensitivity=Math.Max(10,Math.Min(200,s.MouseAimSensitivity??100));
        if(s.AdvancedOptions==null)s.AdvancedOptions=new Dictionary<string,string>();
        if(!s.AdvancedOptions.ContainsKey("VI_PERF_SIZE"))s.AdvancedOptions["VI_PERF_SIZE"]=s.FpsHud?"1":"0";
        s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);
        // Full offline release exposes the native NGX route, not external
        // Streamline plugins or a mod DLL that the package cannot supply.
        s.AdvancedOptions["LARP_FG_BACKEND"]="ngx";
        s.AdvancedOptions["LARP_MFG_UNLOCKER"]="0";
        s.FpsHud=s.AdvancedOptions["VI_PERF_SIZE"]!="0";
        s.AdvancedOptions["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";
        s.CacheDirectory=Cache(s);s.NightFill=false;
        if(s.MouseBindings==null)s.MouseBindings=DefaultMouseBindings();
        s.NativeBindings=ViNativeControls.Copy(s.NativeBindings);
    }
    public static ViSettings Load(){
        var js=new JavaScriptSerializer();ViSettings s=new ViSettings();
        bool existing=File.Exists(Config);
        if(existing)s=js.Deserialize<ViSettings>(File.ReadAllText(Config))??s;
        else if(File.Exists(Legacy)){
            s=js.Deserialize<ViSettings>(File.ReadAllText(Legacy))??s;
            // Keep a known VI catalog; the engine's full shader/PSO keys
            // and adapter/driver scopes remain the compatibility authority.
            if(!ViCacheReuse.HasCatalog(s.CacheDirectory))s.CacheDirectory=null;
            s.BoosterEnabled=false;
        }
        if(String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(Path.Combine(Root,"game-dir.txt")))s.GamePath=File.ReadAllText(Path.Combine(Root,"game-dir.txt")).Trim();
        if(String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(Path.Combine(Root,TitleExe)))s.GamePath=Path.Combine(Root,TitleExe);
        Normalize(s);
        // Native restart keys are owned by settings.ini. Import existing
        // values when upgrading, including values selected before this UI.
        var native=ReadIni(LiveIni);
        var controlValues=ReadIni(Controls);
        if(File.Exists(Controls))s.NativeBindings=ViNativeControls.Copy(controlValues);
        foreach(var spec in ViOptionSpec.All){
            string current;
            if(spec.Key.StartsWith("VI_NATIVE_CONTROL_",StringComparison.Ordinal)){
                if(controlValues.TryGetValue(spec.Key.Substring(18),out current))s.AdvancedOptions[spec.Key]=spec.Normalize(current,false);
            }else if(spec.Key.StartsWith("VI_NATIVE_",StringComparison.Ordinal)&&native.TryGetValue(spec.Key.Substring(10),out current))
                s.AdvancedOptions[spec.Key]=spec.Normalize(current,false);
        }
        DateTime stamp=existing?File.GetLastWriteTimeUtc(Config):DateTime.MaxValue;
        string x;int n;double z;
        if(File.Exists(LiveIni)&&File.GetLastWriteTimeUtc(LiveIni)>stamp){
            var ini=ReadIni(LiveIni);
            if(ini.TryGetValue("frame_generation",out x)){if(x=="off")s.Framegen=0;else if(Int32.TryParse(x.TrimEnd('x'),out n))s.Framegen=n;}
            if(ini.TryGetValue("frame_rate",out x)&&Int32.TryParse(x,out n)){
                string schema;bool unified=ReadIni(PanelFile).TryGetValue("VI_MENU_SCHEMA",out schema)&&schema=="2";
                if(unified||new[]{30,40,60}.Contains(s.Fps)||n!=60)s.Fps=n;
            }
            if(ini.TryGetValue("frame_generator",out x))s.FramegenType=x=="default"?"auto":x;
            if(ini.TryGetValue("resolution",out x))s.Resolution=ResolutionKey(x);
            string backend,mode;
            if(ini.TryGetValue("upscaler",out backend)&&ini.TryGetValue("upscaler_mode",out mode))
                s.Dlss=backend=="off"?"off":backend=="fsr"?"fsr-"+mode:backend=="dittosr"?"ditto-"+mode:mode=="native"?"dlaa":mode;
            foreach(var pair in new[]{new[]{"exposure","LARP_EXPOSURE"},new[]{"texture_detail","LARP_TEXTURE_DETAIL"},new[]{"reflex","LARP_REFLEX"}})
                if(ini.TryGetValue(pair[0],out x))s.AdvancedOptions[pair[1]]=x;
        }
        if(File.Exists(Controls)&&File.GetLastWriteTimeUtc(Controls)>stamp){
            var c=ReadIni(Controls);
            if(c.TryGetValue("sensitivity",out x)&&Double.TryParse(x,NumberStyles.Float,CultureInfo.InvariantCulture,out z))s.MouseSensitivity=(int)Math.Round(z*100);
            if(c.TryGetValue("ads_sensitivity",out x)&&Double.TryParse(x,NumberStyles.Float,CultureInfo.InvariantCulture,out z))s.MouseAimSensitivity=(int)Math.Round(z*100);
            if(c.TryGetValue("enabled",out x))s.MouseKeyboard=x!="0";
            if(c.TryGetValue("invert_y",out x))s.AdvancedOptions["LARP_MOUSE_INVERT_Y"]=x;
            if(c.TryGetValue("wheel_invert",out x))s.AdvancedOptions["LARP_WHEEL_SCROLL_INVERT"]=x;
        }
        if(File.Exists(PanelFile)&&File.GetLastWriteTimeUtc(PanelFile)>stamp){
            var c=ReadIni(PanelFile);
            if(c.TryGetValue("VI_FPS_HUD",out x))s.AdvancedOptions["VI_PERF_SIZE"]=x=="1"?"1":"0";
            if(c.TryGetValue("VI_PERF_SIZE",out x)&&new[]{"0","1","2"}.Contains(x))s.AdvancedOptions["VI_PERF_SIZE"]=x;
            if(c.TryGetValue("VI_FULLSCREEN",out x)&&new[]{"0","1"}.Contains(x))s.AdvancedOptions["VI_FULLSCREEN"]=x;
            if(c.TryGetValue("VI_BINDINGS",out x)){var bindings=DecodeMouseBindings(x);if(bindings!=null)s.MouseBindings=bindings;}
        }
        var menu=Path.Combine(TitleData,"menu_style.ini");
        if(File.Exists(menu)&&File.GetLastWriteTimeUtc(menu)>stamp){
            var live=ReadIni(menu);
            foreach(var pair in new Dictionary<string,string>{{"ds_trigger_strength","LARP_DS_TRIGGER_STRENGTH"},{"ds_lightbar","LARP_DS_LIGHTBAR"},{"ds_haptics","LARP_DS_HAPTICS"},{"haptics_gain","LARP_HAPTICS_GAIN_DB"}}){
                string value;if(live.TryGetValue(pair.Key,out value))s.AdvancedOptions[pair.Value]=value;
            }
            foreach(string k in new[]{"panel_corner","panel_scale","panel_opacity","panel_color","panel_small_detail"}){
                string value;if(live.TryGetValue(k,out value))s.AdvancedOptions["LARP_"+k.ToUpperInvariant()]=value;
            }
        }
        Normalize(s);if(ProfileOverride!=null)s.Profile=ProfileOverride;return s;
    }
    internal static readonly string[][] OutputModes={
        new[]{"s-720","1280x720","720p (1280 x 720)"},
        new[]{"936","1664x936","936p (1664 x 936)"},
        new[]{"1080","1920x1080","1080p (1920 x 1080)"},
        new[]{"s-1440","2560x1440","1440p (2560 x 1440)"},
        new[]{"uw-1440","3440x1440","Ultrawide 3440 x 1440"},
        new[]{"4k","3840x2160","4K (3840 x 2160)"},
        new[]{"sw-1440","5120x1440","Super ultrawide 5120 x 1440"},
    };
    internal static string ResolutionKey(string value){
        if(value=="1440"||value=="1080to1440"||value=="1440p")return "s-1440";
        if(value=="720p")return "s-720";
        if(value=="936p")return "936";
        if(value=="1080p")return "1080";
        if(value=="2160p")return "4k";
        foreach(var mode in OutputModes)if(String.Equals(mode[0],value,StringComparison.OrdinalIgnoreCase)||String.Equals(mode[1],value,StringComparison.OrdinalIgnoreCase))return mode[0];
        return "1080";
    }
    internal static string Resolution(string r){return OutputModes.First(mode=>mode[0]==ResolutionKey(r))[1];}
    private static string Backend(ViSettings s){return s.Dlss=="off"?"off":s.Dlss.StartsWith("fsr-")?"fsr":s.Dlss.StartsWith("ditto-")?"dittosr":"dlss";}
    private static string UpscaleMode(ViSettings s){return s.Dlss=="dlaa"?"native":s.Dlss.StartsWith("fsr-")?s.Dlss.Substring(4):s.Dlss.StartsWith("ditto-")?s.Dlss.Substring(6):s.Dlss=="off"?"quality":s.Dlss;}
    private static string FgBackend(ViSettings s){return s.FramegenType=="auto"?"default":s.FramegenType;}
    private static string FgValue(ViSettings s){return s.Framegen==0?"off":s.Framegen+"x";}
    private static bool AnyEngine(){
        foreach(string name in new[]{"larp","VI-Engine","VI-Runner","VIsionEngine"}){var ps=Process.GetProcessesByName(name);bool found=ps.Length>0;foreach(var p in ps)p.Dispose();if(found)return true;}return false;
    }
    private static void WithEngine(Action action){
        using(var m=new Mutex(false,@"Local\VI.Runtime.Launch")){
            bool held;try{held=m.WaitOne(0);}catch(AbandonedMutexException){held=true;}
            if(!held)throw new InvalidOperationException("VI is already launching.");
            try{if(AnyEngine())throw new InvalidOperationException("Close the current VI instance first.");action();}
            finally{m.ReleaseMutex();}
        }
    }
    private static void Sync(ViSettings s){
        var a=s.AdvancedOptions;
        if(!File.Exists(LiveIni)){
            string selected=Path.Combine(Root,"VI-Selected-Profile.ini");
            if(File.Exists(selected))WriteAtomic(LiveIni,File.ReadAllText(selected));
        }
        var native=new Dictionary<string,string>{{"resolution",Resolution(s.Resolution)},{"frame_rate",s.Fps.ToString(CultureInfo.InvariantCulture)},{"upscaler",Backend(s)},{"upscaler_mode",UpscaleMode(s)},{"frame_generation",FgValue(s)},{"frame_generator",FgBackend(s)},{"exposure",a["LARP_EXPOSURE"]},{"texture_detail",a["LARP_TEXTURE_DETAIL"]},{"reflex",a["LARP_REFLEX"]}};
        var controls=new Dictionary<string,string>{{"sensitivity",(s.MouseSensitivity.Value/100.0).ToString(CultureInfo.InvariantCulture)},{"ads_sensitivity",(s.MouseAimSensitivity.Value/100.0).ToString(CultureInfo.InvariantCulture)},{"invert_y",a["LARP_MOUSE_INVERT_Y"]},{"wheel_invert",a["LARP_WHEEL_SCROLL_INVERT"]},{"enabled",s.MouseKeyboard?"1":"0"}};
        foreach(var kv in a){
            if(kv.Key.StartsWith("VI_NATIVE_CONTROL_",StringComparison.Ordinal))controls[kv.Key.Substring(18)]=kv.Value;
            else if(kv.Key.StartsWith("VI_NATIVE_",StringComparison.Ordinal))native[kv.Key.Substring(10)]=kv.Value;
        }
        WriteIni(LiveIni,native);
        foreach(var kv in ViNativeControls.Copy(s.NativeBindings))controls[kv.Key]=kv.Value;
        if(!controls.ContainsKey("profile"))controls["profile"]=ViNativeControls.Profile(s.NativeBindings);
        WriteIni(Controls,controls,ViNativeControls.BindingKeys);
        var menu=new Dictionary<string,string>();
        foreach(string k in new[]{"panel_corner","panel_scale","panel_opacity","panel_color","panel_small_detail"}){
            string v=a["LARP_"+k.ToUpperInvariant()];
            if(v=="default")v=k=="panel_corner"?"top-left":k=="panel_scale"?"100":k=="panel_opacity"?"50":k=="panel_color"?"black":"1";
            menu[k]=v;
        }
        menu["ds_trigger_strength"]=a["LARP_DS_TRIGGER_STRENGTH"];
        menu["ds_lightbar"]=a["LARP_DS_LIGHTBAR"]=="default"?"dynamic":a["LARP_DS_LIGHTBAR"];
        menu["ds_haptics"]=a["LARP_DS_HAPTICS"];
        menu["haptics_gain"]=a["LARP_HAPTICS_GAIN_DB"];
        menu["display_mode"]=a["VI_FULLSCREEN"]=="1"?"borderless":"windowed";
        WriteIni(Path.Combine(TitleData,"menu_style.ini"),menu);
        WriteIni(PanelFile,new Dictionary<string,string>{{"VI_MOUSE_PERCENT",s.MouseSensitivity.Value.ToString()},{"VI_AIM_PERCENT",s.MouseAimSensitivity.Value.ToString()},{"VI_FRAMEGEN",s.Framegen.ToString()},{"VI_FPS_HUD",s.FpsHud?"1":"0"},{"VI_PERF_SIZE",a["VI_PERF_SIZE"]},{"VI_MENU_SCHEMA","2"},{"VI_FULLSCREEN",a["VI_FULLSCREEN"]},{"VI_BINDINGS",EncodeMouseBindings(s.MouseBindings)}});
        if(!String.IsNullOrWhiteSpace(s.GamePath))WriteAtomic(Path.Combine(Root,"game-dir.txt"),Path.GetDirectoryName(Game(s))+"\r\n");
        WriteIni(Path.Combine(Root,"options.ini"),new Dictionary<string,string>{{"frame_rate",s.Fps.ToString()},{"stream_budget",a["VI_STREAM_BUDGET_MB"]=="default"?"2500":a["VI_STREAM_BUDGET_MB"]}});
    }
    private static void RememberPreviousCaches(ViSettings s){
        ViSettings previous=null;
        if(File.Exists(Config))previous=new JavaScriptSerializer().Deserialize<ViSettings>(File.ReadAllText(Config));
        var sources=(s.PreviousCacheDirectories??new string[0]).AsEnumerable();
        if(previous!=null){
            sources=sources.Concat(previous.PreviousCacheDirectories??new string[0]);
            if(!String.IsNullOrWhiteSpace(previous.CacheDirectory))sources=sources.Concat(new[]{previous.CacheDirectory});
        }
        // Only previously selected local cache roots, never a disk-wide search.
        // Do not import data/saves or follow junctions.
        s.PreviousCacheDirectories=ViCacheReuse.Sources(Cache(s),sources);
    }
    public static void Save(ViSettings s){
        if(AnyEngine())throw new InvalidOperationException("Close the game before changing startup settings; use F1 for live settings.");
        Normalize(s);RememberPreviousCaches(s);if(!String.IsNullOrWhiteSpace(s.GamePath))Game(s);
        Sync(s);
        WriteAtomic(Config,new JavaScriptSerializer().Serialize(s));
    }
    internal static ViSettings CopySettings(ViSettings s){
        var js=new JavaScriptSerializer();return js.Deserialize<ViSettings>(js.Serialize(s));
    }
    private static bool SameKeys(int[] a,int[] b){
        return (a??new int[0]).SequenceEqual(b??new int[0]);
    }
    private static Dictionary<string,T> MergeMap<T>(IDictionary<string,T> baseline,IDictionary<string,T> draft,IDictionary<string,T> latest,Func<T,T,bool> equal){
        var result=new Dictionary<string,T>(StringComparer.OrdinalIgnoreCase);
        baseline=baseline??new Dictionary<string,T>();draft=draft??new Dictionary<string,T>();latest=latest??new Dictionary<string,T>();
        foreach(string k in baseline.Keys.Concat(draft.Keys).Concat(latest.Keys).Distinct(StringComparer.OrdinalIgnoreCase)){
            T old,now,newest;bool a=baseline.TryGetValue(k,out old),b=draft.TryGetValue(k,out now),c=latest.TryGetValue(k,out newest);
            if(a!=b||(a&&b&&!equal(old,now))){if(b)result[k]=now;}
            else if(c)result[k]=newest;
        }
        return result;
    }
    internal static ViSettings MergeLiveSettings(ViSettings baseline,ViSettings draft,ViSettings latest){
        var merged=CopySettings(draft);
        merged.PreviousCacheDirectories=(draft.PreviousCacheDirectories??new string[0]).Concat(latest.PreviousCacheDirectories??new string[0]).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        // All scalar preferences that the current F1 can change.
        if(draft.Fps==baseline.Fps)merged.Fps=latest.Fps;
        if(draft.Framegen==baseline.Framegen)merged.Framegen=latest.Framegen;
        if(draft.FramegenType==baseline.FramegenType)merged.FramegenType=latest.FramegenType;
        if(draft.MouseSensitivity==baseline.MouseSensitivity)merged.MouseSensitivity=latest.MouseSensitivity;
        if(draft.MouseAimSensitivity==baseline.MouseAimSensitivity)merged.MouseAimSensitivity=latest.MouseAimSensitivity;
        if(draft.MouseKeyboard==baseline.MouseKeyboard)merged.MouseKeyboard=latest.MouseKeyboard;
        merged.AdvancedOptions=MergeMap(baseline.AdvancedOptions,draft.AdvancedOptions,latest.AdvancedOptions,(a,b)=>a==b);
        merged.MouseBindings=MergeMap(baseline.MouseBindings,draft.MouseBindings,latest.MouseBindings,SameKeys);
        merged.NativeBindings=MergeMap(baseline.NativeBindings,draft.NativeBindings,latest.NativeBindings,(a,b)=>a==b);
        merged.FpsHud=merged.AdvancedOptions["VI_PERF_SIZE"]!="0";
        return merged;
    }
    private static string Quote(string arg){
        if(arg.IndexOfAny(new[]{'\0','\r','\n'})>=0)throw new ArgumentException("Invalid argument.");
        return "\""+Regex.Replace(arg,"(\\\\*)(\"|$)",m=>m.Groups[1].Value+m.Groups[1].Value+(m.Groups[2].Length==0?"":"\\\""))+"\"";
    }
    internal static Dictionary<string,int[]> DecodeMouseBindings(string raw){
        var result=DefaultMouseBindings().ToDictionary(p=>p.Key,p=>new int[0],StringComparer.Ordinal);
        if(raw=="none")return result;
        var seen=new HashSet<int>();
        foreach(string item in raw.Split(',')){
            var parts=item.Split(':');int k;int[] keys;
            if(parts.Length!=2||!Int32.TryParse(parts[0],NumberStyles.None,CultureInfo.InvariantCulture,out k)||k<=0||k>255||
               new[]{0x70,0x71,0x72,0x74,0x75,0x76,0x77,0x78,0x79,0x7a}.Contains(k)||!seen.Add(k)||
               !result.TryGetValue(parts[1],out keys)||keys.Length>=3)return null;
            result[parts[1]]=keys.Concat(new[]{k}).ToArray();
        }
        return result;
    }
    private static string EncodeMouseBindings(Dictionary<string,int[]> bindings){
        var used=new HashSet<int>();var list=new List<string>();
        foreach(string name in DefaultMouseBindings().Keys){int[] codes;if(!bindings.TryGetValue(name,out codes)||codes==null)continue;foreach(int k in codes)
            if(k>0&&k<=255&&!new[]{0x70,0x71,0x72,0x74,0x75,0x76,0x77,0x78,0x79,0x7a}.Contains(k)&&used.Add(k))list.Add(k.ToString(CultureInfo.InvariantCulture)+":"+name);}
        return list.Count==0?"none":String.Join(",",list);
    }
    internal static ProcessStartInfo StartInfo(ViSettings s,IEnumerable<string> args,bool capture){
        Normalize(s);
        string bin=Path.GetDirectoryName(EnginePath);string game=Game(s);string cache=Cache(s);
        var info=new ProcessStartInfo(EnginePath){Arguments=String.Join(" ",args.Select(Quote)),WorkingDirectory=bin,UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=capture,RedirectStandardError=capture};
        var env=info.EnvironmentVariables;
        foreach(string k in env.Keys.Cast<string>().Where(k=>k.StartsWith("LARP_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("DARNER_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("VI_",StringComparison.OrdinalIgnoreCase)).ToArray())env.Remove(k);
        env["LARP_GAME_DIR"]=Path.GetDirectoryName(game);
        env["LARP_CACHE_DIR"]=cache;
        env["LARP_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");
        env["LARP_DATA_DIR"]=Data;
        env["LARP_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");
        env["LARP_DLSS_PATH"]=Path.Combine(bin,"dlss");
        env["LARP_FSR_PATH"]=Path.Combine(bin,"fsr");
        env["LARP_SDL_PATH"]=bin;
        env["LARP_CONTROLS_INI"]=Controls;
        env["LARP_VI_LIVE_FILE"]=PanelFile;
        env["LARP_VI_F2_FG"]=s.FramegenReady||s.Framegen>0?"1":"0";
        env["LARP_PERF_OVERLAY"]=s.AdvancedOptions["VI_PERF_SIZE"]=="2"?"medium":s.FpsHud?"mini":"off";
        env["LARP_DISPLAY_MODE"]=s.AdvancedOptions["VI_FULLSCREEN"]=="1"?"borderless":"windowed";
        env["LARP_CONTROLS"]=!s.MouseKeyboard||s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="0"?"pad":s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="1"?"mnk":"auto";
        env["LARP_VI_WHEEL_MODE"]=s.AdvancedOptions["VI_WHEEL_MODE"];
        if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="vi")env["LARP_VI_BINDINGS"]=EncodeMouseBindings(s.MouseBindings);
        if(!new[]{30,40,60}.Contains(s.Fps))env["LARP_FRAME_RATE"]=s.Fps.ToString(CultureInfo.InvariantCulture);
        if(s.AdvancedOptions["VI_DLSS_PRESET"]!="default")env["LARP_DLSS_PRESET"]=s.AdvancedOptions["VI_DLSS_PRESET"];
        foreach(var kv in s.AdvancedOptions){
            if(!kv.Key.StartsWith("LARP_")||kv.Key=="LARP_VI_FPS_HUD"||kv.Key=="LARP_EXPOSURE"||kv.Key=="LARP_TEXTURE_DETAIL"||kv.Key=="LARP_REFLEX"||kv.Key=="LARP_MOUSE_INVERT_Y"||kv.Key=="LARP_WHEEL_SCROLL_INVERT"||kv.Value=="default")continue;
            env[kv.Key]=kv.Value;
        }
        env["LARP_LOG"]="info";
        return info;
    }
    private static string LimitBudget(string selected,int cap,bool capDefault){
        int value;
        if(selected=="default"&&!capDefault)return selected;
        if(Int32.TryParse(selected,NumberStyles.None,CultureInfo.InvariantCulture,out value)&&value>0&&value<=cap)return selected;
        return cap.ToString(CultureInfo.InvariantCulture);
    }
    // Launch-time limits only: do not overwrite the user's requested settings.
    internal static string[] EffectiveMemoryBudgets(HardwareCaps h,string profile,string stream,string card,bool enabled){
        if(!enabled)return new[]{stream,card};
        if(h!=null&&h.Known&&h.Nvidia&&h.VramMiB>=3500&&h.VramMiB<=8192){
            int streamCap=h.VramMiB<5000?1000:h.VramMiB<=6500?1500:2500;
            int cardCap=h.VramMiB<5000?2048:h.VramMiB<=6500?4096:6144;
            return new[]{LimitBudget(stream,streamCap,true),LimitBudget(card,cardCap,true)};
        }
        // Values at or above the title's own budget are ignored by the engine.
        int requested;
        if(Int32.TryParse(stream,NumberStyles.None,CultureInfo.InvariantCulture,out requested)){
            if(profile=="series-s"&&requested>=3977)stream="3500";
            else if(profile=="series-x"&&requested>=6236)stream="6000";
        }
        return new[]{stream,card};
    }
    internal static int? ParseShaderHeap(string output,string exe){
        if(String.IsNullOrEmpty(output)||String.IsNullOrEmpty(exe))return null;
        var line=Regex.Match(output,@"^"+Regex.Escape(exe)+@": [^\r\n]*shader heap (?:(?<mb>[0-9]+) MiB\b|not set\b)",
            RegexOptions.IgnoreCase|RegexOptions.Multiline);
        if(!line.Success)return null;
        int n;
        return line.Groups["mb"].Success?(Int32.TryParse(line.Groups["mb"].Value,out n)?(int?)n:null):512;
    }
    internal static int RecommendedShaderHeap(HardwareCaps h){
        return h!=null&&h.Known&&h.Nvidia&&h.VramMiB>0?(h.VramMiB<=8192?1024:2048):0;
    }
    private static int? ReadShaderHeap(){
        var info=new ProcessStartInfo(EnginePath,"nv-profile"){WorkingDirectory=Path.GetDirectoryName(EnginePath),
            UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true};
        var output=new StringBuilder();
        using(var p=new Process{StartInfo=info}){
            p.OutputDataReceived+=(o,e)=>{if(e.Data!=null)lock(output)output.AppendLine(e.Data);};
            p.ErrorDataReceived+=(o,e)=>{};
            p.Start();p.BeginOutputReadLine();p.BeginErrorReadLine();
            if(!p.WaitForExit(6000))return null;
            p.WaitForExit();
            if(p.ExitCode!=0)return null;
            lock(output)return ParseShaderHeap(output.ToString(),Path.GetFileName(EnginePath));
        }
    }
    // Read-only driver check. Driver settings are never changed by this launcher.
    private static void CheckShaderHeap(Action<string> progress){
        int recommended=RecommendedShaderHeap(Hardware);
        if(recommended==0)return;
        int? current;
        try{current=ReadShaderHeap();}catch(Exception e){
            if(progress!=null)progress("NVIDIA shader heap query failed: "+e.Message);
            return;
        }
        if(!current.HasValue){if(progress!=null)progress("NVIDIA shader heap could not be verified.");return;}
        if(current.Value>=1024){if(progress!=null)progress("NVIDIA shader heap verified: "+current.Value+" MiB.");return;}
        var command="& '"+EnginePath.Replace("'","''")+"' nv-profile --mb "+recommended.ToString(CultureInfo.InvariantCulture);
        var answer=System.Windows.Forms.MessageBox.Show(
            "NVIDIA shader heap is "+current.Value+" MiB. This may contribute to DXGI device-removed errors (0x887A0005).\n"+
            "Recommended for this GPU: "+recommended+" MiB. To apply, run the following command once in an Administrator PowerShell:\n\n"+
            command+"\n\nThe launcher does not change driver settings. Continue with the current shader heap?",
            "VI / NVIDIA driver preflight",System.Windows.Forms.MessageBoxButtons.YesNo,
            System.Windows.Forms.MessageBoxIcon.Warning,System.Windows.Forms.MessageBoxDefaultButton.Button2);
        if(answer!=System.Windows.Forms.DialogResult.Yes)throw new IOException("Launch canceled. Apply the recommended NVIDIA profile, then start VI again.");
        if(progress!=null)progress("Continuing with existing NVIDIA shader heap: "+current.Value+" MiB.");
    }
    internal static bool DeviceRemovedInLogTail(string text){
        return Regex.IsMatch(text??"", @"(?im)^VI exit: [^\r\n]*\(0x887A0005\)\s*$");
    }
    internal static bool PreviousPlayDeviceRemoved(string logDirectory){
        try{
            if(!Directory.Exists(logDirectory))return false;
            var latest=new DirectoryInfo(logDirectory).GetFiles("vi-play-*.log")
                .OrderByDescending(f=>f.LastWriteTimeUtc).ThenByDescending(f=>f.Name,StringComparer.Ordinal).FirstOrDefault();
            if(latest==null)return false;
            using(var f=new FileStream(latest.FullName,FileMode.Open,FileAccess.Read,FileShare.ReadWrite)){
                f.Seek(Math.Max(0,f.Length-8192),SeekOrigin.Begin);
                using(var reader=new StreamReader(f,Encoding.UTF8))return DeviceRemovedInLogTail(reader.ReadToEnd());
            }
        }catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}
    }
    private static IEnumerable<string> PlayArgs(ViSettings s,string[] budgets){
        yield return "run";yield return Game(s);yield return "--execute";yield return "--console";yield return s.Profile;
        if(budgets[0]!="default"){yield return "--stream-budget";yield return budgets[0];}
        if(budgets[1]!="default"){yield return "--card-budget";yield return budgets[1];}
        if(!KeepIntro){yield return "--";yield return "-skipToIIS";}
    }
    private static string Hash(string p){using(var h=SHA256.Create())using(var f=File.OpenRead(p))return BitConverter.ToString(h.ComputeHash(f)).Replace("-","");}
    internal sealed class Entry {public string path{get;set;}public string sha256{get;set;}public long bytes{get;set;}}
    internal static readonly string[] RequiredOfflineFiles={
        "GTA-VI.exe","VI-Settings.exe","bin/VI-Runner.exe","bin/VI-Engine.exe",
        "bin/msvcp140.dll","bin/vcruntime140.dll","bin/vcruntime140_1.dll",
        "bin/SDL3.dll","LICENSE-SDL3.txt",
        "bin/D3D12/D3D12Core.dll","bin/D3D12/d3d12SDKLayers.dll",
        "bin/dlss/nvngx_dlss.dll","bin/dlss/nvngx_dlssg.dll","bin/dlss/nvngx_dlssd.dll",
        "bin/fsr/amd_fidelityfx_loader_dx12.dll","bin/fsr/amd_fidelityfx_upscaler_dx12.dll",
        "bin/fsr/amd_fidelityfx_framegeneration_dx12.dll"
    };
    internal static void CheckOfflineEntries(IEnumerable<string> paths){
        var seen=new HashSet<string>(paths,StringComparer.OrdinalIgnoreCase);
        foreach(var path in RequiredOfflineFiles)
            if(!seen.Contains(path))throw new IOException("Incomplete offline VI package: "+path);
    }
    private static void CheckPackage(Action<string> report){
        if(report!=null)report("Verifying complete offline VI package.");
        var entries=new JavaScriptSerializer().Deserialize<Entry[]>(File.ReadAllText(Path.Combine(Root,"vi-package.json")));
        if(entries==null||entries.Length<265)throw new IOException("Incomplete VI manifest.");
        var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(var e in entries){
            if(String.IsNullOrEmpty(e.path)||e.path.Split('/').Any(x=>x==".."||x=="."||x=="")||e.path.Contains(":")||e.path.Contains("\\")||!seen.Add(e.path))throw new IOException("Invalid package manifest path.");
            var f=LocalPath(Path.Combine(Root,e.path.Replace('/',Path.DirectorySeparatorChar)));
            if(!File.Exists(f)||new FileInfo(f).Length!=e.bytes||!String.Equals(Hash(f),e.sha256,StringComparison.OrdinalIgnoreCase))throw new IOException("VI package verification failed: "+e.path);
        }
        CheckOfflineEntries(seen);
        if(report!=null)report("Offline dependencies verified: DirectX, FSR, DLSS, SDL and Visual C++ runtimes.");
    }
    private static string Log(string name){Directory.CreateDirectory(LogsDirectory);return Path.Combine(LogsDirectory,"vi-"+name+"-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff")+".log");}
    private static void WaitForPreparation(Process p,string log,Action<string> progress,bool only,string ack){
        string tail="",failure="";bool started=false,handedOff=false,acknowledged=false,ready=false;
        var gate=new ViPreparationGate();
        FileStream fs=null;StreamReader reader=null;
        Action<string> accept=line=>{
            line=line.TrimEnd('\r');gate.Observe(line);
            if(line=="VI_TITLE_STARTED")started=true;
            if(line.StartsWith("VI_STARTUP_READY ",StringComparison.Ordinal)&&line.Contains("pending=0"))ready=true;
            if(line=="VI_PRESTART_UI_ACKNOWLEDGED")acknowledged=true;
            if(line.StartsWith("Error:")||line.StartsWith("VI exit:"))failure=line;
            if(progress!=null&&(line.StartsWith("VI_PRESTART_")||line.StartsWith("VI_STARTUP_")||line=="VI_TITLE_STARTED"))progress(line);
            if(!only&&line=="VI_PRESTART_RELEASE"){
                if(!gate.Prepared()||!ready||!started||handedOff||progress==null)
                    throw new IOException("Incomplete VI preparation. "+gate.Summary);
                progress(ViLaunchHandoff.Marker);
                ViLaunchHandoff.PublishAcknowledgement(ack);
                handedOff=true;
            }
        };
        Action drain=()=>{
            if(reader==null&&File.Exists(log)){
                try{fs=new FileStream(log,FileMode.Open,FileAccess.Read,FileShare.ReadWrite);reader=new StreamReader(fs,Encoding.UTF8,true);}
                catch(IOException){if(fs!=null)fs.Dispose();fs=null;}
            }
            if(reader==null)return;
            tail+=reader.ReadToEnd();int at;
            while((at=tail.IndexOf('\n'))>=0){accept(tail.Substring(0,at));tail=tail.Substring(at+1);}
        };
        try{
            for(;;){
                drain();
                if(!only&&handedOff&&acknowledged&&started&&ready&&!p.HasExited)return;
                if(p.HasExited){
                    drain();if(tail.Length!=0)accept(tail);
                    if(only&&gate.Accepted(p.ExitCode))return;
                    throw new InvalidOperationException("VI preparation did not complete successfully. "+gate.Summary+" "+failure+"\nLog: "+log);
                }
                Thread.Sleep(150);
            }
        }finally{if(reader!=null)reader.Dispose();else if(fs!=null)fs.Dispose();}
    }
    private static void LaunchPrepared(ViSettings s,Action<string> progress,bool only){
        CheckPackage(progress);CheckShaderHeap(progress);Sync(s);Directory.CreateDirectory(Cache(s));
        RememberPreviousCaches(s);
        ViCacheReuse.ImportPrevious(Cache(s),s.PreviousCacheDirectories,progress);
        s.PreviousCacheDirectories=new string[0];
        WriteAtomic(Config,new JavaScriptSerializer().Serialize(s));
        if(!only&&s.BoosterEnabled)ViGameBooster.Run(s.BoosterBrowsers,s.BoosterMedia,s.BoosterLaunchers,LogsDirectory,progress);
        var a=s.AdvancedOptions;
        var budgets=EffectiveMemoryBudgets(Hardware,s.Profile,a["VI_STREAM_BUDGET_MB"],a["VI_CARD_BUDGET_MB"],a["VI_ADAPTIVE_MEMORY"]=="1");
        if(progress!=null)progress("Effective stream/card budget (MB): "+budgets[0]+"/"+budgets[1]+". Saved settings preserved.");
        var args=PlayArgs(s,budgets).ToArray();var start=StartInfo(s,args,false);
        if(!only&&a["VI_AUTO_CRASH_DIAGNOSTICS"]=="1"&&PreviousPlayDeviceRemoved(LogsDirectory)){
            start.EnvironmentVariables["LARP_D3D12_DRED"]="1";
            if(progress!=null)progress("Previous Device Removed detected; DRED enabled for this launch.");
        }
        string log=Log(only?"precompile":"play");
        string ack=only?null:log+"."+Guid.NewGuid().ToString("N")+".ack";
        string isolated=null;
        start.EnvironmentVariables["LARP_VI_PRESTART"]="1";
        if(only){
            isolated=Path.Combine(Data,"vi-preparation-"+Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(Path.Combine(isolated,"7952987A"));
            File.Copy(LiveIni,Path.Combine(isolated,"7952987A","settings.ini"),true);
            start.EnvironmentVariables["LARP_DATA_DIR"]=isolated;
            start.EnvironmentVariables["LARP_VI_PREPARE_ONLY"]="1";
            start.EnvironmentVariables["LARP_VI_DISCOVERY_ONLY"]="1";
            start.EnvironmentVariables["LARP_CONTROLS_INI"]=Path.Combine(isolated,"vi-controls.ini");
            start.EnvironmentVariables["LARP_VI_LIVE_FILE"]=Path.Combine(isolated,"vi-live-settings.txt");
            File.Copy(Controls,Path.Combine(isolated,"vi-controls.ini"),true);
            File.Copy(PanelFile,Path.Combine(isolated,"vi-live-settings.txt"),true);
        }else start.EnvironmentVariables["LARP_VI_START_ACK"]=ack;
        start.FileName=Path.Combine(Root,"bin","VI-Runner.exe");
        start.Arguments=String.Join(" ",new[]{EnginePath,log}.Concat(args).Select(Quote));
        if(progress!=null)progress("Preparing all recorded and observed startup pipelines locally. The game window remains closed.");
        try{
            using(var p=Process.Start(start)){
                if(p==null)throw new IOException("Runner did not start.");
                WaitForPreparation(p,log,progress,only,ack);
            }
        }finally{
            if(ack!=null&&File.Exists(ack))File.Delete(ack);
            if(isolated!=null&&Directory.Exists(isolated)&&!AnyEngine())Directory.Delete(isolated,true);
        }
    }
    public static void Play(ViSettings s,Action<string> progress){WithEngine(()=>LaunchPrepared(s,progress,false));}
    public static void PlayDiagnostics(ViSettings s,Action<string> progress){Play(s,progress);}
    public static bool IsPrepared(ViSettings s){
        string dir=Path.Combine(Cache(s),"pipelines");
        return File.Exists(Path.Combine(dir,"created-pipelines.bin"))&&File.Exists(Path.Combine(dir,"created-shaders.bin"));
    }
    public static void Prepare(ViSettings s,Action<string> progress,bool refresh){WithEngine(()=>LaunchPrepared(s,progress,true));}
    public static void CompileShaders(ViSettings s,Action<string> progress){WithEngine(()=>LaunchPrepared(s,progress,true));}
    public static string SavesFolder(ViSettings s){return Path.Combine(Root,"Saves");}
    public static void ExportSave(ViSettings s,Action<string> progress){WithEngine(()=>{
        Directory.CreateDirectory(SavesFolder(s));string path=Path.Combine(SavesFolder(s),"VI-save-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff")+".zip");
        using(var zip=ZipFile.Open(path,ZipArchiveMode.Create)){
            foreach(string part in new[]{"saves","storage"}){
                string dir=Path.Combine(TitleData,part);if(!Directory.Exists(dir))continue;
                foreach(string f in Directory.GetFiles(dir,"*",SearchOption.AllDirectories)){LocalPath(f);zip.CreateEntryFromFile(f,f.Substring(TitleData.Length+1).Replace('\\','/'),CompressionLevel.Optimal);}
            }
        }
        if(progress!=null)progress(path);
    });}
    public static void ImportSave(ViSettings s,string archive,Action<string> progress){WithEngine(()=>{
        Directory.CreateDirectory(TitleData);
        string stage=Path.Combine(Data,"vi-save-stage-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage);
        var moved=new List<string>();var installed=new List<string>();
        string backup=Path.Combine(Data,"vi-save-backup-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff"));
        try{
            using(var z=ZipFile.OpenRead(LocalPath(archive))){
                long bytes=0;int count=0;var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                foreach(var e in z.Entries){
                    string n=e.FullName.Replace('\\','/');var parts=n.Split('/');
                    if(parts.Length<2||parts[0]!="saves"&&parts[0]!="storage"||parts.Any(x=>x==".."||x=="."||x.Contains(":")))throw new IOException("Unknown save archive layout.");
                    if(String.IsNullOrEmpty(e.Name))continue;
                    if(!seen.Add(n)||++count>100000||checked(bytes+=e.Length)>8L*1024*1024*1024)throw new IOException("Invalid save archive.");
                    string dst=Path.Combine(stage,n.Replace('/',Path.DirectorySeparatorChar));
                    Directory.CreateDirectory(Path.GetDirectoryName(dst));e.ExtractToFile(dst,false);
                }
                if(!Directory.Exists(Path.Combine(stage,"saves")))throw new IOException("Archive has no saves directory.");
            }
            Directory.CreateDirectory(backup);
            foreach(string part in new[]{"saves","storage"}){
                string dst=Path.Combine(TitleData,part),src=Path.Combine(stage,part);
                if(!Directory.Exists(src))continue;
                if(Directory.Exists(dst)){Directory.Move(dst,Path.Combine(backup,part));moved.Add(part);}
                Directory.Move(src,dst);installed.Add(part);
            }
            if(progress!=null)progress("Imported. Previous save backup: "+backup);
        }catch{
            foreach(string part in installed)Directory.Move(Path.Combine(TitleData,part),Path.Combine(stage,part));
            foreach(string part in moved)Directory.Move(Path.Combine(backup,part),Path.Combine(TitleData,part));
            throw;
        }finally{if(Directory.Exists(stage))Directory.Delete(stage,true);}
    });}

    public static Dictionary<string, int[]> DefaultMouseBindings()
    {
        return new Dictionary<string, int[]> {
            { "A", new[] { 32, 13, 71 } }, { "B", new[] { 8 } },
            { "X", new[] { 70 } }, { "Y", new[] { 89, 69 } },
            { "LB", new[] { 9, 67 } }, { "RB", new[] { 4, 82 } },
            { "LT", new[] { 2, 90 } }, { "RT", new[] { 1, 81 } },
            { "L3", new[] { 160, 161, 162 } }, { "R3", new[] { 72 } },
            { "Menu", new[] { 27 } }, { "View", new[] { 86 } },
            { "Up", new[] { 38 } }, { "Down", new[] { 40 } },
            { "Left", new[] { 37 } }, { "Right", new[] { 39 } },
            { "LeftUp", new[] { 87 } }, { "LeftDown", new[] { 83 } },
            { "LeftLeft", new[] { 65 } }, { "LeftRight", new[] { 68 } },
            { "RightUp", new[] { 73 } }, { "RightDown", new[] { 75 } },
            { "RightLeft", new[] { 74 } }, { "RightRight", new[] { 76 } },
        };
    }


}


// Version-independent local cache policy. The directory's namespace is stable;
// shader translations carry the translator fingerprint, while host PSO keys
// include the full shader bytes, root signature and pipeline description.
// The engine validates the blob hash and the driver decides whether to use it.
// Never move data between different driver scopes or forge a cache key.
internal static class ViCacheReuse {
    private static readonly Regex Scope=new Regex(@"^blobs-windows-v1-[0-9a-f]{64}-[0-9a-f]{16}-(plain|pix)$",RegexOptions.CultureInvariant);
    private static readonly Regex Prefix=new Regex(@"^[0-9a-f]{2}$",RegexOptions.CultureInvariant);
    private static readonly Regex Entry=new Regex(@"^[0-9a-f]{30}$",RegexOptions.CultureInvariant);
    private const string Recipes="created-pipelines.bin", Shaders="created-shaders.bin";
    private static bool SafeExisting(string p){
        try{
            if(!File.Exists(p)&&!Directory.Exists(p))return false;
            ViRuntime.LocalPath(p);
            return (File.GetAttributes(p)&FileAttributes.ReparsePoint)==0;
        }catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}catch(ArgumentException){return false;}
    }
    private static string Canonical(string p){return ViRuntime.LocalPath(p).TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar);}
    private static bool Nested(string a,string b){
        return a.StartsWith(b+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase);
    }
    internal static bool HasCatalog(string root){
        if(String.IsNullOrWhiteSpace(root))return false;
        try{
            string dir=Path.Combine(ViRuntime.LocalPath(root),"pipelines");
            return Tagged(Path.Combine(dir,Recipes),"VICPSOS1")&&Tagged(Path.Combine(dir,Shaders),"VICPSHD1");
        }catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}catch(ArgumentException){return false;}
    }
    private static bool Tagged(string p,string tag){
        if(!SafeExisting(p)||!File.Exists(p))return false;
        using(var f=File.Open(p,FileMode.Open,FileAccess.Read,FileShare.Read))
        using(var b=new BinaryReader(f)){
            return Encoding.ASCII.GetString(b.ReadBytes(8))==tag;
        }
    }
    private static bool CompleteBook(string p,string tag){
        if(!Tagged(p,tag))return false;
        using(var f=File.Open(p,FileMode.Open,FileAccess.Read,FileShare.Read))
        using(var b=new BinaryReader(f)){
            f.Position=8;
            while(f.Position<f.Length){
                if(f.Length-f.Position<4)return false;
                uint size=b.ReadUInt32();
                if(size==0||size>f.Length-f.Position)return false;
                f.Position+=size;
            }
            return true;
        }
    }
    internal static string[] Sources(string target,IEnumerable<string> paths){
        var result=new List<string>();
        var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        string dest=Canonical(target);
        foreach(string path in paths??new string[0]){
            if(String.IsNullOrWhiteSpace(path))continue;
            string source;
            try{source=Canonical(path);}catch(IOException){continue;}catch(UnauthorizedAccessException){continue;}catch(ArgumentException){continue;}
            if(String.Equals(source,dest,StringComparison.OrdinalIgnoreCase)||Nested(source,dest)||Nested(dest,source))continue;
            if(HasCatalog(source)&&seen.Add(source))result.Add(source);
            if(result.Count>=8)break;
        }
        return result.ToArray();
    }
    private static bool BlobHeader(string p){
        if(!SafeExisting(p)||!File.Exists(p))return false;
        using(var f=File.Open(p,FileMode.Open,FileAccess.Read,FileShare.Read))
        using(var b=new BinaryReader(f)){
            return f.Length>32&&Encoding.ASCII.GetString(b.ReadBytes(8))=="VICBLOB1"&&b.ReadUInt64()==(ulong)(f.Length-32);
        }
    }
    private static bool CopyNew(string source,string destination){
        // No overwrite, even if a different process creates a file after
        // the existence check. Never expose a partially copied blob.
        ViRuntime.LocalPath(destination);
        if(File.Exists(destination))return false;
        Directory.CreateDirectory(Path.GetDirectoryName(destination));
        string temp=Path.Combine(Path.GetDirectoryName(destination),".vi-"+Guid.NewGuid().ToString("N").Substring(0,12)+".tmp");
        try{
            File.Copy(source,temp,false);
            if(new FileInfo(temp).Length!=new FileInfo(source).Length)throw new IOException("Incomplete VI cache copy.");
            try{File.Move(temp,destination);return true;}
            catch(IOException){if(File.Exists(destination))return false;throw;}
        }finally{if(File.Exists(temp))File.Delete(temp);}
    }
    internal sealed class Result {internal long Copied, Existing, Skipped, Books;}
    internal static Result Import(string source,string target,Action<string> progress){
        var result=new Result();
        if(Sources(target,new[]{source}).Length==0)return result;
        string from=Path.Combine(Canonical(source),"pipelines"),to=Path.Combine(Canonical(target),"pipelines");
        ViRuntime.LocalPath(to);Directory.CreateDirectory(to);
        string dstRecipes=Path.Combine(to,Recipes),dstShaders=Path.Combine(to,Shaders);
        bool hasRecipes=File.Exists(dstRecipes),hasShaders=File.Exists(dstShaders);
        // Do not combine catalog books from unrelated snapshots. If there is
        // a partial pair, leave it to the strict startup validation to reject.
        if(!hasRecipes&&!hasShaders&&CompleteBook(Path.Combine(from,Recipes),"VICPSOS1")&&CompleteBook(Path.Combine(from,Shaders),"VICPSHD1")){
            bool first=false,second=false;
            try{
                first=CopyNew(Path.Combine(from,Recipes),dstRecipes);
                if(!first)throw new IOException("VI catalog destination changed.");
                second=CopyNew(Path.Combine(from,Shaders),dstShaders);
                if(!second)throw new IOException("VI catalog destination changed.");
                result.Books=2;
            }catch{
                if(first&&File.Exists(dstRecipes))File.Delete(dstRecipes);
                if(second&&File.Exists(dstShaders))File.Delete(dstShaders);
                throw;
            }
            foreach(string n in new[]{"drawn-pipelines.txt","quad-pipelines.txt"}){
                string p=Path.Combine(from,n);
                if(SafeExisting(p)&&File.Exists(p))CopyNew(p,Path.Combine(to,n));
            }
        }
        // Preserve the complete driver identity in the directory name.
        // A different adapter/driver has its own scope; only the current
        // scope and exact content key can be selected by the engine.
        foreach(string dir in Directory.EnumerateDirectories(from)){
            string scope=Path.GetFileName(dir);
            if(!Scope.IsMatch(scope)||!SafeExisting(dir))continue;
            foreach(string sub in Directory.EnumerateDirectories(dir)){
                string prefix=Path.GetFileName(sub);
                if(!Prefix.IsMatch(prefix)||!SafeExisting(sub))continue;
                foreach(string file in Directory.EnumerateFiles(sub)){
                    if(!Entry.IsMatch(Path.GetFileName(file)))continue;
                    string dest=Path.Combine(to,scope,prefix,Path.GetFileName(file));
                    if(File.Exists(dest)){result.Existing++;continue;}
                    if(!BlobHeader(file)){result.Skipped++;continue;}
                    if(CopyNew(file,dest)){
                        result.Copied++;
                        if(progress!=null&&result.Copied%2000==0)progress("Reusing local PSO candidates: "+result.Copied.ToString("N0",CultureInfo.InvariantCulture));
                    }else result.Existing++;
                }
            }
        }
        return result;
    }
    internal static void ImportPrevious(string target,IEnumerable<string> sources,Action<string> progress){
        foreach(string source in Sources(target,sources)){
            if(progress!=null)progress("Reusing compatible local cache namespaces.");
            var r=Import(source,target,progress);
            if(progress!=null)progress("Restored local PSO candidates: "+r.Copied+"; existing "+r.Existing+"; invalid headers skipped "+r.Skipped+". Engine validation follows.");
        }
    }
}
