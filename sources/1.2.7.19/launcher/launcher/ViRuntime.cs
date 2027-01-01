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
    internal static bool IsSpeakerOption(string key){
        return key=="VI_DS_SPEAKER"||key=="VI_DS_SPEAKER_GAIN_DB"||key=="VI_DS_SPEAKER_RADIO";
    }
    private static ViOptionSpec Stage(string key, string label, string help)
    {
        return new ViOptionSpec(key, label, "Performance", "2", "0", help,
            "2", "Stage 2 (default)", "1", "Stage 1", "0", "Off");
    }
    internal static readonly ViOptionSpec KeptMips = new ViOptionSpec(
        "VI_KEPT_MIPS_MB","Retained mip cache","Memory","default","default",
        "Keeps streamed texture mips in VRAM. Auto uses the engine's 128–512 MiB budget. Off disables retention. Takes effect on next launch.",
        "default","Auto","0","Off","128","128 MiB","256","256 MiB","512","512 MiB","1024","1 GiB","2048","2 GiB");
    private static ViOptionSpec WorldScale(string key,string label,string help,params int[] percentages){
        var choices=new[]{"default","Game default"}.Concat(percentages.SelectMany(p=>{
            string value=p.ToString(CultureInfo.InvariantCulture)+"%";
            return new[]{value,value};
        })).ToArray();
        return new ViOptionSpec("VI_NATIVE_"+key,label,"World detail and population","default","default",help,choices);
    }
    internal static readonly ViOptionSpec[] All = {
        WorldScale("draw_scale","Draw distance scale","Scales object and grass draw distances. Lower values reduce CPU draw calls.",20,30,40,50,60,70,80,90,100,125,150),
        WorldScale("crowd_density","Crowd density","Scales pedestrian spawn density on game build 1.0.2.1.",0,10,25,40,50,65,75,85,100,125,150),
        WorldScale("traffic_density","Traffic density","Scales road and parked vehicle spawn density on game build 1.0.2.1.",0,10,25,40,50,65,75,85,100,125,150),
        new ViOptionSpec("VI_VSYNC","VSync override","Display","default","default","On forces presents to synchronize with the display. Auto follows the game's settings.","default","Auto","1","On"),
        new ViOptionSpec("VI_GAME_LANGUAGE","Game language","Display","auto","auto","Overrides in-game text and subtitles the next time the game starts.","auto","System default","en-US","English","fr-FR","Français","de-DE","Deutsch","it-IT","Italiano","es-ES","Español (España)","es-MX","Español (Latinoamérica)","pt-BR","Português (Brasil)","pt-PT","Português (Portugal)","ru-RU","Русский","pl-PL","Polski","ko-KR","한국어","zh-CN","简体中文","zh-TW","繁體中文"),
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
        new ViOptionSpec("VI_NATIVE_first_person","First-person view","Controller","off","default","The view from the character's eyes, on foot and driving (the title has it, no control of its reaches it). F6 switches it too. Game build 1.0.2.1 only.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_async_compute_enabled","Asynchronous compute","Performance","on","default","Native asynchronous compute requires 5 recording threads. Extended 6-8 thread mode disables it to avoid overflowing context tables.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_transfer_queues_enabled","Transfer queues","Performance","default","default","Lets the title use its transfer queues.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_NATIVE_damage_models_enabled","Damage models","Geometry & detail","default","default","Damage models of vehicles and objects.","default","Game default","off","off","on","on"),
        new ViOptionSpec("VI_PANEL_CORNER","Performance overlay position","Display","default","default","Performance panel position; also editable in F1.","default","Game default","top-left","Top left","top-right","Top right","bottom-left","Bottom left","bottom-right","Bottom right"),
        new ViOptionSpec("VI_PANEL_SCALE","Performance overlay scale","Display","default","default","Panel size in percent.","default","Game default","50","50%","60","60%","70","70%","80","80%","90","90%","100","100%","110","110%","120","120%","130","130%","140","140%","150","150%"),
        new ViOptionSpec("VI_PANEL_OPACITY","Performance overlay opacity","Display","default","default","Panel background opacity.","default","Game default","0","0%","25","25%","50","50%","75","75%","100","100%"),
        new ViOptionSpec("VI_PANEL_COLOR","Performance overlay color","Display","default","default","Panel background theme.","default","Game default","black","Black","plum","Plum","graphite","Graphite","navy","Navy","petrol","Petrol","forest","Forest","wine","Wine","violet","Violet","brown","Brown","midnight","Midnight"),
        new ViOptionSpec("VI_PANEL_SMALL_DETAIL","Compact overlay detail","Display","default","default","Include frame-time details in the small overlay.","default","Game default","0","Off","1","On"),
        new ViOptionSpec("VI_HDR_PAPER_WHITE","HDR paper white","Display","150","150","SDR UI luminance in HDR mode. Requires Windows HDR.","80","80 nits","100","100 nits","150","150 nits","200","200 nits","250","250 nits","300","300 nits","400","400 nits","500","500 nits"),
        new ViOptionSpec("VI_HDR_MAX_NITS","HDR peak brightness","Display","default","default","Override peak luminance; default uses the display report.","default","Display default","200","200 nits","400","400 nits","600","600 nits","800","800 nits","1000","1000 nits","1500","1500 nits","2000","2000 nits","4000","4000 nits","10000","10000 nits"),
        Toggle("VI_FULLSCREEN","Borderless fullscreen","Display",true,false,"Native display mode."),
        new ViOptionSpec("VI_DLSS_PRESET","DLSS model","Display","default","default","Native NGX preset.","default","Default","k","K","j","J","m","M","l","L"),
        new ViOptionSpec("VI_MOUSE_CAPTURE","Input source","Input","auto","auto","Select native automatic input, mouse and keyboard, or controller.","auto","Auto","1","Mouse + keyboard","0","Controller"),
        new ViOptionSpec("VI_WHEEL_MODE","Mouse wheel","Input","weapon","weapon","VI scroll opens the weapon wheel; Native uses configured wheel bindings.","weapon","VI weapon wheel","native","Native bindings"),
        new ViOptionSpec("VI_EXPOSURE","Exposure","Lighting","0.0","0.0","Adjusts display brightness in exposure stops. Change it live in F1.","-2.0","-2 EV","-1.5","-1.5 EV","-1.0","-1 EV","-0.75","-0.75 EV","-0.5","-0.5 EV","-0.25","-0.25 EV","0.0","Default","+0.25","+0.25 EV","+0.5","+0.5 EV","+0.75","+0.75 EV","+1.0","+1 EV","+1.5","+1.5 EV","+2.0","+2 EV","default","Game default"),
        new ViOptionSpec("VI_TEXTURE_DETAIL","Texture detail","Lighting","full","full","Native streamed texture detail.","full","Full","1 level down","One level down","2 levels down","Two levels down","default","Game default"),
        new ViOptionSpec("VI_REFLEX","NVIDIA Reflex","Performance","boost","on","Native NVIDIA latency mode.","off","Off","on","On","boost","Boost","default","Game default"),
        new ViOptionSpec("VI_MOUSE_RESPONSE","Mouse response","Input","legacy","legacy","Precision modes use the engine's native sensitivity multiplier and high-priority Raw Input. Balanced adapts anti-judder; Raw disables it. Legacy preserves existing camera sensitivity. Restart required.","legacy","Legacy compatibility","balanced","Precision / adaptive","raw","Raw / no smoothing"),
        new ViOptionSpec("VI_MOUSE_CAMERA","Mouse camera","Compatibility","direct","direct","Native direct camera or right stick.","direct","Direct 1:1","stick","Right stick"),
        new ViOptionSpec("VI_MAP_MOUSE","World map mouse","Compatibility","default","default","Native map wheel zoom or normal pointer.","default","Pointer","wheel","Wheel zoom"),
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
        new ViOptionSpec("VI_FG_BACKEND","DLSS FG integration","Performance","ngx","ngx","Select NGX or Streamline before starting.","ngx","NGX","streamline","Streamline"),
        Toggle("VI_MFG_UNLOCKER","Optional MFG integration","Compatibility",false,false,"Existing optional engine integration. Does not install third-party files."),
        Toggle("VI_NO_ADVISOR","Disable advisor","Compatibility",false,false,"Controls startup advisor."),
        Toggle("VI_STRETCH","Stretch output","Compatibility",false,false,"Apply display stretching at startup."),
        Toggle("VI_HEAP_AHEAD","Heap ahead","Performance",false,false,"Preallocate GPU heaps ahead of demand. Experimental."),
        Toggle("VI_COPY_SLABS","Copy slabs","Performance",false,false,"Reuse small buffer allocations. Experimental."),
        Toggle("VI_ONE_MAKER","Single copy maker","Performance",false,false,"Avoid duplicate concurrent copy creation."),
        Toggle("VI_BUFFER_AHEAD","Buffer ahead","Performance",false,false,"Prepare small buffers ahead of use. Experimental."),
        Toggle("VI_TEXTURE_AT_CACHE","Texture lookup cache","Performance",false,false,"Cache repeat texture lookups."),
        Toggle("VI_COPY_MEMO","Copy memo","Performance",false,false,"Reuse resolved buffer copy lookups."),
        Toggle("VI_DYNAMIC_DEPTH_BIAS","Dynamic depth bias","Performance",false,false,"Share shadow PSOs when host support is verified."),
        Toggle("VI_TILE_ALLOC_PATCH","Wave32 tile allocation","Lighting",false,false,"NVIDIA Wave32 exact-pattern shader correction."),
        Toggle("VI_DLSS_RR","Ray Reconstruction","Lighting",false,false,"Experimental NVIDIA denoiser; DLSS fallback if unavailable."),
        new ViOptionSpec("VI_DRIVER_CACHE_TRIM","Driver cache trim","Performance","0","0","Release stale mapped NVIDIA cache pages after startup.","0","Off","60","60 seconds","120","120 seconds"),
        new ViOptionSpec("VI_GPU_TIMING","GPU submission diagnostic","Performance","default","default","Temporary synchronous submission test. Slower; not a normal performance option.","default","Off","1","On"),
        Toggle("VI_SETTLE_AT_PRESENT","Present synchronization","Performance",false,false,"Experimental lighting/texture stability workaround. Complete outstanding GPU flights at each Present. May reduce FPS; applies on next launch."),
        Toggle("VI_CULL_FIRST","Protect culling pipelines","Performance",true,true,"Do not skip required visibility or depth pyramid work."),
        new ViOptionSpec("VI_PIPELINE_WAIT_MS","Late graphics wait budget","Performance","8","0","Original engine wait policy; 0 uses native default.","0","Native default","2","2 ms","4","4 ms","8","8 ms","16","16 ms"),
        new ViOptionSpec("VI_PRELOAD_THREADS","Startup compile workers","Performance","default","max","Native prewarm workers; Auto respects installed RAM. Explicit worker counts can consume more RAM.","default","Auto (memory-aware)","low","Low","medium","Medium","high","High","max","Maximum","1","1","2","2","4","4","6","6","8","8","12","12","16","16","20","20","24","24","32","32"),
        new ViOptionSpec("VI_PERF_SIZE","Startup performance panel","Performance","1","1","Change it live using F1 or F10.","0","Off","1","Compact FPS","2","Detailed"),
        Toggle("VI_KEEP_WORLD_LOAD","Keep world-load pipelines","Performance",false,false,"Retain up to 256 additional world-load pipelines under the upstream memory guard."),
        Toggle("VI_QUAD_PREWARM","Prewarm all quad variants","Performance",false,false,"Optional; can increase first-start compilation and memory use."),
        KeptMips,
        Toggle("VI_KEEP_DRAWN_PIPELINES","Keep drawn pipelines","Performance",true,true,"Original hot drawn PSO residency."),
        new ViOptionSpec("VI_SUBRENDER_WORKERS","Recording threads","Performance","default","default","5 preserves the original context tables and permits async compute. 6-8 use extended recording with async disabled. Restart required.","default","Default (8)","5","5 (native async capable)","6","6","7","7","8","8"),
        new ViOptionSpec("VI_COMPUTE_QUEUE","Host compute queue","Performance","direct","direct","Experimental real D3D12 compute queue, with command-list gate and verification. Only active with 5 recording threads and Asynchronous compute On. Direct is the comparison/fallback.","direct","Direct (safe)","compute","Compute (experimental)"),
        new ViOptionSpec("VI_COMPUTE_WAITS","Compute wait optimization","Performance","0","0","Experimental: keep legal copy-back work on the compute queue, merge covered waits, and retain every real dependency. Requires guarded Compute mode with 5 recorders. Restart required.","0","Off (baseline)","report","Measure only","1","On (optimized)"),
        new ViOptionSpec("VI_CARD_TIMES","GPU pass profiling","Performance","off","off","Temporary measurement. Frame mode measures GPU frame duration; All also records pass/program timings. Disable for final FPS comparisons.","off","Off","frame","Frame timing","all","All GPU passes"),
        new ViOptionSpec("VI_STREAM_BUDGET_MB","Streamed texture/geometry budget","Memory","5000","2500","Native streaming budget, MB.","default","Game default","1000","1000 MB","1500","1500 MB","2000","2000 MB","2500","2500 MB","3000","3000 MB","3500","3500 MB","4000","4000 MB","4500","4500 MB","5000","5000 MB","6000","6000 MB","7000","7000 MB","8000","8000 MB","10000","10000 MB","12000","12000 MB"),
        new ViOptionSpec("VI_CARD_BUDGET_MB","VRAM budget","Memory","default","default","Native host budget, MB.","default","System budget","2048","2 GiB","3072","3 GiB","4096","4 GiB","5120","5 GiB","6144","6 GiB","7168","7 GiB","8192","8 GiB","9216","9 GiB","10240","10 GiB","12288","12 GiB","16384","16 GiB","20480","20 GiB","24576","24 GiB","32768","32 GiB","49152","48 GiB"),
        Toggle("VI_NO_TEARING","Brightness flicker protection","Display",false,false,"Use composed presentation to reduce flicker. This may limit displayed FPS to the monitor refresh rate. Restart required."),
        Toggle("VI_HDR","HDR10","Compatibility",false,false,"Enable only on compatible displays."),
        new ViOptionSpec("VI_DS_TRIGGERS","Adaptive triggers (DualSense)","Controller","auto","0","Native HID adaptive trigger effects; Auto also supports a controller connected after launch.","auto","Auto","1","On","0","Off"),
        new ViOptionSpec("VI_DS_LIGHTBAR","Controller lightbar","Controller","default","default","Native DualSense/DualShock lightbar.","default","Game color","dynamic","Dynamic","off","Off","blue","Blue","red","Red","amber","Amber","magenta","Magenta","white","White"),
        new ViOptionSpec("VI_DS_TRIGGER_STRENGTH","Adaptive trigger strength","Controller","strong","strong","Adjustable in F1.","strong","Strong","medium","Medium","weak","Weak","off","Off"),
        new ViOptionSpec("VI_DS_HAPTICS","DualSense USB haptics","Controller","auto","auto","Native USB haptics; hook must be installed before live toggling.","auto","Auto","1","On","0","Off"),
        new ViOptionSpec("VI_HAPTICS_GAIN_DB","Haptics gain (dB)","Controller","8","8","USB actuator gain; adjustable in F1.","0","0 dB","4","+4 dB","6","+6 dB","8","+8 dB","10","+10 dB","12","+12 dB","14","+14 dB"),
        Toggle("VI_DS_SPEAKER","Speaker output","Controller",true,true,"While a DualSense is connected by USB or Bluetooth, controller sounds stay off PC speakers even if muted. Change this live in F1."),
        new ViOptionSpec("VI_DS_SPEAKER_GAIN_DB","Speaker volume","Controller","0","0","Adjust the DualSense speaker from -30 to +24 dB in 1 dB steps. Default 0 dB. A limiter protects loud peaks. Adjust live in F1.",
            Enumerable.Range(-30,55).SelectMany(db=>{
                string value=db.ToString(CultureInfo.InvariantCulture);
                return new[]{value,(db>0?"+":"")+value+" dB"};
            }).ToArray()),
        Toggle("VI_DS_SPEAKER_RADIO","Police scanner on speaker","Controller",true,true,"On treats the scanner as a controller sound, even when muted. Off keeps it in the main game mix. Change this live in F1."),
        new ViOptionSpec("VI_DS_TOUCHPAD","Controller touchpad","Controller","auto","auto","Native HID gesture mapping; applies at launch.","auto","Map and swipes","map","Map only","split","Map, swipes and split click","0","Off"),
        new ViOptionSpec("VI_PROMPTS","Button prompts","Controller","playstation","playstation","PlayStation symbols by default, independent of input device.","auto","Auto","playstation","PlayStation","xbox","Xbox","keyboard","Keyboard"),
        Toggle("VI_MOUSE_INVERT_Y","Invert mouse Y","Compatibility",false,false,"Native mouse inversion."),
        Toggle("VI_WHEEL_SCROLL_INVERT","Invert mouse wheel","Compatibility",false,false,"Native wheel inversion.")
    };
    internal static readonly ViOptionSpec[] SpeakerOptions=Array.FindAll(All,s=>IsSpeakerOption(s.Key));
}


internal static class ViQuality {
    internal sealed class Row {
        internal readonly string Key, Group, Selected;
        internal readonly string[] Tiers;
        internal Row(string key,string group,string selected,params string[] tiers){Key=key;Group=group;Selected=selected;Tiers=tiers;}
    }
    internal static readonly string[] Names={"optimized","low","medium","high","ultra","vi-ultra"};
    internal static readonly Row[] Rows={
        new Row("VI_TEXTURE_DETAIL","Textures & streaming","full","2 levels down","1 level down","full","full"),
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
        // Preserve the Ultra table. Only two rows use their High values.
        if (preset == "vi-ultra") {
            preset = row.Key == "VI_NATIVE_local_shadow_quality" ||
                     row.Key == "VI_NATIVE_lens_flares_screen_res_div_exponent" ? "high" : "ultra";
        }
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
        new Row("right_stick_mouse","Mouse -> Right stick","Hold under VI_MOUSE_CAMERA=direct to steer the 360-degree Right Stick with mouse (minigames).","Alt","rightstickmouse"),
        new Row("walk","Walk (hold)","Hold to walk slowly: the left stick is shortened to walk_scale (VI_WALK_SCALE, 0.4). Unbound unless set here or by VI_WALK_KEY.","none"),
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

internal sealed class EngineSettingDefinition
{
    public string key { get; set; }
    public string label { get; set; }
    public string about { get; set; }
    public string group { get; set; }
    public string page { get; set; }
    public string[] choices { get; set; }
    public string @default { get; set; }
    public string source { get; set; }
}
internal sealed class EngineSettingsSchema
{
    public string engine { get; set; }
    public int keyCount { get; set; }
    public int metadataCount { get; set; }
    public EngineSettingDefinition[] settings { get; set; }
}
internal sealed class LarpPreparationMarker
{
    public string engine { get; set; }
    public string engineSha256 { get; set; }
    public string shadersSha256 { get; set; }
    public string settingsSha256 { get; set; }
    public string profile { get; set; }
    public string preparedUtc { get; set; }
}

internal sealed class ViSettings
{
    public string Engine { get; set; }

    public string GamePath { get; set; }
    public string EngineRuntime { get; set; }
    public string Profile { get; set; }
    public string Resolution { get; set; }
    public string Dlss { get; set; }
    public string FramegenType { get; set; }
    public string CacheDirectory { get; set; }
    public string[] PreviousCacheDirectories { get; set; }
    public int Framegen { get; set; }
    public int LemonResumeMultiplier { get; set; }
    public int SpeakerSettingsVersion { get; set; }
    public bool FramegenReady { get; set; }
    public bool MenyooEnabled { get; set; }
    public Dictionary<string,bool> Mods { get; set; }
    public Dictionary<string,string> ModChords { get; set; }
    public bool MouseKeyboard { get; set; }
    public Dictionary<string, int[]> MouseBindings { get; set; }
    public Dictionary<string,string> NativeBindings { get; set; }
    public int? MouseSensitivity { get; set; }
    public int? MouseAimSensitivity { get; set; }
    public bool NightFill { get; set; }
    public Dictionary<string, string> AdvancedOptions { get; set; }
    public Dictionary<string, Dictionary<string, string>> EngineSettings { get; set; }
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
        Engine = "vi";
        EngineSettings = new Dictionary<string, Dictionary<string, string>>(StringComparer.OrdinalIgnoreCase);
        EngineRuntime = ViRuntime.AutoRuntime;
        Profile = "series-x";
        Resolution = "1080";
        Dlss = "dlaa";
        FramegenType = "fsr";
        Framegen = 2;
        MenyooEnabled = true;
        MouseKeyboard = true;
        MouseSensitivity = 467;
        MouseAimSensitivity = 150;
        NightFill = false;
        Fps = ViRuntime.UncappedRate;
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



internal static partial class ViRuntime {
    internal const int MouseBindingSlots=4;
    internal const string AutoRuntime = "auto";
    internal const string CurrentRuntime = "current";
    internal const string LegacyRuntime = "1.2.3.1";
    internal const int UncappedRate = 1000;
    // This key stores the displayed multiplier. Lemon 6× is written as 6.
    private const string LemonResumeKey = "VI_FG_RESUME_MULTIPLIER";
    private const string LegacyManifestSha256 = "411F1AEBD95D97178C5F21FA92D8885324D61992FBFF24C96A9C7DFFB7E341B6";
    private const string LegacyViManifestSha256 = "34AF28EA4AFC161A12DEF415CD886A7EC6CACCA821AB0A1A15DD20D7178FC083";
    private const string LegacyCompatManifestSha256 = "C008A9B186F854A2B051C1262047DB0EFA29F49B583E93AA021ACEE8C140F2AA";
    private const string TitleExe="game_scarlett_master.exe";
    private static readonly string Root=AppDomain.CurrentDomain.BaseDirectory;
    private static readonly Lazy<NativePackageInfo> NativePackage = new Lazy<NativePackageInfo>(() =>
    {
        string path = Path.Combine(Root, "VI-Native.json");
        return File.Exists(path) ? new JavaScriptSerializer().Deserialize<NativePackageInfo>(File.ReadAllText(path)) : null;
    });
    private sealed class NativePackageInfo
    {
        public string engine_family { get; set; }
        public int shader_replacement_assets { get; set; }
    }
    // The launcher always shows the last Current VI build's pages.
    internal static bool NativeV2 { get { return true; } }
    internal static string ProfileOverride;
    internal static bool KeepIntro;
    private static readonly string Data=Path.Combine(Root,"data");
    private static readonly string Config=Path.Combine(Root,"vi-launcher.json");
    private static readonly string Legacy=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),"Vi","vi-launcher.json");
    private static string TitleData {get{return Path.Combine(Data,"7952987A");}}
    private static string LiveIni {get{return Path.Combine(TitleData,"settings.ini");}}
    private static string Controls {get{return Path.Combine(Data,"vi-controls.ini");}}
    private static string PanelFile {get{return Path.Combine(Data,"vi-live-settings.txt");}}
    internal static readonly Regex PreparationProgress=new Regex(@"(?:^|:\s*)(?:PROGRESS\s+)?(\d+)\s*(?:of|/)\s*(\d+)",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant);
    public static string EnginePath {get{return Path.Combine(Root,"bin","VI-Engine.exe");}}

    internal static string GetEngineExecutable(ViSettings s)
    {
        string engine = NormalizeEngine(s.Engine);
        var path = Path.Combine(Root, "bin", "engines", engine, "VI-RenderDX12.exe");
        if (File.Exists(path)) return path;
        throw new IOException(EngineDisplayName(s) + " engine not found at " + path);
    }

    // Old engine selections migrate to VI. Keep the saved VI options.
    internal static string NormalizeEngine(string value)
    {
        return "vi";
    }
    internal static bool IsLarpEngine(ViSettings s)
    {
        string engine = NormalizeEngine(s == null ? "vi" : s.Engine);
        return engine == "vi";
    }
    internal static string EngineSelectionValue(ViSettings s)
    {
        return NormalizeEngine(s == null ? null : s.Engine);
    }
    internal static string EngineDisplayName(ViSettings s)
    {
        return "VI";
    }
    internal static EngineSettingsSchema LoadEngineSettingsSchema(string engine)
    {
        engine = NormalizeEngine(engine);
        if (engine != "vi") throw new ArgumentException("Engine has no VI settings schema.");
        string file = Path.Combine(Root, "bin", "engines", engine, "settings-schema.json");
        if (!File.Exists(file)) throw new IOException("Missing " + engine + " settings catalog: " + file);
        var js = new JavaScriptSerializer();
        js.MaxJsonLength = 16 * 1024 * 1024;
        var schema = js.Deserialize<EngineSettingsSchema>(File.ReadAllText(file));
        if (schema == null || schema.settings == null || schema.settings.Length == 0 ||
            !String.Equals(schema.engine, engine, StringComparison.OrdinalIgnoreCase))
            throw new IOException("Invalid " + engine + " settings catalog: " + file);
        // Only usable controls are passed to the form. Older profiles may
        // still contain hidden keys, but they must not become native INI rows.
        schema.settings=schema.settings.Where(o=>o!=null && !String.IsNullOrWhiteSpace(o.key) &&
            !String.IsNullOrWhiteSpace(o.label) && o.choices!=null &&
            o.choices.Any(v=>!String.IsNullOrWhiteSpace(v) && v!="default") &&
            !RetiredOption(o.key)).ToArray();
        foreach(var item in schema.settings)
            item.choices=item.choices.Where(v=>!String.IsNullOrWhiteSpace(v)).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        return schema;
    }
    internal static bool RetiredOption(string key){
        if(key.StartsWith("VI_NATIVE_",StringComparison.OrdinalIgnoreCase))key=key.Substring(10);
        switch(key.ToLowerInvariant()){
            case "desired_fps": case "graphics_quality_preset": case "texture_quality":
            case "sharpen_intensity": case "tree_quality": case "tree_tessellation_enabled":
            case "rt_directional_shadows": case "crowd_density": case "traffic_density":
            case "control_vehicle_auto_center": case "control_keyboard_driving": return true;
        }
        return false;
    }
    internal static Dictionary<string, string> EngineSettingsFor(ViSettings s, string engine)
    {
        engine = NormalizeEngine(engine);
        var result = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        if (s != null && s.EngineSettings != null)
        {
            Dictionary<string, string> stored;
            if (s.EngineSettings.TryGetValue(engine, out stored) && stored != null)
                foreach (var pair in stored) if(!RetiredOption(pair.Key))result[pair.Key] = pair.Value;
        }
        try
        {
            foreach (var option in LoadEngineSettingsSchema(engine).settings)
                if (!result.ContainsKey(option.key)) result[option.key] = String.IsNullOrEmpty(option.@default) ? "default" : option.@default;
        }
        catch (IOException) { }
        Dictionary<string,string> oldValues; string oldValuesValue;
        if (s != null && s.AdvancedOptions != null && (s.EngineSettings == null || !s.EngineSettings.TryGetValue(engine,out oldValues) || oldValues == null || !oldValues.ContainsKey("vi_stream_budget_mb")))
            if (s.AdvancedOptions.TryGetValue("VI_STREAM_BUDGET_MB",out oldValuesValue)) result["vi_stream_budget_mb"] = oldValuesValue;
        if (s != null && s.AdvancedOptions != null && (s.EngineSettings == null || !s.EngineSettings.TryGetValue(engine,out oldValues) || oldValues == null || !oldValues.ContainsKey("vi_card_budget_mb")))
            if (s.AdvancedOptions.TryGetValue("VI_CARD_BUDGET_MB",out oldValuesValue)) result["vi_card_budget_mb"] = oldValuesValue;
        return result;
    }
    // The launcher's own pages apply to both engines. A value picked on the
    // engine's settings tab (other than its catalog default) takes priority.
    internal static Dictionary<string, string> EffectiveEngineOptions(ViSettings s)
    {
        string engine = NormalizeEngine(s.Engine);
        var result = EngineSettingsFor(s, engine);
        var main = new Dictionary<string, string>(NativeAdvancedIni(s));
        foreach (var pair in NativeIniValues(s, GpuName)) main[pair.Key] = pair.Value;
        main = NativeV2IniValues(s, main);
        Dictionary<string, string> stored = null;
        if (s.EngineSettings != null) s.EngineSettings.TryGetValue(engine, out stored);
        EngineSettingsSchema schema;
        try { schema = LoadEngineSettingsSchema(engine); }
        catch (IOException) { return result; }
        foreach (var option in schema.settings)
        {
            string value, own;
            if (!main.TryGetValue(option.key, out value) || value == "default") continue;
            if (stored != null && stored.TryGetValue(option.key, out own) && own != "default" &&
                own != (option.@default ?? "default")) continue;
            bool lemon = option.key == "frame_generator" && value == "lemon";
            if (!lemon && option.choices != null && option.choices.Length > 0 &&
                !option.choices.Contains(value, StringComparer.OrdinalIgnoreCase)) continue;
            result[option.key] = value;
        }
        string mode;
        if(result.TryGetValue("vi_picture_mode",out mode) &&
           (mode=="1080p-to-1440p" || mode=="native-1440p" || mode=="1080p-upscaled")){
            result["resolution"]="2560x1440";
            if(mode=="1080p-upscaled"){
                if(result["upscaler"]=="off" || result["upscaler"]=="default")
                    result["upscaler"]=HasRtx && HasDlss ? "dlss" : "fsr";
                result["upscaler_mode"]="ultra quality";
                result["scaling_mode"]="default";
            }else{
                result["upscaler"]="off";
                result["scaling_mode"]=mode=="native-1440p"?"1/1":"3/4";
                result["frame_generation"]="off";
                result["ray_reconstruction"]="off";
            }
        }
        return result;
    }
    private static void NormalizeEngineSettings(ViSettings s)
    {
        var all = new Dictionary<string, Dictionary<string, string>>(StringComparer.OrdinalIgnoreCase);
        if (s.EngineSettings != null)
            foreach (var engine in s.EngineSettings)
            {
                bool current = String.Equals(engine.Key, "vi", StringComparison.OrdinalIgnoreCase);
                bool previous = String.Equals(engine.Key, "tequila", StringComparison.OrdinalIgnoreCase);
                if (!current && (!previous || all.ContainsKey("vi"))) continue;
                const string name = "vi";
                var values = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                if (engine.Value != null)
                    foreach (var pair in engine.Value)
                        if (!String.IsNullOrWhiteSpace(pair.Key) && pair.Key.IndexOfAny(new char[] { (char)13, (char)10, (char)0, (char)61 }) < 0 &&
                            pair.Value != null && pair.Value.IndexOfAny(new char[] { (char)13, (char)10, (char)0 }) < 0)
                            values[pair.Key] = pair.Value.Trim();
                all[name] = values;
            }
        s.EngineSettings = all;
    }

    public static string LogsDirectory {get{return Path.Combine(Root,"logs");}}
    internal sealed class HardwareCaps {
        internal bool Known, SingleAdapter;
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
        // WMI can identify a single PCI adapter. Direct3D reports the features.
        var unknown=new HardwareCaps();
        try
        {
            var names = new List<string>();
            int count = 0;
            uint vendor = 0;
            using (var query = new ManagementObjectSearcher("SELECT Name, PNPDeviceID FROM Win32_VideoController"))
            {
                query.Options.Timeout = TimeSpan.FromSeconds(2);
                using (var adapters = query.Get())
                foreach (ManagementObject item in adapters)
                using (item)
                {
                    count++;
                    string name = item["Name"] as string;
                    if (!String.IsNullOrWhiteSpace(name)) names.Add(name);
                    var id = Regex.Match(item["PNPDeviceID"] as string ?? "", @"^PCI\\VEN_([0-9A-F]{4})&", RegexOptions.IgnoreCase);
                    if (id.Success)
                        UInt32.TryParse(id.Groups[1].Value, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out vendor);
                }
            }
            if (names.Count > 0) unknown.Name = String.Join(" / ", names.Distinct());
            unknown.SingleAdapter = count == 1;
            if (unknown.SingleAdapter) unknown.Vendor = vendor;
        }
        catch (ManagementException) { }
        catch (System.Runtime.InteropServices.COMException) { }
        catch (UnauthorizedAccessException) { }
        return unknown;
    }
    private static readonly Lazy<HardwareCaps> DetectedHardware=new Lazy<HardwareCaps>(DetectHardware);
    internal static HardwareCaps Hardware{get{return DetectedHardware.Value;}}
    internal static string GpuName{get{return Hardware.Name;}}
    private static readonly Lazy<string> DetectedGraphicsLabel = new Lazy<string>(DetectGraphicsLabel);
    internal static string GraphicsAdapterLabel { get { return DetectedGraphicsLabel.Value; } }

    private static string DetectGraphicsLabel()
    {
        var hardware = Hardware;
        if (hardware.Known && !String.IsNullOrWhiteSpace(hardware.Name))
            return ViCompatibility.DescribeGraphicsAdapter(hardware.Name, (ulong)hardware.VramMiB);

        var adapters = ViCompatibility.ReadGraphicsAdapters();
        return adapters.Length > 0
            ? String.Join("  /  ", adapters)
            : hardware.Name + "  |  VRAM unavailable";
    }
    internal static bool HasRtx{get{return !Hardware.Known||Hardware.Rtx;}}
    internal static bool HasNvidia{get{return !Hardware.Known||Hardware.Nvidia;}}
    internal static bool HasDitto{get{return File.Exists(Path.Combine(Root,"bin","engines","vi","dittosr","amd_fidelityfx_dx12.dll"));}}
    internal static bool HasDlss{get{return File.Exists(Path.Combine(Root,"bin","engines","vi","dlss","nvngx_dlss.dll"));}}
    internal static bool HasDlssFg{get{return File.Exists(Path.Combine(Root,"bin","engines","vi","streamline","nvngx_dlssg.dll"));}}
    internal static bool HasRayReconstruction{get{return File.Exists(Path.Combine(Root,"bin","engines","vi","dlss","nvngx_dlssd.dll"));}}
    internal static bool HasFsr{get{return File.Exists(Path.Combine(Root,"bin","engines","vi","fsr","amd_fidelityfx_upscaler_dx12.dll"))&&File.Exists(Path.Combine(Root,"bin","engines","vi","fsr","amd_fidelityfx_loader_dx12.dll"));}}
    internal static bool HasFsrFg{get{return File.Exists(Path.Combine(Root,"bin","engines","vi","fsr","amd_fidelityfx_framegeneration_dx12.dll"))&&File.Exists(Path.Combine(Root,"bin","engines","vi","fsr","amd_fidelityfx_loader_dx12.dll"));}}
    private static string XessDirectory{get{return Path.Combine(Root,"bin","engines","vi","xess");}}
    private static bool HasXess{get{return NativeV2&&File.Exists(Path.Combine(XessDirectory,"libxess.dll"));}}
    private static bool HasXessFg{get{return NativeV2&&File.Exists(Path.Combine(XessDirectory,"libxess_fg.dll"))&&File.Exists(Path.Combine(XessDirectory,"libxell.dll"));}}
    private static bool IsXess(string mode){return !String.IsNullOrEmpty(mode)&&mode.StartsWith("xess-",StringComparison.Ordinal);}
    internal static bool IsDlss(string mode){return !String.IsNullOrEmpty(mode)&&mode!="off"&&!IsXess(mode)&&!mode.StartsWith("fsr-")&&!mode.StartsWith("ditto-");}
    internal static bool UpscalerAllowed(HardwareCaps h,string mode,bool dlss,bool fsr,bool ditto){
        return mode=="off"||IsDlss(mode)&&dlss&&(!h.Known||h.Rtx)||mode.StartsWith("fsr-")&&fsr||mode.StartsWith("ditto-")&&ditto;
    }
    internal static bool GeneratorAllowed(HardwareCaps h,string mode,bool dlss,bool fsr,bool ditto){
        return mode=="auto"||mode=="dlss"&&dlss&&(!h.Known||h.CanTryDlssFg)||mode=="fsr"&&fsr;
    }
    internal static bool UpscalerAvailable(string mode){return IsXess(mode)?HasXess:UpscalerAllowed(Hardware,mode,HasDlss,HasFsr,HasDitto);}
    internal static bool FgAvailable(string mode){
        if(mode=="lemon")return NativeV2;
        if(mode=="xess")return HasXessFg;
        return GeneratorAllowed(Hardware,mode,CanUseDlssFgLibraries,HasFsrFg,HasDitto);
    }
    private static int XessFgLimit(string gpu){return Regex.IsMatch(gpu??"",@"\bIntel\b.*\bArc\b",RegexOptions.IgnoreCase)?4:2;}
    private static bool CanUseDlssFgLibraries { get { return HasDlssFg&&(!NativeV2||!Hardware.OldRtx); } }
    internal static bool OlderRtx{get{return Hardware.Known&&Hardware.OldRtx;}}
    internal static bool NativeDlssFg{get{return CanUseDlssFgLibraries&&(!Hardware.Known||Hardware.CanTryDlssFg);}}
    internal static bool MultiFrameGpu{get{return Hardware.Known&&Hardware.Blackwell;}}
    private static readonly int[] LemonMultipliers={0,2,3,4,5,6};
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
    internal static int MaxFg(string backend,bool experimental=false){
        if(backend=="lemon")return NativeV2?LemonMultipliers.Last():1;
        if(backend=="xess")return HasXessFg?XessFgLimit(Hardware.Name):1;
        int limit = MaxFgFor(Hardware,backend,HasFsrFg,CanUseDlssFgLibraries,experimental);
        return NativeV2 ? Math.Min(4,limit) : limit;
    }
    internal static IEnumerable<int> FramegenMultipliers(string generator){
        if(NativeV2&&generator=="lemon")return LemonMultipliers;
        return new[]{0}.Concat(Enumerable.Range(2,MaxFg(generator)-1));
    }
    private static int LemonMultiplier(int requested){
        return LemonMultipliers.LastOrDefault(multiplier=>multiplier<=requested);
    }
    private static bool ValidLemonResume(int multiplier){
        return multiplier>0&&LemonMultipliers.Contains(multiplier);
    }
    private static int LemonResume(ViSettings s){
        int active=s.FramegenType=="lemon"?LemonMultiplier(s.Framegen):0;
        if(active>0)return active;
        return ValidLemonResume(s.LemonResumeMultiplier)?s.LemonResumeMultiplier:2;
    }
    internal static string NativeV2Upscaler(string mode,string profile)
    {
        if(profile=="series-x")return mode;
        if(mode=="dlaa")return "quality";
        if(mode=="fsr-native")return "fsr-quality";
        return mode;
    }
    internal static bool SupportsFramegen(string res,string upscaler,string generator=null){
        if(generator=="lemon")return NativeV2;
        if(generator=="xess"&&!HasXessFg)return false;
        return !String.IsNullOrEmpty(upscaler)&&upscaler!="off"&&(!NativeV2||UpscalerAvailable(upscaler));
    }
    private static bool HdrEnabled(ViSettings s){
        string hdr;
        return s.AdvancedOptions!=null&&s.AdvancedOptions.TryGetValue("VI_HDR",out hdr)&&hdr=="1";
    }
    internal static string CompatibleUpscaler(string mode){
        if(UpscalerAvailable(mode))return mode;
        if(UpscalerAvailable("fsr-native"))return "fsr-native";
        if(UpscalerAvailable("dlaa"))return "dlaa";
        if(HasXess)return "xess-quality";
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
        if (IsLarpEngine(s)) return LocalPath(Path.Combine(Root, "cache-" + NormalizeEngine(s.Engine)));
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
    private static void WriteIni(string path,Dictionary<string,string> values,IEnumerable<string> remove=null,string fallback=null){
        var removing=new HashSet<string>(remove??new string[0],StringComparer.OrdinalIgnoreCase);
        string source=File.Exists(path)?path:fallback;
        var lines=File.Exists(source)?File.ReadAllLines(source).ToList():new List<string>();
        var next=new List<string>();var done=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(string line in lines){
            string t=line.Trim();int i=t.IndexOf('=');string value;
            string key=i>0?t.Substring(0,i).Trim():String.Empty;
            if(String.Equals(path,LiveIni,StringComparison.OrdinalIgnoreCase)){
                key=NativeKey(key);
                if(NativeV2)key=NativeV2SettingsKey(key);
            }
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
        var old=ViCompatibility.NormalizeOptions(a??legacy);
        foreach(var pair in RenamedNativeKeys){
            string value;
            if(!old.ContainsKey("VI_NATIVE_"+pair.Value)&&old.TryGetValue("VI_NATIVE_"+pair.Key,out value))old["VI_NATIVE_"+pair.Value]=value;
        }
        var result=new Dictionary<string,string>(StringComparer.Ordinal);
        foreach(var spec in ViOptionSpec.All){
            string value;
            old.TryGetValue(spec.Key,out value);
            if(spec.Key=="VI_EXPOSURE"&&spec.Values.Contains("+"+value))value="+"+value;
            result[spec.Key]=spec.Normalize(value,false);
        }
        return result;
    }
    internal static Dictionary<string,string> ViCompatibilityProfile(){
        return new Dictionary<string,string>{{"VI_STREAM_BUDGET_MB","2500"},{"VI_CARD_BUDGET_MB","default"},{"VI_PIPELINE_WAIT_MS","0"},{"VI_KEEP_DRAWN_PIPELINES","1"},{"VI_TEXTURE_DETAIL","full"},{"VI_EXPOSURE","0.0"}};
    }
    internal static string NormalizeEngineRuntime(string value)
    {
        return value == CurrentRuntime || value == LegacyRuntime ? value : AutoRuntime;
    }

    internal static string SelectEngineRuntime(string preference, bool nvidia, bool nativeRayQueriesUnsupported)
    {
        string selected = NormalizeEngineRuntime(preference);
        if (selected != AutoRuntime) return selected;
        return nvidia && nativeRayQueriesUnsupported ? LegacyRuntime : CurrentRuntime;
    }

    private static readonly Lazy<string> NativeRayQueryIssue = new Lazy<string>(DetectNativeRayQueryIssue);

    internal static string EffectiveEngineRuntime(ViSettings settings)
    {
        if (IsLarpEngine(settings)) return CurrentRuntime;
        if (NormalizeEngine(settings.Engine) == "gtx") return LegacyRuntime;
        string selected = NormalizeEngineRuntime(settings.EngineRuntime);
        if (selected != AutoRuntime) return selected;
        return SelectEngineRuntime(selected, Hardware.Nvidia, Hardware.Nvidia && NativeRayQueryIssue.Value != null);
    }

    internal static string EngineRuntimeName(string selected)
    {
        if (selected == LegacyRuntime) return "VI 1.2.3.1 Full NVIDIA (Strict)";
        return "Current VI";
    }

    internal static bool UsesLegacyRuntime(ViSettings settings)
    {
        return NormalizeEngine(settings == null ? "vi" : settings.Engine) == "gtx" ||
            (!IsLarpEngine(settings) && EffectiveEngineRuntime(settings) == LegacyRuntime);
    }

    private static string LegacyCache()
    {
        return LocalPath(Path.Combine(Root, "cache-vi-" + LegacyRuntime));
    }

    private static string LegacyData()
    {
        return LocalPath(Path.Combine(Data, "vi-" + LegacyRuntime));
    }

    private static void Normalize(ViSettings s){
        s.Engine = NormalizeEngine(s.Engine);
        s.EngineRuntime = NormalizeEngineRuntime(s.EngineRuntime);
        if (IsLarpEngine(s)) s.EngineRuntime = CurrentRuntime;
        if (NormalizeEngine(s.Engine) == "vi") s.Profile = "series-x";
        NormalizeEngineSettings(s);
        s.Profile=s.Profile=="series-x"?"series-x":"series-s";
        s.Resolution=ResolutionKey(s.Resolution);
        if(!new[]{"off","dlaa","ultra quality","quality","balanced","performance","ultra performance","fsr-native","fsr-ultra quality","fsr-quality","fsr-balanced","fsr-performance","fsr-ultra performance","ditto-native","ditto-ultra quality","ditto-quality","ditto-balanced","ditto-performance","ditto-ultra performance"}.Contains(s.Dlss)
            && !(NativeV2&&new[]{"xess-ultra quality","xess-quality","xess-balanced","xess-performance","xess-ultra performance"}.Contains(s.Dlss)))s.Dlss="quality";
        if(NativeV2&&s.Dlss.StartsWith("ditto-",StringComparison.Ordinal))s.Dlss="quality";
        if(IsXess(s.Dlss)&&!HasXess)s.Dlss=CompatibleUpscaler(s.Dlss);
        if(s.FramegenType=="mvfg"||s.FramegenType=="ditto")s.FramegenType="fsr";
        if(!new[]{"auto","dlss","fsr"}.Contains(s.FramegenType)&&!(NativeV2&&(s.FramegenType=="lemon"||s.FramegenType=="xess")))s.FramegenType="auto";
        if(File.Exists(EnginePath)&&Hardware.Known){
            s.Dlss=CompatibleUpscaler(s.Dlss);
            if(!FgAvailable(s.FramegenType))s.FramegenType="auto";
        }
        bool experimental=s.AdvancedOptions!=null&&s.AdvancedOptions.ContainsKey("VI_MFG_UNLOCKER")&&s.AdvancedOptions["VI_MFG_UNLOCKER"]=="1";
        int fgMax=MaxFg(s.FramegenType,experimental);
        if(s.FramegenType=="lemon")s.Framegen=LemonMultiplier(s.Framegen);
        else s.Framegen=s.Framegen<2||s.Dlss=="off"||fgMax<2?0:Math.Min(s.Framegen,fgMax);
        if(NativeV2)s.LemonResumeMultiplier=LemonResume(s);
        s.Fps=Math.Max(0,Math.Min(UncappedRate,s.Fps));
        s.MouseSensitivity=Math.Max(25,Math.Min(650,s.MouseSensitivity??100));
        s.MouseAimSensitivity=Math.Max(10,Math.Min(200,s.MouseAimSensitivity??100));
        if(s.AdvancedOptions==null)s.AdvancedOptions=new Dictionary<string,string>();
        if(!s.AdvancedOptions.ContainsKey("VI_PERF_SIZE"))s.AdvancedOptions["VI_PERF_SIZE"]=s.FpsHud?"1":"0";
        s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);
        if(NativeV2 && s.SpeakerSettingsVersion<1)s.SpeakerSettingsVersion=1;
        // Full offline release exposes the native NGX route, not external
        // Streamline plugins or a mod DLL that the package cannot supply.
        s.AdvancedOptions["VI_FG_BACKEND"]="ngx";
        s.AdvancedOptions["VI_MFG_UNLOCKER"]="0";
        s.FpsHud=s.AdvancedOptions["VI_PERF_SIZE"]!="0";
        s.AdvancedOptions["VI_FPS_HUD"]=s.FpsHud?"1":"0";
        s.CacheDirectory=Cache(s);s.NightFill=false;
        if(s.MouseBindings==null)s.MouseBindings=DefaultMouseBindings();
        s.NativeBindings=ViNativeControls.Copy(s.NativeBindings);
    }
    internal static string ProfileRecoveryNotice {get;private set;}
    private static ViSettings ReadProfile(string path,out bool recovered){
        recovered=false;
        // Only invalid JSON/schema is recoverable here. Read and backup I/O
        // failures remain visible and never authorize overwriting a profile.
        var bytes=File.ReadAllBytes(path);
        try{
            string text;
            using(var reader=new StreamReader(new MemoryStream(bytes),Encoding.UTF8,true))text=reader.ReadToEnd();
            if(!text.TrimStart().StartsWith("{",StringComparison.Ordinal))
                throw new ArgumentException("Expected a settings object.");
            var settings=new JavaScriptSerializer().Deserialize<ViSettings>(text);
            if(settings==null)throw new ArgumentException("Expected a settings object.");
            return settings;
        }catch(Exception error){
            Exception cause=error;
            while((cause is System.Reflection.TargetInvocationException || cause.GetType()==typeof(Exception)) && cause.InnerException!=null)
                cause=cause.InnerException;
            if(!(cause is ArgumentException || cause is InvalidOperationException ||
                 cause is FormatException || cause is OverflowException || cause is InvalidCastException ||
                 cause is NotSupportedException))throw;
            string digest;
            using(var sha=SHA256.Create())digest=BitConverter.ToString(sha.ComputeHash(bytes)).Replace("-","").ToLowerInvariant();
            string backup=path+".corrupt-"+digest+".bak";
            // Deterministic backup name avoids a new copy on every refresh.
            if(!File.Exists(backup)){
                string temp=backup+"."+Guid.NewGuid().ToString("N")+".tmp";
                try{
                    using(var output=new FileStream(temp,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                        output.Write(bytes,0,bytes.Length);output.Flush(true);
                    }
                    try{File.Move(temp,backup);}catch(IOException){if(!File.Exists(backup))throw;}
                }finally{if(File.Exists(temp))File.Delete(temp);}
            }
            if(!File.ReadAllBytes(backup).SequenceEqual(bytes))
                throw new IOException("Cannot safely preserve the damaged VI settings. No settings changed.");
            recovered=true;
            ProfileRecoveryNotice="Damaged settings preserved in "+Path.GetFileName(backup)+". Recovered defaults and native settings; review before saving.";
            return new ViSettings();
        }
    }
    public static ViSettings Load(bool nativeAuthoritative = false){
        ViSettings s=new ViSettings();
        ProfileRecoveryNotice=null;
        bool existing=File.Exists(Config),recovered=false;
        if(existing)s=ReadProfile(Config,out recovered);
        else if(File.Exists(Legacy)){
            s=ReadProfile(Legacy,out recovered);
            // Keep a known VI catalog; the engine's full shader/PSO keys
            // and adapter/driver scopes remain the compatibility authority.
            if(!ViCacheReuse.HasCatalog(s.CacheDirectory))s.CacheDirectory=null;
            s.BoosterEnabled=false;
        }
        if(String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(Path.Combine(Root,"game-dir.txt")))s.GamePath=File.ReadAllText(Path.Combine(Root,"game-dir.txt")).Trim();
        if(String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(Path.Combine(Root,TitleExe)))s.GamePath=Path.Combine(Root,TitleExe);
        // Old launchers serialized the previous default without a version. Only
        // upgrade saved profiles here so a new choice of -6 dB survives Save.
        // Legacy Series S profiles wrote Quality for a Native AA request.
        // Compare the last run before normalizing the next run to Series X.
        string savedProfile=s.Profile=="series-s"?"series-s":"series-x";
        bool upgradeSpeaker=NativeV2 && s.SpeakerSettingsVersion<1;
        Normalize(s);
        if(upgradeSpeaker && s.AdvancedOptions["VI_DS_SPEAKER_GAIN_DB"]=="-6")
            s.AdvancedOptions["VI_DS_SPEAKER_GAIN_DB"]="0";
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
        DateTime stamp=recovered?DateTime.MinValue:existing?File.GetLastWriteTimeUtc(Config):DateTime.MaxValue;
        var panel=ReadIni(PanelFile);
        bool readPanel=nativeAuthoritative || File.GetLastWriteTimeUtc(PanelFile)>stamp;
        // A pre-upgrade launcher never wrote these keys. Valid F1 choices
        // therefore take priority during migration even if the profile is newer.
        if(NativeV2 && (readPanel || upgradeSpeaker)){
            foreach(var spec in ViOptionSpec.SpeakerOptions){
                string choice;
                if(panel.TryGetValue(spec.Key,out choice) && spec.Values.Contains(choice))
                    s.AdvancedOptions[spec.Key]=choice;
            }
        }
        string x;int n;double z;
        if(File.Exists(LiveIni)&&(nativeAuthoritative||File.GetLastWriteTimeUtc(LiveIni)>stamp)){
            var ini=ReadIni(LiveIni);
            bool savedLemonInHdr=NativeV2&&s.FramegenType=="lemon"&&HdrEnabled(s);
            if(ini.TryGetValue("frame_generator",out x))
                s.FramegenType=x=="mvfg"?"lemon":x=="default"?"auto":x;
            bool lemon=NativeV2&&s.FramegenType=="lemon";
            if(lemon&&ini.TryGetValue("hdr",out x)&&(x=="on"||x=="off"))s.AdvancedOptions["VI_HDR"]=x=="on"?"1":"0";
            if(ini.TryGetValue("frame_generation",out x)){
                // Keep the saved SDR choice even if the native UI just turned HDR off.
                if(x=="off"){
                    if(!lemon||!(savedLemonInHdr||HdrEnabled(s)))s.Framegen=0;
                }else if(Int32.TryParse(x.TrimEnd('x'),out n))s.Framegen=n;
            }
            if(ini.TryGetValue("frame_rate",out x)&&Int32.TryParse(x,out n)){
                string schema;bool unified=panel.TryGetValue("VI_MENU_SCHEMA",out schema)&&schema=="2";
                if(unified||new[]{30,40,60}.Contains(s.Fps)||n!=60)s.Fps=n;
            }
            if(ini.TryGetValue("resolution",out x))s.Resolution=ResolutionKey(x);
            string backend,mode;
            if(ini.TryGetValue("upscaler",out backend)&&ini.TryGetValue("upscaler_mode",out mode)){
                string effective=backend=="off"?"off":backend=="fsr"?"fsr-"+mode:backend=="xess"?"xess-"+mode:backend=="dittosr"?"ditto-"+mode:mode=="native"?"dlaa":mode;
                // A Series S launch projects Native AA to Quality without replacing the saved request.
                if(!NativeV2||effective!=NativeV2Upscaler(s.Dlss,savedProfile))s.Dlss=effective;
            }
            if(NativeMode){
                if(NativeV2&&ini.TryGetValue("display_mode",out x))s.AdvancedOptions["VI_FULLSCREEN"]=x=="windowed"?"0":"1";
                else if(ini.TryGetValue("fullscreen",out x))s.AdvancedOptions["VI_FULLSCREEN"]=x=="on"?"1":"0";
                if(!NativeV2&&ini.TryGetValue("key_icons",out x))s.AdvancedOptions["VI_PROMPTS"]=x=="playstation"?"playstation":x=="off"?"xbox":"keys";
                if(NativeV2&&ini.TryGetValue("ray_reconstruction",out x))s.AdvancedOptions["VI_DLSS_RR"]=x=="on"?"1":"0";
            }
            foreach(var pair in new[]{new[]{"exposure","VI_EXPOSURE"},new[]{"texture_detail","VI_TEXTURE_DETAIL"},new[]{"reflex","VI_REFLEX"}})
                if(ini.TryGetValue(pair[0],out x))s.AdvancedOptions[pair[1]]=x;
        }
        if(File.Exists(Controls)&&(nativeAuthoritative||File.GetLastWriteTimeUtc(Controls)>stamp)){
            var c=ReadIni(Controls);
            if(c.TryGetValue("sensitivity",out x)&&Double.TryParse(x,NumberStyles.Float,CultureInfo.InvariantCulture,out z))s.MouseSensitivity=(int)Math.Round(z*100);
            if(c.TryGetValue("ads_sensitivity",out x)&&Double.TryParse(x,NumberStyles.Float,CultureInfo.InvariantCulture,out z))s.MouseAimSensitivity=(int)Math.Round(z*100);
            if(c.TryGetValue("enabled",out x))s.MouseKeyboard=x!="0";
            if(c.TryGetValue("invert_y",out x))s.AdvancedOptions["VI_MOUSE_INVERT_Y"]=x;
            if(c.TryGetValue("wheel_invert",out x))s.AdvancedOptions["VI_WHEEL_SCROLL_INVERT"]=x;
        }
        if(readPanel){
            var c=panel;
            if(NativeV2&&c.TryGetValue(LemonResumeKey,out x)&&Int32.TryParse(x,NumberStyles.None,CultureInfo.InvariantCulture,out n)&&ValidLemonResume(n))
                s.LemonResumeMultiplier=n;
            if(c.TryGetValue("VI_FPS_HUD",out x))s.AdvancedOptions["VI_PERF_SIZE"]=x=="1"?"1":"0";
            if(c.TryGetValue("VI_PERF_SIZE",out x)&&new[]{"0","1","2"}.Contains(x))s.AdvancedOptions["VI_PERF_SIZE"]=x;
            if(!NativeV2&&c.TryGetValue("VI_FULLSCREEN",out x)&&new[]{"0","1"}.Contains(x))s.AdvancedOptions["VI_FULLSCREEN"]=x;
            if(c.TryGetValue("VI_BINDINGS",out x)){var bindings=DecodeMouseBindings(x);if(bindings!=null)s.MouseBindings=bindings;}
        }
        var menu=Path.Combine(TitleData,"menu_style.ini");
        if(File.Exists(menu)&&(nativeAuthoritative||File.GetLastWriteTimeUtc(menu)>stamp)){
            var live=ReadIni(menu);
            foreach(var pair in new Dictionary<string,string>{{"ds_trigger_strength","VI_DS_TRIGGER_STRENGTH"},{"ds_lightbar","VI_DS_LIGHTBAR"},{"ds_haptics","VI_DS_HAPTICS"},{"haptics_gain","VI_HAPTICS_GAIN_DB"}}){
                string value;if(live.TryGetValue(pair.Key,out value))s.AdvancedOptions[pair.Value]=value;
            }
            foreach(string k in new[]{"panel_corner","panel_scale","panel_opacity","panel_color","panel_small_detail"}){
                string value;if(live.TryGetValue(k,out value))s.AdvancedOptions["VI_"+k.ToUpperInvariant()]=value;
            }
        }
        if(NativeMode){
            string bindings=ViCompatibility.BindingsForRead(Data);
            if(File.Exists(bindings)&&(nativeAuthoritative||File.GetLastWriteTimeUtc(bindings)>stamp)){
                var input=ReadIni(bindings);
                if(NativeV2)ImportNativeV2ControlSettings(s,input);
                if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="vi")ImportNativeBindings(s,input);
                else if(NativeV2)ImportNativeV2Bindings(s,input);
            }
        }
        if(s.AdvancedOptions["VI_MOUSE_RESPONSE"]!="legacy"){
            // F1 writes the active per-engine file. Read only its precise scalar fields,
            // never the stale legacy vi-bindings.ini scales.
            string active=Path.Combine(Data,"bindings-"+NormalizeEngine(s.Engine)+".ini");
            if(File.Exists(active)&&(nativeAuthoritative||File.GetLastWriteTimeUtc(active)>stamp))
                ImportPrecisionMouse(s,ReadIni(active));
        }
        Normalize(s);
        // The native INI can restore a preset's High value on every load.
        // Seed only missing engine preferences. Explicit overrides, including
        // an intentional return to the catalog default, stay user controlled.
        Dictionary<string,string> engineProfile;
        if(!s.EngineSettings.TryGetValue("vi",out engineProfile))
            s.EngineSettings["vi"]=engineProfile=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        string local=s.AdvancedOptions["VI_NATIVE_rt_local_shadows"];
        if(!engineProfile.ContainsKey("rt_local_shadows") && (local=="high" || local=="low"))
            engineProfile["rt_local_shadows"]="low";
        if(ProfileOverride!=null)s.Profile=ProfileOverride;
        ReadModChanges(s);
        ApplyBundledPersianDefault(Root,s);
        return s;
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
    private static readonly string[][] NativeOutputModes=OutputModes
        .Where(mode=>mode[0]!="uw-1440"&&mode[0]!="sw-1440")
        .Concat(new[]{
            new[]{"1280x800","1280x800","1280 × 800 (16:10)"},
            new[]{"1680x1050","1680x1050","1680 × 1050 (16:10)"},
            new[]{"1920x1200","1920x1200","1920 × 1200 (16:10)"},
            new[]{"2560x1600","2560x1600","2560 × 1600 (16:10)"},
            new[]{"3840x2400","3840x2400","3840 × 2400 (16:10)"},
        }).ToArray();
    internal static IEnumerable<string[]> ConfigurableOutputModes{
        get{return NativeV2?NativeOutputModes:NativeMode?OutputModes.Where(mode=>mode[0]=="1080"):OutputModes;}
    }
    private static string[][] ResolutionModes{get{return NativeV2?NativeOutputModes:OutputModes;}}
    internal static string ResolutionKey(string value){
        if(value=="1440"||value=="1080to1440"||value=="1440p")return "s-1440";
        if(value=="720p")return "s-720";
        if(value=="936p")return "936";
        if(value=="1080p")return "1080";
        if(value=="2160p")return "4k";
        foreach(var mode in ResolutionModes)if(String.Equals(mode[0],value,StringComparison.OrdinalIgnoreCase)||String.Equals(mode[1],value,StringComparison.OrdinalIgnoreCase))return mode[0];
        return "1080";
    }
    internal static string Resolution(string r){
        string key=ResolutionKey(r);
        return ResolutionModes.First(mode=>mode[0]==key)[1];
    }
    private static string Backend(ViSettings s){return s.Dlss=="off"?"off":IsXess(s.Dlss)?"xess":s.Dlss.StartsWith("fsr-")?"fsr":s.Dlss.StartsWith("ditto-")?"dittosr":"dlss";}
    private static string UpscaleMode(ViSettings s){return s.Dlss=="dlaa"?"native":s.Dlss.StartsWith("fsr-")?s.Dlss.Substring(4):IsXess(s.Dlss)?s.Dlss.Substring(5):s.Dlss.StartsWith("ditto-")?s.Dlss.Substring(6):s.Dlss=="off"?"quality":s.Dlss;}
    private static string FgBackend(ViSettings s){return s.FramegenType=="auto"?"default":s.FramegenType;}
    private static string FgValue(ViSettings s){return s.Framegen==0?"off":s.Framegen+"x";}
    private static bool AnyEngine(){
        foreach(string name in ViCompatibility.EngineProcessNames){var ps=Process.GetProcessesByName(name);bool found=ps.Length>0;foreach(var p in ps)p.Dispose();if(found)return true;}return false;
    }
    private static void WithEngine(Action action){
        using(var m=new Mutex(false,ViRestart.LaunchMutex)){
            bool held;try{held=m.WaitOne(0);}catch(AbandonedMutexException){held=true;}
            if(!held)throw new InvalidOperationException("VI is already launching.");
            try{if(AnyEngine())throw new InvalidOperationException("Close the current VI instance first.");action();}
            finally{m.ReleaseMutex();}
        }
    }
    private static string EngineOptionValue(IDictionary<string,string> options,string key,string fallback){
        string value;
        return options!=null&&options.TryGetValue(key,out value)&&!String.IsNullOrWhiteSpace(value)&&value!="default"?value:fallback;
    }
    // These options are consumed outside the game's flat settings.ini.
    internal static readonly Dictionary<string,string> ViLaunchOptions = new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase) {
        {"neural_rendering_place","SUSPECT_DLSS_NR_PLACE"},
        {"neural_rendering_route","SUSPECT_DLSS_NR_ROUTE"},
        {"audio_output","SUSPECT_AUDIO_OUTPUT"},
        {"fg_camera","SUSPECT_FG_CAMERA"},
        {"fps_mode","SUSPECT_FPS_MODE"},
        {"ray_tracing","SUSPECT_RT_PRESET"},
        {"host_ray_tracing","SUSPECT_RT"},
        {"rt_ultra","SUSPECT_RT_ULTRA"},
        {"rt_gi_ultra","SUSPECT_RT_GI_ULTRA"},
        {"ultrawide","SUSPECT_ULTRAWIDE"},
        {"anisotropy","SUSPECT_ANISOTROPY"},
        {"hdr_with_windows","SUSPECT_HDR_WITH_WINDOWS"},
        {"kept_textures_mb","SUSPECT_KEPT_MIPS_MB"},
        {"inflate_cache_mb","SUSPECT_INFLATE_CACHE_MB"},
        {"ds_effects","SUSPECT_DS_EFFECTS"},
        {"ds_ps5_feel","SUSPECT_DS_PS5_FEEL"},
        {"mixed_input","SUSPECT_MIXED_INPUT"},
        {"native_actions","SUSPECT_NATIVE_ACTIONS"},
        {"weather_fix","SUSPECT_WEATHER_FIX"},
        {"nvapi_cvv","SUSPECT_CVV"},
        {"draw_scale","SUSPECT_DRAW_SCALE"},
        {"vignette","SUSPECT_VIGNETTE"},
        {"depth_of_field","SUSPECT_DOF"},
        {"aim_vignette","SUSPECT_AIM_VIGNETTE"},
        {"dark_edges","SUSPECT_DARK_EDGES"},
        {"heat_haze","VI_HEAT_HAZE"},
        {"rain_fix","SUSPECT_RAIN_FIX"},
        {"hdr_peak_brightness","SUSPECT_HDR_PEAK_NITS"},
        {"hdr_black_level","SUSPECT_HDR_FLARE"},
        {"hdr_paper_white","SUSPECT_HDR_PAPER_WHITE"},
        {"hdr_brightness","SUSPECT_HDR_BRIGHTNESS"},
        {"upscaler_sharpener","SUSPECT_SHARPEN_MODE"},
        {"frame_warp","SUSPECT_FRAME_WARP"},
        {"frame_warp_reach","SUSPECT_FRAME_WARP_MAX_DEG"},
        {"neural_rendering","SUSPECT_DLSS_NR"},
        {"neural_rendering_scale","SUSPECT_DLSS_NR_SCALE"},
        {"menu_scale","VI_MENU_SCALE"},
        {"perf_alerts","VI_PERF_ALERTS"},
        {"panel_scale","VI_OPTION_MONITOR_SCALE"},
        {"panel_position","VI_OPTION_MONITOR_CORNER"},
        {"panel_opacity","VI_OPTION_MONITOR_OPACITY"},
        {"left_stick_curve","VI_OPTION_LEFT_STICK_CURVE"},
        {"right_stick_curve","VI_OPTION_RIGHT_STICK_CURVE"},
        {"left_stick_sensitivity","VI_OPTION_LEFT_STICK_SENSITIVITY"},
        {"right_stick_sensitivity","VI_OPTION_RIGHT_STICK_SENSITIVITY"},
    };
    private static void SyncLarpEngineSettings(ViSettings s){
        string engine=NormalizeEngine(s.Engine);
        var options=EffectiveEngineOptions(s);
        var values=options.Where(pair=>pair.Key!="vi_picture_mode"&&!ViLaunchOptions.ContainsKey(pair.Key)&&pair.Value!="default"&&pair.Key!="display_mode"&&pair.Key!="hdr"&&pair.Key!="ray_reconstruction"&&pair.Key!="resolution"&&pair.Key!="frame_rate"&&pair.Key!="vi_stream_budget_mb"&&pair.Key!="vi_card_budget_mb"&&pair.Key!="vi_prepare_jobs"&&pair.Key!="vi_menu_pad_chord"&&pair.Key!="vi_fps_pad_chord"&&pair.Key!="vi_fg_pad_chord"&&pair.Key!="vi_first_person_pad_chord").ToDictionary(pair=>pair.Key,pair=>pair.Value,StringComparer.OrdinalIgnoreCase);
        string title=Path.Combine(Data,"7952987A");
        Directory.CreateDirectory(Path.Combine(title,"storage"));
        Directory.CreateDirectory(Path.Combine(title,"saves"));
        // settings.ini is a per-launch bridge, not the persistent per-engine profile.
        // Rebuild it from the selected engine only so legacy VI Native/other-engine
        // keys cannot leak into VI and trigger ignored-key warnings.
        string settingsPath=Path.Combine(title,"settings.ini");
        if(EngineOptionValue(options,"frame_generator","default")=="lemon")values["frame_generator"]="mvfg";
        if(EngineOptionValue(options,"ray_reconstruction","off")=="on" && EngineOptionValue(options,"upscaler","off")=="dlss")
            values["upscaler"]="dlss-rr";
        var iniLines=values.OrderBy(pair=>pair.Key,StringComparer.OrdinalIgnoreCase).Select(pair=>pair.Key+" = "+pair.Value);
        WriteAtomic(settingsPath,String.Join("\r\n",iniLines)+"\r\n");
        string bindings=Path.Combine(Data,"bindings-"+engine+".ini");
        WriteAtomic(bindings,LarpBindingText(s));
    }
    private static void Sync(ViSettings s){
        if (IsLarpEngine(s)) {
            SyncLarpEngineSettings(s);
            var panelValues=new Dictionary<string,string>{
                {LemonResumeKey,LemonResume(s).ToString(CultureInfo.InvariantCulture)},
                {"VI_FRAMEGEN",(s.FramegenType=="lemon"&&HdrEnabled(s)?0:s.Framegen).ToString(CultureInfo.InvariantCulture)}
            };
            foreach(var spec in ViOptionSpec.SpeakerOptions)panelValues[spec.Key]=s.AdvancedOptions[spec.Key];
            WriteIni(PanelFile,panelValues,ViOptionSpec.SpeakerOptions.Select(spec=>spec.Key));
            WriteIni(Path.Combine(Data,"vi-bindings.ini"),new Dictionary<string,string>{{"Prompts",s.AdvancedOptions["VI_PROMPTS"]}},fallback:ViCompatibility.BindingsForRead(Data));
            return;
        }
        var a=s.AdvancedOptions;
        if(!File.Exists(LiveIni)){
            string selected=Path.Combine(Root,"VI-Selected-Profile.ini");
            if(File.Exists(selected))WriteAtomic(LiveIni,File.ReadAllText(selected));
        }
        var native=new Dictionary<string,string>{{"resolution",Resolution(s.Resolution)},{"frame_rate",s.Fps.ToString(CultureInfo.InvariantCulture)},{"upscaler",Backend(s)},{"upscaler_mode",UpscaleMode(s)},{"frame_generation",FgValue(s)},{"frame_generator",FgBackend(s)},{"exposure",a["VI_EXPOSURE"]},{"texture_detail",a["VI_TEXTURE_DETAIL"]},{"reflex",a["VI_REFLEX"]}};
        var controls=new Dictionary<string,string>{{"sensitivity",(s.MouseSensitivity.Value/100.0).ToString(CultureInfo.InvariantCulture)},{"ads_sensitivity",(s.MouseAimSensitivity.Value/100.0).ToString(CultureInfo.InvariantCulture)},{"invert_y",a["VI_MOUSE_INVERT_Y"]},{"wheel_invert",a["VI_WHEEL_SCROLL_INVERT"]},{"enabled",s.MouseKeyboard?"1":"0"}};
        foreach(var kv in a){
            if(kv.Key.StartsWith("VI_NATIVE_CONTROL_",StringComparison.Ordinal))controls[kv.Key.Substring(18)]=kv.Value;
            else if(kv.Key.StartsWith("VI_NATIVE_",StringComparison.Ordinal))native[kv.Key.Substring(10)]=kv.Value;
        }
        if(NativeMode){
            native=new Dictionary<string,string>(NativeAdvancedIni(s));
            foreach(var kv in NativeIniValues(s,GpuName))native[kv.Key]=kv.Value;
            if(NativeV2)native=NativeV2IniValues(s,native);
        }
        WriteIni(LiveIni,native,NativeV2?new[]{"kept_mips"}:null);
        foreach(var kv in ViNativeControls.Copy(s.NativeBindings))controls[kv.Key]=kv.Value;
        if(!controls.ContainsKey("profile"))controls["profile"]=ViNativeControls.Profile(s.NativeBindings);
        WriteIni(Controls,controls,ViNativeControls.BindingKeys);
        if(NativeV2){
            string bindings=Path.Combine(Data,"vi-bindings.ini");
            WriteIni(bindings,new Dictionary<string,string>{{"Prompts",a["VI_PROMPTS"]}},fallback:ViCompatibility.BindingsForRead(Data));
        }
        var menu=new Dictionary<string,string>();
        foreach(string k in new[]{"panel_corner","panel_scale","panel_opacity","panel_color","panel_small_detail"}){
            string v=a["VI_"+k.ToUpperInvariant()];
            if(v=="default")v=k=="panel_corner"?"top-left":k=="panel_scale"?"100":k=="panel_opacity"?"50":k=="panel_color"?"black":"1";
            menu[k]=v;
        }
        menu["ds_trigger_strength"]=a["VI_DS_TRIGGER_STRENGTH"];
        menu["ds_lightbar"]=a["VI_DS_LIGHTBAR"]=="default"?"dynamic":a["VI_DS_LIGHTBAR"];
        menu["ds_haptics"]=a["VI_DS_HAPTICS"];
        menu["haptics_gain"]=a["VI_HAPTICS_GAIN_DB"];
        menu["display_mode"]=a["VI_FULLSCREEN"]=="1"?"borderless":"windowed";
        WriteIni(Path.Combine(TitleData,"menu_style.ini"),menu);
        int liveFg=NativeV2&&s.FramegenType=="lemon"&&HdrEnabled(s)?0:s.Framegen;
        var livePanel=new Dictionary<string,string>{{"VI_MOUSE_PERCENT",s.MouseSensitivity.Value.ToString()},{"VI_AIM_PERCENT",s.MouseAimSensitivity.Value.ToString()},{"VI_FRAMEGEN",liveFg.ToString()},{"VI_FPS_HUD",s.FpsHud?"1":"0"},{"VI_PERF_SIZE",a["VI_PERF_SIZE"]},{"VI_MENU_SCHEMA","2"},{"VI_FULLSCREEN",a["VI_FULLSCREEN"]},{"VI_BINDINGS",EncodeMouseBindings(s.MouseBindings)}};
        if(NativeV2){
            livePanel[LemonResumeKey]=LemonResume(s).ToString(CultureInfo.InvariantCulture);
            foreach(var spec in ViOptionSpec.SpeakerOptions)livePanel[spec.Key]=a[spec.Key];
        }
        // Drop stale case variants of the speaker keys so the launcher and
        // F1 always read the same value after either one rewrites the panel.
        WriteIni(PanelFile,livePanel,NativeV2?ViOptionSpec.SpeakerOptions.Select(spec=>spec.Key):null);
        if(!String.IsNullOrWhiteSpace(s.GamePath))WriteAtomic(Path.Combine(Root,"game-dir.txt"),Path.GetDirectoryName(Game(s))+"\r\n");
        WriteIni(Path.Combine(Root,"options.ini"),new Dictionary<string,string>{{"frame_rate",s.Fps.ToString()},{"stream_budget",a["VI_STREAM_BUDGET_MB"]=="default"?"2500":a["VI_STREAM_BUDGET_MB"]}});
    }
    private static void RememberPreviousCaches(ViSettings s){
        ViSettings previous=null;
        if(File.Exists(Config)){bool recovered;previous=ReadProfile(Config,out recovered);}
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
        // Use the same cross-process mutex as preparation, play and save restore.
        WithEngine(()=>{
            Normalize(s);RememberPreviousCaches(s);if(!String.IsNullOrWhiteSpace(s.GamePath))Game(s);
            if (EffectiveEngineRuntime(s) == CurrentRuntime) Sync(s);
            WriteAtomic(Config,new JavaScriptSerializer().Serialize(s));
            PublishInGameSelections(s);
            CompleteModChanges(s);
        });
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
    private static Dictionary<string,Dictionary<string,string>> MergeEngineSettings(
        IDictionary<string,Dictionary<string,string>> baseline,IDictionary<string,Dictionary<string,string>> draft,IDictionary<string,Dictionary<string,string>> latest){
        baseline=baseline??new Dictionary<string,Dictionary<string,string>>();draft=draft??new Dictionary<string,Dictionary<string,string>>();latest=latest??new Dictionary<string,Dictionary<string,string>>();
        var result=new Dictionary<string,Dictionary<string,string>>(StringComparer.OrdinalIgnoreCase);
        foreach(string engine in baseline.Keys.Concat(draft.Keys).Concat(latest.Keys).Distinct(StringComparer.OrdinalIgnoreCase)){
            Dictionary<string,string> a,b,c;baseline.TryGetValue(engine,out a);draft.TryGetValue(engine,out b);latest.TryGetValue(engine,out c);
            result[engine]=MergeMap(a,b,c,(x,y)=>x==y);
        }
        return result;
    }
    internal static ViSettings MergeLiveSettings(ViSettings baseline,ViSettings draft,ViSettings latest){
        var merged=CopySettings(draft);
        if(merged.Mods!=null && latest.Mods!=null)
            for(int i=1;i<=ModNames.Length;i++)if(i!=4 && ModOn(draft,i)==ModOn(baseline,i))merged.Mods[ModCode(i)]=ModOn(latest,i);
        merged.PreviousCacheDirectories=(draft.PreviousCacheDirectories??new string[0]).Concat(latest.PreviousCacheDirectories??new string[0]).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        // All scalar preferences that the current F1 can change.
        if(draft.Fps==baseline.Fps)merged.Fps=latest.Fps;
        bool involvesLemon=NativeV2&&(baseline.FramegenType=="lemon"||draft.FramegenType=="lemon"||latest.FramegenType=="lemon");
        bool editedLemonChoice=involvesLemon&&(draft.Framegen!=baseline.Framegen||draft.FramegenType!=baseline.FramegenType);
        if(!editedLemonChoice){
            if(draft.Framegen==baseline.Framegen)merged.Framegen=latest.Framegen;
            if(draft.FramegenType==baseline.FramegenType)merged.FramegenType=latest.FramegenType;
        }
        merged.LemonResumeMultiplier=latest.LemonResumeMultiplier;
        if(NativeV2&&draft.Dlss==baseline.Dlss)merged.Dlss=latest.Dlss;
        if(draft.MouseSensitivity==baseline.MouseSensitivity)merged.MouseSensitivity=latest.MouseSensitivity;
        if(draft.MouseAimSensitivity==baseline.MouseAimSensitivity)merged.MouseAimSensitivity=latest.MouseAimSensitivity;
        if(draft.MouseKeyboard==baseline.MouseKeyboard)merged.MouseKeyboard=latest.MouseKeyboard;
        if(draft.MenyooEnabled==baseline.MenyooEnabled)merged.MenyooEnabled=latest.MenyooEnabled;
        merged.AdvancedOptions=MergeMap(baseline.AdvancedOptions,draft.AdvancedOptions,latest.AdvancedOptions,(a,b)=>a==b);
        merged.EngineSettings=MergeEngineSettings(baseline.EngineSettings,draft.EngineSettings,latest.EngineSettings);
        merged.MouseBindings=MergeMap(baseline.MouseBindings,draft.MouseBindings,latest.MouseBindings,SameKeys);
        merged.NativeBindings=MergeMap(baseline.NativeBindings,draft.NativeBindings,latest.NativeBindings,(a,b)=>a==b);
        merged.FpsHud=merged.AdvancedOptions["VI_PERF_SIZE"]!="0";
        return merged;
    }
    internal static string Quote(string arg){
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
               !result.TryGetValue(parts[1],out keys)||keys.Length>=MouseBindingSlots)return null;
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
        string engineExe=GetEngineExecutable(s);
        string bin=Path.GetDirectoryName(engineExe);
        string game=Game(s);
        string cache=Cache(s);
        var info=new ProcessStartInfo(engineExe){Arguments=String.Join(" ",args.Select(Quote)),WorkingDirectory=bin,UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=capture,RedirectStandardError=capture};
        var env=info.EnvironmentVariables;
        if(IsLarpEngine(s)){
            foreach(string key in env.Keys.Cast<string>().Where(k=>k.StartsWith("VI_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("LARP_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("SUSPECT_",StringComparison.OrdinalIgnoreCase)).ToArray())env.Remove(key);
            var options=EffectiveEngineOptions(s);
            string bindings=Path.Combine(Data,"bindings-"+NormalizeEngine(s.Engine)+".ini");
            env["LARP_GAME_DIR"]=Path.GetDirectoryName(game);
            env["LARP_CACHE_DIR"]=cache;
            env["LARP_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");
            env["LARP_DATA_DIR"]=Data;
            // Unset means "search parent directories", including bin/shader-replace
            // from older versions. "0" would disable the built-in probe resolve too.
            // Pin this renderer to its own directory, empty on a stock install.
            string localShaders=Path.Combine(bin,"shader-replace");
            Directory.CreateDirectory(localShaders);
            env["LARP_SHADER_REPLACE"]=localShaders;
            env["LARP_DLSS_PATH"]=Path.Combine(bin,"dlss");
            env["LARP_FSR_PATH"]=Path.Combine(bin,"fsr");
            env["LARP_SDL_PATH"]=bin;
            env["LARP_CONTROLS_INI"]=bindings;
            env["LARP_MNK_BINDINGS"]=bindings;
            env["LARP_RESOLUTION"]=EngineOptionValue(options,"resolution","1920x1080");
            env["LARP_FRAME_RATE"]=EngineOptionValue(options,"frame_rate","1000");
            string prompts=s.AdvancedOptions["VI_PROMPTS"];
            if(prompts!="auto")env["LARP_PROMPTS"]=prompts=="keyboard"?"keys":prompts;
            env["LARP_LOG"]="info";
            // Hide only the in-game shader/pipeline progress banner; compilation and startup waits remain unchanged.
            env["LARP_HIDE_PIPELINE_BANNER"]="1";
            // Positions match the F1 backend table. Off belongs to the multiplier.
            env["VI_F1_FG_LIMITS"]=String.Join(",",new int[]{0,0,0,MaxFg("dlss"),MaxFg("fsr"),MaxFg("xess"),HdrEnabled(s)?0:6});
            env["LARP_FG_HOTKEY"]="1";
            if(EngineOptionValue(options,"frame_generator","default")=="lemon")env["VI_LEMON_FG"]="1";
            string menuChord=EngineOptionValue(options,"vi_menu_pad_chord","l2+create");
            string fpsChord=EngineOptionValue(options,"vi_fps_pad_chord","l1+create");
            string fgChord=EngineOptionValue(options,"vi_fg_pad_chord","off");
            string firstPersonChord=EngineOptionValue(options,"vi_first_person_pad_chord","r1+create");
            env["LARP_MENU_PAD_CHORD"]=menuChord;
            env["LARP_FPS_PAD_CHORD"]=fpsChord;
            env["LARP_OVERLAY_PAD_CHORD"]=menuChord=="off"?"0":"1";
            env["LARP_FG_PAD_CHORD"]=fgChord;
            env["LARP_FIRST_PERSON_PAD_CHORD"]=firstPersonChord;
            env["LARP_DS_SPEAKER"]=s.AdvancedOptions["VI_DS_SPEAKER"]=="1"?"1":"0";
            env["LARP_DS_SPEAKER_GAIN_DB"]=s.AdvancedOptions["VI_DS_SPEAKER_GAIN_DB"];
            env["LARP_DS_SPEAKER_RADIO"]=s.AdvancedOptions["VI_DS_SPEAKER_RADIO"];
            env["LARP_DS_HAPTICS"]=s.AdvancedOptions["VI_DS_HAPTICS"];
            env["LARP_HAPTICS_GAIN_DB"]=s.AdvancedOptions["VI_HAPTICS_GAIN_DB"];
            env["LARP_DS_LIGHTBAR"]=s.AdvancedOptions["VI_DS_LIGHTBAR"];
            env["LARP_DS_TOUCHPAD"]=s.AdvancedOptions["VI_DS_TOUCHPAD"];
            env["LARP_DS_TRIGGERS"]=s.AdvancedOptions["VI_DS_TRIGGERS"];
            env["LARP_DS_TRIGGER_STRENGTH"]=s.AdvancedOptions["VI_DS_TRIGGER_STRENGTH"];
            env["LARP_VI_FPS_HUD"]=s.AdvancedOptions["VI_FPS_HUD"];
            env["LARP_PERF_OVERLAY"] = s.AdvancedOptions["VI_PERF_SIZE"] == "2" ? "full" : s.FpsHud ? "mini" : "off";
            env["LARP_VI_WHEEL_MODE"]=s.AdvancedOptions["VI_WHEEL_MODE"];
            env["LARP_WHEEL_SCROLL_INVERT"]=s.AdvancedOptions["VI_WHEEL_SCROLL_INVERT"];
            // Native VI backend configuration. Keep the legacy names inside the settings bridge only.
            foreach(string old in env.Keys.Cast<string>().Where(k=>k.StartsWith("LARP_",StringComparison.Ordinal)).ToArray())
                env["SUSPECT_"+old.Substring(5)]=env[old];

            env["SUSPECT_HDR"]=EngineOptionValue(options,"hdr","off")=="on"?"1":"0";
            env["SUSPECT_DISPLAY_MODE"]=EngineOptionValue(options,"display_mode","windowed");
            foreach(var item in ViLaunchOptions) {
                string chosen=EngineOptionValue(options,item.Key,"default");
                if(chosen=="default")continue;
                if(item.Key=="vignette"||item.Key=="aim_vignette"||item.Key=="frame_warp"||item.Key=="neural_rendering")
                    chosen=chosen=="on"?"1":"0";
                if(item.Key=="mixed_input"||item.Key=="weather_fix"||item.Key=="nvapi_cvv"||item.Key=="rt_gi_ultra")
                    chosen=chosen=="on"?"1":"0";
                env[item.Value]=chosen;
            }
            if(s.AdvancedOptions["VI_DLSS_PRESET"]!="default")env["SUSPECT_DLSS_PRESET"]=s.AdvancedOptions["VI_DLSS_PRESET"];
            foreach(var item in ViAdvancedLaunchOptions){
                if(item.Key=="VI_MOUSE_RESPONSE")continue; // handled explicitly with the native response calibration below
                if(item.Key=="VI_NATIVE_nvapi_cvv" && EngineOptionValue(options,"nvapi_cvv","default")!="default")continue;
                string value;
                if(!s.AdvancedOptions.TryGetValue(item.Key,out value)||String.IsNullOrEmpty(value)||value=="default")continue;
                env[item.Value]=item.Key=="VI_NATIVE_nvapi_cvv"?(value=="on"?"1":"0"):value;
            }
            env["SUSPECT_DS_POLICE_RADIO"]=s.AdvancedOptions["VI_DS_SPEAKER_RADIO"]=="1"?"1":"0";
            env["SUSPECT_DS_TOUCHPAD_MAP"]=s.AdvancedOptions["VI_DS_TOUCHPAD"]=="0"?"0":"1";
            env["VI_F2_FG"]=s.FramegenReady && s.FramegenType!="xess"?"1":"0";
            env[LemonResumeKey]=LemonResume(s).ToString(CultureInfo.InvariantCulture);
            env["SUSPECT_NO_ADVISOR"]="1";
            env["SUSPECT_SKIP_NV_PROFILE_PROMPT"]="1";
            env["SUSPECT_PREWARM_TIER"]="full";
            env["SUSPECT_COMPILE_BANNER"]="0";
            env["SUSPECT_OVERLAY_HINT"]="0";
            env["SUSPECT_SHADER_TOAST"]="0";
            string response=s.AdvancedOptions["VI_MOUSE_RESPONSE"];
            // Keep existing profiles unchanged; precision mode uses the real engine input options.
            env["SUSPECT_CONTROLS"]=!s.MouseKeyboard||s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="0"?"pad":response=="legacy"?"mnk":s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="1"?"mnk":"auto";
            env["SUSPECT_MOUSE_CAMERA"]=s.AdvancedOptions["VI_MOUSE_CAMERA"];
            if(response!="legacy"){
                env["SUSPECT_RAWINPUT_THREAD"]="1";
                env["SUSPECT_MOUSE_SMOOTH"]=response=="raw"?"off":"auto";
            }
            env["SUSPECT_CONSOLE"]=s.Profile;
            env["VI_QUIET_PLAY"]="1";
            env["VI_HUD_START"]=s.FpsHud && s.AdvancedOptions["VI_FPS_HUD"]=="1"?env["SUSPECT_PERF_OVERLAY"]:"off";
            return info;
        }
        env["VI_GAME_DIR"]=Path.GetDirectoryName(game);
        env["VI_CACHE_DIR"]=cache;
        env["VI_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");
        env["VI_DATA_DIR"]=Data;
        env["VI_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");
        env["VI_DLSS_PATH"]=Path.Combine(bin,"dlss");
        env["VI_FSR_PATH"]=Path.Combine(bin,"fsr");
        env["VI_SDL_PATH"]=bin;
        env["VI_CONTROLS_INI"]=Controls;
        env["VI_LIVE_FILE"]=PanelFile;
        env["VI_F2_FG"]=s.FramegenReady||s.Framegen>0?"1":"0";
        env["VI_PERF_OVERLAY"]=s.AdvancedOptions["VI_PERF_SIZE"]=="2"?"medium":s.FpsHud?"mini":"off";
        env["VI_DISPLAY_MODE"]=s.AdvancedOptions["VI_FULLSCREEN"]=="1"?"borderless":"windowed";
        env["VI_CONTROLS"]=!s.MouseKeyboard||s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="0"?"pad":s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="1"?"mnk":"auto";
        env["VI_WHEEL_MODE"]=s.AdvancedOptions["VI_WHEEL_MODE"];
        if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="vi")env["VI_BINDINGS"]=EncodeMouseBindings(s.MouseBindings);
        if(!new[]{30,40,60}.Contains(s.Fps))env["VI_FRAME_RATE"]=s.Fps.ToString(CultureInfo.InvariantCulture);
        if(s.AdvancedOptions["VI_DLSS_PRESET"]!="default")env["VI_DLSS_PRESET"]=s.AdvancedOptions["VI_DLSS_PRESET"];
        foreach(var kv in s.AdvancedOptions){
            if(ViOptionSpec.IsSpeakerOption(kv.Key))continue;
            if(!kv.Key.StartsWith("VI_",StringComparison.Ordinal)||kv.Key=="VI_FPS_HUD"||kv.Key=="VI_EXPOSURE"||kv.Key=="VI_TEXTURE_DETAIL"||kv.Key=="VI_REFLEX"||kv.Key=="VI_MOUSE_INVERT_Y"||kv.Key=="VI_WHEEL_SCROLL_INVERT"||kv.Value=="default")continue;
            env[kv.Key]=kv.Value;
        }
        env["VI_LOG"]="info";
        return info;
    }
    private static IEnumerable<string> PlayArgs(ViSettings s){
        var a=s.AdvancedOptions;
        yield return "run";yield return Game(s);yield return "--execute";yield return "--console";yield return s.Profile;
        if(IsLarpEngine(s)){
            var options=EngineSettingsFor(s,s.Engine);string stream,card;
            if(!options.TryGetValue("vi_stream_budget_mb",out stream))stream="default";
            if(!options.TryGetValue("vi_card_budget_mb",out card))card="default";
            if(stream!="default"){yield return "--stream-budget";yield return stream;}
            if(card!="default"){yield return "--card-budget";yield return card;}
        }else{
            if(a["VI_STREAM_BUDGET_MB"]!="default"){yield return "--stream-budget";yield return a["VI_STREAM_BUDGET_MB"];}
            if(a["VI_CARD_BUDGET_MB"]!="default"){yield return "--card-budget";yield return a["VI_CARD_BUDGET_MB"];}
        }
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
    private static HashSet<string> VerifyManifestFiles(string root, IEnumerable<Entry> entries)
    {
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var e in entries)
        {
            if (String.IsNullOrEmpty(e.path) || e.path.Split('/').Any(x => x == ".." || x == "." || x == "") ||
                e.path.Contains(":") || e.path.Contains("\\") || !seen.Add(e.path))
                throw new IOException("Invalid package manifest path.");
            var file = LocalPath(Path.Combine(root, e.path.Replace('/', Path.DirectorySeparatorChar)));
            if (!File.Exists(file) || new FileInfo(file).Length != e.bytes || !String.Equals(Hash(file), e.sha256, StringComparison.OrdinalIgnoreCase))
                throw new IOException("VI package verification failed: " + e.path);
        }
        return seen;
    }

    internal static void CheckLegacyRuntime(string package)
    {
        package = LocalPath(package);
        string manifest = LocalPath(Path.Combine(package, "vi-package.json"));
        if (!File.Exists(manifest))
            throw new FileNotFoundException("Install the official VI 1.2.3.1 Full NVIDIA runtime in bin/runtimes/vi-1.2.3.1.", manifest);
        string digest = Hash(manifest);
        if (!String.Equals(digest, LegacyManifestSha256, StringComparison.OrdinalIgnoreCase) &&
            !String.Equals(digest, LegacyViManifestSha256, StringComparison.OrdinalIgnoreCase) &&
            !String.Equals(digest, LegacyCompatManifestSha256, StringComparison.OrdinalIgnoreCase))
            throw new IOException("The VI 1.2.3.1 runtime manifest does not match an approved Full NVIDIA build.");
        var entries = new JavaScriptSerializer().Deserialize<Entry[]>(File.ReadAllText(manifest));
        var verified = VerifyManifestFiles(package, entries.Where(e => e.path.StartsWith("bin/", StringComparison.Ordinal) || e.path == "LICENSE.txt"));
        var folders = new Stack<string>();
        folders.Push(Path.Combine(package, "bin"));
        while (folders.Count != 0)
        {
            foreach (string path in Directory.EnumerateFileSystemEntries(folders.Pop()))
            {
                string full = LocalPath(path);
                if (Directory.Exists(full)) folders.Push(full);
                else
                {
                    string relative = full.Substring(package.Length + 1).Replace(Path.DirectorySeparatorChar, '/');
                    if (!verified.Contains(relative))
                        throw new IOException("Unexpected file in the VI 1.2.3.1 runtime: " + relative);
                }
            }
        }
    }

    private static Entry[] ReadPackageManifest()
    {
        string path = LocalPath(Path.Combine(Root, "vi-package.json"));
        var entries = new JavaScriptSerializer().Deserialize<Entry[]>(File.ReadAllText(path));
        if (entries == null) throw new IOException("Incomplete VI manifest.");
        return entries;
    }

    private static string DetectNativeRayQueryIssue()
    {
        if (!NativeMode || !Hardware.SingleAdapter) return null;
        try
        {
            var sdk = ReadPackageManifest().Where(e => e.path == "bin/D3D12/D3D12Core.dll" || e.path == "bin/D3D12/d3d12SDKLayers.dll").ToArray();
            if (sdk.Length != 2) return null;
            VerifyManifestFiles(Root, sdk);
            string bin = Path.GetDirectoryName(EnginePath);
            return ViCompatibility.DxrStartupError(ViCompatibility.ReadDefaultDxrTier(bin), Path.Combine(bin, "shader-replace"));
        }
        catch (IOException) { return null; }
        catch (UnauthorizedAccessException) { return null; }
        catch (ArgumentException) { return null; }
        catch (InvalidOperationException) { return null; }
    }

    private static Entry[] CheckPackage(Action<string> report){
        if(report!=null)report("Verifying complete offline VI package.");
        var currentEntries = ReadPackageManifest().Where(e => e.path == null ||
            !e.path.StartsWith("bin/runtimes/", StringComparison.OrdinalIgnoreCase)).ToArray();
        if (!NativeV2&&currentEntries.Length < (NativeMode ? 180 : 265)) throw new IOException("Incomplete VI manifest.");
        var seen = VerifyManifestFiles(Root, currentEntries);
        CheckOfflineEntries(seen);
        if(NativeMode){
            int shaderCount=NativeV2?NativePackage.Value.shader_replacement_assets:156;
            if(shaderCount<=0||seen.Count(x=>x.StartsWith("bin/shader-replace/",StringComparison.OrdinalIgnoreCase))!=shaderCount)
                throw new IOException("Incomplete VI shader inventory.");
            if(NativeV2&&!seen.Contains("VI-Native.json"))
                throw new IOException("Missing verified VI native runtime metadata.");
            foreach(string name in new[]{"sl.common.dll","sl.dlss.dll","sl.dlss_g.dll","sl.interposer.dll","sl.pcl.dll","sl.reflex.dll","nvngx_dlss.dll","nvngx_dlssg.dll"})
                if(!seen.Contains("bin/streamline/"+name))throw new IOException("Missing VI Streamline dependency: "+name);
            if(!seen.Contains("bin/bindings.ini")||!ViCompatibility.HasAttribution(seen))
                throw new IOException("Incomplete VI controls or attribution.");
        }
        if(report!=null)report("Offline dependencies verified: DirectX, FSR, DLSS, SDL and Visual C++ runtimes.");
        return currentEntries;
    }
    private static string Log(string name){Directory.CreateDirectory(LogsDirectory);return Path.Combine(LogsDirectory,"vi-"+name+"-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff")+".log");}
    private static void WaitForPreparation(Process p,string log,Action<string> progress,bool only,string ack,string enginePath){
        string tail="",failure="";bool started=false,handedOff=false,acknowledged=false,ready=false;
        var gate=new ViPreparationGate();
        FileStream fs=null;StreamReader reader=null;
        Action<string> accept=line=>{
            line=line.TrimEnd('\r');gate.Observe(line);
            if(line=="VI_TITLE_STARTED")started=true;
            if(line.StartsWith("VI_STARTUP_READY ",StringComparison.Ordinal)&&line.Contains("pending=0"))ready=true;
            if(line=="VI_PRESTART_UI_ACKNOWLEDGED")acknowledged=true;
            if(line.StartsWith("Error:")||line.StartsWith("VI exit:",StringComparison.OrdinalIgnoreCase))failure=line;
            if(progress!=null&&(line.StartsWith("VI_PRESTART_")||line.StartsWith("VI_STARTUP_")||line=="VI_TITLE_STARTED"))progress(line);
            if(!only&&line=="VI_PRESTART_RELEASE"){
                if(!gate.Prepared()||!ready||!started||handedOff||progress==null)
                    throw new IOException("Incomplete VI preparation. "+gate.Summary);
                ViLaunchHandoff.TryGrantForeground(p,enginePath);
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
                    if (gate.BlockedByWindows)
                        throw new IOException("Windows blocked access to a file during game startup (error 225). See the blocked path in the log.\nLog: " + log);
                    throw new InvalidOperationException("VI preparation did not complete successfully. "+gate.Summary+" "+failure+"\nLog: "+log);
                }
                Thread.Sleep(150);
            }
        }finally{if(reader!=null)reader.Dispose();else if(fs!=null)fs.Dispose();}
    }
    // Local upstream comparison: the official executable has no VI-specific
    // startup gate or acknowledgements. Never manufacture a preparation receipt.
    internal static bool NativeMode{get{return true;}}
    internal static bool OfficialNativeMode{get{return NativeMode||ViCompatibility.HasOfficialMetadata(Root);}}
    internal static string NativeEngineName{get{return "VI";}}
    private static string NativeCache(ViSettings s){
        string selected=Cache(s);
        if(!NativeV2)return ViCompatibility.NativeCacheDirectory(selected,NativeMode);
        return NativeV2CacheDirectory(selected);
    }
    internal static string NativeV2CacheDirectory(string selected)
    {
        string parent=Path.GetDirectoryName(Path.GetFullPath(selected).TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar));
        return LocalPath(Path.Combine(parent??Path.GetPathRoot(selected),"cache-native-v2"));
    }
    internal static string NativeScale(string mode){
        switch(mode){
            case "native": return "1.0";
            case "ultra quality": return "0.77";
            case "balanced": return "0.58";
            case "performance": return "0.5";
            case "ultra performance": return "0.3333333333";
            default: return "0.6666666667";
        }
    }
    internal static int NativeRate(int fps){
        var rates=new[]{0,30,40,60,75,90,120,144,165,180,240,360,UncappedRate};
        return rates.OrderBy(x=>Math.Abs(x-Math.Max(0,Math.Min(UncappedRate,fps)))).First();
    }
    internal static string NativeGenerator(string requested,string gpu){
        if(requested=="lemon"&&NativeV2)return "lemon";
        if(requested=="xess"&&HasXessFg)return "xess";
        bool modern=Regex.IsMatch(gpu??"",@"\bRTX\s+(40|50)\d{2}\b",RegexOptions.IgnoreCase);
        if(requested=="fsr")return "fsr";
        return modern?"dlss":"fsr";
    }

    private static readonly HashSet<string> NativeSettingsKeys=new HashSet<string>(new[]{"aim_vignette","alpha_transmission","async_compute_enabled","bulk_cores","bvh_quality","compile_async","core_reserve","damage_models_enabled","decal_quality","decoration_texture_shift","deepsurface_quality","desired_fps","directional_screen_space_shadow_quality","directional_shadow_quality","dlss_mfg_unlock","dlss_model","ds_lightbar","ds_triggers","even_pacing","exposure","fg_dilated","fg_jittered","first_person","frame_generation","frame_generator","frame_rate","fullscreen","fur_display_quality","gamma","global_illumination_quality","graphics","graphics_quality_preset","grass_lod","hair_gpu_memory_budget","hair_simulation_quality","hdr","heap_ahead","imposter_quality","intro_video","kept_mips","key_icons","lens_flare","lens_flares_screen_res_div_exponent","lighting_quality","local_shadow_quality","luma_sharpen","map_msaa","memory_saver","menu_background","menu_color","mfg_unlocker","mirror_quality","motion_blur","motion_blur_limit","motion_blur_scale","mouse_capture","no_vignette","object_detail_distance","particle_quality","people_props_texture_limit","people_texture_limit","pom_quality","ray_tracing","reflection_quality","reflex","reflex_limit","resolution","rt_directional_shadows","rt_dynamic_shadows","rt_fast_trace","rt_local_shadows","rt_lod_light_shadows","rt_struct_cache","scaling_mode","shadow_alpha_shadow_quality","shadow_alpha_tinted_shadows","shadow_grass_shadows","shadow_long_shadows","shadow_particle_shadows","shadow_soft_shadows","sharpen_intensity","skip_game_taa","small_cull_threshold","speckle_filter","ssro_sample_count","subsurface_scatter_quality","sync_interval","taa","tessellation","texture_cache","texture_detail","texture_distance_all","texture_distance_buildings","texture_distance_distant","texture_distance_far_1","texture_distance_far_2","texture_distance_far_3","texture_distance_far_4","texture_distance_hd_models","texture_distance_high_mat","texture_distance_lone_hd","texture_distance_low_mat","texture_distance_medium_mat","texture_distance_objects","texture_level_bias","texture_quality","texture_streaming_quality","texture_upgrades_a_frame","timecycle_quality","transfer_queues_enabled","tree_quality","tree_tessellation_enabled","upscaler","upscaler_mode","upscaler_sharpening","vehicle_camera","vehicle_hd_count","vehicle_lod_bias","vehicle_texture_limit","vibrance","volumetrics_lighting_quality","volumetrics_quality","volumetrics_raymarch_resolution_unclamped","vrs_enabled","water_lighting_quality","water_quality","water_reflection_res_x","water_reflection_res_y","water_reflection_ssr","water_simulation_quality","water_surface_wave_sim_quality","water_tessellation_quality","weapon_texture_limit","weather_fix","world_height_shadow_quality"},StringComparer.Ordinal);
    private static readonly HashSet<string> NativeAdapterKeys=new HashSet<string>(new[]{"VI_FULLSCREEN","VI_DLSS_PRESET","VI_MOUSE_CAPTURE","VI_CONTROL_LAYOUT","VI_PERF_SIZE","VI_STREAM_BUDGET_MB","VI_CARD_BUDGET_MB","VI_NATIVE_CONTROL_vehicle_auto_center","VI_EXPOSURE","VI_TEXTURE_DETAIL","VI_REFLEX","VI_MOUSE_CAMERA","VI_MOUSE_INVERT_Y","VI_WHEEL_SCROLL_INVERT","VI_WHEEL_MODE","VI_PROMPTS","VI_HEAP_AHEAD","VI_COPY_SLABS","VI_ONE_MAKER","VI_BUFFER_AHEAD","VI_DRIVER_CACHE_TRIM","VI_CULL_FIRST","VI_PRELOAD_THREADS","VI_KEEP_DRAWN_PIPELINES","VI_HDR","VI_HDR_PAPER_WHITE","VI_HDR_MAX_NITS","VI_DS_TRIGGERS","VI_DS_LIGHTBAR","VI_DS_HAPTICS","VI_HAPTICS_GAIN_DB","VI_NO_TEARING","VI_KEPT_MIPS_MB","VI_GPU_TIMING","VI_SUBRENDER_WORKERS","VI_COMPUTE_QUEUE","VI_COMPUTE_WAITS","VI_CARD_TIMES"},StringComparer.Ordinal);
    // These legacy controls still have a native reader. Keep unset options out
    // of the environment so the in-game preference can remain authoritative.
    internal static readonly Dictionary<string,string> ViAdvancedLaunchOptions=new Dictionary<string,string>{
        {"VI_MAP_MOUSE","SUSPECT_MAP_MOUSE"},
        {"VI_MOUSE_RESPONSE","SUSPECT_MOUSE_SMOOTH"},
        {"VI_NATIVE_hud_placement","SUSPECT_HUD_PLACEMENT"},
        {"VI_NATIVE_hud_scale","SUSPECT_HUD_SCALE"},
        {"VI_NATIVE_nvapi_cvv","SUSPECT_CVV"}
    };
    internal static bool NativeOptionSupported(string key){
        if(NativeV2&&ViAdvancedLaunchOptions.ContainsKey(key))return true;
        if(!NativeV2)return NativeAdapterKeys.Contains(key)||(key.StartsWith("VI_NATIVE_",StringComparison.Ordinal)&&NativeSettingsKeys.Contains(key.Substring(10)));
        if(key=="VI_COMPUTE_QUEUE"||key=="VI_COMPUTE_WAITS")return false;
        return NativeAdapterKeys.Contains(key)||ViOptionSpec.IsSpeakerOption(key)||key=="VI_VSYNC"||key=="VI_GAME_LANGUAGE"||key=="VI_DLSS_RR"||key=="VI_NATIVE_CONTROL_keyboard_driving"||key=="VI_DS_TRIGGER_STRENGTH"||key=="VI_DS_TOUCHPAD"||
            key.StartsWith("VI_NATIVE_",StringComparison.Ordinal)&&NativeV2SettingsKeys.Contains(NativeV2SettingsKey(key.Substring(10)));
    }
    internal static Dictionary<string,string> NativeAdvancedIni(ViSettings s){
        var a=s.AdvancedOptions;
        var d=new Dictionary<string,string>();
        foreach(var kv in a){
            if(!kv.Key.StartsWith("VI_NATIVE_",StringComparison.Ordinal))continue;
            string key=kv.Key.Substring(10);
            if(NativeSettingsKeys.Contains(key)||NativeV2&&(key=="draw_scale"||key=="crowd_density"||key=="traffic_density"))d[key]=kv.Value;
        }
        // Low directional RT produces blocky tiles in Vi's native path.
        if(d.ContainsKey("rt_directional_shadows")&&d["rt_directional_shadows"]=="low")d["rt_directional_shadows"]="default";
        d["vehicle_camera"]=a["VI_NATIVE_CONTROL_vehicle_auto_center"]=="0"?"off":a["VI_NATIVE_CONTROL_vehicle_auto_center"]=="auto"?"auto":"on";
        d["heap_ahead"]=a["VI_HEAP_AHEAD"]=="1"?"on":"off";
        d["hdr"]=a["VI_HDR"]=="1"?"on":"off";
        d["ds_triggers"]=a["VI_DS_TRIGGERS"]=="0"?"off":a["VI_DS_TRIGGERS"]=="1"?"on":"default";
        string bar=a["VI_DS_LIGHTBAR"];
        d["ds_lightbar"]=new[]{"off","blue","red","magenta","white"}.Contains(bar)?bar:"default";
        d["dlss_model"]=a["VI_DLSS_PRESET"]=="default"?"default":a["VI_DLSS_PRESET"].ToUpperInvariant();
        if(!NativeV2)d["kept_mips"]=a[ViOptionSpec.KeptMips.Key]=="1024"?"1 GB":a[ViOptionSpec.KeptMips.Key]=="0"?"none":"default";
        return d;
    }
    internal static Dictionary<string,string> NativeAdvancedEnvironment(ViSettings s){
        var a=s.AdvancedOptions;var d=new Dictionary<string,string>();
        foreach(string key in new[]{"VI_COPY_SLABS","VI_ONE_MAKER","VI_BUFFER_AHEAD","VI_DRIVER_CACHE_TRIM","VI_CULL_FIRST","VI_HDR_PAPER_WHITE","VI_HDR_MAX_NITS","VI_DS_HAPTICS","VI_HAPTICS_GAIN_DB","VI_NO_TEARING","VI_WHEEL_SCROLL_INVERT","VI_WHEEL_MODE"}){
            string v=a[key];if(v!="default"&&v!="auto")d[key]=v;
        }
        if(NativeV2){
            foreach(var spec in ViOptionSpec.SpeakerOptions){
                string setting;
                a.TryGetValue(spec.Key,out setting);
                d[spec.Key]=spec.Normalize(setting,false);
            }
            var option=ViOptionSpec.KeptMips;
            string value;
            a.TryGetValue(option.Key,out value);
            value=option.Normalize(value,false);
            if(value!=option.Default)d[option.Key]=value;
            if(a.TryGetValue("VI_VSYNC",out value)&&value=="1")d["VI_VSYNC"]="1";
            option=Array.Find(ViOptionSpec.All,spec=>spec.Key=="VI_GAME_LANGUAGE");
            a.TryGetValue(option.Key,out value);
            value=option.Normalize(value,false);
            if(value!=option.Default)d[option.Key]=value;
        }
        d["VI_KEEP_DRAWN"]=a["VI_KEEP_DRAWN_PIPELINES"];
        int n;string workers=a["VI_PRELOAD_THREADS"];
        if(Int32.TryParse(workers,out n))d["VI_PIPELINE_THREADS"]=Math.Max(2,Math.Min(Environment.ProcessorCount,n)).ToString(CultureInfo.InvariantCulture);
        else if(workers!="default"){
            int count=Environment.ProcessorCount;
            d["VI_PIPELINE_THREADS"]=Math.Max(2,workers=="max"?count:workers=="high"?count*3/4:workers=="medium"?count/2:count/4).ToString(CultureInfo.InvariantCulture);
        }
        if(a["VI_GPU_TIMING"]=="1")d["VI_GPU_TIMING"]="1";
        foreach(var kv in NativeSchedulerEnvironment(a)){
            if(!NativeV2||kv.Key!="VI_ASYNC_COMPUTE"&&kv.Key!="VI_COMPUTE_QUEUE"&&kv.Key!="VI_COMPUTE_LIST_GATE"&&kv.Key!="VI_COMPUTE_WAITS")
                d[kv.Key]=kv.Value;
        }
        // Current VI checks the live backend and display mode for each F2 press.
        bool fgHotkey=s.FramegenType!="xess"&&(s.FramegenReady||(!NativeV2&&s.Framegen>0));
        d["VI_FG_HOTKEY"]=fgHotkey?"1":"0";
        return d;
    }
    // Keep the confirmed 8-recorder default. Async mode is an explicit test,
    // constrained to the game's original 5 recorders / 12 context indices.
    internal static Dictionary<string,string> NativeSchedulerEnvironment(Dictionary<string,string> a){
        var d=new Dictionary<string,string>(StringComparer.Ordinal);
        string workers,asyncSetting,queue,profile,waitMode;
        if(!a.TryGetValue("VI_SUBRENDER_WORKERS",out workers))workers="default";
        if(new[]{"5","6","7","8"}.Contains(workers))d["VI_SUBRENDER_WORKERS"]=workers;
        if(workers=="5"&&a.TryGetValue("VI_NATIVE_async_compute_enabled",out asyncSetting)&&asyncSetting=="on"){
            d["VI_ASYNC_COMPUTE"]="report";
            if(a.TryGetValue("VI_COMPUTE_QUEUE",out queue)&&queue=="compute"){
                // A compute-type list cannot accept graphics-only commands.
                // Always pair this experimental mode with the engine's
                // existing gate and fail-fast verification, never ungated.
                d["VI_COMPUTE_QUEUE"]="compute";
                d["VI_COMPUTE_LIST_GATE"]="verify";
                // Native code retains layout, alias, UAV ordering and fence
                // coverage checks. Never remove a wait simply by its count.
                if(!a.TryGetValue("VI_COMPUTE_WAITS",out waitMode)||!new[]{"0","report","1"}.Contains(waitMode))waitMode="0";
                d["VI_COMPUTE_WAITS"]=waitMode;
            }else{
                // First isolate title async from host queue type; classify
                // the work without changing command recording.
                d["VI_COMPUTE_QUEUE"]="direct";
                d["VI_COMPUTE_LIST_GATE"]="report";
            }
        }
        if(a.TryGetValue("VI_CARD_TIMES",out profile)&&(profile=="frame"||profile=="all")){
            d["VI_CARD_FRAME_MS"]="report";
            if(profile=="all")d["VI_CARD_TIMES"]="all";
        }
        return d;
    }
    internal static Dictionary<string,string> NativeIniValues(ViSettings s,string gpu){
        string backend=Backend(s);
        if(backend=="dittosr")throw new NotSupportedException("VI does not provide DittoSR; select DLSS or FSR.");
        string generator=NativeGenerator(s.FramegenType,gpu);
        string prompts=s.AdvancedOptions["VI_PROMPTS"];
        bool lemon=generator=="lemon";
        bool compatible=lemon?!HdrEnabled(s):backend!="off";
        int fg=0;
        if(s.Framegen>=2&&compatible){
            if(lemon)fg=LemonMultiplier(s.Framegen);
            else if(generator=="fsr")fg=2;
            else if(generator=="xess")fg=Math.Min(s.Framegen,XessFgLimit(gpu));
            else fg=Math.Min(s.Framegen,Regex.IsMatch(gpu??"",@"\bRTX\s+50\d{2}\b",RegexOptions.IgnoreCase)?4:2);
        }
        return new Dictionary<string,string>{
            {"resolution",Resolution(s.Resolution)},{"frame_rate",NativeRate(s.Fps).ToString(CultureInfo.InvariantCulture)},
            {"upscaler",backend},{"upscaler_mode",UpscaleMode(s)},{"frame_generator",generator},{"frame_generation",fg==0?"off":fg+"x"},
            {"exposure",s.AdvancedOptions["VI_EXPOSURE"]},{"reflex",s.AdvancedOptions["VI_REFLEX"]},{"texture_detail",s.AdvancedOptions["VI_TEXTURE_DETAIL"]},
            {"fullscreen",s.AdvancedOptions["VI_FULLSCREEN"]=="1"?"on":"off"},
            {"key_icons",prompts=="playstation"?"playstation":prompts=="xbox"?"off":"keyboard"},
            {"weather_fix","off"},{"mfg_unlocker","off"},{"dlss_mfg_unlock","off"}
        };
    }
    private static readonly HashSet<string> NativeV2SettingsKeys=new HashSet<string>(new[]{
        "aim_vignette", "alpha_transmission", "async_compute_enabled", "bvh_quality", "damage_models_enabled",
        "crowd_density", "dark_edges", "decal_quality", "decoration_resolution_shift", "deepsurface_quality", "depth_of_field", "draw_scale",
        "desired_fps", "directional_screen_space_shadow_quality", "directional_shadow_quality", "display_mode", "exposure", "first_person",
        "frame_generation", "frame_generator", "frame_rate", "fur_display_quality", "gamma",
        "global_illumination_quality", "graphics_quality_preset", "grass_lod", "hair_gpu_memory_budget", "hair_simulation_quality",
        "hdr", "heat_haze", "imposter_quality", "lens_flares_screen_res_div_exponent", "lighting_quality",
        "local_shadow_quality", "lod_scale", "manual_mip_bias", "map_msaa", "max_tex_upgrades_per_frame",
        "mirror_quality", "motion_blur", "motion_blur_limit", "motion_blur_scale", "particle_quality",
        "ped_max_texture_quality", "ped_prop_max_texture_quality", "pom_quality", "ray_reconstruction", "reflection_quality",
        "reflex", "resolution", "rt_directional_shadows", "rt_dynamic_shadows", "rt_local_shadows",
        "rt_lod_light_shadows", "scaling_mode", "shadow_alpha_shadow_quality", "shadow_alpha_tinted_shadows", "shadow_grass_shadows",
        "shadow_long_shadows", "shadow_particle_shadows", "shadow_soft_shadows", "sharpen_intensity", "small_cull_threshold",
        "ssro_sample_count", "subsurface_scatter_quality", "sync_interval", "taa", "tessellation",
        "tex_lod_scale_buildings", "tex_lod_scale_global", "tex_lod_scale_hd", "tex_lod_scale_lod", "tex_lod_scale_mat_high",
        "tex_lod_scale_mat_low", "tex_lod_scale_mat_med", "tex_lod_scale_objects", "tex_lod_scale_orphan_hd", "tex_lod_scale_slod1",
        "tex_lod_scale_slod2", "tex_lod_scale_slod3", "tex_lod_scale_slod4", "texture_detail", "texture_quality", "traffic_density",
        "texture_streaming_quality", "timecycle_quality", "transfer_queues_enabled", "tree_quality", "tree_tessellation_enabled",
        "upscaler", "upscaler_mode", "upscaler_sharpener", "upscaler_sharpening", "vehicle_hd_count",
        "vehicle_lod_bias", "vehicle_max_texture_quality", "vignette", "volumetrics_lighting_quality", "volumetrics_quality",
        "volumetrics_raymarch_resolution_unclamped", "vrs_enabled", "water_lighting_quality", "water_quality", "water_reflection_res_x",
        "water_reflection_res_y", "water_reflection_ssr", "water_simulation_quality", "water_surface_wave_sim_quality", "water_tessellation_quality",
        "weapon_max_texture_quality", "world_height_shadow_quality",
    },StringComparer.OrdinalIgnoreCase);

    internal static string NativeV2SettingsKey(string key)
    {
        foreach(var mapping in RenamedNativeKeys)
            if(String.Equals(mapping.Value,key,StringComparison.OrdinalIgnoreCase))return mapping.Key;
        return key;
    }

    internal static Dictionary<string,string> NativeV2IniValues(ViSettings s,Dictionary<string,string> native)
    {
        var settings=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        foreach(var value in native){
            string key=NativeV2SettingsKey(value.Key);
            if(NativeV2SettingsKeys.Contains(key))settings[key]=value.Value;
        }
        if(NativeV2Upscaler(s.Dlss,s.Profile)!=s.Dlss)settings["upscaler_mode"]="quality";
        settings["display_mode"]=s.AdvancedOptions["VI_FULLSCREEN"]=="1"?"borderless":"windowed";
        settings["ray_reconstruction"]=s.AdvancedOptions["VI_DLSS_RR"]=="1"?"on":"off";
        return settings;
    }

    internal static string NativeBindingText(ViSettings s){
        var b=new StringBuilder("# VI launcher bindings for the VI engine.\r\n");
        string[][] names={
            new[]{"A","A"},new[]{"B","B"},new[]{"X","X"},new[]{"Y","Y"},
            new[]{"LB","LB"},new[]{"RB","RB"},new[]{"LT","LT"},new[]{"RT","RT"},
            new[]{"L3","LS"},new[]{"R3","RS"},new[]{"Menu","Menu"},new[]{"View","View"},
            new[]{"Up","DpadUp"},new[]{"Down","DpadDown"},new[]{"Left","DpadLeft"},new[]{"Right","DpadRight"},
            new[]{"LeftUp","MoveUp"},new[]{"LeftDown","MoveDown"},new[]{"LeftLeft","MoveLeft"},new[]{"LeftRight","MoveRight"},
            new[]{"RightUp","LookUp"},new[]{"RightDown","LookDown"},new[]{"RightLeft","LookLeft"},new[]{"RightRight","LookRight"},
            new[]{"WheelUp","WheelUp"},new[]{"WheelDown","WheelDown"}
        };
        var used=new HashSet<int>();
        var reserved=new HashSet<int>(new[]{0x70,0x71,0x72,0x74,0x75,0x76,0x77,0x78,0x79,0x7a});
        foreach(var pair in names){
            int[] codes;
            if(pair[0]=="WheelUp"||pair[0]=="WheelDown"){
                if(!String.Equals(s.AdvancedOptions["VI_WHEEL_MODE"],"weapon",StringComparison.OrdinalIgnoreCase))continue;
                bool invert=s.AdvancedOptions["VI_WHEEL_SCROLL_INVERT"]=="1";
                codes=pair[0]=="WheelUp"?new[]{invert?15:14}:new[]{invert?14:15};
            }else if(s.MouseBindings==null||!s.MouseBindings.TryGetValue(pair[0],out codes)||codes==null)continue;
            var keys=codes.Where(k=>k>0&&k<255&&!reserved.Contains(k)&&used.Add(k)).Select(k=>"0x"+k.ToString("X2",CultureInfo.InvariantCulture)).ToArray();
            if(keys.Length>0||NativeV2)b.Append(pair[1]).Append(" = ").Append(keys.Length>0?String.Join(", ",keys):"none").Append("\r\n");
        }
        double scale=(s.MouseSensitivity??100)/100.0;
        b.Append("Sensitivity = ").Append((0.045*scale).ToString("0.########",CultureInfo.InvariantCulture)).Append("\r\n");
        double aim=(s.MouseAimSensitivity??100)/100.0;
        b.Append("AimSensitivity = ").Append((0.0015*aim).ToString("0.########",CultureInfo.InvariantCulture)).Append("\r\n");
        b.Append("NativeAim = ").Append(s.AdvancedOptions["VI_MOUSE_CAMERA"]=="stick"?"0":"1").Append("\r\nMenuMouse = 1\r\n");
        if(NativeV2){
            b.Append("NativeActions = 0\r\n");
            b.Append("Enabled = ").Append(s.MouseKeyboard?"1":"0").Append("\r\n");
        }
        b.Append("InvertY = ").Append(s.AdvancedOptions["VI_MOUSE_INVERT_Y"]=="1"?"1":"0").Append("\r\n");
        return b.ToString();
    }
    // Bindings for VI. The VI layout is the controller diagram's text as it is. The
    // native layout puts the Native Key Map over it, under the names the two engines read; an action
    // neither engine has (walk, stick drags, radio wheel, aircraft throttle) is not written.
    private static readonly string[][] LarpContextKeys={
        new[]{"Horn","horn"},new[]{"AircraftYawLeft","flight_yaw_left"},new[]{"AircraftYawRight","flight_yaw_right"},
        new[]{"AircraftPitchForward","flight_pitch_down"},new[]{"AircraftPitchBack","flight_pitch_up"},
        new[]{"AircraftRollLeft","flight_roll_left"},new[]{"AircraftRollRight","flight_roll_right"},
        new[]{"AircraftFire","flight_fire"},new[]{"AircraftGear","flight_gear"}
    };
    internal static void ImportPrecisionMouse(ViSettings s,Dictionary<string,string> values){
        string v;double n;
        if(values.TryGetValue("Sensitivity",out v)&&Double.TryParse(v,NumberStyles.Float,CultureInfo.InvariantCulture,out n)&&!Double.IsNaN(n)&&!Double.IsInfinity(n)&&n>=0.25&&n<=6.5)s.MouseSensitivity=(int)Math.Round(n*100);
        if(values.TryGetValue("ads_sensitivity",out v)&&Double.TryParse(v,NumberStyles.Float,CultureInfo.InvariantCulture,out n)&&!Double.IsNaN(n)&&!Double.IsInfinity(n)&&n>=0.1&&n<=2)s.MouseAimSensitivity=(int)Math.Round(n*100);
    }
    internal static string LarpBindingText(ViSettings s){
        var keys=new List<string>();
        var values=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        Action<string,string> set=(key,value)=>{if(!values.ContainsKey(key))keys.Add(key);values[key]=value;};
        foreach(string row in NativeBindingText(s).Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries)){
            int equal=row.IndexOf('=');
            if(equal>0)set(row.Substring(0,equal).Trim(),row.Substring(equal+1).Trim());
        }
        if(s.AdvancedOptions["VI_MOUSE_RESPONSE"]!="legacy"){
            // The VI runtime expects a dimensionless multiplier, not another engine's
            // absolute stick scale (0.045) or radians-per-count (0.0015).
            set("Sensitivity",((s.MouseSensitivity??55)/100.0).ToString("0.####",CultureInfo.InvariantCulture));
            set("ads_sensitivity",((s.MouseAimSensitivity??70)/100.0).ToString("0.####",CultureInfo.InvariantCulture));
        }
        set("KeyboardDriving",s.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"]);
        set("VehicleAutoCenter",s.AdvancedOptions["VI_NATIVE_CONTROL_vehicle_auto_center"]);
        if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="native"){
            Func<string,string> native=key=>ViNativeControls.Value(ViNativeControls.Rows.First(row=>row.Key==key),s.NativeBindings);
            foreach(var pair in NativeV2ControlKeys)set(pair[0],native(pair[1]));
            // Unbound leaves the engine's own aircraft and horn keys in place.
            foreach(var pair in LarpContextKeys){
                string value=native(pair[1]);
                if(!String.Equals(value,"none",StringComparison.OrdinalIgnoreCase))set(pair[0],value);
            }
            set("DpadRight",CombineNativeKeys(values["DpadRight"],native("interact")));
            set("RT",CombineNativeKeys("Mouse1",native("shoot_key")));
            set("LT",CombineNativeKeys("Mouse2",native("aim_key")));
            set("NativeActions","1");
        }
        return "# VI launcher bindings for VI.\r\n"+String.Join("",keys.Select(key=>key+" = "+values[key]+"\r\n"));
    }
    internal static int NativeKeyCode(string text){
        text=(text??"").Trim();
        int n;
        if(text.Length==1&&Char.IsLetterOrDigit(text[0]))return Char.ToUpperInvariant(text[0]);
        if(text.StartsWith("0x",StringComparison.OrdinalIgnoreCase)&&Int32.TryParse(text.Substring(2),NumberStyles.HexNumber,CultureInfo.InvariantCulture,out n))return n>0&&n<255?n:0;
        var names=new Dictionary<string,int>(StringComparer.OrdinalIgnoreCase){
            {"Mouse1",1},{"Mouse2",2},{"Mouse3",4},{"Mouse4",5},{"Mouse5",6},{"WheelUp",14},{"WheelDown",15},
            {"Backspace",8},{"Tab",9},{"Enter",13},{"Shift",16},{"Ctrl",17},{"Alt",18},{"Esc",27},{"Space",32},
            {"LShift",160},{"RShift",161},{"LCtrl",162},{"RCtrl",163},{"LAlt",164},{"RAlt",165},
            {"Semicolon",186},{"Equals",187},{"Comma",188},{"Minus",189},{"Period",190},{"Slash",191},{"Tilde",192},
            {"LBracket",219},{"Backslash",220},{"RBracket",221},{"Quote",222}
        };
        if(names.TryGetValue(text,out n))return n;
        System.Windows.Forms.Keys k;
        return Enum.TryParse<System.Windows.Forms.Keys>(text,true,out k)&&(int)k>0&&(int)k<255?(int)k:0;
    }
    internal static void ImportNativeBindings(ViSettings s,Dictionary<string,string> ini){
        string[][] pairs={
            new[]{"A","A"},new[]{"B","B"},new[]{"X","X"},new[]{"Y","Y"},new[]{"LB","LB"},new[]{"RB","RB"},new[]{"LT","LT"},new[]{"RT","RT"},
            new[]{"L3","LS"},new[]{"R3","RS"},new[]{"Menu","Menu"},new[]{"View","View"},
            new[]{"Up","DpadUp"},new[]{"Down","DpadDown"},new[]{"Left","DpadLeft"},new[]{"Right","DpadRight"},
            new[]{"LeftUp","MoveUp"},new[]{"LeftDown","MoveDown"},new[]{"LeftLeft","MoveLeft"},new[]{"LeftRight","MoveRight"},
            new[]{"RightUp","LookUp"},new[]{"RightDown","LookDown"},new[]{"RightLeft","LookLeft"},new[]{"RightRight","LookRight"}
        };
        if(s.MouseBindings==null)s.MouseBindings=DefaultMouseBindings();
        foreach(var pair in pairs){
            string raw;
            if(ini.TryGetValue(pair[1],out raw)){
                s.MouseBindings[pair[0]]=raw.Split(',').Select(NativeKeyCode).Where(code=>code>0&&!new[]{0x70,0x71,0x72,0x75,0x79}.Contains(code)).Distinct().ToArray();
            }else s.MouseBindings[pair[0]]=new int[0];
        }
        string v;double z;
        if(s.AdvancedOptions["VI_MOUSE_RESPONSE"]=="legacy"&&ini.TryGetValue("Sensitivity",out v)&&Double.TryParse(v,NumberStyles.Float,CultureInfo.InvariantCulture,out z)&&!Double.IsNaN(z)&&!Double.IsInfinity(z))s.MouseSensitivity=(int)Math.Round(z/0.045*100);
        if(s.AdvancedOptions["VI_MOUSE_RESPONSE"]=="legacy"&&ini.TryGetValue("AimSensitivity",out v)&&Double.TryParse(v,NumberStyles.Float,CultureInfo.InvariantCulture,out z)&&!Double.IsNaN(z)&&!Double.IsInfinity(z))s.MouseAimSensitivity=(int)Math.Round(z/0.0015*100);
        if(ini.TryGetValue("InvertY",out v))s.AdvancedOptions["VI_MOUSE_INVERT_Y"]=v=="1"?"1":"0";
    }
    private static readonly string[][] NativeV2ControlKeys={
        new[]{"MoveUp","move_up"},new[]{"MoveDown","move_down"},new[]{"MoveLeft","move_left"},new[]{"MoveRight","move_right"},
        new[]{"A","sprint"},new[]{"X","jump"},new[]{"B","reload"},new[]{"Y","enter_vehicle"},new[]{"LB","weapon_wheel"},new[]{"RB","cover"},
        new[]{"LS","crouch"},new[]{"RS","look_behind"},new[]{"Focus","focus"},new[]{"Menu","menu"},new[]{"View","view"},
        new[]{"DpadUp","dpad_up"},new[]{"DpadDown","dpad_down"},new[]{"DpadLeft","dpad_left"},new[]{"DpadRight","dpad_right"},
        new[]{"Handbrake","handbrake"},new[]{"RightStickMouse","right_stick_mouse"},new[]{"Headlights","headlights"}
    };
    private static readonly string[][] NativeV2ContextControlKeys={
        new[]{"Walk","walk"},new[]{"LeftStickDrag","left_stick_drag"},new[]{"RightStickDrag","right_stick_drag"},
        new[]{"Horn","horn"},new[]{"RadioWheel","radio_wheel"},new[]{"FlightThrottleUp","flight_throttle_up"},
        new[]{"FlightThrottleDown","flight_throttle_down"},new[]{"FlightYawLeft","flight_yaw_left"},
        new[]{"FlightYawRight","flight_yaw_right"},new[]{"FlightPitchDown","flight_pitch_down"},
        new[]{"FlightPitchUp","flight_pitch_up"},new[]{"FlightRollLeft","flight_roll_left"},
        new[]{"FlightRollRight","flight_roll_right"},new[]{"FlightFire","flight_fire"},new[]{"FlightGear","flight_gear"}
    };

    internal static Dictionary<string,string> NativeV2BindingValues(ViSettings s)
    {
        var values=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        foreach(string row in NativeBindingText(s).Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries)){
            int equal=row.IndexOf('=');
            if(equal>0)values[row.Substring(0,equal).Trim()]=row.Substring(equal+1).Trim();
        }
        values["Prompts"]=s.AdvancedOptions["VI_PROMPTS"];
        values["WheelWeaponSwitch"]=s.AdvancedOptions["VI_WHEEL_MODE"]=="weapon"?"1":"0";
        values["VehicleAutoCenter"]=s.AdvancedOptions["VI_NATIVE_CONTROL_vehicle_auto_center"];
        values["KeyboardDriving"]=s.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"];
        if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="vi"){
            foreach(var pair in NativeV2ContextControlKeys)values[pair[0]]="none";
            return values;
        }

        foreach(var pair in NativeV2ControlKeys.Concat(NativeV2ContextControlKeys)){
            var control=ViNativeControls.Rows.First(row=>row.Key==pair[1]);
            values[pair[0]]=ViNativeControls.Value(control,s.NativeBindings);
        }
        values["DpadRight"]=CombineNativeKeys(values["DpadRight"],ViNativeControls.Value(ViNativeControls.Rows.First(row=>row.Key=="interact"),s.NativeBindings));
        values["RT"]=CombineNativeKeys("Mouse1",ViNativeControls.Value(ViNativeControls.Rows.First(row=>row.Key=="shoot_key"),s.NativeBindings));
        values["LT"]=CombineNativeKeys("Mouse2",ViNativeControls.Value(ViNativeControls.Rows.First(row=>row.Key=="aim_key"),s.NativeBindings));
        values["NativeActions"]="1";
        return values;
    }

    private static string CombineNativeKeys(string primary,string secondary)
    {
        if(String.IsNullOrWhiteSpace(secondary)||secondary=="none")return primary;
        if(String.IsNullOrWhiteSpace(primary)||primary=="none")return secondary;
        return String.Join(", ",(primary+","+secondary).Split(',').Select(key=>key.Trim()).Distinct(StringComparer.OrdinalIgnoreCase));
    }

    private static void ImportNativeV2Bindings(ViSettings s,Dictionary<string,string> values)
    {
        foreach(var pair in NativeV2ControlKeys.Concat(NativeV2ContextControlKeys)){
            string value;
            if(values.TryGetValue(pair[0],out value)){
                var row=ViNativeControls.Rows.First(item=>item.Key==pair[1]);
                if(!String.Equals(value,ViNativeControls.Value(row,s.NativeBindings),StringComparison.OrdinalIgnoreCase)){
                    s.NativeBindings[pair[1]]=value;
                    s.NativeBindings["profile"]="custom";
                }
            }
        }
        string sensitivity;
        double scale;
        if(s.AdvancedOptions["VI_MOUSE_RESPONSE"]=="legacy"&&values.TryGetValue("Sensitivity",out sensitivity)&&Double.TryParse(sensitivity,NumberStyles.Float,CultureInfo.InvariantCulture,out scale)&&!Double.IsNaN(scale)&&!Double.IsInfinity(scale))
            s.MouseSensitivity=(int)Math.Round(scale/0.045*100);
        if(s.AdvancedOptions["VI_MOUSE_RESPONSE"]=="legacy"&&values.TryGetValue("AimSensitivity",out sensitivity)&&Double.TryParse(sensitivity,NumberStyles.Float,CultureInfo.InvariantCulture,out scale)&&!Double.IsNaN(scale)&&!Double.IsInfinity(scale))
            s.MouseAimSensitivity=(int)Math.Round(scale/0.0015*100);
        if(values.TryGetValue("InvertY",out sensitivity))s.AdvancedOptions["VI_MOUSE_INVERT_Y"]=sensitivity=="1"?"1":"0";
    }

    private static void ImportNativeV2ControlSettings(ViSettings s,Dictionary<string,string> values)
    {
        string value;
        if(values.TryGetValue("Prompts",out value))s.AdvancedOptions["VI_PROMPTS"]=value=="keys"?"keyboard":value;
        if(values.TryGetValue("KeyboardDriving",out value)){
            if(value=="on"||value=="1")s.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"]="1";
            else if(value=="off"||value=="0")s.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"]="0";
        }
        if(values.TryGetValue("VehicleAutoCenter",out value))
            s.AdvancedOptions["VI_NATIVE_CONTROL_vehicle_auto_center"]=value=="off"?"0":value=="on"?"1":value;
    }

    internal static void ConfigureNativeEnvironment(ProcessStartInfo start,ViSettings s,string cache,string bindings){
        // Keep the new engine's own defaults. No inherited VI/GPU experimental switches.
        var env=start.EnvironmentVariables;
        foreach(string key in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable).ToArray())env.Remove(key);
        string bin=Path.GetDirectoryName(EnginePath);
        env["VI_GAME_DIR"]=Path.GetDirectoryName(Game(s));
        env["VI_CACHE_DIR"]=cache;
        env["VI_DATA_DIR"]=Data;
        env["VI_SHADER_REPLACE"]=Path.Combine(bin,"shader-replace");
        env["VI_DLSS_PATH"]=Path.Combine(bin,"dlss");
        env["VI_FSR_PATH"]=Path.Combine(bin,"fsr");
        if(HasXess||HasXessFg)env["VI_XESS_PATH"]=XessDirectory;
        env["VI_SDL_PATH"]=bin;
        env["VI_RESOLUTION"]=Resolution(s.Resolution);
        // Editable native settings are synchronized to settings.ini, not
        // fixed by environment variables. F1/F2 therefore work live.
        if(Backend(s)=="dittosr")throw new NotSupportedException("VI does not provide DittoSR; select DLSS or FSR.");
        env["VI_PRESTART"]="1";
        env["VI_LIVE_FILE"]=PanelFile;
        env["VI_PERF_OVERLAY"]=s.AdvancedOptions["VI_PERF_SIZE"]=="2"?"full":s.FpsHud?"mini":"0";
        env["VI_PIPELINE_STARTUP_WAIT"]="1";
        env["VI_COMPILE_ASYNC"]="0";
        bool mouse=s.MouseKeyboard&&s.AdvancedOptions["VI_MOUSE_CAPTURE"]!="0";
        if(mouse||NativeV2)env["VI_MNK_BINDINGS"]=bindings;
        if(NativeV2){
            env[LemonResumeKey]=LemonResume(s).ToString(CultureInfo.InvariantCulture);
            env["VI_MNK"]=mouse?"1":"0";
            env["VI_MOUSE_CAPTURE"]=mouse?s.AdvancedOptions["VI_MOUSE_CAPTURE"]:"0";
            env["VI_NO_MODS"]="1";
            env["VI_STREAMLINE_DIR"]=Path.Combine(bin,"streamline");
            env["VI_PROMPTS"]=s.AdvancedOptions["VI_PROMPTS"];
            if(s.AdvancedOptions["VI_DS_TRIGGERS"]!="auto")env["VI_DS_TRIGGERS"]=s.AdvancedOptions["VI_DS_TRIGGERS"];
            if(s.AdvancedOptions["VI_DS_LIGHTBAR"]!="default"&&s.AdvancedOptions["VI_DS_LIGHTBAR"]!="dynamic")
                env["VI_DS_LIGHTBAR"]=s.AdvancedOptions["VI_DS_LIGHTBAR"];
            env["VI_DS_TRIGGER_STRENGTH"]=s.AdvancedOptions["VI_DS_TRIGGER_STRENGTH"];
            if(s.AdvancedOptions["VI_DS_TOUCHPAD"]!="auto")env["VI_DS_TOUCHPAD"]=s.AdvancedOptions["VI_DS_TOUCHPAD"];
        }
        if(s.AdvancedOptions["VI_DLSS_PRESET"]!="default")env["VI_DLSS_PRESET"]=s.AdvancedOptions["VI_DLSS_PRESET"].ToUpperInvariant();
        foreach(var kv in NativeAdvancedEnvironment(s))env[kv.Key]=kv.Value;
        // Full native warm plus VI's validated prestart gate. Keep optional
        // mods and save-changing weather migration disabled.
        env["VI_WARM"]="0";
        env["VI_WEATHER_FIX"]="off";
        if(!NativeV2){
            env["VI_MFG_UNLOCKER"]="off";
            env["VI_DLSSG_UNLOCK"]="off";
        }
        env["VI_OWNED"]="none";
    }
    private static void LaunchOfficialNative(ViSettings s,Action<string> progress,bool only){
        if(only)throw new NotSupportedException(NativeEngineName+" does not expose VI's preparation-only protocol. Its own full pipeline warmup runs during Play.");
        if(NativeMode&&Resolution(s.Resolution)!="1920x1080")throw new NotSupportedException("This audited local VI build currently supports 1920x1080.");
        CheckPackage(progress);
        Sync(s);
        var cache=NativeCache(s);
        Directory.CreateDirectory(cache);
        var args=PlayArgs(s).ToArray();
        var start=StartInfo(s,args,false);
        var env=start.EnvironmentVariables;
        foreach(string key in env.Keys.Cast<string>().Where(k=>k.StartsWith("VI_",StringComparison.OrdinalIgnoreCase)).ToArray())env.Remove(key);
        env["VI_CACHE_DIR"]=cache;
        env["VI_PIPELINE_CACHE_DIR"]=Path.Combine(cache,"pipelines");
        if(s.Fps!=30&&s.Fps!=40&&s.Fps!=60)env.Remove("VI_FRAME_RATE");
        if(NativeMode){
            string bindings=Path.Combine(Data,"vi-bindings.ini");
            if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="vi")WriteAtomic(bindings,NativeBindingText(s));
            else if(!File.Exists(bindings))File.Copy(ViCompatibility.BindingsForRead(Data,Path.Combine(Path.GetDirectoryName(EnginePath),"bindings.ini")),bindings);
            ConfigureNativeEnvironment(start,s,cache,bindings);
        }
        string log=Log(NativeMode?"native":"official");
        ViCompatibility.PrepareLegacyEnvironment(start,Root);
        start.FileName=Path.Combine(Root,"bin","VI-Runner.exe");
        start.Arguments=String.Join(" ",new[]{EnginePath,log}.Concat(args).Select(Quote));
        if(progress!=null)progress("Starting "+NativeEngineName+". Native pipeline warmup; VI preparation-only is unavailable.");
        using(var runner=Process.Start(start)){
            if(runner==null)throw new IOException("Official engine runner did not start.");
            var timer=Stopwatch.StartNew();
            while(timer.Elapsed<TimeSpan.FromSeconds(120)){
                if(runner.HasExited)throw new IOException(NativeEngineName+" exited ("+runner.ExitCode+"). Log: "+log);
                foreach(var engine in Process.GetProcessesByName("VI-Engine")){
                    using(engine){
                        try{
                            if(!engine.HasExited&&String.Equals(engine.MainModule.FileName,EnginePath,StringComparison.OrdinalIgnoreCase)&&engine.MainWindowHandle!=IntPtr.Zero){
                                if(progress!=null)progress(NativeEngineName+" game window created. Native pipeline warmup may still be active.");
                                return;
                            }
                        }catch(System.ComponentModel.Win32Exception){}catch(InvalidOperationException){}
                    }
                }
                Thread.Sleep(150);
            }
            throw new IOException("Official engine runner is active, but the game window has not been confirmed. Log: "+log);
        }
    }
    private static void LaunchNativePrepared(ViSettings s,Action<string> progress,bool only){
        if(!NativeV2&&Resolution(s.Resolution)!="1920x1080")throw new NotSupportedException("This audited local VI build currently supports 1920x1080.");
        var launchTimer=Stopwatch.StartNew();
        var verifiedPackage=CheckPackage(progress);
        long packageMs=launchTimer.ElapsedMilliseconds;
        string reason = NativeRayQueryIssue.Value;
        if (reason != null) throw new NotSupportedException(reason);
        Sync(s);
        var cache=NativeCache(s);
        Directory.CreateDirectory(cache);
        var args=PlayArgs(s).ToArray();
        var start=StartInfo(s,args,false);
        string log=Log(only?"precompile":"play");
        string ack=only?null:log+"."+Guid.NewGuid().ToString("N")+".ack";
        string isolated=null;
        string bindings=Path.Combine(Data,"vi-bindings.ini");
        if(NativeV2)WriteIni(bindings,NativeV2BindingValues(s));
        else if(s.AdvancedOptions["VI_CONTROL_LAYOUT"]=="vi")WriteAtomic(bindings,NativeBindingText(s));
        else if(!File.Exists(bindings))File.Copy(ViCompatibility.BindingsForRead(Data,Path.Combine(Path.GetDirectoryName(EnginePath),"bindings.ini")),bindings);
        ConfigureNativeEnvironment(start,s,cache,bindings);
        if(NativeV2){
            var rendererEntries=verifiedPackage
                .Where(e=>e.path.StartsWith("bin/",StringComparison.OrdinalIgnoreCase)||e.path=="VI-Native.json")
                .OrderBy(e=>e.path,StringComparer.Ordinal);
            string inventory=String.Join("\n",rendererEntries.Select(e=>e.path+" "+e.bytes.ToString(CultureInfo.InvariantCulture)+" "+e.sha256));
            using(var sha=SHA256.Create()){
                start.EnvironmentVariables["VI_PREPARED_PACKAGE"]=BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(inventory))).Replace("-","").ToLowerInvariant();
            }
            if(!only)start.EnvironmentVariables["VI_REUSE_PREPARED"]="1";
        }
        if(only){
            isolated=Path.Combine(Data,"vi-preparation-"+Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(Path.Combine(isolated,"7952987A"));
            File.Copy(LiveIni,Path.Combine(isolated,"7952987A","settings.ini"),true);
            File.Copy(bindings,Path.Combine(isolated,"vi-bindings.ini"),true);
            File.Copy(PanelFile,Path.Combine(isolated,"vi-live-settings.txt"),true);
            start.EnvironmentVariables["VI_DATA_DIR"]=isolated;
            start.EnvironmentVariables["VI_LIVE_FILE"]=Path.Combine(isolated,"vi-live-settings.txt");
            if(start.EnvironmentVariables["VI_MNK_BINDINGS"]!=null)start.EnvironmentVariables["VI_MNK_BINDINGS"]=Path.Combine(isolated,"vi-bindings.ini");
            start.EnvironmentVariables["VI_PREPARE_ONLY"]="1";
            start.EnvironmentVariables["VI_DISCOVERY_ONLY"]="1";
        }else{
            start.EnvironmentVariables["VI_START_ACK"]=ack;
            if(NativeV2){
                ConfigureMenyooForPlay(start, Path.GetDirectoryName(EnginePath), s.MenyooEnabled, progress);
                start.EnvironmentVariables[ViRestart.Enabled]="1";
                start.EnvironmentVariables[ViRestart.LauncherHash]=verifiedPackage.Single(
                    entry=>String.Equals(entry.path,"GTA-VI.exe",StringComparison.OrdinalIgnoreCase)).sha256;
            }
        }
        ViCompatibility.PrepareLegacyEnvironment(start,Root);
        start.FileName=Path.Combine(Root,"bin","VI-Runner.exe");
        start.Arguments=String.Join(" ",new[]{EnginePath,log}.Concat(args).Select(Quote));
        if(progress!=null)progress("Preparing all recorded and observed startup pipelines locally. The game window remains closed.");
        try{
            start.EnvironmentVariables["VI_LAUNCH_TIMING"]=String.Format(CultureInfo.InvariantCulture,
                "package_ms={0} setup_ms={1}",packageMs,launchTimer.ElapsedMilliseconds);
            using(var runner=Process.Start(start)){
                if(runner==null)throw new IOException("VI runner did not start.");
                WaitForPreparation(runner,log,progress,only,ack,EnginePath);
            }
        }finally{
            if(ack!=null&&File.Exists(ack))File.Delete(ack);
            if(isolated!=null&&Directory.Exists(isolated)&&!AnyEngine())Directory.Delete(isolated,true);
        }
    }
    internal static ProcessStartInfo LegacyStartInfo(string package, string game, string data, string log, string ack,
        int frameRate = UncappedRate, bool flickerProtection = false)
    {
        string bin = Path.Combine(package, "bin");
        var args = new List<string> { Path.Combine(bin, "VI-Engine.exe"), log, "run", game, "--execute", "--console", "series-s" };
        if (!KeepIntro) args.AddRange(new[] { "--", "-skipToIIS" });
        var start = new ProcessStartInfo(Path.Combine(Root, "bin", "VI-Runner.exe"))
        {
            Arguments = String.Join(" ", args.Select(Quote)),
            WorkingDirectory = bin,
            UseShellExecute = false,
            CreateNoWindow = true
        };
        var env = start.EnvironmentVariables;
        foreach (string key in env.Keys.Cast<string>().Where(ViCompatibility.IsEngineEnvironmentVariable).ToArray())
            env.Remove(key);
        string cache = LegacyCache();
        env["LARP_GAME_DIR"] = Path.GetDirectoryName(game);
        env["LARP_DATA_DIR"] = data;
        env["LARP_CACHE_DIR"] = cache;
        env["LARP_PIPELINE_CACHE_DIR"] = Path.Combine(cache, "pipelines");
        env["LARP_SHADER_REPLACE"] = Path.Combine(bin, "shader-replace");
        env["LARP_DLSS_PATH"] = Path.Combine(bin, "dlss");
        env["LARP_FSR_PATH"] = Path.Combine(bin, "fsr");
        env["LARP_CONTROLS_INI"] = Path.Combine(data, "vi-controls.ini");
        env["LARP_VI_LIVE_FILE"] = Path.Combine(data, "vi-live-settings.txt");
        env["LARP_PROMPTS"] = "playstation";
        // The legacy INI accepts 30, 40 and 60. Its environment override accepts 1–1000.
        if (frameRate > 0) env["LARP_FRAME_RATE"] = Math.Min(frameRate, UncappedRate).ToString(CultureInfo.InvariantCulture);
        env["LARP_NO_TEARING"] = flickerProtection ? "1" : "0";
        env["LARP_LOG"] = "info";
        env["LARP_VI_PRESTART"] = "1";
        if (ack == null)
        {
            env["LARP_VI_PREPARE_ONLY"] = "1";
            env["LARP_VI_DISCOVERY_ONLY"] = "1";
        }
        else env["LARP_VI_START_ACK"] = ack;
        return start;
    }

    private static void SeedLegacyIni(string data, string profileData, string name, Dictionary<string, string> defaults)
    {
        string target = LocalPath(Path.Combine(data, name));
        if (File.Exists(target)) return;
        string profile = LocalPath(Path.Combine(profileData, name));
        if (File.Exists(profile)) WriteAtomic(target, File.ReadAllText(profile));
        else WriteIni(target, defaults);
    }

    private static void LaunchLegacyPrepared(ViSettings s, Action<string> progress, bool only)
    {
        string game = Game(s);
        string package = Path.Combine(Root, "bin", "runtimes", "vi-" + LegacyRuntime);
        if (progress != null) progress("Verifying VI 1.2.3.1 Full NVIDIA.");
        CheckLegacyRuntime(package);
        CheckPackage(null);
        string cache = LegacyCache();
        Directory.CreateDirectory(cache);
        string legacyData = LegacyData();
        string data = only ? Path.Combine(legacyData, "preparation-" + Guid.NewGuid().ToString("N")) : legacyData;
        string log = Log(only ? "precompile-1.2.3.1" : "play-1.2.3.1");
        string ack = only ? null : log + "." + Guid.NewGuid().ToString("N") + ".ack";
        try
        {
            SeedLegacyIni(data, legacyData, Path.Combine("7952987A", "settings.ini"), new Dictionary<string, string> {
                {"resolution", "1920x1080"},
                {"upscaler", "off"}, {"frame_generation", "off"}
            });
            SeedLegacyIni(data, legacyData, "vi-controls.ini", new Dictionary<string, string> {
                {"sensitivity", "4.67"}, {"ads_sensitivity", "1.5"}, {"invert_y", "0"},
                {"wheel_invert", "0"}, {"enabled", "1"}
            });
            SeedLegacyIni(data, legacyData, "vi-live-settings.txt", new Dictionary<string, string> {
                {"VI_MOUSE_PERCENT", "467"}, {"VI_AIM_PERCENT", "150"},
                {"VI_FRAMEGEN", "0"}, {"VI_FPS_HUD", "1"}
            });
            var start = LegacyStartInfo(package, game, data, log, ack, s.Fps, s.AdvancedOptions["VI_NO_TEARING"] == "1");
            if (progress != null) progress("Preparing VI 1.2.3.1 startup pipelines. Series S, separate shader cache.");
            using (var runner = Process.Start(start))
            {
                if (runner == null) throw new IOException("VI runner did not start.");
                WaitForPreparation(runner, log, progress, only, ack, Path.Combine(package, "bin", "VI-Engine.exe"));
            }
        }
        finally
        {
            if (ack != null && File.Exists(ack)) File.Delete(ack);
            if (only && Directory.Exists(data) && !AnyEngine()) Directory.Delete(data, true);
        }
    }

    private static bool IsLarpPrepared(ViSettings s){
        if(!IsLarpEngine(s))return false;
        try{
            string exe=GetEngineExecutable(s),shader=Path.Combine(Path.GetDirectoryName(Game(s)),"shaders.rpf");
            string marker=Path.Combine(Cache(s),"vi-prepare-complete.json");
            if(!File.Exists(marker)||!File.Exists(shader)||!File.Exists(exe))return false;
            var saved=new JavaScriptSerializer().Deserialize<LarpPreparationMarker>(File.ReadAllText(marker));
            if(saved==null||saved.engine!=NormalizeEngine(s.Engine)||saved.profile!=(NormalizeEngine(s.Engine)=="vi"?"series-x":s.Profile))return false;
            if(saved.engineSha256!=Hash(exe)||saved.shadersSha256!=Hash(shader)||saved.settingsSha256!=Hash(Path.Combine(Data,"7952987A","settings.ini")))return false;
            string pipelines=Path.Combine(Cache(s),"pipelines");
            return Directory.Exists(pipelines)&&Directory.GetFiles(pipelines,"*",SearchOption.AllDirectories).Length>0;
        }catch{return false;}
    }
    private static void PrepareLarpEngine(ViSettings s,Action<string> progress){
        string engine=NormalizeEngine(s.Engine),exe=GetEngineExecutable(s),shader=Path.Combine(Path.GetDirectoryName(Game(s)),"shaders.rpf");
        if(!File.Exists(exe))throw new IOException("VI engine executable is missing: "+exe);
        if(!File.Exists(shader)||new FileInfo(shader).Length==0)throw new IOException("Game shader archive is missing or empty: "+shader);
        SyncLarpEngineSettings(s);
        string cache=Cache(s),pipelines=Path.Combine(cache,"pipelines");
        Directory.CreateDirectory(pipelines);
        string ini=Path.Combine(Data,"7952987A","settings.ini");
        string catalog=Path.Combine(pipelines,"created-pipelines.bin");
        if(!File.Exists(catalog)||new FileInfo(catalog).Length==0)
            throw new IOException("VI needs the pipeline catalog for this installation. Restore the VI cache backup before starting.");
        var args=new List<string>{"precompile","--cache-dir",cache,"--settings",ini,"--tier","full"};
        var start=StartInfo(s,args,true);
        start.FileName=ConfigureMods(s,start,exe,progress);
        start.WorkingDirectory=Path.GetDirectoryName(start.FileName);
        string log=Log(engine+"-prepare");
        var output=new StringBuilder();
        object gate=new object();
        Action<string> collect=line=>{
            lock(gate)output.AppendLine(line);
            if(progress!=null) {
                var count=Regex.Match(line,@"^precompile: (\d+)/(\d+) compiled");
                if(count.Success)progress("PROGRESS "+count.Groups[1].Value+"/"+count.Groups[2].Value);
            }
        };
        using(var process=new Process{StartInfo=start}){
            process.OutputDataReceived+=(o,e)=>{if(e.Data!=null)collect(e.Data);};
            process.ErrorDataReceived+=(o,e)=>{if(e.Data!=null)collect("ERROR: "+e.Data);};
            if(!process.Start())throw new IOException("VI preparation process did not start.");
            process.BeginOutputReadLine();process.BeginErrorReadLine();
            process.WaitForExit();process.WaitForExit();
            string text;lock(gate)text=output.ToString();
            File.WriteAllText(log,text,new UTF8Encoding(false));
            if(process.ExitCode!=0)throw new IOException("VI shader preparation failed with exit code "+process.ExitCode+". Log: "+log);
            var plan=Regex.Match(text,@"precompile: (\d+) recipes listed, (\d+) chosen, (\d+) already compiled, (\d+) to compile, (\d+) without shaders");
            var summary=Regex.Match(text,@"precompile: compiled=(\d+) made=(\d+) skipped_warm=(\d+) faulty_skipped=(\d+)");
            bool incomplete=!plan.Success || !summary.Success;
            if(!incomplete){
                int chosen=Int32.Parse(plan.Groups[2].Value,CultureInfo.InvariantCulture);
                int compiled=Int32.Parse(summary.Groups[1].Value,CultureInfo.InvariantCulture);
                int warm=Int32.Parse(summary.Groups[3].Value,CultureInfo.InvariantCulture);
                incomplete=chosen<=0 || compiled+warm!=chosen || summary.Groups[4].Value!="0" || plan.Groups[5].Value!="0";
            }
            if(incomplete)
                throw new IOException("VI full pipeline preparation was incomplete; the game was not started. Review: "+log);
        }
        string shaderCache=Path.Combine(cache,"shaders");
        if(!Directory.Exists(shaderCache)||Directory.GetFiles(shaderCache,"*",SearchOption.AllDirectories).Length==0||
            !Directory.Exists(pipelines)||Directory.GetFiles(pipelines,"*",SearchOption.AllDirectories).Length==0)
            throw new IOException("VI preparation did not produce both shader and pipeline caches. The game was not started. Log: "+log);
        var markerData=new LarpPreparationMarker{engine=engine,engineSha256=Hash(exe),shadersSha256=Hash(shader),settingsSha256=Hash(Path.Combine(Data,"7952987A","settings.ini")),profile=engine=="vi"?"series-x":s.Profile,preparedUtc=DateTime.UtcNow.ToString("O",CultureInfo.InvariantCulture)};
        WriteAtomic(Path.Combine(cache,"vi-prepare-complete.json"),new JavaScriptSerializer().Serialize(markerData));
        if(progress!=null)progress("VI shader and pipeline preparation completed and verified.");
    }
    private static bool LarpGameWindowExists(string exe){
        string name=Path.GetFileNameWithoutExtension(exe);
        foreach(var p in Process.GetProcessesByName(name))using(p){try{if(!p.HasExited&&String.Equals(p.MainModule.FileName,exe,StringComparison.OrdinalIgnoreCase)&&p.MainWindowHandle!=IntPtr.Zero)return true;}catch{}}
        foreach(var p in Process.GetProcessesByName("game_scarlett_master"))using(p){try{if(!p.HasExited&&p.MainWindowHandle!=IntPtr.Zero)return true;}catch{}}
        return false;
    }
    private static void LaunchLarpGame(ViSettings s,Action<string> progress){
        string engineExe=GetEngineExecutable(s),log=Log(NormalizeEngine(s.Engine)+"-play");
        var args=PlayArgs(s).ToArray();
        var start=StartInfo(s,args,false);
        ConfigureMenyooForLarpPlay(start,Path.Combine(Root,"bin"),s.MenyooEnabled,progress);
        foreach (string key in new[]{"NO_MODS","MODS_DIR","TRAINER_TOGGLE"}) {
            string value=start.EnvironmentVariables["LARP_"+key];
            if(value!=null)start.EnvironmentVariables["SUSPECT_"+key]=value;
        }
        ExportInGameMods(s,start);
        engineExe=ConfigureMods(s,start,engineExe,progress,false);
        start.FileName=Path.Combine(Root,"bin","VI-Runner.exe");
        start.Arguments=String.Join(" ",new[]{engineExe,log}.Concat(args).Select(Quote));
        if(progress!=null)progress("Starting "+EngineDisplayName(s)+" through the VI runner.");
        using(var runner=Process.Start(start)){
            if(runner==null)throw new IOException("VI runner did not start "+EngineDisplayName(s)+".");
            var timer=Stopwatch.StartNew();
            while(timer.Elapsed<TimeSpan.FromSeconds(120)){
                if(runner.HasExited)throw new IOException(EngineDisplayName(s)+" runner exited ("+runner.ExitCode+"). Log: "+log);
                if(LarpGameWindowExists(engineExe)){if(progress!=null)progress(EngineDisplayName(s)+" game window confirmed.");return;}
                Thread.Sleep(150);
            }
            throw new IOException(EngineDisplayName(s)+" started but no game window was confirmed within 120 seconds. Log: "+log);
        }
    }
    private static void LaunchLarpPrepared(ViSettings s,Action<string> progress,bool only){
        // PrepareLarpEngine synchronizes settings before opening the cache;
        // do not write the same native files a second time here.
        // Always run the full offline shader/pipeline preparation gate before spawning the game.
        // Existing cache entries are reused by the engine; preparation is revalidated on every Play.
        PrepareLarpEngine(s,progress);
        if(!only){
            // Dismiss all preparation UI after full validation and before the game process is spawned.
            if(progress!=null)progress(ViLaunchHandoff.Marker);
            LaunchLarpGame(s,progress);
        }
    }
    private static void LaunchPrepared(ViSettings s,Action<string> progress,bool only){
        LaunchLarpPrepared(s,progress,only);
    }

    private static void LaunchSelected(ViSettings settings, Action<string> progress, bool only)
    {
        WithEngine(() =>
        {
            if(Directory.Exists(Path.Combine(Root,"vi-mod-install.lock")))
                throw new InvalidOperationException("A mod installation is in progress. Close the installer before preparing or launching VI.");
            if (progress != null) progress("Selected " + EngineDisplayName(settings) + ".");
            LaunchPrepared(settings, progress, only);
        });
    }

    public static void Play(ViSettings s,Action<string> progress){LaunchSelected(s,progress,false);}
    public static void PlayDiagnostics(ViSettings s,Action<string> progress){Play(s,progress);}
    public static bool IsPrepared(ViSettings s){return IsLarpPrepared(s);}
    public static void Prepare(ViSettings s,Action<string> progress,bool refresh){LaunchSelected(s,progress,true);}
    public static void CompileShaders(ViSettings s,Action<string> progress){LaunchSelected(s,progress,true);}
    public static string SavesFolder(ViSettings s)
    {
        string folder = Path.Combine(Root, "Saves");
        return UsesLegacyRuntime(s) ? Path.Combine(folder, "vi-" + LegacyRuntime) : folder;
    }
    public static void ExportSave(ViSettings s,Action<string> progress){WithEngine(()=>{
        string title = UsesLegacyRuntime(s) ? Path.Combine(LegacyData(), "7952987A") : TitleData;
        string folder = SavesFolder(s);
        Directory.CreateDirectory(folder);
        string path=Path.Combine(folder,"VI-save-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff")+".zip");
        string temp=path+"."+Guid.NewGuid().ToString("N")+".partial";
        try{
            string saves=Path.Combine(title,"saves");
            if(!Directory.Exists(saves)||!Directory.EnumerateFiles(saves,"*",SearchOption.AllDirectories).Any())
                throw new IOException("No game saves were found to export.");
            using(var zip=ZipFile.Open(temp,ZipArchiveMode.Create)){
                foreach(string part in new[]{"saves","storage"}){
                    string dir=Path.Combine(title,part);if(!Directory.Exists(dir))continue;
                    foreach(string f in Directory.GetFiles(dir,"*",SearchOption.AllDirectories)){LocalPath(f);zip.CreateEntryFromFile(f,f.Substring(title.Length+1).Replace('\\','/'),CompressionLevel.Optimal);}
                }
            }
            File.Move(temp,path);
        }finally{if(File.Exists(temp))File.Delete(temp);}
        if(progress!=null)progress(path);
    });}

    public static void ImportSave(ViSettings s,string archive,Action<string> progress){WithEngine(()=>{
        string data = UsesLegacyRuntime(s) ? LegacyData() : Data;
        string title = LocalPath(Path.Combine(data, "7952987A"));
        Directory.CreateDirectory(title);
        string stage=Path.Combine(data,"vi-save-stage-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage);
        var moved=new List<string>();var installed=new List<string>();
        bool preserveStage=false;
        string backup=Path.Combine(data,"vi-save-backup-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff"));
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
                string dst=LocalPath(Path.Combine(title,part)),src=Path.Combine(stage,part);
                if(!Directory.Exists(src))continue;
                if(Directory.Exists(dst)){Directory.Move(dst,Path.Combine(backup,part));moved.Add(part);}
                Directory.Move(src,dst);installed.Add(part);
            }
            if(progress!=null)progress("Imported. Previous save backup: "+backup);
        }catch(Exception original){
            try{
                foreach(string part in installed)Directory.Move(Path.Combine(title,part),Path.Combine(stage,part));
                foreach(string part in moved)Directory.Move(Path.Combine(backup,part),Path.Combine(title,part));
            }catch(Exception rollback){
                preserveStage=true;
                throw new IOException("Save restore failed and rollback could not finish. Both recovery folders were retained: "+backup+" and "+stage,new AggregateException(original,rollback));
            }
            throw;
        }finally{if(!preserveStage&&Directory.Exists(stage))Directory.Delete(stage,true);}
    });}

    internal static Dictionary<string,int[]> RecommendedPcBindings(){
        // No function keys or controller chords: reserve those for VI and mods.
        var m=DefaultMouseBindings();
        m["A"]=new[]{32,13};m["B"]=new[]{162,8};m["X"]=new[]{82};
        m["Y"]=new[]{70};m["LB"]=new[]{9,14,15};m["RB"]=new[]{81,4};
        m["LT"]=new[]{2,90};m["RT"]=new[]{1};m["L3"]=new[]{160,161};
        m["R3"]=new[]{67};m["Up"]=new[]{38,84};m["Right"]=new[]{39,69};
        return m;
    }

    public static Dictionary<string, int[]> DefaultMouseBindings()
    {
        return new Dictionary<string, int[]> {
            { "A", new[] { 32, 13, 71 } }, { "B", new[] { 8 } },
            { "X", new[] { 70 } }, { "Y", new[] { 89, 69 } },
            { "LB", new[] { 9, 67, 14, 15 } }, { "RB", new[] { 4, 82 } },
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
