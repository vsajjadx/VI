using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Web.Script.Serialization;

internal static class NativeV2Harness
{
    private static void Check(bool condition, string name)
    {
        if (!condition) throw new Exception(name);
        Console.WriteLine("PASS " + name);
    }

    private static void Main()
    {
        string root = AppDomain.CurrentDomain.BaseDirectory;
        string metadata = Path.Combine(root, "VI-Native.json");
        File.WriteAllText(metadata, "{\"engine_family\":\"vi-native-v2\",\"shader_replacement_assets\":172}");
        string game = Path.Combine(root, "game_scarlett_master.exe");
        File.WriteAllText(game, "launcher fixture");
        string data = Path.Combine(root, "data");
        var launcher = typeof(ViLauncher).Assembly;
        Check(((AssemblyTitleAttribute)Attribute.GetCustomAttribute(launcher,typeof(AssemblyTitleAttribute))).Title=="VI Settings" &&
            ((AssemblyProductAttribute)Attribute.GetCustomAttribute(launcher,typeof(AssemblyProductAttribute))).Product=="VI" &&
            ViRuntime.EngineRuntimeName("current")=="Current VI" && ViRuntime.CurrentRuntime=="current",
            "uppercase VI display branding preserves engine selection keys");
        string cache = ViRuntime.NativeV2CacheDirectory(Path.Combine(root, "my-cache"));
        Check(ViRuntime.NativeV2 && ViRuntime.NativeMode, "explicit metadata selects second native adapter");
        Check(cache == Path.Combine(root,"cache-native-v2"),"new native cache namespace is separate");
        Check(ViRuntime.NativeV2Upscaler("dlaa","series-s")=="quality" &&
            ViRuntime.NativeV2Upscaler("fsr-native","series-s")=="fsr-quality" &&
            ViRuntime.NativeV2Upscaler("dlaa","series-x")=="dlaa","restrict full-resolution upscaler by console profile");
        Check(ViRuntime.NativeV2SettingsKey("object_detail_distance")=="lod_scale" &&
            ViRuntime.NativeV2SettingsKey("water_quality")=="water_quality","restore engine-specific setting name");
        Check(!ViRuntime.NativeOptionSupported("VI_COMPUTE_WAITS") &&
            ViRuntime.NativeOptionSupported("VI_NATIVE_object_detail_distance"),"keep unsupported experimental scheduling disabled");
        Check(ViRuntime.NativeOptionSupported("VI_PIPELINE_WAIT_MS") && ViRuntime.NativeV2PipelineWait("0")=="8" &&
            ViRuntime.NativeV2PipelineWait("16")=="8" && ViRuntime.NativeV2PipelineWait("2")=="2",
            "existing late graphics wait setting caps Current VI at 8 ms");

        var s = ViRuntime.Load();
        s.GamePath = game;
        s.Profile = "series-s";
        s.Dlss = "dlaa";
        s.Fps = 0;
        s.MouseKeyboard = false;
        s.AdvancedOptions["VI_FULLSCREEN"] = "0";
        s.AdvancedOptions["VI_PERF_SIZE"] = "2";
        s.AdvancedOptions["VI_DS_TRIGGERS"] = "0";
        s.AdvancedOptions["VI_DS_LIGHTBAR"] = "amber";
        s.AdvancedOptions["VI_DS_TRIGGER_STRENGTH"] = "weak";
        s.AdvancedOptions["VI_EXPOSURE"] = "+0.25";
        var ini = ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
        Check(ini["upscaler"]=="dlss" && ini["upscaler_mode"]=="quality" && ini["frame_rate"]=="0","engine INI accepts existing display and frame-rate settings");
        Check(ini["display_mode"]=="windowed" && !ini.ContainsKey("fullscreen") && !ini.ContainsKey("resolution"),"use the backend window mode and pass resolution at launch");
        Check(ViRuntime.NativeOptionSupported("VI_EXPOSURE") && ini["exposure"]=="+0.25",
            "keep the selected EV in settings.ini for F1");
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        start.EnvironmentVariables["LARP_DRIVE_BENCH"]="1";
        start.EnvironmentVariables["VI_EXIT_WHEN"]="stale";
        start.EnvironmentVariables["VI_EXPOSURE"]="+1.0";
        start.EnvironmentVariables["LARP_PIPELINE_WAIT_MS"]="500";
        string bindings=Path.Combine(data,"vi-bindings.ini");
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_DATA_DIR"]==data &&
            start.EnvironmentVariables["VI_CACHE_DIR"]==cache,
            "current saves retain their data root and shaders use the new cache");
        Check(start.EnvironmentVariables["VI_START_ACK"]==null &&
            start.EnvironmentVariables[ViRestart.Enabled]==null &&
            start.EnvironmentVariables["VI_PRESTART"]=="1" &&
            start.EnvironmentVariables["VI_RESOLUTION"]=="1920x1080" &&
            start.EnvironmentVariables["VI_PERF_OVERLAY"]=="full","launch keeps strict gate, resolution and HUD preferences");
        Check(start.EnvironmentVariables["VI_MNK"]=="0" &&
            start.EnvironmentVariables["VI_MNK_BINDINGS"]==bindings &&
            start.EnvironmentVariables["VI_NO_MODS"]=="1","mouse disabled explicitly and mutable bindings isolated");
        Check(start.EnvironmentVariables["VI_DS_TRIGGERS"]=="0" &&
            start.EnvironmentVariables["VI_DS_LIGHTBAR"]=="amber" &&
            start.EnvironmentVariables["VI_DS_TRIGGER_STRENGTH"]=="weak","restore native DualSense settings with supported environment keys");
        Check(start.EnvironmentVariables["LARP_DRIVE_BENCH"]==null &&
            start.EnvironmentVariables["VI_EXIT_WHEN"]==null,"remove inherited automation switches");
        Check(start.EnvironmentVariables["VI_EXPOSURE"]==null,"an inherited environment cannot freeze live exposure");
        Check(start.EnvironmentVariables["VI_PIPELINE_WAIT_MS"]=="8" &&
            start.EnvironmentVariables["LARP_PIPELINE_WAIT_MS"]==null,"Current VI Play defaults to the 8 ms renderer budget");
        s.AdvancedOptions["VI_PIPELINE_WAIT_MS"]="4";
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_PIPELINE_WAIT_MS"]=="4","preserve a lower explicit Play budget");
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings,true);
        Check(start.EnvironmentVariables["VI_PIPELINE_WAIT_MS"]==null && start.EnvironmentVariables["VI_PRESTART"]=="1",
            "Prepare does not use the bounded in-play wait budget");

        s.AdvancedOptions["VI_CONTROL_LAYOUT"]="native";
        s.AdvancedOptions["VI_WHEEL_MODE"]="native";
        s.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"]="1";
        s.NativeBindings["move_up"]="I";
        s.NativeBindings["dpad_right"]="none";
        s.NativeBindings["interact"]="E";
        var controls=ViRuntime.NativeV2BindingValues(s);
        Check(controls["MoveUp"]=="I" && controls["DpadRight"]=="E" &&
            controls["WheelWeaponSwitch"]=="0" && controls["KeyboardDriving"]=="1","native controls, driving and wheel choice use the new schema");
        ViNativeControls.ApplyProfile(s.NativeBindings,"classic");
        s.NativeBindings["flight_fire"]="none";
        controls=ViRuntime.NativeV2BindingValues(s);
        Check(controls["Walk"]=="G" && controls["Horn"]=="G" && controls["LeftStickDrag"]=="MOUSE4" &&
            controls["FlightYawLeft"]=="Q, NUM7" && controls["FlightFire"]=="none" && !controls.ContainsKey("AircraftYawLeft"),
            "native context bindings preserve the Classic layout and an explicit clear");
        s.AdvancedOptions["VI_CONTROL_LAYOUT"]="vi";
        Check(ViRuntime.NativeV2BindingValues(s)["FlightYawLeft"]=="none","Vi controller mapping clears native context bindings");

        string title = Path.Combine(data,"7952987A");
        Directory.CreateDirectory(title);
        string saved = Path.Combine(root,"vi-launcher.json");
        File.WriteAllText(saved,new JavaScriptSerializer().Serialize(s));
        File.SetLastWriteTimeUtc(saved,DateTime.UtcNow.AddSeconds(-5));
        string live = Path.Combine(title,"settings.ini");
        File.WriteAllText(live,"upscaler=dlss\nupscaler_mode=quality\ndisplay_mode=windowed\nexposure=0.5\n");
        File.WriteAllText(Path.Combine(data,"vi-live-settings.txt"),"VI_FULLSCREEN=1\n");
        File.WriteAllText(bindings,"VehicleAutoCenter=off\nKeyboardDriving=0\nPrompts=keys\n");
        var savedRequest = ViRuntime.Load();
        Check(savedRequest.Dlss=="dlaa","reload preserves requested DLAA when Series S used Quality");
        Check(savedRequest.AdvancedOptions["VI_FULLSCREEN"]=="0","native window preference wins over stale panel settings");
        Check(savedRequest.AdvancedOptions["VI_EXPOSURE"]=="+0.5","restore a live EV edit with canonical sign");
        Check(savedRequest.AdvancedOptions["VI_PROMPTS"]=="keyboard" &&
            savedRequest.AdvancedOptions["VI_NATIVE_CONTROL_vehicle_auto_center"]=="0" &&
            savedRequest.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"]=="0","F1 input choices survive another launch");
        File.WriteAllText(live,"upscaler=dlss\nupscaler_mode=balanced\n");
        Check(ViRuntime.Load().Dlss=="balanced","an actual native upscaler change is read back");
        TestFramegen(root,s,cache,bindings);
        TestRestart(root);
        Console.WriteLine("NATIVE_V2_TESTS_OK");
    }

    private static void TestFramegen(string root,ViSettings s,string cache,string bindings)
    {
        string bin=Path.Combine(root,"bin");
        string dlss=Path.Combine(bin,"dlss");
        string fsr=Path.Combine(bin,"fsr");
        Directory.CreateDirectory(dlss);
        Directory.CreateDirectory(fsr);
        File.WriteAllText(Path.Combine(dlss,"nvngx_dlss.dll"),"fixture inventory");
        File.WriteAllText(Path.Combine(fsr,"amd_fidelityfx_loader_dx12.dll"),"fixture inventory");
        File.WriteAllText(Path.Combine(fsr,"amd_fidelityfx_upscaler_dx12.dll"),"fixture inventory");

        s.Dlss="quality";
        s.FramegenType="fsr";
        s.Framegen=0;
        s.FramegenReady=true;
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_FG_HOTKEY"]=="0","FG hotkey requires an available generator");

        File.WriteAllText(Path.Combine(fsr,"amd_fidelityfx_framegeneration_dx12.dll"),"fixture inventory");
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        var ini=ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
        Check(ini["upscaler"]=="dlss" && ini["upscaler_mode"]=="quality" && ini["frame_generator"]=="fsr" &&
            ini["frame_generation"]=="off" && start.EnvironmentVariables["VI_FG_HOTKEY"]=="1" &&
            start.EnvironmentVariables["VI_FRAME_GENERATION"]==null,
            "DLSS Quality with FSR starts FG off and enables F2 without freezing the runtime setting");

        s.Framegen=2;
        s.FramegenReady=false;
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        ini=ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
        Check(ini["frame_generation"]=="2x" && start.EnvironmentVariables["VI_FG_HOTKEY"]=="0",
            "explicitly disabled F2 stays off even when startup FG is on");

        s.Framegen=0;
        s.FramegenReady=true;
        s.Dlss="fsr-quality";
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_FG_HOTKEY"]=="1","FSR upscaling also allows the FSR FG hotkey");
        s.Dlss="off";
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(s.FramegenReady && start.EnvironmentVariables["VI_FG_HOTKEY"]=="0",
            "stock upscaling gates F2 while preserving the saved hotkey preference");
    }

    private static void TestRestart(string root)
    {
        var receipt = new ViRestart();
        receipt.ObserveStdout("VI_RESTART_REQUESTED");
        receipt.ObserveStdout("VI_TITLE_STARTED");
        receipt.ObserveStdout("VI_PRESTART_UI_ACKNOWLEDGED");
        receipt.ObserveStdout("VI_PRESTART_RELEASE");
        Check(!receipt.Accepted(199, true, false, false), "restart requires acknowledgment and request in handoff order");
        receipt.ObserveStdout("VI_PRESTART_UI_ACKNOWLEDGED");
        Check(!receipt.Accepted(199, true, false, false), "exit 199 by itself is insufficient");
        receipt.ObserveStdout("VI_RESTART_REQUESTED");
        Check(receipt.Accepted(199, true, false, false) && !receipt.Accepted(1, true, false, false),
            "successful restart requires both the explicit request and exit 199");
        Check(!receipt.Accepted(199, false, false, false) && !receipt.Accepted(199, true, true, false) &&
            !receipt.Accepted(199, true, false, true), "standalone, discovery and Prepare cannot restart");

        string bin = Path.Combine(root, "bin");
        string runner = Path.Combine(bin, "VI-Runner.exe");
        string engine = Path.Combine(bin, "VI-Engine.exe");
        string log = Path.Combine(root, "logs", "vi-play-20261210-132306693.log");
        string ack = log + ".0123456789abcdef0123456789abcdef.ack";
        Check(ViRestart.VerifiedLauncherPath(runner, engine, log, ack) == Path.Combine(root, "GTA-VI.exe"),
            "restart selects the canonical sibling launcher");
        bool rejected = false;
        try { ViRestart.VerifiedLauncherPath(runner, Path.Combine(bin, "runtimes", "vi-1.2.3.1", "bin", "VI-Engine.exe"), log, ack); }
        catch (IOException) { rejected = true; }
        Check(rejected, "restart refuses the legacy engine path");
        rejected = false;
        try { ViRestart.VerifiedLauncherPath(runner, engine, log, Path.Combine(root, "data", "unrelated.ack")); }
        catch (IOException) { rejected = true; }
        Check(rejected, "restart refuses an unrelated acknowledgement path");

        using (var bytes = new MemoryStream(new byte[] { 1, 2, 3 }))
        using (var sha = SHA256.Create())
        {
            string hash = BitConverter.ToString(sha.ComputeHash(bytes)).Replace("-", "");
            bytes.Position = 0;
            bool matching = ViRestart.MatchesLauncherHash(bytes, hash);
            bytes.Position = 0;
            Check(matching && !ViRestart.MatchesLauncherHash(bytes, null), "restart launcher must match the original package hash");
        }
    }
}
