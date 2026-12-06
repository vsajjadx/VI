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
        Toggle("VICTORY_FULLSCREEN", "Borderless fullscreen", "Display", true, false, "VI borderless window on next launch."),
        new ViOptionSpec("VICTORY_DLSS_PRESET", "DLSS model", "Display", "default", "default", "VI native NGX preset.", "default","Default (M)","k","K","j","J","m","M","l","L"),
        new ViOptionSpec("VICTORY_MOUSE_CAPTURE", "Mouse capture", "Input", "auto", "auto", "Auto captures when appropriate. Off releases the mouse while retaining exact keyboard bindings.", "auto","Auto","1","On","0","Off"),
        Toggle("VICTORY_IME_ENGLISH","English keyboard layout","Input",false,false,"Activate an already installed en-US keyboard layout on the game window thread."),
        new ViOptionSpec("LARP_EXPOSURE","Exposure","Lighting","0.0","0.0","Native VI exposure; not the old VI lighting approximation.","-1.0","-1 EV","-0.5","-0.5 EV","0.0","Default","0.5","+0.5 EV","1.0","+1 EV"),
        new ViOptionSpec("LARP_TEXTURE_DETAIL","Texture detail","Lighting","full","full","Keep full mip detail by default.","full","Full","1 level down","One level down","2 levels down","Two levels down"),
        new ViOptionSpec("LARP_REFLEX","NVIDIA Reflex","Performance","on","on","Native VI Reflex.","off","Off","on","On","boost","Boost"),
        new ViOptionSpec("LARP_MOUSE_CAMERA","Mouse camera","Performance","direct","direct","Direct 1:1 camera for the verified title build; stick mode remains available for compatibility.","direct","Direct 1:1","stick","Right-stick emulation"),
        new ViOptionSpec("LARP_VI_KEEP_USED_PSOS","Retain used PSOs","Performance","4096","4096","Retain only a bounded set of previously requested and ready graphics PSOs during startup. More may use more RAM.","0","Off","1024","1024","2048","2048","4096","4096 (default)","8192","8192 (32 GB RAM recommended)"),
        new ViOptionSpec("LARP_VI_PLAY_COMPILE_WORKERS","Gameplay compile workers","Performance","4","4","Limits concurrent driver compilation during gameplay; full preload workers remain available during startup and phase loading.","2","2","4","4 (default)","6","6","8","8","32","Unrestricted"),
        new ViOptionSpec("LARP_VI_LATE_SKIP","Late PSO skip mode","Performance","maximum","conservative","Maximum: zero waits for late graphics including new PSOs; protects compute, bake, culling and known UAV writes. Full: experimental zero waits for ALL late passes; may cause missing lighting, geometry or persistent visual errors. Startup preparation stays strict.","maximum","Maximum (default)","protected","Protected G-buffer only","full","Full skip (experimental)","conservative","Conservative"),
        new ViOptionSpec("LARP_PIPELINE_WAIT_MS","Late graphics wait budget","Performance","2","2","Worker-only per-frame wait for transient G-buffer graphics; compute, bake and persistent passes stay strict.","0","Conservative","1","1 ms","2","2 ms (default)","4","4 ms","8","8 ms"),
        new ViOptionSpec("LARP_PRELOAD_THREADS","Startup compile workers","Performance","max","max","Maximum uses all available logical CPUs (up to 32) during initial preparation.","medium","Medium","high","High","max","Maximum"),
        Toggle("LARP_VI_FPS_HUD","FPS counter","Performance",false,false,"Same compact FPS / FG counter as F10 and the in-game VI panel."),
        new ViOptionSpec("LARP_VI_RAY_TRACING","Ray Tracing (DXR)","Display","1","1","On preserves the original renderer. Off is experimental: dependent ray-query passes may be omitted and lighting/reflections may break.","1","On (native)","0","Off (experimental)"),
        new ViOptionSpec("LARP_VI_RT_SUN_SHADOWS","RT sun shadows","Ray Tracing","default","default","Title's shadow quality; Low is not necessarily fully disabled.","default","Game default","low","Low","medium","Medium","high","High","ultra","Ultra"),
        new ViOptionSpec("LARP_VI_RT_LOCAL_SHADOWS","RT local shadows","Ray Tracing","default","default","Title's local-light ray-traced shadow quality.","default","Game default","low","Low","medium","Medium","high","High","ultra","Ultra"),
        new ViOptionSpec("LARP_VI_RT_DISTANT_SHADOWS","RT distant lights","Ray Tracing","default","default","Title's distant-light ray-traced shadow switch.","default","Game default","on","On","off","Off"),
        new ViOptionSpec("LARP_VI_RT_DYNAMIC_SHADOWS","RT moving shadows","Ray Tracing","default","default","Title's moving-object ray-traced shadow switch.","default","Game default","on","On","off","Off"),
        new ViOptionSpec("LARP_SUBRENDER_WORKERS","Recording threads","Performance","default","default","Default preserves the current engine behavior. Alternative counts are experimental; 5 uses the title's original recording threads.","default","Engine default","5","5","6","6","7","7","8","8"),
        new ViOptionSpec("LARP_DSP_GAIN","DSP audio gain","Audio","1","1","VI audio gain 1.0 is recommended; choose 2.0 for the previous loudness. This is the convolution gain, not the master volume.","0.5","0.5","1","1.0 (recommended)","1.5","1.5","2","2.0 (previous VI)"),
        Toggle("LARP_DSP_CONVOLVE","DSP reverb / TV and phone","Audio",true,true,"On preserves convolution, TV and phone audio. Off outputs silence for the convolution path; use only for diagnosis."),
        Toggle("LARP_VI_DSP_SIMD","AVX2 audio processing","Audio",true,true,"Runtime-detected AVX2 FFT and accumulation. Off is the scalar comparison path."),
        new ViOptionSpec("VI_STREAM_BUDGET_MB","Streamed texture/geometry budget","Memory","2500","2500","Existing 2500 MB profile is retained. Game default lets the title choose. Lower budgets may reduce texture detail.","2500","2500 MB (VI default)","default","Game default","2000","2000 MB","3000","3000 MB","3500","3500 MB","4000","4000 MB","5000","5000 MB"),
        new ViOptionSpec("VI_CARD_BUDGET_MB","VRAM budget","Memory","default","default","Only limits the host's reported budget where lower. Does not change the graphics adapter or force all textures into RAM.","default","System budget","6144","6 GiB","7168","7 GiB","8192","8 GiB","8704","8.5 GiB","9216","9 GiB","10240","10 GiB","12288","12 GiB"),
        new ViOptionSpec("LARP_ALIAS_SHARE","Alias pool sharing","Memory","auto","auto","Auto retains the engine's budget-based choice. On shares host alias copies; Off uses more VRAM.","auto","Auto","1","On","0","Off"),
        new ViOptionSpec("VI_DXC_VARIANT","Replacement shader compiler","Compatibility","stable","stable","Only the updated stable shaders are compatible with this translator. The old experimental variant is not selectable.","stable","Stable (DXC 1.8)"),
        Toggle("LARP_HDR","HDR10","Compatibility",false,false,"Enable only on compatible HDR display."),
        Toggle("LARP_DS_TRIGGERS","Adaptive triggers (DualSense)","Controller",true,false,"Send actual adaptive effects to supported physical DualSense / Edge devices. USB or Bluetooth with SDL HID support. Turn off when an external controller tool owns the device."),
        new ViOptionSpec("LARP_VI_TRIGGER_MODE","Trigger effect mode","Controller","game","game","Game effects uses the existing title hook plus GameInput fallback. Vibration and Resistance use GameInput trigger levels only.","game","Game effects","vibration","Vibration","wall","Resistance"),
        new ViOptionSpec("LARP_VI_TRIGGER_LEFT","L2 effect strength","Controller","100","100","Scale adaptive-trigger force, not the analog input value.","25","25%","50","50%","75","75%","100","100%"),
        new ViOptionSpec("LARP_VI_TRIGGER_RIGHT","R2 effect strength","Controller","100","100","Scale adaptive-trigger force, not the analog input value.","25","25%","50","50%","75","75%","100","100%"),
        new ViOptionSpec("LARP_VI_INPUT_SOURCE","Active input source","Controller","auto","auto","Auto keeps a single active controller and switches only on deliberate input. Controller only and Keyboard only isolate devices.","auto","Auto (exclusive)","controller","Controller only","keyboard","Keyboard and mouse only"),
        new ViOptionSpec("LARP_VI_STEER_FILTER_MS","Lateral spike filter","Controller","16","16","Reject short lateral pulses while already moving straight. Sustained intentional steering passes after the selected confirmation time.","0","Off","8","8 ms","16","16 ms (default)","24","24 ms","32","32 ms"),
        Toggle("LARP_VI_EXCLUSIVE_KEYS","Prevent duplicated keyboard actions","Controller",true,true,"Keys mapped to the emulated pad are not also sent as native keyboard actions. Unmapped keys remain available."),
        Toggle("LARP_VI_CAPS_DRIVING","Caps Lock driving mode","Controller",true,true,"In keyboard mode, Caps Lock toggles W/S acceleration and braking; physical controllers and custom lateral bindings stay unchanged."),
        new ViOptionSpec("LARP_PROMPTS","Button prompts","Controller","auto","auto","Choose the startup prompt style. Automatic detects PlayStation controllers at startup; runtime atlas switching is not supported.","auto","Auto","xbox","Xbox","playstation","PlayStation","keyboard","Keyboard"),
        new ViOptionSpec("LARP_VI_STICK_DEADZONE","Stick deadzone","Controller","0.08","0.08","Suppress small unwanted lateral movement. Full input outside the deadzone is retained. Applies to physical sticks, not mouse aim.","0","Off","0.05","5%","0.08","8% (default)","0.12","12%","0.15","15%"),
        Toggle("LARP_MOUSE_INVERT_Y","Invert mouse Y","Compatibility",false,false,"VI native raw-input mouse inversion."),
        Toggle("LARP_WHEEL_SCROLL_INVERT","Invert mouse wheel","Compatibility",false,false,"VI native wheel inversion.")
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
        Profile = "series-s";
        Resolution = "1080";
        Dlss = "quality";
        FramegenType = "auto";
        Framegen = 0;
        MouseKeyboard = true;
        NightFill = true;
        Fps = 1000;
        CloseOnLaunch = true;
        FocusPlayOnStart = true;
        RevalidateGameDirectory = true;
        BoosterEnabled = true;
        BoosterBrowsers = true;
        BoosterMedia = true;
        BoosterLaunchers = false;
    }
}

internal sealed class ViInstall {
    public string Engine { get; set; }
    public string EngineSHA256 { get; set; }
    public string Cache { get; set; }
    public string Data { get; set; }
    public string Logs { get; set; }
    public string ShaderDirectory { get; set; }
    public string DlssDirectory { get; set; }
    public string FsrDirectory { get; set; }
    public string SdlDirectory { get; set; }
    public string Gpu { get; set; }
}
internal sealed class ViDependency {
    public string Path {get;set;}
    public string Group {get;set;}
    public string SHA256 {get;set;}
    public long Bytes {get;set;}
}
internal static class ViRuntime {
    private const string TitleExe="game_scarlett_master.exe";
    private static readonly string Root=AppDomain.CurrentDomain.BaseDirectory;
    private static readonly string Roaming=Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
    private static readonly string OldConfig=Path.Combine(Roaming,"VI","runtime-launcher.json");
    private static readonly string PortableConfig=Path.Combine(Root,"vi-launcher.json");
    private static readonly string ConfigPath=LocalPath(Environment.GetEnvironmentVariable("VI_LAUNCHER_CONFIG") ?? (File.Exists(PortableConfig)?PortableConfig:Path.Combine(Roaming,"VI","vi-launcher.json")));
    // Offline policy is unconditional: network drives and redirected paths
    // are not prerequisites, fallbacks or download sources.
    internal static string LocalPath(string value){
        if(String.IsNullOrWhiteSpace(value))throw new IOException("Missing local path.");
        string full=Path.GetFullPath(value);
        if(full.StartsWith(@"\\",StringComparison.Ordinal)||full.StartsWith("//",StringComparison.Ordinal))
            throw new IOException("VI offline requires local storage, not a network path.");
        var drive=new DriveInfo(Path.GetPathRoot(full));
        if(drive.DriveType!=DriveType.Fixed&&drive.DriveType!=DriveType.Removable&&drive.DriveType!=DriveType.Ram)
            throw new IOException("VI offline requires a local disk: "+full);
        for(string path=full;!String.IsNullOrEmpty(path);path=Path.GetDirectoryName(path)){
            if((File.Exists(path)||Directory.Exists(path))&&(File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)
                throw new IOException("VI offline does not use redirected storage: "+path);
            if(String.Equals(path,Path.GetPathRoot(path),StringComparison.OrdinalIgnoreCase))break;
        }
        return full;
    }
    private static readonly char[] InvalidConsoleArg={'\r','\n','\0'};
    internal static readonly Regex PreparationProgress=new Regex(@"^\s*(\d+)\s+of\s+(\d+)",RegexOptions.CultureInvariant);
    private static string ManifestPath(string value){
        if(String.IsNullOrWhiteSpace(value))throw new InvalidOperationException("Missing runtime path.");
        value=Environment.ExpandEnvironmentVariables(value);
        return LocalPath(Path.IsPathRooted(value)?value:Path.Combine(Root,value));
    }
    private static string DetectGpu(){
        try{
            var names=new List<string>();
            using(var q=new ManagementObjectSearcher("root\\CIMV2","SELECT Name FROM Win32_VideoController")){
                q.Options.Timeout=TimeSpan.FromSeconds(2);
                using(var all=q.Get())foreach(ManagementObject item in all)using(item){string n=item["Name"] as string;if(!String.IsNullOrWhiteSpace(n))names.Add(n);}
            }
            var nvidia=names.Where(n=>n.IndexOf("NVIDIA",StringComparison.OrdinalIgnoreCase)>=0).ToArray();
            return nvidia.Length==1?nvidia[0]:(names.Count==1?names[0]:"");
        }catch(Exception){return "";}
    }
    private static readonly Lazy<ViInstall> Installed=new Lazy<ViInstall>(()=>{
        string path=Path.Combine(Root,"VI-Runtime","vi-runtime.json");
        if(!File.Exists(path))throw new FileNotFoundException("VI runtime manifest missing",path);
        var r=new JavaScriptSerializer().Deserialize<ViInstall>(File.ReadAllText(path));
        if(r==null||String.IsNullOrWhiteSpace(r.Engine)||String.IsNullOrWhiteSpace(r.Cache)||String.IsNullOrWhiteSpace(r.Data))throw new InvalidOperationException("Invalid VI runtime manifest.");
        r.Engine=ManifestPath(r.Engine);r.Cache=ManifestPath(r.Cache);r.Data=ManifestPath(r.Data);r.Logs=ManifestPath(r.Logs);r.ShaderDirectory=ManifestPath(r.ShaderDirectory);r.DlssDirectory=ManifestPath(r.DlssDirectory);r.FsrDirectory=ManifestPath(r.FsrDirectory);r.SdlDirectory=ManifestPath(r.SdlDirectory);
        if(String.IsNullOrWhiteSpace(r.Gpu))r.Gpu=DetectGpu();
        return r;
    });
    private static ViInstall Runtime {get{return Installed.Value;}}
    public static string EnginePath {get{return Runtime.Engine;}}
    public static string LogsDirectory {get{return Runtime.Logs;}}
    internal static string GpuName {get{return Runtime.Gpu??"";}}
    internal static bool OlderRtx {get{return Regex.IsMatch(GpuName,@"\bRTX\s+(20|30)\d{2}\b",RegexOptions.IgnoreCase);}}
    internal static bool NativeDlssFg {get{return Regex.IsMatch(GpuName,@"\bRTX\s+(40|50)\d{2}\b",RegexOptions.IgnoreCase);}}
    internal static bool MultiFrameGpu {get{return Regex.IsMatch(GpuName,@"\bRTX\s+50\d{2}\b",RegexOptions.IgnoreCase);}}
    private static string LiveIni {get{return Path.Combine(Runtime.Data,"7952987A","settings.ini");}}
    private static Dictionary<string,string> ReadIni(){var r=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);if(!File.Exists(LiveIni))return r;foreach(string line in File.ReadAllLines(LiveIni)){string text=line.Trim();int n=text.IndexOf('=');if(n>0&&!text.StartsWith(";")&&!text.StartsWith("#"))r[text.Substring(0,n).Trim()]=text.Substring(n+1).Split(';')[0].Trim();}return r;}
    private static void MergeLive(ViSettings s){
        if(!File.Exists(ConfigPath)||!File.Exists(LiveIni)||File.GetLastWriteTimeUtc(LiveIni)<=File.GetLastWriteTimeUtc(ConfigPath))return;
        var a=ReadIni();string x;int n;double f;
        if(a.TryGetValue("frame_rate",out x)&&Int32.TryParse(x,out n)&&n>=1&&n<=1000)s.Fps=n;
        if(a.TryGetValue("resolution",out x)){if(x=="1280x720")s.Resolution="s-720";else if(x=="1920x1080")s.Resolution="1080";else if(x=="2560x1440")s.Resolution="s-1440";else if(x=="3840x2160")s.Resolution="4k";}
        if(a.TryGetValue("upscaler",out x)&&x=="off")s.Dlss="off";
        else if(a.TryGetValue("upscaler_mode",out x)&&Double.TryParse(x,NumberStyles.Float,CultureInfo.InvariantCulture,out f))s.Dlss=f>=.9?"dlaa":f>=.63?"quality":f>=.54?"balanced":"performance";
        if(a.TryGetValue("frame_generation",out x)){if(x=="off")s.Framegen=0;else if(x.EndsWith("x")&&Int32.TryParse(x.TrimEnd('x'),out n))s.Framegen=n;}
        if(a.TryGetValue("frame_generator",out x)&&(x=="fsr"||x=="dlss"))s.FramegenType=x;
        s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);
        foreach(var pair in new[]{new[]{"texture_detail","LARP_TEXTURE_DETAIL"},new[]{"exposure","LARP_EXPOSURE"},new[]{"reflex","LARP_REFLEX"}})if(a.TryGetValue(pair[0],out x)&&x!="default")s.AdvancedOptions[pair[1]]=x;
    }
    private static void SyncIni(ViSettings s,ProcessStartInfo info){
        var env=info.EnvironmentVariables;var vals=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase){{"resolution",env["LARP_RESOLUTION"]},{"frame_rate",env["LARP_FRAME_RATE"]},{"upscaler",env["LARP_UPSCALER"]},{"upscaler_mode",env["LARP_UPSCALER_SCALE"]},{"frame_generation",env["LARP_FRAME_GENERATION"]},{"frame_generator",env["LARP_FRAME_GENERATOR"]??"default"},{"texture_detail",env["LARP_TEXTURE_DETAIL"]},{"exposure",env["LARP_EXPOSURE"]},{"reflex",env["LARP_REFLEX"]}};
        var lines=File.Exists(LiveIni)?File.ReadAllLines(LiveIni).ToList():new List<string>();var done=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        for(int i=0;i<lines.Count;i++){string line=lines[i].Trim();int n=line.IndexOf('=');string value;if(n>0&&!line.StartsWith(";")&&!line.StartsWith("#")&&vals.TryGetValue(line.Substring(0,n).Trim(),out value)){string key=line.Substring(0,n).Trim();lines[i]=key+" = "+value;done.Add(key);}}
        foreach(var pair in vals)if(!done.Contains(pair.Key))lines.Add(pair.Key+" = "+pair.Value);
        WriteAtomic(LiveIni,String.Join("\r\n",lines)+"\r\n");
    }
    private static string ViLiveFile {get{return Path.Combine(Runtime.Data,"vi-live-settings.txt");}}
    private static void MergeViPanel(ViSettings s){
        if(!File.Exists(ViLiveFile)||(File.Exists(ConfigPath)&&File.GetLastWriteTimeUtc(ViLiveFile)<=File.GetLastWriteTimeUtc(ConfigPath)))return;
        foreach(string l in File.ReadAllLines(ViLiveFile)){int at=l.IndexOf('=');int n;if(at<1||!Int32.TryParse(l.Substring(at+1).Trim(),out n))continue;switch(l.Substring(0,at).Trim()){
            case "VICTORY_VI_MOUSE_PERCENT":s.MouseSensitivity=Math.Max(25,Math.Min(650,n));break;
            case "VICTORY_VI_AIM_PERCENT":s.MouseAimSensitivity=Math.Max(10,Math.Min(200,n));break;
            case "VICTORY_MENU_FRAMEGEN":s.Framegen=n>=2?Math.Min(n,4):0;break;
            case "VICTORY_VI_FPS_HUD":s.FpsHud=n==1;break;
        }}
    }
    private static void SyncViPanel(ViSettings s){WriteAtomic(ViLiveFile,"VICTORY_VI_MOUSE_PERCENT="+(s.MouseSensitivity??100)+"\r\nVICTORY_VI_AIM_PERCENT="+(s.MouseAimSensitivity??100)+"\r\nVICTORY_MENU_FRAMEGEN="+s.Framegen+"\r\nVICTORY_VI_FPS_HUD="+(s.FpsHud?"1":"0")+"\r\n");}
    public static ViSettings Load(){
        var serializer=new JavaScriptSerializer();var s=new ViSettings();
        if(File.Exists(ConfigPath))s=serializer.Deserialize<ViSettings>(File.ReadAllText(ConfigPath))??s;
        else{
            if(String.Equals(ConfigPath,Path.Combine(Roaming,"VI","vi-launcher.json"),StringComparison.OrdinalIgnoreCase)&&File.Exists(OldConfig))s=serializer.Deserialize<ViSettings>(File.ReadAllText(LocalPath(OldConfig)))??s;
            s.Profile="series-s";s.Resolution="1080";s.Dlss="quality";s.Fps=1000;s.Framegen=0;s.FramegenReady=true;s.FramegenType="auto";
        }
        MergeLive(s);MergeViPanel(s);
        if(s.PrestartVersion<1){s.Fps=1000;s.FramegenReady=true;s.PrestartVersion=1;}
        if(String.IsNullOrWhiteSpace(s.GamePath)){string p=Path.Combine(Root,TitleExe);if(File.Exists(p))s.GamePath=p;}
        NormalizeProfile(s);
        if(s.Framegen<2)s.Framegen=0;else s.Framegen=Math.Min(s.Framegen,NativeDlssFg&&s.FramegenType!="fsr"&&MultiFrameGpu?4:2);
        if(!NativeDlssFg&&s.FramegenType=="dlss")s.FramegenType="auto";
        s.CacheDirectory=CacheBase(s);s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);s.AdvancedOptions["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";s.NightFill=false;
        return s;
    }
    internal static Dictionary<string,string> NormalizeAdvanced(Dictionary<string,string> choices,Dictionary<string,string> legacy=null){
        var result=new Dictionary<string,string>(StringComparer.Ordinal);foreach(var spec in ViOptionSpec.All){string value;if(choices!=null&&choices.TryGetValue(spec.Key,out value))result[spec.Key]=spec.Normalize(value,false);else if(legacy!=null&&legacy.TryGetValue(spec.Key,out value))result[spec.Key]=spec.Normalize(value,true);else result[spec.Key]=spec.Default;}return result;
    }
    internal static Dictionary<string,string> EffectiveAdvanced(ViSettings s){return NormalizeAdvanced(s.AdvancedOptions);}
    internal static Dictionary<string,string> ViCompatibilityProfile(){
        return new Dictionary<string,string>(StringComparer.Ordinal){
            {"VI_STREAM_BUDGET_MB","default"},{"VI_CARD_BUDGET_MB","default"},{"LARP_ALIAS_SHARE","auto"},
            {"LARP_DSP_GAIN","1"},{"LARP_DSP_CONVOLVE","1"},{"LARP_VI_DSP_SIMD","1"},
            {"LARP_SUBRENDER_WORKERS","default"},{"LARP_PIPELINE_WAIT_MS","2"},
            {"VI_DXC_VARIANT","stable"}
        };
    }
    private static bool AnyEngine(){foreach(string name in new[]{"larp","VI-Runner","VI-Engine","VIsionEngine","vi-runtime"}){var ps=Process.GetProcessesByName(name);bool running=ps.Length>0;foreach(var p in ps)p.Dispose();if(running)return true;}return false;}
    private static void WithEngine(Action work){using(var mutex=new Mutex(false,@"Local\VI.Runtime.Launch")){bool taken;try{taken=mutex.WaitOne(0);}catch(AbandonedMutexException){taken=true;}if(!taken)throw new InvalidOperationException("VI is already launching.");try{if(AnyEngine())throw new InvalidOperationException("Close the current game before using this action.");work();}finally{mutex.ReleaseMutex();}}}
    public static void Save(ViSettings s){if(AnyEngine())throw new InvalidOperationException("Close the game before saving startup settings. F1 opens live VI settings.");NormalizeProfile(s);s.PrestartVersion=1;s.CacheDirectory=CacheBase(s);s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);s.NightFill=false;WriteAtomic(ConfigPath,new JavaScriptSerializer().Serialize(s));}
    private static string CacheBase(ViSettings s){
        string raw=String.IsNullOrWhiteSpace(s.CacheDirectory)?Runtime.Cache:s.CacheDirectory;
        string path=LocalPath(raw).TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar);
        if(String.IsNullOrEmpty(Path.GetDirectoryName(path))||!Path.IsPathRooted(path))throw new IOException("Choose a cache folder, not a drive root.");
        foreach(string protectedPath in new[]{Runtime.Data,Runtime.Logs,Path.GetDirectoryName(EnginePath)}){
            string other=Path.GetFullPath(protectedPath).TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar);
            if(String.Equals(path,other,StringComparison.OrdinalIgnoreCase)||path.StartsWith(other+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase)||other.StartsWith(path+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase))
                throw new IOException("Choose a dedicated cache directory outside VI data, logs and engine files.");
        }
        if(!String.IsNullOrWhiteSpace(s.GamePath)&&File.Exists(s.GamePath)){
            string game=Path.GetFullPath(s.GamePath);
            if(game.StartsWith(path+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase))
                throw new IOException("Do not select a directory containing the game executable.");
        }
        return path;
    }
    internal static string SelectCacheLocation(ViSettings s,string folder){
        if(!Directory.Exists(folder))throw new DirectoryNotFoundException(folder);
        string chosen=HasRecordedCache(folder)?folder:Path.Combine(folder,"VI-PipelineCache");
        var copy=new ViSettings{CacheDirectory=chosen,GamePath=s.GamePath};
        chosen=CacheBase(copy);
        if(Directory.Exists(chosen)&&!HasRecordedCache(chosen))throw new IOException("Selected cache exists but is incomplete. Choose another folder or restore it.");
        return chosen;
    }
    public static string EffectiveCache(ViSettings s){
        string current=CacheBase(s);
        string suffix=(s.Profile=="series-x"?"-series-x":"")+(EffectiveAdvanced(s)["VI_DXC_VARIANT"]=="dxc19"?"-dxc19":"");
        if(suffix.Length==0)return current;
        string trimmed=current.TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar);
        return Path.Combine(Path.GetDirectoryName(trimmed),Path.GetFileName(trimmed)+suffix);
    }
    private static bool HasRecordedCache(string root){
        string p=Path.Combine(root,"pipelines");
        return ViCatalog.HasBooks(p);
    }
    private static long CacheBytes(string root){
        if((File.GetAttributes(root)&FileAttributes.ReparsePoint)!=0)throw new IOException("Cannot copy a redirected cache directory.");
        long sum=0;
        foreach(string file in Directory.EnumerateFiles(root)){
            if((File.GetAttributes(file)&FileAttributes.ReparsePoint)!=0)throw new IOException("Cannot copy a redirected cache file.");
            sum=checked(sum+new FileInfo(file).Length);
        }
        foreach(string dir in Directory.EnumerateDirectories(root))sum=checked(sum+CacheBytes(dir));
        return sum;
    }
    private static void CopyCacheTree(string source,string destination,Action<string> progress){
        if((File.GetAttributes(source)&FileAttributes.ReparsePoint)!=0)throw new IOException("Cannot copy a redirected cache directory.");
        Directory.CreateDirectory(destination);
        foreach(string file in Directory.EnumerateFiles(source)){
            if((File.GetAttributes(file)&FileAttributes.ReparsePoint)!=0)throw new IOException("Cannot copy a redirected cache file.");
            string to=Path.Combine(destination,Path.GetFileName(file));
            File.Copy(file,to,false);
            if(new FileInfo(file).Length!=new FileInfo(to).Length)throw new IOException("Cache copy size mismatch: "+file);
        }
        foreach(string dir in Directory.EnumerateDirectories(source))
            CopyCacheTree(dir,Path.Combine(destination,Path.GetFileName(dir)),progress);
    }
    private static string CatalogPath(ViSettings s){return ViCatalog.Master(Runtime.Data,Game(s));}
    // Every distributed VI build carries the complete portable title catalog.
    // Missing files are a local package error, never a request to rediscover
    // a smaller starting set or to download a dependency.
    private static void RequireOfflineSeed(){
        string seed=LocalPath(Path.Combine(Root,"VI-Runtime","VI-CatalogSeed"));
        foreach(string name in new[]{"created-pipelines.bin","full-title-index.tsv","game-sha256.txt","quad-pipelines.txt","required-live-hashes.txt","static-discovered-index.tsv","static-required-hashes.txt","title-files.txt","README.txt"}){
            string file=LocalPath(Path.Combine(seed,name));
            if(!HasFile(file))throw new IOException("Incomplete offline catalog: "+name+". Restore the full local VI package.");
        }
        // Scanner is optional: actual title initialization can record local PSOs.
    }
    private static void SyncCatalog(ViSettings s,Action<string> progress){
        try{RequireOfflineSeed();}catch(IOException ex){if(progress!=null)progress(ex.Message+" Local catalog discovery remains available.");}
        string game=Game(s),originalBase=CacheBase(s);
        if(!ViCatalog.MatchesSeedTitle(Root,game)||ViCatalog.ForeignScopedCache(originalBase,ViCatalog.TitleId(game))){
            // Never migrate an unscoped legacy driver cache into a different title.
            // Reuse verified portable recipes, not another installation's PSO blobs.
            originalBase=ViCatalog.IsolateCache(originalBase,ViCatalog.TitleId(game));
            s.CacheDirectory=originalBase;
        }
        string originalEffective=EffectiveCache(s);
        long bytes=Directory.Exists(originalEffective)?CacheBytes(originalEffective):0;
        string selected;
        try{selected=ViAutoCache.Select(game,Root,originalBase,bytes,progress);}
        catch(Exception ex){
            if(!(ex is ManagementException)&&!(ex is IOException)&&!(ex is UnauthorizedAccessException)&&!(ex is System.ComponentModel.Win32Exception))throw;
            selected=LocalPath(originalBase);
            Directory.CreateDirectory(selected);
            if(progress!=null)progress("Automatic disk ranking unavailable; keeping local cache: "+selected+" ("+ex.Message+")");
        }
        s.CacheDirectory=selected;
        string selectedEffective=EffectiveCache(s);
        ViCatalog.Ensure(Root,Runtime.Data,game,new[]{originalBase,originalEffective,selected,selectedEffective,Path.GetFullPath(Runtime.Cache)},progress);
        ViAutoCache.CopyVerified(originalEffective,selectedEffective,progress);
        Directory.CreateDirectory(selectedEffective);
        WriteAtomic(ConfigPath,new JavaScriptSerializer().Serialize(s));
    }
    internal static bool SupportsFramegen(string resolution,string upscaler){return upscaler!="off";}
    internal static void NormalizeProfile(ViSettings s){
        s.Profile=String.Equals(s.Profile,"series-x",StringComparison.OrdinalIgnoreCase)?"series-x":"series-s";
        // Keep the existing Series S resolution IDs. Migrate old unused X IDs.
        if(s.Resolution=="1440"||s.Resolution=="1080to1440")s.Resolution="s-1440";
        if(!new[]{"s-720","1080","s-1440","4k"}.Contains(s.Resolution))s.Resolution="1080";
        if(s.Profile=="series-s"&&s.Resolution=="4k")s.Resolution="s-1440";
    }
    private static string ResolutionOf(string r){switch(r){case "s-720":return "1280x720";case "s-1440":return "2560x1440";case "4k":return "3840x2160";default:return "1920x1080";}}
    private static string ScaleOf(string r){switch(r){case "dlaa":return "1.0";case "balanced":return "0.58";case "performance":return "0.5";default:return "0.6666666667";}}
    private static IEnumerable<string> PlayArgs(ViSettings s){yield return "run";yield return Game(s);yield return "--execute";yield return "--console";yield return s.Profile=="series-x"?"series-x":"series-s";
        var a=EffectiveAdvanced(s);
        if(a["VI_STREAM_BUDGET_MB"]!="default"){yield return "--stream-budget";yield return a["VI_STREAM_BUDGET_MB"];}
        if(a["VI_CARD_BUDGET_MB"]!="default"){yield return "--card-budget";yield return a["VI_CARD_BUDGET_MB"];}}
    private sealed class ShaderVariantEntry{
        public string Name {get;set;}
        public string SHA256 {get;set;}
        public long Bytes {get;set;}
    }
    private static string EffectiveShaderDirectory(ViSettings s){
        if(EffectiveAdvanced(s)["VI_DXC_VARIANT"]!="dxc19")return Runtime.ShaderDirectory;
        string dir=Path.Combine(Path.GetDirectoryName(Runtime.ShaderDirectory.TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar)),"shader-replace-dxc19");
        string manifest=Path.Combine(dir,"vi-dxc19-manifest.json");
        if(!File.Exists(manifest))throw new InvalidOperationException("The verified offline DXC 1.9 shader package is not installed. Use Stable.");
        var entries=new JavaScriptSerializer().Deserialize<ShaderVariantEntry[]>(File.ReadAllText(manifest));
        if(entries==null||entries.Count(x=>x.Name!=null&&x.Name.EndsWith(".dxil",StringComparison.OrdinalIgnoreCase))!=88)
            throw new InvalidOperationException("DXC 1.9 shader manifest is incomplete.");
        var names=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(var f in entries){
            if(f.Name==null||f.Name!=Path.GetFileName(f.Name)||!Regex.IsMatch(f.Name,@"^[a-f0-9]{16}\.(compute|pixel|vertex|mesh)\.(dxil|views|interface)$")||!names.Add(f.Name))
                throw new InvalidOperationException("DXC 1.9 manifest contains an invalid entry.");
            string file=Path.Combine(dir,f.Name);
            if(!File.Exists(file)||new FileInfo(file).Length!=f.Bytes)throw new IOException("DXC 1.9 file missing or incomplete: "+f.Name);
            using(var sha=SHA256.Create())using(var stream=File.OpenRead(file))
                if(!String.Equals(BitConverter.ToString(sha.ComputeHash(stream)).Replace("-",""),f.SHA256,StringComparison.OrdinalIgnoreCase))
                    throw new IOException("DXC 1.9 shader hash mismatch: "+f.Name);
        }
        // Disallow unlisted shader files; the engine reads this directory.
        if(Directory.GetFiles(dir).Any(f=>Path.GetFileName(f)!="vi-dxc19-manifest.json"&&!names.Contains(Path.GetFileName(f))))
            throw new IOException("Unlisted DXC 1.9 shader files found.");
        return dir;
    }
    // Exact local compatibility scope. A driver, rendering configuration or
    // engine/runtime change invalidates only the readiness index, never the
    // catalog or driver blob files themselves.
    private static string ScopeHash(IEnumerable<string> lines){
        using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(String.Join("\n",lines)))).Replace("-","");
    }
    private static string CacheScope(ViSettings s,System.Collections.Specialized.StringDictionary env){
        var gpu=new List<string>();
        using(var query=new ManagementObjectSearcher("root\\CIMV2","SELECT PNPDeviceID,DriverVersion FROM Win32_VideoController")){
            query.Options.Timeout=TimeSpan.FromSeconds(5);
            using(var rows=query.Get())foreach(ManagementObject row in rows)using(row){
                string id=Convert.ToString(row["PNPDeviceID"]),driver=Convert.ToString(row["DriverVersion"]);
                if(String.IsNullOrWhiteSpace(id)||String.IsNullOrWhiteSpace(driver))return "";
                gpu.Add(id+"|"+driver);
            }
        }
        if(gpu.Count==0)return "";
        var ignored=new HashSet<string>(new[]{
            "LARP_CACHE_DIR","LARP_DATA_DIR","LARP_GAME_DIR","LARP_VI_CATALOG_DIR","LARP_SHADER_REPLACE","LARP_DLSS_PATH","LARP_FSR_PATH","LARP_SDL_PATH",
            "LARP_VI_LIVE_FILE","LARP_CONTROLS_INI","LARP_VI_PRESTART","LARP_VI_LAUNCHER_PROGRESS","LARP_VI_START_ACK","LARP_LOG",
            "LARP_MOUSE_SENS","LARP_MOUSE_INVERT_Y","LARP_WHEEL_SCROLL_INVERT","LARP_MOUSE_CAMERA","LARP_VI_AIM_SCALE","LARP_VI_BINDINGS","LARP_CONTROLS",
            "LARP_VI_DISABLE_KEYBOARD","LARP_VI_IME_ENGLISH","LARP_VI_FPS_HUD","LARP_PRELOAD_THREADS","LARP_VI_KEEP_USED_PSOS","LARP_VI_PLAY_COMPILE_WORKERS",
            "LARP_PIPELINE_WAIT_MS","LARP_VI_LATE_SKIP","LARP_FRAME_RATE","LARP_DISPLAY_MODE","LARP_FRAME_GENERATION","LARP_FRAME_GENERATOR","LARP_VI_F2_FG","LARP_VI_NATIVE_SCOPE","LARP_VI_PRIOR_SCOPE"
        },StringComparer.OrdinalIgnoreCase);
        var scope=new List<string>{"VI_READY_SCOPE_V1",Runtime.EngineSHA256,ViCatalog.HashFile(Path.Combine(OfflineBundle,"manifest.json")),ViCatalog.TitleId(Game(s)),s.Profile,Environment.OSVersion.Version.ToString()};
        scope.AddRange(gpu.OrderBy(x=>x,StringComparer.Ordinal));
        scope.AddRange(env.Keys.Cast<string>().Where(k=>k.StartsWith("LARP_",StringComparison.OrdinalIgnoreCase)&&!ignored.Contains(k)).OrderBy(k=>k,StringComparer.OrdinalIgnoreCase).Select(k=>k.ToUpperInvariant()+"="+env[k]));
        // Exact per-engine readiness remains separate from cross-release blob reuse.
        // Audited input, region-copy and residency changes preserve the
        // exact translated PSO descriptions and replacement binaries.
        if((String.Equals(scope[1],"12B307699733E1300C56EA30653F1F830D7B10CF13C9158B3A385E0C7934D128",StringComparison.OrdinalIgnoreCase)
            || String.Equals(scope[1],"603658574012234B1B0DE51BD4D12612CD88A48EFD81367C1B668DE4BDC91B9C",StringComparison.OrdinalIgnoreCase))
            && String.Equals(scope[2],"73A5BB99C59E75EF549552CCE513C7E92585C2063417DEB5B50C0A587FE2D5E6",StringComparison.OrdinalIgnoreCase))
            scope[1]="E5A5D033EF9737BE81A983525E58B3DD686A4FB3B046B3B8B2EC1A8EEEB3B7AD";
        // Audited FG-only update: exact engine and manifest pair.
        // No shader translator, title PSO descriptor or blob ABI change.
        if(String.Equals(scope[1],"45915BBDE471F47A8FCF88878F1948646DDC5E3FC19752AE8FFB9FF386DAF2B3",StringComparison.OrdinalIgnoreCase)
            && String.Equals(scope[2],"73A5BB99C59E75EF549552CCE513C7E92585C2063417DEB5B50C0A587FE2D5E6",StringComparison.OrdinalIgnoreCase))
            scope[1]="FCC640B90698F6D391A0D166496DA867F3ED92386946533D56BA86C9D7D1A6A0";
        string exact=ScopeHash(scope);
        var deps=ReadDependencies().Where(f=>!f.Group.StartsWith("shader-replace",StringComparison.Ordinal)).Select(f=>f.Group+"|"+f.Path+"|"+f.Bytes.ToString(CultureInfo.InvariantCulture)+"|"+f.SHA256.ToUpperInvariant()).OrderBy(x=>x,StringComparer.Ordinal);
        string runtimeIdentity=ScopeHash(deps);
        var native=new List<string>(scope);
        native[0]="VI_NATIVE_BLOB_V1";native[1]="EXACT_D3D12_DESCRIPTION_V1";native[2]=runtimeIdentity;
        env["LARP_VI_NATIVE_SCOPE"]=ScopeHash(native);
        // Only migrate the verified predecessor on the same driver/config/runtime.
        if(runtimeIdentity=="AE2329AD97BFB2209AA3C4FB5E6A8F0C548BCCA81280013E3E86DFC11E7DE198"){
            var prior=new List<string>(scope);
            prior[1]="4C644B06FB10AEC3307CADA6E0E887A5F48DB5B28113B73346EEC9A8A73BFF5E";prior[2]="7AA18B684D12426D4211D9420FCABD136D6C68E2110CB21694C0A851DA0FBBCC";
            env["LARP_VI_PRIOR_SCOPE"]=ScopeHash(prior);
        }
        return exact;
    }
    private static ProcessStartInfo StartInfo(ViSettings s,IEnumerable<string> args,bool capture,bool water=false){
        if(!File.Exists(EnginePath))throw new FileNotFoundException("VI engine missing",EnginePath);
        var info=new ProcessStartInfo(EnginePath){Arguments=String.Join(" ",args.Select(Quote)),WorkingDirectory=Path.GetDirectoryName(EnginePath),UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=capture,RedirectStandardError=capture};
        var env=info.EnvironmentVariables;foreach(string k in env.Keys.Cast<string>().Where(k=>k.StartsWith("LARP_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("DARNER_",StringComparison.OrdinalIgnoreCase)).ToArray())env.Remove(k);
        env["LARP_VI_CATALOG_DIR"]=CatalogPath(s);env["LARP_GAME_DIR"]=Path.GetDirectoryName(Game(s));env["LARP_CACHE_DIR"]=EffectiveCache(s);env["LARP_DATA_DIR"]=Runtime.Data;env["LARP_SHADER_REPLACE"]=EffectiveShaderDirectory(s);env["LARP_DLSS_PATH"]=Runtime.DlssDirectory;env["LARP_FSR_PATH"]=Runtime.FsrDirectory;env["LARP_SDL_PATH"]=Runtime.SdlDirectory;
        env["LARP_VI_PRESTART"]="0";env["LARP_VI_LAUNCHER_PROGRESS"]="1";env["LARP_VI_LIVE_FILE"]=ViLiveFile;env["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";env["LARP_NO_MODS"]="1";env["LARP_MFG_UNLOCKER"]="0";env["LARP_TRAINER"]="0";env["LARP_LOG"]="info";env["LARP_RESOLUTION"]=ResolutionOf(s.Resolution);env["LARP_UPSCALER"]=s.Dlss=="off"?"off":"dlss";env["LARP_UPSCALER_SCALE"]=ScaleOf(s.Dlss);env["LARP_FRAME_RATE"]=Math.Max(1,Math.Min(1000,s.Fps)).ToString(CultureInfo.InvariantCulture);
        int fg=SupportsFramegen(s.Resolution,s.Dlss)&&s.Framegen>=2?Math.Min(s.Framegen,MultiFrameGpu&&s.FramegenType!="fsr"?4:2):0;
        env["LARP_FRAME_GENERATION"]=fg==0?"off":fg.ToString(CultureInfo.InvariantCulture)+"x";
        if(s.FramegenType=="fsr"||!NativeDlssFg)env["LARP_FRAME_GENERATOR"]="fsr";else if(s.FramegenType=="dlss")env["LARP_FRAME_GENERATOR"]="dlss";
        env["LARP_VI_F2_FG"]=((s.FramegenReady||fg>0)&&SupportsFramegen(s.Resolution,s.Dlss)?Math.Max(1,fg-1):0).ToString(CultureInfo.InvariantCulture);
        var adv=EffectiveAdvanced(s);env["LARP_DISPLAY_MODE"]=adv["VICTORY_FULLSCREEN"]=="1"?"borderless":"windowed";if(adv["VICTORY_DLSS_PRESET"]!="default")env["LARP_DLSS_PRESET"]=adv["VICTORY_DLSS_PRESET"];
        env["LARP_CONTROLS"]=s.MouseKeyboard?(adv["VICTORY_MOUSE_CAPTURE"]=="1"?"mnk":adv["VICTORY_MOUSE_CAPTURE"]=="0"?"pad":"auto"):"pad";env["LARP_VI_DISABLE_KEYBOARD"]=s.MouseKeyboard?"0":"1";env["LARP_VI_IME_ENGLISH"]=adv["VICTORY_IME_ENGLISH"];
        env["LARP_VI_BINDINGS"]=EncodeMouseBindings(s.MouseBindings??DefaultMouseBindings());env["LARP_MOUSE_SENS"]=(Math.Max(25,Math.Min(s.MouseSensitivity??100,650))/100.0).ToString(CultureInfo.InvariantCulture);env["LARP_VI_AIM_SCALE"]=(Math.Max(10,Math.Min(s.MouseAimSensitivity??100,200))/100.0).ToString(CultureInfo.InvariantCulture);
        // Exact launcher-owned settings; do not inherit an unrelated controls.ini.
        env["LARP_CONTROLS_INI"]=Path.Combine(Runtime.Data,"vi-controls.ini");
        foreach(var kv in adv.Where(kv=>kv.Key.StartsWith("LARP_",StringComparison.Ordinal))){
            if(kv.Value=="default"&&(kv.Key=="LARP_SUBRENDER_WORKERS"||kv.Key.StartsWith("LARP_VI_RT_",StringComparison.Ordinal)))continue;
            env[kv.Key]=kv.Value;
        }
        env["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";
        try{env["LARP_VI_CACHE_SCOPE"]=CacheScope(s,env);}catch(ManagementException){env["LARP_VI_CACHE_SCOPE"]="";}
        return info;
    }
    private static string OfflineBundle {get{return LocalPath(Path.Combine(Root,"VI-Runtime","VI-Offline"));}}
    private static ViDependency[] ReadDependencies(){
        string m=Path.Combine(OfflineBundle,"manifest.json");if(!File.Exists(m))throw new FileNotFoundException("Offline dependency manifest missing. Restore the complete VI runtime package.",m);
        var files=new JavaScriptSerializer().Deserialize<ViDependency[]>(File.ReadAllText(m));
        if(files==null||files.Length==0||files.Select(f=>f.Path).Distinct(StringComparer.OrdinalIgnoreCase).Count()!=files.Length)throw new InvalidOperationException("Invalid offline dependency manifest.");
        foreach(var f in files)if(String.IsNullOrEmpty(f.Path)||Path.IsPathRooted(f.Path)||f.Path.Split('\\','/').Any(x=>x==".."||x==".")||!Regex.IsMatch(f.SHA256??"",@"\A[0-9A-Fa-f]{64}\z")||f.Bytes<=0||!new[]{"SDL3","D3D12","dlss","fsr","shader-replace","shader-replace-dxc19"}.Contains(f.Group))throw new InvalidOperationException("Invalid dependency record.");
        // A release must carry every required runtime group, not only the files present on this PC.
        foreach(var required in new[]{"SDL3.dll","D3D12\\D3D12Core.dll","D3D12\\d3d12SDKLayers.dll","dlss\\nvngx_dlss.dll","dlss\\nvngx_dlssg.dll","fsr\\amd_fidelityfx_framegeneration_dx12.dll","fsr\\amd_fidelityfx_loader_dx12.dll"})
            if(!files.Any(f=>String.Equals(f.Path.Replace('/','\\'),required,StringComparison.OrdinalIgnoreCase)))throw new InvalidOperationException("Offline manifest missing: "+required);
        foreach(var group in new[]{"shader-replace","shader-replace-dxc19"})
            if(!files.Any(f=>f.Group==group&&f.Path.EndsWith(".dxil",StringComparison.OrdinalIgnoreCase)))throw new InvalidOperationException("Offline shader group missing: "+group);
        return files;
    }
    private static string DependencyTarget(ViDependency f){
        string rel=Path.GetFileName(f.Path);switch(f.Group){case "SDL3":return Path.Combine(Runtime.SdlDirectory,rel);case "D3D12":return Path.Combine(Path.GetDirectoryName(EnginePath),"D3D12",rel);case "dlss":return Path.Combine(Runtime.DlssDirectory,rel);case "fsr":return Path.Combine(Runtime.FsrDirectory,rel);case "shader-replace":return Path.Combine(Runtime.ShaderDirectory,rel);case "shader-replace-dxc19":return Path.Combine(Path.GetDirectoryName(Runtime.ShaderDirectory.TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar)),"shader-replace-dxc19",rel);default:throw new InvalidOperationException("Unknown dependency group.");}
    }
    // The local receipt is a performance cache, not a substitute for package
    // authentication. Any changed/missing file is hashed again; a new
    // manifest invalidates the old receipt. No network fallback exists.
    private sealed class DependencyReceipt {
        public string Manifest {get;set;}
        public Dictionary<string,string> Files {get;set;}
    }
    private static string DependencyStamp(string path,ViDependency f){
        var info=new FileInfo(LocalPath(path));
        if(!info.Exists||info.Length!=f.Bytes)return null;
        return f.SHA256.ToUpperInvariant()+"|"+info.Length+"|"+info.LastWriteTimeUtc.Ticks+"|"+info.CreationTimeUtc.Ticks;
    }
    private static bool ValidDependency(string path,ViDependency f){
        try{
            string stamp=DependencyStamp(path,f);if(stamp==null)return false;
            using(var sha=SHA256.Create())using(var stream=File.OpenRead(path)){
                if(!String.Equals(BitConverter.ToString(sha.ComputeHash(stream)).Replace("-",""),f.SHA256,StringComparison.OrdinalIgnoreCase))return false;
            }
            return stamp==DependencyStamp(path,f);
        }catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}
    }
    private static void RepairDependencies(Action<string> progress){
        var files=ReadDependencies();var serializer=new JavaScriptSerializer{MaxJsonLength=16*1024*1024};
        string manifestId=ViCatalog.HashFile(Path.Combine(OfflineBundle,"manifest.json"));
        string receipt=LocalPath(Path.Combine(Runtime.Data,"vi-runtime-verified-v1.json"));
        Dictionary<string,string> previous=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        try{
            if(File.Exists(receipt)){
                var old=serializer.Deserialize<DependencyReceipt>(File.ReadAllText(receipt));
                if(old!=null&&old.Manifest==manifestId&&old.Files!=null)
                    previous=new Dictionary<string,string>(old.Files,StringComparer.OrdinalIgnoreCase);
            }
        }catch(IOException){}catch(ArgumentException){}catch(InvalidOperationException){}
        var next=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        int hashed=0,cached=0,restored=0;
        bool full=previous.Count==0;
        if(progress!=null)progress(full?"Verifying offline runtime once (new package).":"Checking local runtime receipt.");
        Func<string,ViDependency,bool> check=(path,f)=>{
            path=LocalPath(path);
            string stamp=DependencyStamp(path,f),prior;
            if(stamp==null)return false;
            if(previous.TryGetValue(path,out prior)&&prior==stamp){next[path]=stamp;cached++;return true;}
            hashed++;
            if(!ValidDependency(path,f))return false;
            if(stamp!=DependencyStamp(path,f))throw new IOException("Dependency changed during validation: "+path);
            next[path]=stamp;return true;
        };
        // Require the complete offline repair source even on warm launches.
        foreach(var f in files)if(!check(Path.Combine(OfflineBundle,f.Path),f))
            throw new InvalidOperationException("Missing or invalid local dependency: "+f.Path+". Restore the complete offline VI package from your local backup.");
        foreach(var f in files){
            string target=LocalPath(DependencyTarget(f));if(check(target,f))continue;
            Directory.CreateDirectory(Path.GetDirectoryName(target));string tmp=target+".vi-repair-"+Guid.NewGuid().ToString("N");
            try{
                File.Copy(Path.Combine(OfflineBundle,f.Path),tmp);if(!ValidDependency(tmp,f))throw new IOException("Dependency staging hash mismatch");
                if(File.Exists(target))File.Replace(tmp,target,null);else File.Move(tmp,target);
                if(!ValidDependency(target,f))throw new IOException("Dependency restore hash mismatch");
                next[target]=DependencyStamp(target,f);restored++;
            }finally{if(File.Exists(tmp))File.Delete(tmp);}
            if(progress!=null)progress("Restored local "+f.Path);
        }
        if(next.Count!=previous.Count||next.Any(kv=>!previous.ContainsKey(kv.Key)||previous[kv.Key]!=kv.Value))
            WriteAtomic(receipt,serializer.Serialize(new DependencyReceipt{Manifest=manifestId,Files=next}));
        if(progress!=null)progress("Offline dependencies verified: "+files.Length+" files, "+restored+" restored locally; "+hashed+" hashes, "+cached+" receipt hits.");
    }
    private static void CheckEngine(){using(var sha=SHA256.Create())using(var stream=File.OpenRead(EnginePath)){string actual=BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","");if(!String.Equals(actual,Runtime.EngineSHA256,StringComparison.OrdinalIgnoreCase))throw new InvalidOperationException("VI engine hash does not match the installed manifest.");}}
    private static void WriteControls(ViSettings s){var a=EffectiveAdvanced(s);string text="sensitivity = "+(Math.Max(25,Math.Min(s.MouseSensitivity??100,650))/100.0).ToString(CultureInfo.InvariantCulture)+"\ninvert_y = "+a["LARP_MOUSE_INVERT_Y"]+"\nwheel_invert = "+a["LARP_WHEEL_SCROLL_INVERT"]+"\n";WriteAtomic(Path.Combine(Runtime.Data,"vi-controls.ini"),text);}
    private static string NewLog(string label){Directory.CreateDirectory(LogsDirectory);return Path.Combine(LogsDirectory,label+"-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff",CultureInfo.InvariantCulture)+".log");}
    private static void WaitForPreparation(Process p,string log,Action<string> progress,bool only,string ack){
        string tail="",failure="";bool started=false,ready=false,handedOff=false,acknowledged=false;var gate=new ViPreparationGate();
        FileStream fs=null;StreamReader reader=null;
        Action<string> accept=line=>{
            line=line.TrimEnd('\r');
            gate.Observe(line);
            if(line=="VI_TITLE_STARTED"){
                // Internal title initialization is allowed while its presentation window is cloaked.
                started=true;
            }
            if(!only&&line=="VI_PRESTART_RELEASE"){
                if(!gate.Prepared())throw new IOException("Incomplete preparation; game window will remain closed. "+gate.Summary);
                if(handedOff||String.IsNullOrEmpty(ack)||progress==null)throw new IOException("Invalid window handoff state.");
                progress(ViLaunchHandoff.Marker);
                // Publish only a fully written receipt: the engine never
                // observes a partially written or exclusively locked file.
                ViLaunchHandoff.PublishAcknowledgement(ack);
                handedOff=true;
            }

            if(line=="VI_PRESTART_UI_ACKNOWLEDGED")acknowledged=true;
            if(line.StartsWith("VI_STARTUP_READY ",StringComparison.Ordinal)&&line.Contains("pending=0"))ready=true;
            if(line.StartsWith("VI_PRESTART_RESULT")||line.StartsWith("VI_PRESTART_WARNING")||line.StartsWith("Error:")||line.StartsWith("VI exit:"))failure=line;
            if(progress!=null){
                if(line.StartsWith("VI_STARTUP_PROGRESS ",StringComparison.Ordinal)||line=="VI_TITLE_STARTED")progress(line);
                else if(PreparationProgress.IsMatch(line)||line.StartsWith("VI_PRESTART_")||line.StartsWith("VI_STATIC_WARM_")||line.StartsWith("VI_STARTUP_READY")||line.StartsWith("VI_ADAPTIVE_"))progress(line);
            }
        };
        Action drain=()=>{
            if(reader==null&&File.Exists(log)){try{fs=new FileStream(log,FileMode.Open,FileAccess.Read,FileShare.ReadWrite);reader=new StreamReader(fs,Encoding.UTF8,true);}catch(IOException){if(fs!=null)fs.Dispose();fs=null;}}
            if(reader==null)return;
            tail+=reader.ReadToEnd();int at;
            while((at=tail.IndexOf('\n'))>=0){accept(tail.Substring(0,at));tail=tail.Substring(at+1);}
        };
        try{
            for(;;){
                drain();
                if(!only&&handedOff&&acknowledged&&started&&ready&&!p.HasExited)return;
                if(p.HasExited){drain();if(tail.Length!=0)accept(tail);if(only&&gate.Accepted(p.ExitCode))return;throw new InvalidOperationException("VI startup/preparation did not complete successfully. "+(only?gate.Summary+" ":"")+failure+"\nLog: "+log);}
                Thread.Sleep(150);
            }
        }finally{if(reader!=null)reader.Dispose();else if(fs!=null)fs.Dispose();}
    }
    private static void Launch(ViSettings s,Action<string> progress,bool only=false,bool cold=false){
        CheckEngine();RepairDependencies(progress);if(!only)WriteControls(s);string runner=Path.Combine(Root,"VI-Runtime","VI-Runner.exe");if(!File.Exists(runner))throw new FileNotFoundException("VI log runner missing",runner);
        bool adaptive=ViCatalog.NeedsDiscovery(CatalogPath(s)),discovery=only&&adaptive;
        var args=PlayArgs(s).ToList();if(only&&!discovery){args.Remove("--execute");args.Add("--prepare-only");}
        var start=StartInfo(s,args,false);start.EnvironmentVariables["LARP_VI_PRESTART"]="1";
        if(adaptive)start.EnvironmentVariables["LARP_VI_ADAPTIVE_CATALOG"]="1";
        if(!only){SyncIni(s,start);SyncViPanel(s);}
        string log=NewLog(discovery?"vi-discover":only?"vi-precompile":"vi-play");
        string ack=only&&!discovery?null:log+"."+Guid.NewGuid().ToString("N")+".ack";
        if(ack!=null)start.EnvironmentVariables["LARP_VI_START_ACK"]=ack;
        string isolated=null;
        if(discovery){
            isolated=Path.Combine(Runtime.Data,"vi-discovery-"+Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(isolated);
            start.EnvironmentVariables["LARP_VI_DISCOVERY_ONLY"]="1";
            start.EnvironmentVariables["LARP_DATA_DIR"]=isolated;
            start.EnvironmentVariables["LARP_VI_LIVE_FILE"]=Path.Combine(isolated,"vi-live-settings.txt");
            start.EnvironmentVariables["LARP_CONTROLS_INI"]=Path.Combine(isolated,"vi-controls.ini");
            if(File.Exists(LiveIni)){
                string to=Path.Combine(isolated,"7952987A","settings.ini");Directory.CreateDirectory(Path.GetDirectoryName(to));File.Copy(LiveIni,to);
            }
        }
        start.FileName=runner;start.Arguments=String.Join(" ",new[]{EnginePath,log}.Concat(args).Select(Quote));
        if(progress!=null)progress(discovery?"Creating a new local pipeline cache using isolated title startup. Personal saves are not loaded.":adaptive?"Creating a new local pipeline cache from actual title startup.":"Preparing all recorded pipelines before opening the game.");
        try{using(var p=Process.Start(start)){if(p==null)throw new InvalidOperationException("VI runner failed to start");WaitForPreparation(p,log,progress,only,ack);}}
        finally{
            if(ack!=null&&File.Exists(ack))File.Delete(ack);
            if(isolated!=null&&Directory.Exists(isolated))Directory.Delete(isolated,true);
        }
    }
    public static void Play(ViSettings s,Action<string> progress){WithEngine(()=>{
        SyncCatalog(s,progress);
        Game(s); // Launch performs the single local verification pass.
        if(s.BoosterEnabled) ViGameBooster.Run(s.BoosterBrowsers,s.BoosterMedia,s.BoosterLaunchers,LogsDirectory,progress);
        Launch(s,progress);
    });}
    public static void PlayDiagnostics(ViSettings s,Action<string> progress){Play(s,progress);}
    private static bool HasFile(string p){return File.Exists(p)&&new FileInfo(p).Length>0;}
    // Cold start uses the engine's normal title pipeline creation path, never a downloader.
    // Do not reinterpret or erase an incompatible old cache, and do not bypass the warm-cache gate.
    internal static bool CanStartCold(ViSettings s){
        string path=EffectiveCache(s);
        if(path.StartsWith(@"\\",StringComparison.Ordinal))return false;
        return !Directory.Exists(path)&&!File.Exists(path) || Directory.Exists(path)&&!Directory.EnumerateFileSystemEntries(path).Any();
    }
    public static bool IsPrepared(ViSettings s){try{return ViCatalog.HasBooks(CatalogPath(s))||HasRecordedCache(EffectiveCache(s))||HasRecordedCache(CacheBase(s));}catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}}
    public static void Prepare(ViSettings s,Action<string> progress,bool refresh){WithEngine(()=>{CheckEngine();RepairDependencies(progress);if(!IsPrepared(s))throw new InvalidOperationException("No existing VI pipeline cache. Play performs normal startup preparation; a separate compile pass requires recorded recipes. Nothing deleted.");if(progress!=null)progress("Existing VI cache located. Actual completeness is checked by the engine at launch; nothing cleared.");});}
    public static void CompileShaders(ViSettings s,Action<string> progress){WithEngine(()=>{SyncCatalog(s,progress);Launch(s,progress,true);});}
    public static string SavesFolder(ViSettings s){return Path.Combine(Path.GetDirectoryName(Game(s)),"Saves");}
    private static void SaveCommand(ViSettings s,string[] args,Action<string> progress){CheckEngine();var info=StartInfo(s,args,true);string log=NewLog(args[0]);using(var p=Process.Start(info)){var output=p.StandardOutput.ReadToEndAsync();var errors=p.StandardError.ReadToEndAsync();p.WaitForExit();string text=output.GetAwaiter().GetResult()+"\n"+errors.GetAwaiter().GetResult();File.WriteAllText(log,text);if(p.ExitCode!=0)throw new InvalidOperationException("VI "+args[0]+" failed: "+text+"\n"+log);if(progress!=null)progress(text.Trim());}}
    public static void ExportSave(ViSettings s,Action<string> progress){WithEngine(()=>SaveCommand(s,new[]{"save-export",Game(s)},progress));}
    public static void ImportSave(ViSettings s,string archive,Action<string> progress){WithEngine(()=>SaveCommand(s,new[]{"save-import",Game(s),Path.GetFullPath(archive)},progress));}
    private static void WriteAtomic(string path, string value)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        string pending = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            File.WriteAllText(pending, value, new UTF8Encoding(false));
            if (File.Exists(path)) File.Replace(pending, path, null);
            else File.Move(pending, path);
        }
        finally
        {
            if (File.Exists(pending)) File.Delete(pending);
        }
    }

    private static string Game(ViSettings settings)
    {
        string path = String.IsNullOrWhiteSpace(settings.GamePath)?settings.GamePath:LocalPath(settings.GamePath);
        if (!String.IsNullOrEmpty(path) && Directory.Exists(path)) path = Path.Combine(path, TitleExe);
        if (String.IsNullOrWhiteSpace(path) || !File.Exists(path) ||
            !String.Equals(Path.GetFileName(path), TitleExe, StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("Select the folder containing " + TitleExe + " in VI-Settings.exe.");
        return LocalPath(path);
    }

    private static string Quote(string arg)
    {
        if (arg.IndexOfAny(InvalidConsoleArg) >= 0) throw new ArgumentException("Invalid path or argument.");
        return "\"" + Regex.Replace(arg, "(\\\\*)(\"|$)", match =>
            match.Groups[1].Value + match.Groups[1].Value +
            (match.Groups[2].Length == 0 ? "" : "\\\"")) + "\"";
    }

    public static Dictionary<string, int[]> DefaultMouseBindings()
    {
        return new Dictionary<string, int[]> {
            { "A", new[] { 32, 13 } }, { "B", new[] { 82, 8 } },
            { "X", new[] { 88 } }, { "Y", new[] { 70, 89 } },
            { "LB", new[] { 9 } }, { "RB", new[] { 81, 69 } },
            { "LT", new[] { 2, 90 } }, { "RT", new[] { 1 } },
            { "L3", new[] { 160, 161, 162 } }, { "R3", new[] { 4, 67, 72 } },
            { "Menu", new[] { 27 } }, { "View", new[] { 86 } },
            { "Up", new[] { 38 } }, { "Down", new[] { 40 } },
            { "Left", new[] { 37 } }, { "Right", new[] { 39 } },
            { "LeftUp", new[] { 87 } }, { "LeftDown", new[] { 83 } },
            { "LeftLeft", new[] { 65 } }, { "LeftRight", new[] { 68 } },
            { "RightUp", new[] { 73 } }, { "RightDown", new[] { 75 } },
            { "RightLeft", new[] { 74 } }, { "RightRight", new[] { 76 } },
        };
    }

    private static string EncodeMouseBindings(Dictionary<string, int[]> bindings)
    {
        var used = new HashSet<int>();
        var pairs = new List<string>();
        foreach (var action in DefaultMouseBindings().Keys)
        {
            int[] codes;
            if (!bindings.TryGetValue(action, out codes) || codes == null) continue;
            foreach (int code in codes)
                if (code > 0 && code <= 255 && used.Add(code))
                    pairs.Add(code.ToString(CultureInfo.InvariantCulture) + ":" + action);
        }
        return pairs.Count == 0 ? "none" : String.Join(",", pairs);
    }

}
