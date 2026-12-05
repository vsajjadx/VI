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
        new ViOptionSpec("LARP_VI_KEEP_USED_PSOS","Retain used PSOs","Performance","2048","2048","Retain only a bounded set of previously requested and ready graphics PSOs during startup. More may use more RAM.","0","Off","1024","1024","2048","2048 (default)","4096","4096"),
        new ViOptionSpec("LARP_VI_PLAY_COMPILE_WORKERS","Gameplay compile workers","Performance","4","4","Limits concurrent driver compilation during gameplay; full preload workers remain available during startup and phase loading.","2","2","4","4 (default)","6","6","8","8","32","Unrestricted"),
        new ViOptionSpec("LARP_PIPELINE_WAIT_MS","Late graphics wait budget","Performance","0","0","Conservative preserves original waits. Bounded waits may temporarily omit a non-lasting draw; compute and bake waits unchanged.","0","Conservative","8","8 ms (experimental)","16","16 ms (experimental)"),
        new ViOptionSpec("LARP_PRELOAD_THREADS","Startup compile workers","Performance","high","high","Worker count during initial load.","medium","Medium","high","High","max","Maximum"),
        Toggle("LARP_VI_FPS_HUD","FPS counter","Performance",false,false,"Same compact FPS / FG counter as F10 and the in-game VI panel."),
        Toggle("LARP_HDR","HDR10","Compatibility",false,false,"Enable only on compatible HDR display."),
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
    public bool Ghosting { get; set; }
    public Dictionary<string, string> AdvancedOptions { get; set; }
    public int Fps { get; set; }
    public int PrestartVersion { get; set; }
    public bool FpsHud { get; set; }
    public bool CloseOnLaunch { get; set; }
    public bool FocusPlayOnStart { get; set; }
    public bool RevalidateGameDirectory { get; set; }

    public ViSettings()
    {
        Profile = "series-s";
        Resolution = "1080";
        Dlss = "quality";
        FramegenType = "auto";
        Framegen = 0;
        MouseKeyboard = true;
        NightFill = true;
        Ghosting = true;
        Fps = 1000;
        CloseOnLaunch = true;
        FocusPlayOnStart = true;
        RevalidateGameDirectory = true;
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
    private static readonly string ConfigPath=Environment.GetEnvironmentVariable("VI_LAUNCHER_CONFIG") ?? Path.Combine(Roaming,"VI","vi-launcher.json");
    private static readonly char[] InvalidConsoleArg={'\r','\n','\0'};
    internal static readonly Regex PreparationProgress=new Regex(@"^\s*(\d+)\s+of\s+(\d+)",RegexOptions.CultureInvariant);
    private static string ManifestPath(string value){
        if(String.IsNullOrWhiteSpace(value))throw new InvalidOperationException("Missing runtime path.");
        value=Environment.ExpandEnvironmentVariables(value);
        return Path.GetFullPath(Path.IsPathRooted(value)?value:Path.Combine(Root,value));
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
        if(a.TryGetValue("resolution",out x)){if(x=="1280x720")s.Resolution="s-720";else if(x=="1920x1080")s.Resolution="1080";else if(x=="2560x1440")s.Resolution="s-1440";}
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
            if(File.Exists(OldConfig))s=serializer.Deserialize<ViSettings>(File.ReadAllText(OldConfig))??s;
            s.Profile="series-s";s.Resolution="1080";s.Dlss="quality";s.Fps=1000;s.Framegen=0;s.FramegenReady=true;s.FramegenType="auto";
        }
        MergeLive(s);MergeViPanel(s);
        if(s.PrestartVersion<1){s.Fps=1000;s.FramegenReady=true;s.PrestartVersion=1;}
        if(String.IsNullOrWhiteSpace(s.GamePath)){string p=Path.Combine(Root,TitleExe);if(File.Exists(p))s.GamePath=p;}
        s.Profile="series-s";if(!new[]{"s-720","1080","s-1440"}.Contains(s.Resolution))s.Resolution="1080";
        if(s.Framegen<2)s.Framegen=0;else s.Framegen=Math.Min(s.Framegen,NativeDlssFg&&s.FramegenType!="fsr"&&MultiFrameGpu?4:2);
        if(!NativeDlssFg&&s.FramegenType=="dlss")s.FramegenType="auto";
        s.CacheDirectory=Runtime.Cache;s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);s.AdvancedOptions["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";s.NightFill=false;s.Ghosting=false;
        return s;
    }
    internal static Dictionary<string,string> NormalizeAdvanced(Dictionary<string,string> choices,Dictionary<string,string> legacy=null){
        var result=new Dictionary<string,string>(StringComparer.Ordinal);foreach(var spec in ViOptionSpec.All){string value;if(choices!=null&&choices.TryGetValue(spec.Key,out value))result[spec.Key]=spec.Normalize(value,false);else if(legacy!=null&&legacy.TryGetValue(spec.Key,out value))result[spec.Key]=spec.Normalize(value,true);else result[spec.Key]=spec.Default;}return result;
    }
    internal static Dictionary<string,string> EffectiveAdvanced(ViSettings s){return NormalizeAdvanced(s.AdvancedOptions);}
    private static bool AnyEngine(){foreach(string name in new[]{"larp","VI-Runner","VI-Engine","VIsionEngine","vi-runtime"}){var ps=Process.GetProcessesByName(name);bool running=ps.Length>0;foreach(var p in ps)p.Dispose();if(running)return true;}return false;}
    private static void WithEngine(Action work){using(var mutex=new Mutex(false,@"Local\VI.Runtime.Launch")){bool taken;try{taken=mutex.WaitOne(0);}catch(AbandonedMutexException){taken=true;}if(!taken)throw new InvalidOperationException("VI is already launching.");try{if(AnyEngine())throw new InvalidOperationException("Close the current game before using this action.");work();}finally{mutex.ReleaseMutex();}}}
    public static void Save(ViSettings s){if(AnyEngine())throw new InvalidOperationException("Close the game before saving startup settings. F1 opens live VI settings.");s.Profile="series-s";s.PrestartVersion=1;s.CacheDirectory=Runtime.Cache;s.AdvancedOptions=NormalizeAdvanced(s.AdvancedOptions);s.NightFill=false;s.Ghosting=false;WriteAtomic(ConfigPath,new JavaScriptSerializer().Serialize(s));}
    public static string EffectiveCache(ViSettings s){return Path.GetFullPath(Runtime.Cache);}
    internal static bool SupportsFramegen(string resolution,string upscaler){return upscaler!="off";}
    private static string ResolutionOf(string r){switch(r){case "s-720":return "1280x720";case "s-1440":return "2560x1440";default:return "1920x1080";}}
    private static string ScaleOf(string r){switch(r){case "dlaa":return "1.0";case "balanced":return "0.58";case "performance":return "0.5";default:return "0.6666666667";}}
    private static IEnumerable<string> PlayArgs(ViSettings s){yield return "run";yield return Game(s);yield return "--execute";yield return "--console";yield return "series-s";yield return "--stream-budget";yield return "2500";}
    private static ProcessStartInfo StartInfo(ViSettings s,IEnumerable<string> args,bool capture,bool water=false){
        if(!File.Exists(EnginePath))throw new FileNotFoundException("VI engine missing",EnginePath);
        var info=new ProcessStartInfo(EnginePath){Arguments=String.Join(" ",args.Select(Quote)),WorkingDirectory=Path.GetDirectoryName(EnginePath),UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=capture,RedirectStandardError=capture};
        var env=info.EnvironmentVariables;foreach(string k in env.Keys.Cast<string>().Where(k=>k.StartsWith("LARP_",StringComparison.OrdinalIgnoreCase)||k.StartsWith("DARNER_",StringComparison.OrdinalIgnoreCase)).ToArray())env.Remove(k);
        env["LARP_GAME_DIR"]=Path.GetDirectoryName(Game(s));env["LARP_CACHE_DIR"]=EffectiveCache(s);env["LARP_DATA_DIR"]=Runtime.Data;env["LARP_SHADER_REPLACE"]=Runtime.ShaderDirectory;env["LARP_DLSS_PATH"]=Runtime.DlssDirectory;env["LARP_FSR_PATH"]=Runtime.FsrDirectory;env["LARP_SDL_PATH"]=Runtime.SdlDirectory;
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
        foreach(var kv in adv.Where(kv=>kv.Key.StartsWith("LARP_",StringComparison.Ordinal)))env[kv.Key]=kv.Value;
        env["LARP_VI_FPS_HUD"]=s.FpsHud?"1":"0";
        return info;
    }
    private static string OfflineBundle {get{return Path.Combine(Root,"VI-Runtime","VI-Offline");}}
    private static ViDependency[] ReadDependencies(){
        string m=Path.Combine(OfflineBundle,"manifest.json");if(!File.Exists(m))throw new FileNotFoundException("Offline dependency manifest missing. Restore the complete VI runtime package.",m);
        var files=new JavaScriptSerializer().Deserialize<ViDependency[]>(File.ReadAllText(m));
        if(files==null||files.Length==0||files.Select(f=>f.Path).Distinct(StringComparer.OrdinalIgnoreCase).Count()!=files.Length)throw new InvalidOperationException("Invalid offline dependency manifest.");
        foreach(var f in files)if(String.IsNullOrEmpty(f.Path)||Path.IsPathRooted(f.Path)||f.Path.Split('\\','/').Any(x=>x==".."||x==".")||!Regex.IsMatch(f.SHA256??"",@"\A[0-9A-Fa-f]{64}\z")||f.Bytes<=0||!new[]{"SDL3","D3D12","dlss","fsr","shader-replace"}.Contains(f.Group))throw new InvalidOperationException("Invalid dependency record.");
        return files;
    }
    private static string DependencyTarget(ViDependency f){
        string rel=Path.GetFileName(f.Path);switch(f.Group){case "SDL3":return Path.Combine(Runtime.SdlDirectory,rel);case "D3D12":return Path.Combine(Path.GetDirectoryName(EnginePath),"D3D12",rel);case "dlss":return Path.Combine(Runtime.DlssDirectory,rel);case "fsr":return Path.Combine(Runtime.FsrDirectory,rel);case "shader-replace":return Path.Combine(Runtime.ShaderDirectory,rel);default:throw new InvalidOperationException("Unknown dependency group.");}
    }
    private static bool ValidDependency(string path,ViDependency f){try{if(!File.Exists(path)||new FileInfo(path).Length!=f.Bytes)return false;using(var sha=SHA256.Create())using(var stream=File.OpenRead(path))return String.Equals(BitConverter.ToString(sha.ComputeHash(stream)).Replace("-",""),f.SHA256,StringComparison.OrdinalIgnoreCase);}catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}}
    internal static string[] DependencyGroups(){return new[]{"D3D12","SDL3","dlss","fsr","shader-replace"};}
    internal static string DependencyLabel(string group){switch(group){case "D3D12":return "DirectX Agility SDK 1.620.2";case "SDL3":return "SDL3 controller runtime";case "dlss":return "NVIDIA DLSS model";case "fsr":return "AMD FSR frame generation";case "shader-replace":return "VI shader replacements";default:return group;}}
    internal static string DependencyStatus(string group){var list=ReadDependencies().Where(f=>f.Group==group).ToArray();if(list.Length==0)return "Not in manifest";int good=list.Count(f=>ValidDependency(DependencyTarget(f),f));if(good==list.Length)return "Ready - "+good+"/"+list.Length;int recover=list.Count(f=>ValidDependency(Path.Combine(OfflineBundle,f.Path),f));return good+"/"+list.Length+" ready; "+recover+" bundled";}
    internal static string DependencyDownloadPage(string group){switch(group){case "D3D12":return "https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.620.2";case "SDL3":return "https://github.com/libsdl-org/SDL/releases/tag/release-3.4.22";case "dlss":return "https://github.com/NVIDIA/DLSS";case "fsr":return "https://gpuopen.com/fidelityfx-sdk/";default:return "https://github.com/gamingwithhomie/larp/releases/tag/v1.0.11";}}
    private static void RepairDependencies(string group,Action<string> progress){
        var files=ReadDependencies().Where(f=>group==null||f.Group==group).ToArray();var missing=files.Where(f=>!ValidDependency(DependencyTarget(f),f)).ToArray();
        // Validate every replacement first. Never perform network requests here.
        foreach(var f in missing)if(!ValidDependency(Path.Combine(OfflineBundle,f.Path),f))throw new InvalidOperationException("Missing or invalid local dependency: "+f.Path+". Open Runtime dependencies to get the matching vendor package. No download was started.");
        foreach(var f in missing){string target=DependencyTarget(f);Directory.CreateDirectory(Path.GetDirectoryName(target));string tmp=target+".vi-repair-"+Guid.NewGuid().ToString("N");try{File.Copy(Path.Combine(OfflineBundle,f.Path),tmp);if(!ValidDependency(tmp,f))throw new IOException("Dependency staging hash mismatch");if(File.Exists(target)){string backup=target+".previous-"+Guid.NewGuid().ToString("N");File.Replace(tmp,target,backup);}else File.Move(tmp,target);if(!ValidDependency(target,f))throw new IOException("Dependency restore hash mismatch");}finally{if(File.Exists(tmp))File.Delete(tmp);}if(progress!=null)progress("Restored local "+f.Path);}
        if(progress!=null)progress("Offline dependencies verified: "+files.Length+" files, "+missing.Length+" restored; no downloads.");
    }
    internal static void RepairDependencyGroup(string group){WithEngine(()=>RepairDependencies(group,null));}
    internal static void ImportDependencyGroup(string group,string folder){WithEngine(()=>{
        var files=ReadDependencies().Where(f=>f.Group==group).ToArray();if(files.Length==0)throw new InvalidOperationException("Unknown dependency group.");
        // A manually downloaded archive is accepted only after it is extracted
        // and every expected file matches this exact tested release.
        var map=new Dictionary<ViDependency,string>();foreach(var f in files){string leaf=Path.GetFileName(f.Path);var hits=Directory.GetFiles(folder,leaf,SearchOption.AllDirectories).Where(p=>ValidDependency(p,f)).ToArray();if(hits.Length==0)throw new InvalidOperationException("Expected version/hash not found in selected folder: "+leaf);map[f]=hits[0];}
        foreach(var f in files){string dest=Path.Combine(OfflineBundle,f.Path);Directory.CreateDirectory(Path.GetDirectoryName(dest));if(ValidDependency(dest,f))continue;string tmp=dest+".vi-import-"+Guid.NewGuid().ToString("N");try{File.Copy(map[f],tmp);if(!ValidDependency(tmp,f))throw new IOException("Import hash mismatch");if(File.Exists(dest))File.Replace(tmp,dest,dest+".previous-"+Guid.NewGuid().ToString("N"));else File.Move(tmp,dest);}finally{if(File.Exists(tmp))File.Delete(tmp);}}
        RepairDependencies(group,null);
    });}
    private static void CheckEngine(){using(var sha=SHA256.Create())using(var stream=File.OpenRead(EnginePath)){string actual=BitConverter.ToString(sha.ComputeHash(stream)).Replace("-","");if(!String.Equals(actual,Runtime.EngineSHA256,StringComparison.OrdinalIgnoreCase))throw new InvalidOperationException("VI engine hash does not match the installed manifest.");}}
    private static void WriteControls(ViSettings s){var a=EffectiveAdvanced(s);string text="sensitivity = "+(Math.Max(25,Math.Min(s.MouseSensitivity??100,650))/100.0).ToString(CultureInfo.InvariantCulture)+"\ninvert_y = "+a["LARP_MOUSE_INVERT_Y"]+"\nwheel_invert = "+a["LARP_WHEEL_SCROLL_INVERT"]+"\n";WriteAtomic(Path.Combine(Runtime.Data,"vi-controls.ini"),text);}
    private static string NewLog(string label){Directory.CreateDirectory(LogsDirectory);return Path.Combine(LogsDirectory,label+"-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff",CultureInfo.InvariantCulture)+".log");}
    private static void WaitForPreparation(Process p,string log,Action<string> progress,bool only){
        string tail="",failure="";bool released=false,started=false,onlyDone=false,ready=false;
        FileStream fs=null;StreamReader reader=null;
        Action<string> accept=line=>{
            line=line.TrimEnd('\r');
            if(line=="VI_PRESTART_RELEASE")released=true;
            if(line=="VI_TITLE_STARTED")started=true;
            if(line=="VI_PRESTART_ONLY_DONE")onlyDone=true;
            if(line.StartsWith("VI_STARTUP_READY ",StringComparison.Ordinal)&&line.Contains("pending=0"))ready=true;
            if(line.StartsWith("VI_PRESTART_RESULT")||line.StartsWith("VI_PRESTART_WARNING")||line.StartsWith("Error:")||line.StartsWith("VI exit:"))failure=line;
            if(progress!=null){
                if(line.StartsWith("VI_STARTUP_PROGRESS ",StringComparison.Ordinal))progress(line.Substring("VI_STARTUP_PROGRESS ".Length));
                else if(PreparationProgress.IsMatch(line)||line.StartsWith("VI_PRESTART_")||line.StartsWith("VI_STARTUP_READY"))progress(line);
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
                if(!only&&started&&ready&&!p.HasExited)return;
                if(p.HasExited){drain();if(tail.Length!=0)accept(tail);if(only&&released&&onlyDone&&p.ExitCode==0)return;throw new InvalidOperationException("VI startup/preparation did not complete successfully. "+failure+"\nLog: "+log);}
                Thread.Sleep(150);
            }
        }finally{if(reader!=null)reader.Dispose();else if(fs!=null)fs.Dispose();}
    }
    private static void Launch(ViSettings s,Action<string> progress,bool only=false){
        CheckEngine();RepairDependencies(null,progress);if(!only)WriteControls(s);string runner=Path.Combine(Root,"VI-Runtime","VI-Runner.exe");if(!File.Exists(runner))throw new FileNotFoundException("VI log runner missing",runner);
        var args=PlayArgs(s).ToList();if(only){args.Remove("--execute");args.Add("--prepare-only");}
        var start=StartInfo(s,args,false);if(only)start.EnvironmentVariables["LARP_VI_PRESTART"]="1";if(!only){SyncIni(s,start);SyncViPanel(s);}string log=NewLog(only?"vi-precompile":"vi-play");start.FileName=runner;start.Arguments=String.Join(" ",new[]{EnginePath,log}.Concat(args).Select(Quote));if(progress!=null)progress(only?"Validating recorded pipelines in a separate process.":"Starting VI using the existing cache and normal startup preparation.");using(var p=Process.Start(start)){if(p==null)throw new InvalidOperationException("VI runner failed to start");WaitForPreparation(p,log,progress,only);}
    }
    public static void Play(ViSettings s,Action<string> progress){WithEngine(()=>{
        if(!IsPrepared(s))throw new InvalidOperationException("Recorded pipeline cache is missing. Restore your existing compatible VI cache before using Play. No cold preparation was started.");
        Launch(s,progress,true);
        // WaitForPreparation returns only after successful process exit.
        if(AnyEngine())throw new InvalidOperationException("Preparation process is still active; game was not started.");
        Launch(s,progress);
    });}
    public static void PlayDiagnostics(ViSettings s,Action<string> progress){Play(s,progress);}
    public static void PlayCapture(ViSettings s,Action<string> progress){WithEngine(()=>{
        CheckEngine();RepairDependencies(null,progress);WriteControls(s);string rd=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),"RenderDoc","renderdoccmd.exe");if(!File.Exists(rd))throw new InvalidOperationException("Install 64-bit RenderDoc first.");string dir=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),"VI Captures",DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff"));Directory.CreateDirectory(dir);
        var args=new[]{"capture","--working-dir",Path.GetDirectoryName(EnginePath),"--capture-file",Path.Combine(dir,"VI"),"--opt-hook-children",EnginePath}.Concat(PlayArgs(s));var info=StartInfo(s,args,true);SyncIni(s,info);SyncViPanel(s);info.EnvironmentVariables["LARP_VI_LAUNCHER_PROGRESS"]="0";info.FileName=rd;
        using(var p=Process.Start(info)){var stdout=p.StandardOutput.ReadToEndAsync();var stderr=p.StandardError.ReadToEndAsync();p.WaitForExit();var a=stdout.GetAwaiter().GetResult();var b=stderr.GetAwaiter().GetResult();if(p.ExitCode<=0||!b.Split('\n').Any(x=>x.Trim()=="Launched as ID "+p.ExitCode.ToString(CultureInfo.InvariantCulture)))throw new InvalidOperationException("RenderDoc launch failed: "+b+a);}
        if(progress!=null)progress("RenderDoc active. F12 captures a frame to "+dir);
    });}
    private static bool HasFile(string p){return File.Exists(p)&&new FileInfo(p).Length>0;}
    public static bool IsPrepared(ViSettings s){try{string p=Path.Combine(EffectiveCache(s),"pipelines");return HasFile(Path.Combine(p,"created-pipelines.bin"))&&HasFile(Path.Combine(p,"created-shaders.bin"))&&Directory.Exists(Path.Combine(p,"blobs"))&&Directory.EnumerateFiles(Path.Combine(p,"blobs"),"*",SearchOption.AllDirectories).Any();}catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}}
    public static void Prepare(ViSettings s,Action<string> progress,bool refresh){WithEngine(()=>{CheckEngine();RepairDependencies(null,progress);if(!IsPrepared(s))throw new InvalidOperationException("No existing VI pipeline cache. Play performs normal startup preparation; a separate compile pass requires recorded recipes. Nothing deleted.");if(progress!=null)progress("Existing VI cache located. Actual completeness is checked by the engine at launch; nothing cleared.");});}
    public static void CompileShaders(ViSettings s,Action<string> progress){WithEngine(()=>Launch(s,progress,true));}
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
        string path = settings.GamePath;
        if (!String.IsNullOrEmpty(path) && Directory.Exists(path)) path = Path.Combine(path, TitleExe);
        if (String.IsNullOrWhiteSpace(path) || !File.Exists(path) ||
            !String.Equals(Path.GetFileName(path), TitleExe, StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("Select the folder containing " + TitleExe + " in VI-Settings.exe.");
        return Path.GetFullPath(path);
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
