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
        Toggle("VICTORY_FULLSCREEN", "Borderless fullscreen", "Display", true, false, "Applies at the next game start."),
        new ViOptionSpec("VICTORY_DLSS_PRESET", "DLSS model", "Display", "default", "default",
            "The requested model is used when DLSS upscaling is active; SDK support varies.",
            "default","Default","k","K","j","J","m","M","l","L"),
        new ViOptionSpec("VICTORY_MOUSE_CAPTURE", "Mouse capture", "Input", "auto", "auto",
            "Auto captures the mouse in mouse/keyboard mode. Off releases it and disables captured-mouse camera control.",
            "auto","Auto","1","On","0","Off"),
        Toggle("VICTORY_IME_ENGLISH", "English keyboard layout", "Input", false, false,
            "Selects the installed en-US keyboard layout on the game window's thread."),
        new ViOptionSpec("VICTORY_AMBIENT", "Light estimate", "Lighting", "0.8", "0",
            "Approximate indirect lighting; Off removes this estimate.",
            "0.8","0.8 (default)","1","1.0","0.5","0.5","0","Off"),
        Toggle("VICTORY_AMBIENT_SPECULAR","Reflection estimate","Lighting",true,false,"Approximate reflections where the ray-tracing path is unavailable."),
        new ViOptionSpec("VICTORY_AMBIENT_AIR","Fog cap","Lighting","1.5","0","Limits fog scatter relative to the surrounding light.",
            "1.5","1.5 (default)","1","1.0","2","2.0","0","None"),
        Toggle("VICTORY_WATER_LIGHT","Water lighting correction","Lighting",true,true,"Controls the engine's corrected water pipeline; applies before preparation."),
        new ViOptionSpec("VICTORY_LEAVE_OUT","Heat haze / decal passes","Compatibility","02384a60fda6f2d0,731a39171b568298","",
            "Compatibility mode omits two known problematic passes. Original passes may smear or slow down.",
            "02384a60fda6f2d0,731a39171b568298","Compatibility (default)","","Original (experimental)"),
        Toggle("VICTORY_EARLY_DEPTH","Early depth test","Performance",true,false,"Preserves supported early-depth tests during shader translation. Cache keys follow the choice."),
        Toggle("VICTORY_WC_NO_BACK","Skip large copy-backs","Performance",true,false,"Keep large eligible write-combined GPU writes on the card. Off uses the conservative copy-back path."),
        new ViOptionSpec("VICTORY_SOFT_VIEWS","Deferred memory views","Compatibility","copies","0","Use soft copy views to reduce mapping stalls; Off uses normal mapping.",
            "copies","Copy views (default)","0","Off"),
        Toggle("VICTORY_TEXTURE_NO_WAIT","Nonblocking texture reads","Performance",true,false,"Off waits for mapped texture bytes; may reduce corruption at the cost of stalls."),
        Stage("VICTORY_RELAY","GPU relay","Experimental GPU relay stages; compare for visual defects and frame pacing."),
        Stage("VICTORY_CARD_STEPS","GPU copy steps","Selects the GPU-assisted copy/fill submission stage."),
        Stage("VICTORY_INDIRECT_BATCH","Indirect batching","Selects how indirect argument batches are combined."),
        new ViOptionSpec("VICTORY_CARD_BUFFERS_MIN_KB","GPU compare threshold","Performance","64","64","Minimum size for eligible GPU buffer comparisons.",
            "64","64 KB (default)","1024","1024 KB"),
        Toggle("VICTORY_PORT_CONSTANTS","In-place constant heap","Compatibility",false,false,"Experimental: use the existing constant-heap in-place path; may affect correctness."),
        Toggle("VICTORY_THIN","Thin command lists","Performance",true,false,"Parallel recording of title command lists; disable for compatibility testing."),
        new ViOptionSpec("VICTORY_JOIN_PARTS","Join submission parts","Performance","8","1","Maximum parts per combined submission.",
            "8","8 (default)","1","1 (Off)"),
        Toggle("VICTORY_ASYNC_SUBMIT","Async submit without Thin","Performance",false,false,"Thin already uses asynchronous submission. With Thin off, async is required for frame generation."),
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

internal static class ViRuntime
{
    private const string TitleExe = "game_scarlett_master.exe";
    private static readonly string Root = AppDomain.CurrentDomain.BaseDirectory;
    private static readonly string Roaming = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
    private static readonly string Local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
    private static readonly string ConfigPath = Path.Combine(Roaming, "VI", "runtime-launcher.json");
    private static readonly string LegacyConfig = Path.Combine(Roaming, "VIsion", "settings.json");
    private static readonly string LegacyHome = Path.Combine(Local, "victory");
    private static readonly string LocalHome = Path.Combine(Local, "VI", "runtime");
    private static readonly Regex ShaderSummary = new Regex(@"^(\d+) shaders in the cache, (\d+) do not translate,");
    private static readonly Regex ShaderCacheEntry = new Regex(@"^[0-9a-f]{2}[\\/][0-9a-f]{62}$");
    private static readonly Regex PipelineSummary = new Regex(@"^\d+ made in .* \((\d+) have no host pipeline, (\d+) ended their process\);");
    private static readonly Regex LibrarySummary = new Regex(@"^(\d+) of (\d+) in the pipeline library in ");
    private static readonly Regex WaterSummary = new Regex(@"^Water pipeline preparation checked (\d+) local entries\.$");
    internal static readonly Regex PreparationProgress = new Regex(
        @"^\s*(\d+)\s+of\s+(\d+)(?:\s+in the (?:pipeline )?library)?(?:\s*[, ]|$)",
        RegexOptions.CultureInvariant);
    private static readonly char[] InvalidConsoleArg = { '\r', '\n', '\0' };

    public static string LogsDirectory { get { return Path.Combine(RuntimeHome, "logs"); } }

    public static string EnginePath { get { return Path.Combine(Root, "VI-Runtime", "VI-Engine.exe"); } }

    private static string WaterCompilerPath { get { return Path.Combine(Root, "VI-Runtime", "VI-Water-Compiler.exe"); } }

    private static string RuntimeHome
    {
        get
        {
            string configured = Environment.GetEnvironmentVariable("VICTORY_HOME");
            if (String.IsNullOrWhiteSpace(configured)) configured = Environment.GetEnvironmentVariable("VI_HOME");
            if (!String.IsNullOrWhiteSpace(configured)) return Path.GetFullPath(configured);
            // existing installs keep the live engine's F1 settings, saves, SDKs and shader cache.
            return File.Exists(LegacyConfig) && Directory.Exists(LegacyHome) ? LegacyHome : LocalHome;
        }
    }

    private static Dictionary<string, object> ReadObject(string path)
    {
        return new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(File.ReadAllText(path));
    }

    private static T Value<T>(Dictionary<string, object> obj, string key, T fallback)
    {
        object value;
        return obj != null && obj.TryGetValue(key, out value) && value is T ? (T)value : fallback;
    }

    public static ViSettings Load()
    {
        ViSettings settings = new ViSettings();
        if (File.Exists(ConfigPath))
            settings = new JavaScriptSerializer().Deserialize<ViSettings>(File.ReadAllText(ConfigPath)) ?? settings;
        else if (File.Exists(LegacyConfig))
        {
            var legacy = ReadObject(LegacyConfig);
            var engine = Value<Dictionary<string, object>>(legacy, "engine", null);
            var startup = Value<Dictionary<string, object>>(legacy, "startup", null);
            var folder = Value<string>(legacy, "game_dir", null);
            if (!String.IsNullOrWhiteSpace(folder)) settings.GamePath = Path.Combine(folder, TitleExe);
            settings.Profile = Value(engine, "profile", settings.Profile);
            settings.Dlss = Value(engine, "dlss", settings.Dlss);
            settings.Framegen = Value(engine, "framegen", settings.Framegen);
            settings.Fps = Value(engine, "fps", settings.Fps);
            settings.CloseOnLaunch = Value(startup, "close_on_launch", settings.CloseOnLaunch);
            settings.FocusPlayOnStart = Value(startup, "focus_play_on_start", settings.FocusPlayOnStart);
            settings.RevalidateGameDirectory = Value(startup, "revalidate_game_dir", settings.RevalidateGameDirectory);
            settings.Resolution = settings.Profile == "series-x" ? "1440" : "1080";
        }
        string nearby = Path.Combine(Root, TitleExe);
        if (!File.Exists(ConfigPath) && File.Exists(nearby)) settings.GamePath = nearby;
        if (String.IsNullOrEmpty(settings.GamePath))
        {
            string pathFile = Path.Combine(Root, "game-path.txt");
            if (File.Exists(pathFile)) settings.GamePath = File.ReadAllText(pathFile).Trim();
        }
        var live = ReadLiveMenuSettings();
        int n;
        if (live.TryGetValue("VICTORY_VI_MOUSE_PERCENT", out n)) settings.MouseSensitivity = Math.Max(25, Math.Min(n, 650));
        if (live.TryGetValue("VICTORY_VI_AIM_PERCENT", out n)) settings.MouseAimSensitivity = Math.Max(10, Math.Min(n, 200));
        if (live.ContainsKey("VICTORY_VI_PANEL_FG") && live.TryGetValue("VICTORY_MENU_FRAMEGEN", out n))
            settings.Framegen = n >= 2 && n <= 6 ? n : 0;
        settings.AdvancedOptions = NormalizeAdvanced(settings.AdvancedOptions, ReadMenuValues());
        if (OlderRtx && String.Equals(settings.FramegenType, "dlss", StringComparison.OrdinalIgnoreCase))
            settings.FramegenType = "auto";
        return settings;
    }

    private static Dictionary<string, string> ReadMenuValues()
    {
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        try {
            foreach (string line in File.ReadAllLines(Path.Combine(RuntimeHome, "victory-settings.txt"), Encoding.UTF8)) {
                int i = line.IndexOf('=');
                if (i > 0) result[line.Substring(0,i).Trim()] = line.Substring(i+1).Trim();
            }
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
        return result;
    }

    internal static Dictionary<string, string> NormalizeAdvanced(Dictionary<string, string> choices,
        Dictionary<string, string> legacy = null)
    {
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var spec in ViOptionSpec.All) {
            string value;
            if (choices != null && choices.TryGetValue(spec.Key, out value)) result[spec.Key] = spec.Normalize(value, false);
            else if (legacy != null && legacy.TryGetValue(spec.Key, out value)) result[spec.Key] = spec.Normalize(value, true);
            else result[spec.Key] = spec.Default;
        }
        return result;
    }

    internal static Dictionary<string, string> EffectiveAdvanced(ViSettings settings)
    {
        var values = NormalizeAdvanced(settings.AdvancedOptions);
        if (values["VICTORY_MOUSE_CAPTURE"] == "auto") values["VICTORY_MOUSE_CAPTURE"] = settings.MouseKeyboard ? "1" : "0";
        if (SupportsFramegen(settings.Resolution, settings.Dlss) && (settings.Framegen >= 2 || settings.FramegenReady)
            && values["VICTORY_THIN"] == "0")
            values["VICTORY_ASYNC_SUBMIT"] = "1";
        // Only enable the new optimizer/Opus path by default on the measured profile.
        bool measuredPerf = settings.Profile == "series-s" && settings.Resolution == "1080" &&
            settings.Dlss == "quality" && settings.Framegen == 0 && !settings.FramegenReady &&
            Regex.IsMatch(GpuName, @"\bRTX\s+3080\b", RegexOptions.IgnoreCase);
        values["VICTORY_SHADER_OPT"] = measuredPerf ? "831" : "63";
        values["VICTORY_APU_ASYNC"] = measuredPerf ? "1" : "0";
        values["VICTORY_DSTORAGE_ORDER"] = measuredPerf ? "oldest" : "fair";
        values["VICTORY_DSP_ASYNC"] = "0";
        return values;
    }

    private static string DetectGpu()
    {
        // Informational only: the Rust resolver makes the authoritative
        // decision using the DXGI adapter actually selected for the title.
        try {
            var names = new List<string>();
            using (var searcher = new ManagementObjectSearcher("root\\CIMV2", "SELECT Name FROM Win32_VideoController"))
            {
                searcher.Options.Timeout = TimeSpan.FromSeconds(2);
                using (var found = searcher.Get()) foreach (ManagementObject item in found)
                    using (item) { string name = item["Name"] as string; if (!String.IsNullOrWhiteSpace(name)) names.Add(name); }
            }
            string selected = Environment.GetEnvironmentVariable("VICTORY_ADAPTER");
            if (!String.IsNullOrWhiteSpace(selected)) {
                var matching = names.Where(n => n.IndexOf(selected, StringComparison.OrdinalIgnoreCase) >= 0).ToArray();
                if (matching.Length == 1) return matching[0];
            }
            // If several GPUs are present we cannot claim which one DXGI chose.
            return names.Count == 1 ? names[0] : "";
        } catch (Exception) { return ""; }
    }

    private static readonly Lazy<string> Gpu = new Lazy<string>(DetectGpu);
    internal static string GpuName { get { return Gpu.Value; } }
    internal static bool OlderRtx { get { return Regex.IsMatch(GpuName, @"\bRTX\s+(20|30)\d{2}\b", RegexOptions.IgnoreCase); } }
    internal static bool MultiFrameGpu { get { return Regex.IsMatch(GpuName, @"\bRTX\s+50\d{2}\b", RegexOptions.IgnoreCase); } }
    internal static bool NativeDlssFg { get { return Regex.IsMatch(GpuName, @"\bRTX\s+(40|50)\d{2}\b|\bRTX.*\b(Ada|Blackwell)\b", RegexOptions.IgnoreCase); } }

    private static Dictionary<string, int> ReadLiveMenuSettings()
    {
        var result = new Dictionary<string, int>(StringComparer.Ordinal);
        try {
            string path = Path.Combine(RuntimeHome, "victory-settings.txt");
            foreach (string line in File.ReadAllLines(path, Encoding.UTF8)) {
                int i = line.IndexOf('='), value;
                if (i > 0 && Int32.TryParse(line.Substring(i + 1).Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out value))
                    result[line.Substring(0, i).Trim()] = value;
            }
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        return result;
    }

    private static void SyncLiveMenuSettings(ViSettings settings)
    {
        string path = Path.Combine(RuntimeHome, "victory-settings.txt");
        var old = ReadLiveMenuSettings();
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        if (old.ContainsKey("VICTORY_VI_MOUSE_PERCENT") && settings.MouseSensitivity.HasValue)
            values["VICTORY_VI_MOUSE_PERCENT"] = Math.Max(25, Math.Min(settings.MouseSensitivity.Value, 650)).ToString(CultureInfo.InvariantCulture);
        if (old.ContainsKey("VICTORY_VI_AIM_PERCENT") && settings.MouseAimSensitivity.HasValue)
            values["VICTORY_VI_AIM_PERCENT"] = Math.Max(10, Math.Min(settings.MouseAimSensitivity.Value, 200)).ToString(CultureInfo.InvariantCulture);
        if (old.ContainsKey("VICTORY_VI_PANEL_FG"))
            values["VICTORY_MENU_FRAMEGEN"] = settings.Framegen.ToString(CultureInfo.InvariantCulture);
        foreach (string key in values.Keys.ToList()) { int n; if (old.TryGetValue(key, out n) && n.ToString(CultureInfo.InvariantCulture) == values[key]) values.Remove(key); }
        if (values.Count == 0) return;
        var lines = File.ReadAllLines(path, Encoding.UTF8).Where(line => {
            int i = line.IndexOf('=');
            return i <= 0 || !values.ContainsKey(line.Substring(0, i).Trim());
        }).ToList();
        lines.AddRange(values.Select(kv => kv.Key + "=" + kv.Value));
        WriteAtomic(path, String.Join("\r\n", lines) + "\r\n");
    }

    public static void Save(ViSettings settings)
    {
        // Do not race an in-game F1 write with a stale launcher form.
        var games = Process.GetProcessesByName("VI-Engine");
        bool running = games.Length != 0;
        foreach (var game in games) game.Dispose();
        if (running) throw new InvalidOperationException("Close the game before saving startup settings. Use F1 for live controls.");
        settings.AdvancedOptions = NormalizeAdvanced(settings.AdvancedOptions);
        WriteAtomic(ConfigPath, new JavaScriptSerializer().Serialize(settings));
        SyncLiveMenuSettings(settings);
    }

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

    public static string EffectiveCache(ViSettings settings)
    {
        string folder = settings.CacheDirectory;
        if (String.IsNullOrWhiteSpace(folder)) folder = Environment.GetEnvironmentVariable("VICTORY_CACHE_DIR");
        if (String.IsNullOrWhiteSpace(folder)) folder = Environment.GetEnvironmentVariable("VI_CACHE_DIR");
        if (String.IsNullOrWhiteSpace(folder))
        {
            string home = RuntimeHome;
            folder = String.Equals(home, LocalHome, StringComparison.OrdinalIgnoreCase)
                ? Path.Combine(Path.GetDirectoryName(Game(settings)), "VI-Cache")
                : Path.Combine(home, "cache");
        }
        return Path.GetFullPath(folder);
    }

    private static string Quote(string arg)
    {
        if (arg.IndexOfAny(InvalidConsoleArg) >= 0) throw new ArgumentException("Invalid path or argument.");
        return "\"" + Regex.Replace(arg, "(\\\\*)(\"|$)", match =>
            match.Groups[1].Value + match.Groups[1].Value +
            (match.Groups[2].Length == 0 ? "" : "\\\"")) + "\"";
    }

    private static bool Uses720Output(ViSettings settings)
    {
        return settings.Profile == "series-s" && settings.Resolution == "s-720";
    }

    internal static bool SupportsFramegen(string resolution, string upscaler)
    {
        // This engine's FSR/DLSS FG paths both depend on DLSS upscaling.
        return upscaler != "off" && (resolution != "s-720" || upscaler == "quality" ||
            upscaler == "balanced" || upscaler == "performance");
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

    private static HashSet<string> EngineMenuKeys()
    {
        var keys = new HashSet<string>(StringComparer.Ordinal);
        try
        {
            string path = Path.Combine(RuntimeHome, "victory-settings.txt");
            string text = new UTF8Encoding(false, true).GetString(File.ReadAllBytes(path)).TrimStart('\ufeff');
            foreach (string line in text.Split('\n'))
            {
                int equals = line.IndexOf('=');
                if (equals > 0) keys.Add(line.Substring(0, equals).Trim());
            }
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        catch (DecoderFallbackException) { }
        return keys;
    }

    private static IEnumerable<string> PlayArgs(ViSettings settings)
    {
        yield return "play";
        yield return Game(settings);
        bool output720 = Uses720Output(settings);
        if (settings.Profile == "series-s" && settings.Resolution == "s-1440")
            yield return "--s-1440";
        else if (settings.Profile == "series-s") yield return "--series-s";
        yield return "--res";
        yield return settings.Resolution == "4k" || settings.Resolution == "1080to1440"
            ? settings.Resolution : "1440";
        yield return "--dlss";
        yield return settings.Dlss;
        bool supportsFramegen = SupportsFramegen(settings.Resolution, settings.Dlss);
        if (supportsFramegen && settings.Framegen >= 2 && settings.Framegen <= 6)
        {
            yield return "--framegen";
            yield return settings.Framegen.ToString(CultureInfo.InvariantCulture);
        }
        if (supportsFramegen && settings.FramegenReady && settings.Dlss != "off")
            yield return "--framegen-ready";
        yield return "--fg-type";
        yield return settings.FramegenType;
        yield return "--set";
        yield return "VI_LAUNCHER_OWNS_GRAPHICS=1";
        // The FSR callback alone consumes this switch. It is not a shader
        // translation option, so changing it does not invalidate a warm cache.
        // Explicit zero also wins over a stale shell environment setting.
        yield return "--set";
        yield return settings.Ghosting ? "VI_FSR_VEHICLE_GUARD=1" : "VI_FSR_VEHICLE_GUARD=0";
        yield return "--fps";
        yield return Math.Max(1, Math.Min(settings.Fps, 1000)).ToString(CultureInfo.InvariantCulture);
        // Four helpers reduced the native-frame tail on the measured 20-thread Alder Lake configuration.
        string processor = Environment.GetEnvironmentVariable("PROCESSOR_IDENTIFIER") ?? "";
        if (settings.Framegen == 0 && Environment.ProcessorCount == 20 &&
            processor.IndexOf("Family 6 Model 151", StringComparison.OrdinalIgnoreCase) >= 0)
        {
            yield return "--set";
            yield return "VICTORY_WIDE_THREADS=4";
            yield return "--set";
            yield return "VI_WIDE_THREADS=4";
        }
        // the engine checks the selected adapter and graphics settings on each start.
        yield return "--set";
        yield return "VI_TEXTURE_TARGET_RESERVE=1";
        bool measuredNative = settings.Profile == "series-s" && settings.Resolution == "1080" &&
            settings.Dlss == "quality" && settings.Framegen == 0;
#if ALDER_LAKE_DX12
        bool measuredDx12 = measuredNative && !settings.FramegenReady;
        if (measuredDx12)
        {
            // the alder lake dx12 engine averaged 24.18 and 23.51 fps with these switches.
            yield return "--no-framegen-ready";
            foreach (string value in new[] {
                "VI_ALIAS_DIRECT_COPY=1", "VI_SCOPED_INDIRECT_BATCH=1", "VI_BATCH_DYNAMIC_RELEASE=1",
                "VI_GRAPHICS_ROOT_WORDS=1", "VI_SCRATCH_PRE_RESIDENT=1", "VI_SCRATCH_RIGHTSIZE=1",
                "VI_READ_ONLY_DEPTH_TWIN=1", "VI_JOIN_WRITES_CACHE=1", "VI_CARD_HOLDER_INDEX=1",
                "VI_SEND_OVERLAP_RECORD=1", "VI_CARD_COMPARE_WAVE_FOLD=1",
                "VICTORY_THIN_THREADS=4", "VICTORY_WIDE_THREADS=4",
                "VICTORY_STREAMLINE_PRESENT=1", "VI_STREAMLINE_FSR_PRESENT=0",
                "VICTORY_TEXTURE_ROOM_PERCENT=86",
                // the saved in-game menu can override the command-line frame generation choice.
                "VICTORY_FRAMEGEN=0", "VICTORY_FSR_FRAMEGEN=0", "VICTORY_FRAMEGEN_X=0",
                "VICTORY_MENU_FRAMEGEN=0"
            })
            {
                yield return "--set";
                yield return value;
            }
        }
#endif
        // the split texture heaps and the 2 gib target reserve kept the tested series s route populated.
        yield return "--set";
        yield return "VICTORY_POOL_SMALL=1";
        yield return "--set";
        yield return "VI_POOL_SMALL=1";
        // The 1080p Series S render targets settle below 2 GiB even with FSR FG.
        // FG already retains its separate 80-percent VRAM admission limit.
        if (measuredNative || (settings.Profile == "series-s" && settings.Resolution == "1080" && settings.Dlss == "quality" && OlderRtx))
        {
            yield return "--set";
            yield return "VICTORY_CARD_ROOM_FOR_TARGETS_MB=2048";
            yield return "--set";
            yield return "VI_CARD_ROOM_FOR_TARGETS_MB=2048";
        }
        if (measuredNative)
        {
            yield return "--set";
            yield return "VICTORY_PLACED_READS=0";
            yield return "--set";
            yield return "VI_PLACED_READS=0";
        }
        yield return "--set";
        yield return "VI_TEXTURE_SPLIT_SMALL=1";
        yield return "--set";
        yield return "VI_TEXTURE_SPAN_EXACT_HEAD=1";
        yield return "--set";
        yield return "VI_TEXTURE_POOL_FAST_COUNT=1";
        // Use the same capped free-pool credit for admission and idle eviction.
        // Otherwise new textures wait while the sweep keeps old copies for ten minutes.
        foreach (string optimization in new[] { "VI_TABLE_SAME=1", "VI_TEXTURE_CATCHUP_HEADROOM=1", "VI_HEAP_SLOT_MASK=1",
            "VI_TEXTURE_ROOM_RECOVERY=1", "VICTORY_TEXTURE_SOFT_MB=3000", "VICTORY_SLOT_EVICT=1",
            "VICTORY_ALLOCATOR_TRIM=1", "VICTORY_TEXTURE_STAGE_MS=24", "VICTORY_TEXTURE_CATCHUP=1", "VICTORY_HEAP_TWIN=1", "VICTORY_PAGE_BUFFERS=3" })
        {
            yield return "--set";
            yield return optimization;
        }
        yield return "--set";
        yield return "VI_FG_WARMUP_ACTUAL_BACKEND=1";
        yield return "--set";
        yield return "VI_WINDOW_BRAND=1";
        if (supportsFramegen && (settings.Framegen >= 2 || settings.FramegenReady) && settings.FramegenType != "dlss")
        {
            yield return "--set";
            yield return "VI_STREAMLINE_FSR_PRESENT=1";
            yield return "--set";
            yield return "VICTORY_STREAMLINE_PRESENT=1";
        }
        yield return "--set";
        yield return "VI_FRAMEGEN_HOTKEY=F2";
        yield return "--set";
        yield return "VI_LIVE_PANEL=1";
        if (output720)
        {
            yield return "--set";
            yield return "VI_OUTPUT_720P=1";
        }
        if (settings.MouseKeyboard)
        {
            yield return "--set";
            yield return "VI_MOUSE_KEYBOARD=1";
            // Cursor sampling keeps mouse look working if raw input never
            // reaches the focused presentation window. Preserve key bindings.
            foreach (string value in new[] {
                "VI_MOUSE_CURSOR_MOTION=1",
                "VICTORY_MOUSE_LOOK=1", "VICTORY_MOUSE_WARP=1"
            })
            {
                yield return "--set";
                yield return value;
            }
            if (settings.MouseBindings != null)
            {
                yield return "--set";
                yield return "VI_MOUSE_KEYBOARD_BINDINGS=" + EncodeMouseBindings(settings.MouseBindings);
            }
            // an explicit launcher choice takes precedence over the engine settings file.
            var menuKeys = EngineMenuKeys();
            if (settings.MouseSensitivity.HasValue || !menuKeys.Contains("VICTORY_MOUSE_LOOK_SPEED"))
            {
                int percent = Math.Max(25, Math.Min(settings.MouseSensitivity ?? 100, 650));
                int speed = (int)Math.Round(65000.0 / percent);
                yield return "--set";
                yield return "VICTORY_MOUSE_LOOK_SPEED=" + speed.ToString(CultureInfo.InvariantCulture);
            }
            if (!menuKeys.Contains("VICTORY_MOUSE_LOOK_BANK"))
            {
                yield return "--set";
                yield return "VICTORY_MOUSE_LOOK_BANK=110";
            }
            if (settings.MouseAimSensitivity.HasValue)
            {
                int percent = Math.Max(10, Math.Min(settings.MouseAimSensitivity.Value, 200));
                yield return "--set";
                yield return "VI_MOUSE_AIM_SENSITIVITY=" + percent.ToString(CultureInfo.InvariantCulture);
            }
        }
        if (settings.NightFill)
        {
            yield return "--set";
#if ALDER_LAKE_DX12
            yield return measuredDx12 ? "VI_AMBIENT_NIGHT_FILL=0.1" : "VI_AMBIENT_NIGHT_FILL=0.075";
#else
            yield return "VI_AMBIENT_NIGHT_FILL=0.075";
#endif
        }
        // Explicit startup options go last, after all profile optimizations.
        foreach (var choice in EffectiveAdvanced(settings).OrderBy(kv => kv.Key, StringComparer.Ordinal))
        {
            yield return "--set";
            yield return choice.Key + "=" + choice.Value;
        }
        // Keep the installed build's in-game warm-up. It marks this engine hash after the
        // first completed warm run, then restarts itself with these exact game options.
    }

    private static ProcessStartInfo StartInfo(ViSettings settings, IEnumerable<string> args, bool capture, bool water = false)
    {
#if ALDER_LAKE_DX12
        // the packaged engine uses LLVM's alderlake instruction target for the entire executable.
        string cpu = Registry.GetValue(@"HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "Identifier", "") as string ?? "";
        if (!cpu.StartsWith("Intel64 Family 6 Model 151 ", StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("This DX12 package requires Intel Alder Lake (family 6, model 151). Use the standard VI Windows package on this PC.");
#endif
        if (!File.Exists(EnginePath)) throw new FileNotFoundException("Missing VI runtime. Extract the complete VI release.", EnginePath);
        var commandArgs = args.ToArray();
        var info = new ProcessStartInfo(EnginePath)
        {
            Arguments = String.Join(" ", commandArgs.Select(Quote)),
            WorkingDirectory = Path.GetDirectoryName(EnginePath),
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = capture,
            RedirectStandardError = capture,
        };
        // the launcher hides the engine console. prompts there cannot be answered.
        info.EnvironmentVariables["VI_LAUNCHER_NONINTERACTIVE"] = "1";
        info.EnvironmentVariables["VICTORY_HOME"] = RuntimeHome;
        info.EnvironmentVariables["VICTORY_CACHE_DIR"] = EffectiveCache(settings);
        info.EnvironmentVariables["VI_HOME"] = info.EnvironmentVariables["VICTORY_HOME"];
        info.EnvironmentVariables["VI_CACHE_DIR"] = info.EnvironmentVariables["VICTORY_CACHE_DIR"];
        info.EnvironmentVariables.Remove("VI_WATER_FOLD");
        info.EnvironmentVariables.Remove("VI_WATER_FOLD_DIR");
        info.EnvironmentVariables.Remove("VI_WATER_COMPILER");
        if (water)
        {
            info.EnvironmentVariables["VI_WATER_COMPILER"] = WaterCompilerPath;
            info.EnvironmentVariables["VI_WATER_FOLD"] = "1";
        }
        // Precompile and warm use the same shader-affecting switches as play.
        // Play resolves its arguments itself; preparation children inherit these.
        if (commandArgs.Length > 0 && (commandArgs[0] == "shaders" || commandArgs[0] == "preload" || commandArgs[0] == "prepare-water-fold"))
            foreach (var choice in EffectiveAdvanced(settings))
                info.EnvironmentVariables[choice.Key] = choice.Value;
        info.EnvironmentVariables.Remove("VICTORY_PRELOAD");
        info.EnvironmentVariables.Remove("VICTORY_LOG_FILE");
        return info;
    }

    private static void WithEngine(Action operation)
    {
        using (var mutex = new Mutex(false, @"Local\VI.Runtime.Launch"))
        {
            bool taken;
            try { taken = mutex.WaitOne(0); }
            catch (AbandonedMutexException) { taken = true; }
            if (!taken) throw new InvalidOperationException("VI is already launching or preparing the cache.");
            try
            {
                foreach (string name in new[] { "VI-Engine", "VIsionEngine", "vi-runtime" })
                {
                    var processes = Process.GetProcessesByName(name);
                    foreach (var process in processes) process.Dispose();
                    if (processes.Length != 0)
                        throw new InvalidOperationException("Close the current game or shader preparation first.");
                }
                operation();
            }
            finally { mutex.ReleaseMutex(); }
        }
    }

    public static void Play(ViSettings settings, Action<string> progress)
    {
        WithEngine(() =>
        {
            RunPreparation(settings, "preload", false, progress);
            EnsureSdk(settings, progress);
            bool water = PrepareWater(settings, progress);
            if (progress != null) progress("Starting the game…");
            using (Process process = Process.Start(StartInfo(settings, PlayArgs(settings), false, water))) { }
        });
    }

    private static bool PrepareWater(ViSettings settings, Action<string> progress)
    {
        if (EffectiveAdvanced(settings)["VICTORY_WATER_LIGHT"] == "0" || !File.Exists(WaterCompilerPath)) return false;
        try
        {
            int ready = 0;
            RunCommand(settings, new[] { "prepare-water-fold" }, progress, line =>
            {
                Match summary = WaterSummary.Match(line);
                if (summary.Success) ready = Count(summary, 1);
            }, true);
            return ready >= 2;
        }
        catch (InvalidOperationException exception)
        {
            if (progress != null) progress("Using standard water lighting. " + exception.Message);
            return false;
        }
    }

    private static string NewCaptureFolder()
    {
        string documents = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
        string folder = Path.Combine(String.IsNullOrEmpty(documents) ? Local : documents,
            "VI Captures", DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff", CultureInfo.InvariantCulture));
        Directory.CreateDirectory(folder);
        return folder;
    }

    public static void PlayDiagnostics(ViSettings settings, Action<string> progress)
    {
        WithEngine(() =>
        {
            RunPreparation(settings, "preload", false, progress);
            EnsureSdk(settings, progress);
            bool water = PrepareWater(settings, progress);
            string folder = NewCaptureFolder();
            var capture = new[] { "--set", "VI_CAPTURE_HOTKEY=1", "--set", "VICTORY_CAPTURE=" + folder };
            var start = StartInfo(settings, PlayArgs(settings).Concat(capture), false, water);
            if (String.IsNullOrWhiteSpace(start.EnvironmentVariables["VICTORY_LOG"]))
                start.EnvironmentVariables["VICTORY_LOG"] = "info";
            using (Process process = Process.Start(start)) { }
            if (progress != null) progress("Press F12 to save render diagnostics to " + folder);
        });
    }

    public static void PlayCapture(ViSettings settings, Action<string> progress)
    {
        WithEngine(() =>
        {
            string renderDoc = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                "RenderDoc", "renderdoccmd.exe");
            if (!File.Exists(renderDoc))
                throw new InvalidOperationException("Install 64-bit RenderDoc in Program Files to capture frames.");
            RunPreparation(settings, "preload", false, progress);
            EnsureSdk(settings, progress);
            bool water = PrepareWater(settings, progress);

            string folder = NewCaptureFolder();
            // launch the engine itself so renderdoc is loaded before its first d3d12 device.
            var args = new[] { "capture", "--working-dir", Path.GetDirectoryName(EnginePath),
                "--capture-file", Path.Combine(folder, "VI"), "--opt-hook-children", EnginePath };
            var start = StartInfo(settings, args.Concat(PlayArgs(settings)), true, water);
            start.FileName = renderDoc;
            if (progress != null) progress("Starting with RenderDoc…");
            using (Process process = Process.Start(start))
            {
                // drain both streams while renderdoc waits for the target to be ready.
                var output = process.StandardOutput.ReadToEndAsync();
                var errors = process.StandardError.ReadToEndAsync();
                process.WaitForExit();
                string stdout = output.GetAwaiter().GetResult().Trim();
                string stderr = errors.GetAwaiter().GetResult().Trim();
                // renderdoccmd returns the target control id on a successful asynchronous launch.
                string ready = "Launched as ID " + process.ExitCode.ToString(CultureInfo.InvariantCulture);
                if (process.ExitCode <= 0 || !stderr.Split('\n').Any(line => line.Trim() == ready))
                    throw new InvalidOperationException("RenderDoc could not start VI (code " + process.ExitCode + ").\n\n" +
                        (stderr.Length > 0 ? stderr : stdout));
            }
            if (progress != null) progress("Press F12 to capture a frame. Files go to " + folder);
        });
    }

    public static void Prepare(ViSettings settings, Action<string> progress, bool refresh)
    {
        WithEngine(() =>
        {
            RunPreparation(settings, "preload", refresh, progress);
            PrepareWater(settings, progress);
        });
    }

    public static void CompileShaders(ViSettings settings, Action<string> progress)
    {
        WithEngine(() => RunPreparation(settings, "shaders", false, progress));
    }

    public static string SavesFolder(ViSettings settings)
    {
        return Path.Combine(Path.GetDirectoryName(Game(settings)), "Saves");
    }

    public static void ExportSave(ViSettings settings, Action<string> progress)
    {
        WithEngine(() => RunCommand(settings, new[] { "save-export", Game(settings) }, progress, line => {
            if (line.StartsWith("Save exported:", StringComparison.Ordinal) && progress != null) progress(line);
        }));
    }

    public static void ImportSave(ViSettings settings, string archive, Action<string> progress)
    {
        WithEngine(() => RunCommand(settings, new[] { "save-import", Game(settings), Path.GetFullPath(archive) }, progress, null));
    }

    private static void EnsureSdk(ViSettings settings, Action<string> progress)
    {
        string path = RuntimeHome;
        var engineDir = Path.GetDirectoryName(EnginePath);
        var streamline = Path.Combine("nvidia-sdk", "Streamline", "bin", "x64", "sl.interposer.dll");
        if (settings.Dlss != "off" &&
            !File.Exists(Path.Combine(path, streamline)) &&
            !File.Exists(Path.Combine(engineDir, streamline)) &&
            !File.Exists(Path.Combine(engineDir, "sl.interposer.dll")))
            TryDownloadSdk(settings, "get-dlss", "NVIDIA DLSS", progress);
        const string fsr = "amd_fidelityfx_framegeneration_dx12.dll";
        if (SupportsFramegen(settings.Resolution, settings.Dlss) &&
            (settings.Framegen >= 2 || settings.FramegenReady && settings.Dlss != "off") &&
            (OlderRtx || settings.FramegenType == "fsr" || settings.FramegenType == "auto" && !NativeDlssFg) &&
            !File.Exists(Path.Combine(path, "amd-fidelityfx", fsr)) &&
            !File.Exists(Path.Combine(engineDir, "fidelityfx", fsr)) &&
            !File.Exists(Path.Combine(engineDir, fsr)))
            TryDownloadSdk(settings, "get-fsr", "AMD Frame Generation", progress);
    }

    private static void TryDownloadSdk(ViSettings settings, string command, string feature, Action<string> progress)
    {
        try { RunCommand(settings, new[] { command }, progress, null); }
        catch (InvalidOperationException error)
        {
            // the engine selects the available features at startup. keep the
            // user's choice so a later start can use the SDK once it is installed.
            if (progress != null) progress(feature + " is unavailable. " + error.Message);
        }
    }

    private sealed class PrepReceipt
    {
        public string Key { get; set; }
        public string SampleShader { get; set; }
        public int ShaderCount { get; set; }
        public int UnsupportedShaders { get; set; }
        public int LibraryCount { get; set; }
        public int LibraryCandidates { get; set; }
        public int NoHostPipelines { get; set; }
        public bool HadPipelineBook { get; set; }
    }

    private static string Stamp(string path)
    {
        var file = new FileInfo(path);
        if (!file.Exists) return "";
        return file.FullName.ToUpperInvariant() + "|" + file.Length + "|" + file.LastWriteTimeUtc.Ticks;
    }

    private static string DriverStamp()
    {
        var versions = new List<string>();
        try
        {
            using (var key = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"))
            {
                if (key != null)
                {
                    foreach (string sub in key.GetSubKeyNames().OrderBy(x => x, StringComparer.Ordinal))
                    {
                        if (sub.Length != 4 || !sub.All(Char.IsDigit)) continue;
                        try
                        {
                            using (var adapter = key.OpenSubKey(sub))
                            {
                                if (adapter == null) continue;
                                string version = adapter.GetValue("DriverVersion") as string;
                                if (!String.IsNullOrEmpty(version))
                                    versions.Add(adapter.GetValue("MatchingDeviceId") + ":" + version);
                            }
                        }
                        catch (System.Security.SecurityException) { }
                        catch (UnauthorizedAccessException) { }
                    }
                }
            }
        }
        catch (System.Security.SecurityException) { }
        catch (UnauthorizedAccessException) { }
        if (versions.Count == 0)
        {
            // The core runtime changes with driver/OS updates even under an account that
            // cannot enumerate GPU registry keys. Do not query or run the game for this.
            versions.Add(Stamp(Path.Combine(Environment.SystemDirectory, "D3D12Core.dll")));
            var driverStore = Path.Combine(Environment.SystemDirectory, "DriverStore", "FileRepository");
            if (Directory.Exists(driverStore))
                versions.Add(Directory.GetLastWriteTimeUtc(driverStore).Ticks.ToString(CultureInfo.InvariantCulture));
        }
        return Environment.OSVersion.VersionString + "|" + String.Join(";", versions);
    }

    private static string Key(ViSettings settings, string mode)
    {
        string env = String.Join(";", Environment.GetEnvironmentVariables().Keys.Cast<string>()
            .Where(k => k.StartsWith("VICTORY_", StringComparison.OrdinalIgnoreCase) &&
                        k != "VICTORY_PRELOAD" && k != "VICTORY_LOG_FILE" && k != "VICTORY_DATA_DIR")
            .OrderBy(k => k, StringComparer.OrdinalIgnoreCase)
            .Select(k => k + "=" + Environment.GetEnvironmentVariable(k)));
        string manifest = String.Join("\n", new[] {
            "vi-prep-2", mode, Stamp(Game(settings)), Stamp(EnginePath), EffectiveCache(settings),
            String.Join(";", EffectiveAdvanced(settings).OrderBy(kv => kv.Key, StringComparer.Ordinal).Select(kv => kv.Key + "=" + kv.Value)),
            DriverStamp(), settings.Profile, settings.Resolution, settings.Dlss, settings.FramegenType,
            settings.Framegen.ToString(CultureInfo.InvariantCulture),
            Stamp(Path.Combine(RuntimeHome, "victory-settings.txt")), env,
        });
        using (var sha = SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(manifest))).Replace("-", "");
    }

    private static string ReceiptPath(string cache, string mode, string key)
    {
        return Path.Combine(cache, ".vi-prepared", mode + "-" + key + ".json");
    }

    private static string Pipelines(string cache, string file)
    {
        return Path.Combine(cache, "pipelines", file);
    }

    private static bool HasData(string path)
    {
        var file = new FileInfo(path);
        return file.Exists && file.Length > 0;
    }

    private static bool IsPublishedShader(string folder, string path)
    {
        string prefix = folder + Path.DirectorySeparatorChar;
        path = Path.GetFullPath(path);
        return path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) &&
            ShaderCacheEntry.IsMatch(path.Substring(prefix.Length)) && HasData(path);
    }

    private static PrepReceipt ValidReceipt(string cache, string mode, string key)
    {
        try
        {
            string path = ReceiptPath(cache, mode, key);
            if (!File.Exists(path)) return null;
            var receipt = new JavaScriptSerializer().Deserialize<PrepReceipt>(File.ReadAllText(path));
            if (receipt == null || receipt.Key != key || receipt.ShaderCount <= 0 ||
                String.IsNullOrEmpty(receipt.SampleShader) ||
                !IsPublishedShader(Path.Combine(cache, "shaders"), receipt.SampleShader))
                return null;
            if (mode == "preload")
            {
                if (receipt.LibraryCount > 0 && !HasData(Pipelines(cache, "host-pipelines.bin"))) return null;
                if (HasData(Pipelines(cache, "known-pipelines.bin")) != receipt.HadPipelineBook) return null;
                if (receipt.LibraryCandidates > 0 && receipt.LibraryCount == 0) return null;
            }
            return receipt;
        }
        catch (IOException) { return null; }
        catch (ArgumentException) { return null; }
        catch (InvalidOperationException) { return null; }
    }

    public static bool IsPrepared(ViSettings settings)
    {
        try { return ValidReceipt(EffectiveCache(settings), "preload", Key(settings, "preload")) != null; }
        catch (InvalidOperationException) { return false; }
        catch (IOException) { return false; }
        catch (ArgumentException) { return false; }
    }

    private static int Count(Match match, int group)
    {
        return Int32.Parse(match.Groups[group].Value, CultureInfo.InvariantCulture);
    }

    private static void RunPreparation(ViSettings settings, string mode, bool refresh, Action<string> progress)
    {
        string cache = EffectiveCache(settings);
        string key = Key(settings, mode);
        if (!refresh && ValidReceipt(cache, mode, key) != null)
        {
            if (progress != null) progress("Using saved preparation.");
            return;
        }
        var result = new PrepReceipt { Key = key, ShaderCount = -1, LibraryCandidates = -1 };
        int crashed = 0;
        bool driverStage = false;
        result.HadPipelineBook = HasData(Pipelines(cache, "known-pipelines.bin"));
        string title = Path.GetDirectoryName(Game(settings));
        string logPath = RunCommand(settings, new[] { mode, title }, progress, line =>
        {
            Match summary = ShaderSummary.Match(line);
            if (summary.Success)
            {
                result.ShaderCount = Count(summary, 1);
                result.UnsupportedShaders = Count(summary, 2);
            }
            summary = PipelineSummary.Match(line);
            if (summary.Success)
            {
                result.NoHostPipelines = Count(summary, 1);
                crashed = Count(summary, 2);
                driverStage = true;
            }
            summary = LibrarySummary.Match(line);
            if (summary.Success)
            {
                result.LibraryCount = Count(summary, 1);
                result.LibraryCandidates = Count(summary, 2);
            }
        });
        string shaders = Path.Combine(cache, "shaders");
        if (result.ShaderCount < 0)
            throw new InvalidOperationException("The engine did not report a finished shader scan.\n\n" + logPath);
        if (result.ShaderCount == 0)
        {
            string message = result.UnsupportedShaders == 0 ? "No readable shaders were found in " + title + "." :
                "Shader preparation could not cache any of the " + result.UnsupportedShaders + " shaders it scanned in " + title + ".";
            throw new InvalidOperationException(message + "\n\n" + logPath);
        }
        if (Directory.Exists(shaders))
            result.SampleShader = Directory.EnumerateFiles(shaders, "*", SearchOption.AllDirectories)
                .FirstOrDefault(path => IsPublishedShader(shaders, path));
        if (result.SampleShader == null)
            throw new InvalidOperationException("The scan reported shaders but found no completed shader cache entries in " + shaders + ".\n\n" + logPath);
        if (mode == "preload" && (!driverStage || crashed > 0 || result.LibraryCandidates < 0 ||
            (result.LibraryCandidates > 0 && (result.LibraryCount <= 0 || !HasData(Pipelines(cache, "host-pipelines.bin"))))))
            throw new InvalidOperationException("The pipeline preparation did not finish. Its completed work is kept.\n\n" + logPath);
        // Zero previously seen PSOs is valid. Once gameplay creates the first book, warm it once.
        // Unsupported outcomes are recorded as counts and are never reported as built.
        WriteAtomic(ReceiptPath(cache, mode, key), new JavaScriptSerializer().Serialize(result));
        if (mode == "preload")
        {
            result.Key = Key(settings, "shaders");
            WriteAtomic(ReceiptPath(cache, "shaders", result.Key), new JavaScriptSerializer().Serialize(result));
        }
        if (progress != null)
            progress(result.UnsupportedShaders == 0 && result.NoHostPipelines == 0
                ? "Preparation saved." : "Preparation saved. Unsupported shaders and pipelines are listed in the log.");
    }

    private static string RunCommand(ViSettings settings, string[] args, Action<string> progress, Action<string> record, bool water = false)
    {
        string logDir = LogsDirectory;
        Directory.CreateDirectory(logDir);
        string logPath = Path.Combine(logDir, args[0] + "-" + DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff") + ".log");
        using (var writer = new StreamWriter(logPath, false, new UTF8Encoding(false)))
        using (var process = new Process { StartInfo = StartInfo(settings, args, true, water) })
        {
            writer.WriteLine(process.StartInfo.Arguments);
            writer.WriteLine("Cache: " + process.StartInfo.EnvironmentVariables["VICTORY_CACHE_DIR"]);
            var progressClock = Stopwatch.StartNew();
            bool unresolvedHost = false;
            DataReceivedEventHandler line = (sender, e) =>
            {
                if (e.Data == null) return;
                lock (writer)
                {
                    writer.WriteLine(e.Data);
                    unresolvedHost |= e.Data.IndexOf("could not resolve host", StringComparison.OrdinalIgnoreCase) >= 0 ||
                        e.Data.IndexOf("remote name could not be resolved", StringComparison.OrdinalIgnoreCase) >= 0;
                    if (record != null) record(e.Data);
                    bool stage = ShaderSummary.IsMatch(e.Data) || e.Data.Contains(" pipelines known, ") ||
                        PipelineSummary.IsMatch(e.Data) || e.Data.StartsWith("into the pipeline library: ", StringComparison.Ordinal) ||
                        LibrarySummary.IsMatch(e.Data) || e.Data.StartsWith("Downloading ", StringComparison.Ordinal);
                    if (stage || (progressClock.ElapsedMilliseconds >= 350 && PreparationProgress.IsMatch(e.Data)))
                    {
                        writer.Flush();
                        if (progress != null) progress(e.Data);
                        progressClock.Restart();
                    }
                }
            };
            process.OutputDataReceived += line;
            process.ErrorDataReceived += line;
            process.Start();
            process.BeginOutputReadLine();
            process.BeginErrorReadLine();
            process.WaitForExit();
            if (process.ExitCode != 0)
                throw new InvalidOperationException("VI " + args[0] + " exited with code " + process.ExitCode + "." +
                    (unresolvedHost ? " This PC could not resolve the download server's name." : "") + "\n\n" + logPath);
        }
        return logPath;
    }
}
