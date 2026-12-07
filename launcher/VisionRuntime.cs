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
        Toggle("VI_FULLSCREEN","Borderless fullscreen","Display",true,false,"Native display mode."),
        new ViOptionSpec("VI_DLSS_PRESET","DLSS model","Display","default","default","Native NGX preset.","default","Default","k","K","j","J","m","M","l","L"),
        new ViOptionSpec("VI_MOUSE_CAPTURE","Input source","Input","auto","auto","Select native automatic input, mouse and keyboard, or controller.","auto","Auto","1","Mouse + keyboard","0","Controller"),
        new ViOptionSpec("VI_WHEEL_MODE","Mouse wheel","Input","weapon","weapon","VI scroll opens the weapon wheel; Native uses original cycling.","weapon","VI weapon wheel","native","Native cycling"),
        new ViOptionSpec("LARP_EXPOSURE","Exposure","Lighting","0.0","0.0","Native exposure; no extra lighting effect.","-2.0","-2 EV","-1.5","-1.5 EV","-1.0","-1 EV","-0.75","-0.75 EV","-0.5","-0.5 EV","-0.25","-0.25 EV","0.0","Default","+0.25","+0.25 EV","+0.5","+0.5 EV","+0.75","+0.75 EV","+1.0","+1 EV","+1.5","+1.5 EV","+2.0","+2 EV"),
        new ViOptionSpec("LARP_TEXTURE_DETAIL","Texture detail","Lighting","full","full","Native streamed texture detail.","full","Full","1 level down","One level down","2 levels down","Two levels down"),
        new ViOptionSpec("LARP_REFLEX","NVIDIA Reflex","Performance","boost","on","Native NVIDIA latency mode.","off","Off","on","On","boost","Boost"),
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
        new ViOptionSpec("VI_NATIVE_global_illumination_quality","Global illumination quality","Restart rendering","low","default","Quality of the global illumination. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_local_shadow_quality","Local shadow quality","Restart rendering","low","default","Quality of the shadows of local lights. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_mirror_quality","Mirror quality","Restart rendering","low","default","Quality of mirror reflections. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_reflection_quality","Reflection quality","Restart rendering","low","default","Quality of reflections. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_subsurface_scatter_quality","Subsurface scattering","Restart rendering","low","default","Quality of subsurface scattering (skin and the like). Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","low","low","medium","medium","high","high","ultra","ultra"),
        new ViOptionSpec("VI_NATIVE_decoration_resolution_shift","Decoration texture shift","Restart rendering","default","default","Resolution of decoration textures, as a power-of-two shift down. Applied on next launch; no in-game frame reset. Experimental native setting.","default","Game default","0","0","1","1","2","2","3","3"),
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
        Toggle("LARP_CULL_FIRST","Protect culling pipelines","Performance",true,true,"Do not skip required visibility or depth pyramid work."),
        new ViOptionSpec("LARP_PIPELINE_WAIT_MS","Late graphics wait budget","Performance","8","0","Original engine wait policy; 0 uses native default.","0","Native default","2","2 ms","4","4 ms","8","8 ms","16","16 ms"),
        new ViOptionSpec("LARP_PRELOAD_THREADS","Startup compile workers","Performance","max","max","Native prewarm workers.","medium","Medium","high","High","max","Maximum"),
        new ViOptionSpec("VI_PERF_SIZE","Startup performance panel","Performance","1","1","Change it live using F1, F9 or F10.","0","Off","1","Compact FPS","2","Detailed"),
        Toggle("LARP_KEEP_DRAWN_PIPELINES","Keep drawn pipelines","Performance",true,true,"Original hot drawn PSO residency."),
        new ViOptionSpec("LARP_SUBRENDER_WORKERS","Recording threads","Performance","default","default","Original engine option.","default","Default","5","5","6","6","7","7","8","8"),
        new ViOptionSpec("VI_STREAM_BUDGET_MB","Streamed texture/geometry budget","Memory","5000","2500","Native streaming budget, MB.","default","Game default","2000","2000 MB","2500","2500 MB","3000","3000 MB","4000","4000 MB","5000","5000 MB","6000","6000 MB"),
        new ViOptionSpec("VI_CARD_BUDGET_MB","VRAM budget","Memory","default","default","Native host budget, MB.","default","System budget","6144","6 GiB","8192","8 GiB","9216","9 GiB","10240","10 GiB","12288","12 GiB"),
        Toggle("LARP_HDR","HDR10","Compatibility",false,false,"Enable only on compatible displays."),
        Toggle("LARP_DS_TRIGGERS","Adaptive triggers (DualSense)","Controller",true,false,"Native HID adaptive trigger effects."),
        new ViOptionSpec("LARP_DS_LIGHTBAR","Controller lightbar","Controller","default","default","Native DualSense/DualShock lightbar.","default","Game color","off","Off","red","Red","amber","Amber","magenta","Magenta","white","White"),
        new ViOptionSpec("LARP_PROMPTS","Button prompts","Controller","playstation","playstation","PlayStation symbols by default, independent of input device.","playstation","PlayStation","xbox","Xbox","keyboard","Keyboard"),
        Toggle("LARP_MOUSE_INVERT_Y","Invert mouse Y","Compatibility",false,false,"Native mouse inversion."),
        Toggle("LARP_WHEEL_SCROLL_INVERT","Invert mouse wheel","Compatibility",false,false,"Native wheel inversion.")
    };
}

internal sealed class ViSettings
{
    public string GamePath { get; set; }
    public string Profile { get; set; }
    public string Resolution { get; set; }
    public string Dlss { get; set; }
    public string FramegenType { get; set; }
    public string CacheDirectory { get; set; }
    public int Framegen { get; set; }
    public bool FramegenReady { get; set; }
    public bool MouseKeyboard { get; set; }
    public Dictionary<string, int[]> MouseBindings { get; set; }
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
    private static string DetectGpu(){
        try{
            var names=new List<string>();
            using(var q=new ManagementObjectSearcher("SELECT Name FROM Win32_VideoController")){
                q.Options.Timeout=TimeSpan.FromSeconds(2);
                using(var all=q.Get())foreach(ManagementObject item in all)using(item){string n=item["Name"] as string;if(!String.IsNullOrWhiteSpace(n))names.Add(n);}
            }
            return names.FirstOrDefault(n=>n.IndexOf("NVIDIA",StringComparison.OrdinalIgnoreCase)>=0)??names.FirstOrDefault()??"";
        }catch{return "";}
    }
    private static readonly Lazy<string> Gpu=new Lazy<string>(DetectGpu);
    internal static string GpuName {get{return Gpu.Value;}}
    internal static bool OlderRtx {get{return Regex.IsMatch(GpuName,@"\bRTX\s+(20|30)\d{2}\b",RegexOptions.IgnoreCase);}}
    internal static bool NativeDlssFg {get{return Regex.IsMatch(GpuName,@"\bRTX\s+(40|50)\d{2}\b",RegexOptions.IgnoreCase);}}
    internal static bool MultiFrameGpu {get{return Regex.IsMatch(GpuName,@"\bRTX\s+50\d{2}\b",RegexOptions.IgnoreCase);}}
    internal static int MaxFg(string backend){return backend=="mvfg"?6:((backend=="auto"||backend=="dlss")&&MultiFrameGpu?6:2);}
    internal static bool SupportsFramegen(string res,string upscaler){return upscaler!="off";}
    internal static string SelectCacheLocation(string folder){
        string f=LocalPath(folder);
        if(String.Equals(Path.GetFileName(f.TrimEnd('\\')),"VI-1.2.3-cache",StringComparison.OrdinalIgnoreCase))return f;
        return Path.Combine(f,"VI-1.2.3-cache");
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
    private static Dictionary<string,string> ReadIni(string path){
        var r=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        if(File.Exists(path))foreach(string line in File.ReadAllLines(path)){
            string t=line.Trim();int i=t.IndexOf('=');
            if(i>0&&!t.StartsWith("#")&&!t.StartsWith(";"))r[t.Substring(0,i).Trim()]=t.Substring(i+1).Split(';','#')[0].Trim();
        }
        return r;
    }
    private static void WriteIni(string path,Dictionary<string,string> values){
        var lines=File.Exists(path)?File.ReadAllLines(path).ToList():new List<string>();
        var next=new List<string>();var done=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(string line in lines){
            string t=line.Trim();int i=t.IndexOf('=');string value;
            if(i>0&&!t.StartsWith("#")&&!t.StartsWith(";")&&values.TryGetValue(t.Substring(0,i).Trim(),out value)){
                string key=t.Substring(0,i).Trim();
                if(done.Add(key))next.Add(key+" = "+value);
            }else next.Add(line);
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
        var old=a??legacy??new Dictionary<string,string>();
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
        if(s.Resolution=="1440"||s.Resolution=="1080to1440")s.Resolution="s-1440";
        if(!new[]{"s-720","1080","s-1440","4k"}.Contains(s.Resolution))s.Resolution="1080";
        if(s.Profile=="series-s"&&s.Resolution=="4k")s.Resolution="s-1440";
        if(!new[]{"off","dlaa","ultra quality","quality","balanced","performance","ultra performance","fsr-native","fsr-ultra quality","fsr-quality","fsr-balanced","fsr-performance","fsr-ultra performance","ditto-native","ditto-ultra quality","ditto-quality","ditto-balanced","ditto-performance","ditto-ultra performance"}.Contains(s.Dlss))s.Dlss="quality";
        if(!new[]{"auto","dlss","fsr","mvfg","ditto"}.Contains(s.FramegenType)||OlderRtx&&s.FramegenType=="dlss")s.FramegenType="auto";
        s.Framegen=s.Framegen<2||s.Dlss=="off"?0:Math.Min(s.Framegen,MaxFg(s.FramegenType));
        s.Fps=Math.Max(1,Math.Min(1000,s.Fps));
        s.MouseSensitivity=Math.Max(25,Math.Min(650,s.MouseSensitivity??100));
        s.MouseAimSensitivity=Math.Max(10,Math.Min(200,s.MouseAimSensitivity??100));
        if(s.AdvancedOptions==null)s.AdvancedOptions=new Dictionary<string,string>();
        if(!s.AdvancedOptions.ContainsKey("VI_PERF_SIZE"))s.AdvancedOptions["VI_PERF_SIZE"]=s.FpsHud?"1":"0";
        s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);
        s.FpsHud=s.AdvancedOptions["VI_PERF_SIZE"]!="0";
        s.AdvancedOptions["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";
        s.CacheDirectory=Cache(s);s.NightFill=false;
        if(s.MouseBindings==null)s.MouseBindings=DefaultMouseBindings();
    }
    public static ViSettings Load(){
        var js=new JavaScriptSerializer();ViSettings s=new ViSettings();
        bool existing=File.Exists(Config);
        if(existing)s=js.Deserialize<ViSettings>(File.ReadAllText(Config))??s;
        else if(File.Exists(Legacy)){
            s=js.Deserialize<ViSettings>(File.ReadAllText(Legacy))??s;
            s.CacheDirectory=null; // Never reuse old VI readiness / compiled PSOs.
            s.BoosterEnabled=false;
        }
        if(String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(Path.Combine(Root,"game-dir.txt")))s.GamePath=File.ReadAllText(Path.Combine(Root,"game-dir.txt")).Trim();
        if(String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(Path.Combine(Root,TitleExe)))s.GamePath=Path.Combine(Root,TitleExe);
        Normalize(s);
        // Native restart keys are owned by settings.ini. Import existing
        // values when upgrading, including values selected before this UI.
        var native=ReadIni(LiveIni);
        var controlValues=ReadIni(Controls);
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
            if(ini.TryGetValue("resolution",out x))s.Resolution=x=="1280x720"?"s-720":x=="2560x1440"?"s-1440":x=="3840x2160"?"4k":"1080";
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
        Normalize(s);if(ProfileOverride!=null)s.Profile=ProfileOverride;return s;
    }
    private static string Resolution(string r){return r=="s-720"?"1280x720":r=="s-1440"?"2560x1440":r=="4k"?"3840x2160":"1920x1080";}
    private static string Backend(ViSettings s){return s.Dlss=="off"?"off":s.Dlss.StartsWith("fsr-")?"fsr":s.Dlss.StartsWith("ditto-")?"dittosr":"dlss";}
    private static string UpscaleMode(ViSettings s){return s.Dlss=="dlaa"?"native":s.Dlss.StartsWith("fsr-")?s.Dlss.Substring(4):s.Dlss.StartsWith("ditto-")?s.Dlss.Substring(6):s.Dlss=="off"?"quality":s.Dlss;}
    private static string FgBackend(ViSettings s){return s.FramegenType=="auto"?(OlderRtx?"fsr":"default"):s.FramegenType;}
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
        WriteIni(Controls,controls);
        WriteIni(PanelFile,new Dictionary<string,string>{{"VI_MOUSE_PERCENT",s.MouseSensitivity.Value.ToString()},{"VI_AIM_PERCENT",s.MouseAimSensitivity.Value.ToString()},{"VI_FRAMEGEN",s.Framegen.ToString()},{"VI_FPS_HUD",s.FpsHud?"1":"0"},{"VI_PERF_SIZE",a["VI_PERF_SIZE"]},{"VI_MENU_SCHEMA","2"},{"VI_FULLSCREEN",a["VI_FULLSCREEN"]},{"VI_BINDINGS",EncodeMouseBindings(s.MouseBindings)}});
        if(!String.IsNullOrWhiteSpace(s.GamePath))WriteAtomic(Path.Combine(Root,"game-dir.txt"),Path.GetDirectoryName(Game(s))+"\r\n");
        WriteIni(Path.Combine(Root,"options.ini"),new Dictionary<string,string>{{"frame_rate",s.Fps.ToString()},{"stream_budget",a["VI_STREAM_BUDGET_MB"]=="default"?"2500":a["VI_STREAM_BUDGET_MB"]}});
    }
    public static void Save(ViSettings s){
        if(AnyEngine())throw new InvalidOperationException("Close the game before changing startup settings; use F1 for live settings.");
        Normalize(s);if(!String.IsNullOrWhiteSpace(s.GamePath))Game(s);
        Sync(s);
        WriteAtomic(Config,new JavaScriptSerializer().Serialize(s));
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
    private static IEnumerable<string> PlayArgs(ViSettings s){
        var a=s.AdvancedOptions;
        yield return "run";yield return Game(s);yield return "--execute";yield return "--console";yield return s.Profile;
        if(a["VI_STREAM_BUDGET_MB"]!="default"){yield return "--stream-budget";yield return a["VI_STREAM_BUDGET_MB"];}
        if(a["VI_CARD_BUDGET_MB"]!="default"){yield return "--card-budget";yield return a["VI_CARD_BUDGET_MB"];}
        if(!KeepIntro){yield return "--";yield return "-skipToIIS";}
    }
    private static string Hash(string p){using(var h=SHA256.Create())using(var f=File.OpenRead(p))return BitConverter.ToString(h.ComputeHash(f)).Replace("-","");}
    internal sealed class Entry {public string path{get;set;}public string sha256{get;set;}public long bytes{get;set;}}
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
        if(!seen.Contains("bin/VI-Engine.exe")||!seen.Contains("bin/VI-Runner.exe")||!seen.Contains("VI-Settings.exe"))throw new IOException("Core files missing from package manifest.");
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
        CheckPackage(progress);Sync(s);Directory.CreateDirectory(Cache(s));
        if(!only&&s.BoosterEnabled)ViGameBooster.Run(s.BoosterBrowsers,s.BoosterMedia,s.BoosterLaunchers,LogsDirectory,progress);
        var args=PlayArgs(s).ToArray();var start=StartInfo(s,args,false);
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
