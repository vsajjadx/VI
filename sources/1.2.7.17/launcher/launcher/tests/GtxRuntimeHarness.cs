using System;
using System.IO;
using System.IO.Compression;
using System.Windows.Forms;

internal static class GtxRuntimeHarness
{
    private static void Check(bool condition, string message)
    {
        if (!condition) throw new Exception(message);
        Console.WriteLine("PASS " + message);
    }

    [STAThread]
    public static void Main(string[] args)
    {
        TestFrameRate(AppDomain.CurrentDomain.BaseDirectory);
        if (args.Length == 1 && args[0] == "--frame-rate-only") return;
        Check(new ViSettings().EngineRuntime == ViRuntime.AutoRuntime, "new settings default to Auto");
        Check(ViRuntime.NormalizeEngineRuntime("native") == ViRuntime.AutoRuntime, "previous preview default migrates to Auto");
        Check(ViRuntime.SelectEngineRuntime("auto", true, true) == ViRuntime.LegacyRuntime, "NVIDIA without inline DXR selects 1.2.3.1 Strict");
        Check(ViRuntime.SelectEngineRuntime("auto", true, false) == ViRuntime.CurrentRuntime, "supported or unknown NVIDIA capability uses current Vi");
        Check(ViRuntime.SelectEngineRuntime("auto", false, true) == ViRuntime.CurrentRuntime, "the GTX profile is limited to NVIDIA");
        Check(ViRuntime.SelectEngineRuntime("current", true, true) == ViRuntime.CurrentRuntime, "explicit current override is preserved");
        Check(ViRuntime.SelectEngineRuntime(ViRuntime.LegacyRuntime, true, true) == ViRuntime.LegacyRuntime,
            "manual 1.2.3.1 choice is preserved");
        Check(ViRuntime.SelectEngineRuntime("0.2.16.25", true, true) == ViRuntime.LegacyRuntime,
            "0.2.16.25 cannot be chosen as a fallback");
        var settings = new ViSettings { EngineRuntime = ViRuntime.LegacyRuntime };
        Check(ViRuntime.UsesLegacyRuntime(ViRuntime.CopySettings(settings)), "exact legacy selection survives settings serialization");
        Check(!ViRuntime.FgAvailable("lemon") && ViRuntime.MaxFg("lemon")==1 &&
            ViRuntime.NativeGenerator("lemon","NVIDIA GeForce GTX 1080")=="fsr",
            "legacy packages retain the existing FG choices without exposing Lemon");
        Check(!ViRuntime.UsesLegacyRuntime(new ViSettings { EngineRuntime = "../custom" }), "unknown selections cannot choose a runtime path");

        const string failure = "VI_PRESTART_RESULT total=60619 ready=60555 existing_failures=0 unexpected_failures=64 pending=0";
        using (var view = new ViCompileView())
        {
            view.Reset();
            view.Observe("VI_STARTUP_PROGRESS 102 of 104 pipelines; pending=2 loaded=100 compiled=0 optional_total=4 optional_done=2");
            Check(view.Stage == "Preparing additional pipelines" && view.Done == 102 && view.Total == 104,
                "optional precompilation displays its active stage and unfinished work");
            view.Observe(failure);
            Check(view.Failed && view.FailedPipelines == 64 && view.PendingPipelines == 0,
                "GTX receipt shows 64 failures and zero pending");
        }
        var gate = new ViPreparationGate();
        gate.Observe("VI_PRESTART_CACHE loaded=60555 compiled=0 written=0 pending=0 write_failed=0 no_blob=0");
        gate.Observe(failure);
        gate.Observe("VI_PRESTART_RELEASE");
        Check(!gate.Prepared(), "failed GTX receipt cannot release the strict gate");
        var blocked = new ViPreparationGate();
        blocked.Observe("Operation did not complete successfully because the file contains a virus or potentially unwanted software. (os error 225)");
        Check(blocked.BlockedByWindows && !blocked.ResultSeen, "Windows block is reported independently of GPU preparation");

        Check(!ViRunner.ShouldReportExit(true, true, false, false), "pre-handoff failures return to the launcher");
        Check(ViRunner.ShouldReportExit(true, true, true, false), "after handoff the runner reports failures");
        Check(ViRunner.ShouldReportExit(true, false, false, false), "standalone runner keeps its exit reporting");
        Check(!ViRunner.ShouldReportExit(true, false, false, true), "cache discovery has no runner dialog");

        string fixtures = AppDomain.CurrentDomain.BaseDirectory;
        string native = Path.Combine(fixtures, "data", "7952987A");
        string legacy = Path.Combine(fixtures, "data", "vi-1.2.3.1", "7952987A");
        Directory.CreateDirectory(Path.Combine(native, "saves"));
        Directory.CreateDirectory(Path.Combine(legacy, "saves"));
        string nativeIni = Path.Combine(native, "settings.ini");
        File.WriteAllText(nativeIni, "resolution=1920x1080");
        File.WriteAllText(Path.Combine(native, "saves", "slot"), "native fixture");
        File.WriteAllText(Path.Combine(legacy, "saves", "slot"), "legacy fixture");
        ViRuntime.Save(settings);
        Check(File.ReadAllText(nativeIni) == "resolution=1920x1080", "saving the legacy selection leaves native title settings untouched");
        string archive = null;
        ViRuntime.ExportSave(settings, path => archive = path);
        using (var zip = ZipFile.OpenRead(archive))
        using (var entry = new StreamReader(zip.GetEntry("saves/slot").Open()))
            Check(entry.ReadToEnd() == "legacy fixture", "save export reads only the selected legacy profile");
        File.WriteAllText(Path.Combine(legacy, "saves", "slot"), "temporary change");
        ViRuntime.ImportSave(settings, archive, null);
        Check(File.ReadAllText(Path.Combine(legacy, "saves", "slot")) == "legacy fixture" &&
            File.ReadAllText(Path.Combine(native, "saves", "slot")) == "native fixture",
            "legacy save import leaves the native save untouched");

        if (args.Length > 1)
        {
            int? tier = ViCompatibility.ReadDefaultDxrTier(args[1]);
            Console.WriteLine("Bundled Agility SDK default-adapter DXR tier encoding: " + (tier.HasValue ? tier.ToString() : "unavailable"));
        }
        if (args.Length == 0) return;
        string root = args[0];
        ViRuntime.CheckLegacyRuntime(root);
        Check(true, "official legacy payload verifies against its pinned manifest");
        string bin = Path.Combine(root, "bin");
        string shaders = Path.Combine(bin, "shader-replace");
        Check(ViCompatibility.DxrStartupError(10, shaders).Contains("DXR 1.0"), "diagnoses Tier 1.0 with real DXIL requiring Tier 1.1");
        Check(ViCompatibility.DxrStartupError(11, shaders) == null, "Tier 1.1 continues");
        Check(ViCompatibility.DxrStartupError(null, shaders) == null, "unknown capability does not block startup");
        Check(ViCompatibility.DxrStartupError(10, Path.Combine(root, "absent")) == null, "unrelated runtimes without ray-query DXIL are not blocked");

        string game = Path.Combine(root, "user game", "game_scarlett_master.exe");
        string data = Path.Combine(root, "test data");
        string log = Path.Combine(root, "test.log");
        string ack = log + ".ack";
        Environment.SetEnvironmentVariable("LARP_SHADER_REPLACE", "off");
        Environment.SetEnvironmentVariable("VI_COMPUTE_QUEUE", "compute");
        Environment.SetEnvironmentVariable("VI_FG_RESUME_MULTIPLIER", "6");
        var play = ViRuntime.LegacyStartInfo(root, game, data, log, ack);
        Check(play.WorkingDirectory == bin && play.Arguments.Contains(Path.Combine(bin, "VI-Engine.exe")), "launch uses the exact legacy engine and DLL directory");
        Check(play.Arguments.Contains((char)34 + "series-s" + (char)34), "legacy mode selects the audited Series S route");
        var env = play.EnvironmentVariables;
        Check(env["LARP_SHADER_REPLACE"] == shaders && env["VI_COMPUTE_QUEUE"] == null, "inherited flags cannot replace shaders or enable native experiments");
        Check(env["VI_FG_RESUME_MULTIPLIER"] == null, "legacy launch cannot inherit Current VI's Lemon resume factor");
        Check(env["LARP_DATA_DIR"] == data && env["LARP_CACHE_DIR"].EndsWith("cache-vi-1.2.3.1"), "legacy data and cache have their own paths");
        Check(env["LARP_VI_PRESTART"] == "1" && env["LARP_VI_START_ACK"] == ack && env["LARP_VI_PREPARE_ONLY"] == null, "Play requests the strict release and UI acknowledgement");
        env = ViRuntime.LegacyStartInfo(root, game, data, log, null).EnvironmentVariables;
        Check(env["LARP_VI_PREPARE_ONLY"] == "1" && env["LARP_VI_DISCOVERY_ONLY"] == "1" && env["LARP_VI_START_ACK"] == null, "Prepare uses discovery without launching the game window");
    }

    private static void TestFrameRate(string root)
    {
        string game = Path.Combine(root,"game_scarlett_master.exe");
        string data = Path.Combine(root,"data");
        string log = Path.Combine(root,"test.log");
        var env = ViRuntime.LegacyStartInfo(root,game,data,log,null).EnvironmentVariables;
        Check(env["LARP_FRAME_RATE"] == "1000" && env["LARP_NO_TEARING"] == "0",
            "GTX selects the pinned engine's uncapped override and unlocked presentation by default");
        env = ViRuntime.LegacyStartInfo(root,game,data,log,null,60,true).EnvironmentVariables;
        Check(env["LARP_FRAME_RATE"] == "60" && env["LARP_NO_TEARING"] == "1",
            "GTX forwards an explicit frame rate and flicker-protection choice");
        env = ViRuntime.LegacyStartInfo(root,game,data,log,null,120).EnvironmentVariables;
        Check(env["LARP_FRAME_RATE"] == "120","GTX forwards rates only the environment supports");
        env = ViRuntime.LegacyStartInfo(root,game,data,log,null,0).EnvironmentVariables;
        Check(env["LARP_FRAME_RATE"] == null,"GTX leaves its in-game cap alone for the Current VI display-refresh selection");
    }
}
