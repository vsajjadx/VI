using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Web.Script.Serialization;
using System.Windows.Forms;

internal static class NativeV2Harness
{
    private static void Check(bool condition, string name)
    {
        if (!condition) throw new Exception(name);
        Console.WriteLine("PASS " + name);
    }

    [STAThread]
    private static void Main(string[] args)
    {
        string root = AppDomain.CurrentDomain.BaseDirectory;
        string metadata = Path.Combine(root, "VI-Native.json");
        File.WriteAllText(metadata, "{\"engine_family\":\"vi-native-v2\",\"shader_replacement_assets\":172}");
        string game = Path.Combine(root, "game_scarlett_master.exe");
        File.WriteAllText(game, "launcher fixture");
        // A fresh local profile keeps the fixture independent of roaming user settings.
        File.WriteAllText(Path.Combine(root,"vi-launcher.json"),"{}");
        string data = Path.Combine(root, "data");
        string cache = ViRuntime.NativeV2CacheDirectory(Path.Combine(root, "my-cache"));
        if(Array.IndexOf(args,"--frame-rate-only")<0 && Array.IndexOf(args,"--speaker-range-only")<0)TestTrainerShortcut(root);
        if(Array.IndexOf(args,"--trainer-only")>=0)return;
        if(Array.IndexOf(args,"--frame-rate-only")<0)TestSpeakerRange();
        if(Array.IndexOf(args,"--speaker-range-only")>=0)return;
        TestFrameRate(root,cache,Path.Combine(data,"vi-bindings.ini"));
        if(Array.IndexOf(args,"--frame-rate-only")>=0)return;
        {
            var originalMenu = new System.Web.Script.Serialization.JavaScriptSerializer().Deserialize<ViSettings>("{}");
            Check(originalMenu.MenyooEnabled, "Existing profiles keep local trainer support");
            originalMenu = ViRuntime.Load();
            var menuOff = ViRuntime.CopySettings(originalMenu);
            menuOff.MenyooEnabled = false;
            Check(!ViRuntime.CopySettings(menuOff).MenyooEnabled, "Trainer preference survives serialization");
            Check(!ViRuntime.MergeLiveSettings(originalMenu,menuOff,originalMenu).MenyooEnabled, "Trainer edits survive F1 merge");
            Check(!ViRuntime.MergeLiveSettings(originalMenu,originalMenu,menuOff).MenyooEnabled, "Preserve trainer changes from another launcher");
            var mods=ViRuntime.CopySettings(originalMenu);
            mods.Mods=new Dictionary<string,bool>();
            mods.ModChords=new Dictionary<string,string>();
            for(int id=1;id<=ViRuntime.ModNames.Length;id++){
                string key=ViRuntime.ModCode(id);
                mods.Mods[key]=true;
                if(id==4)mods.MenyooEnabled=true;
                ViRuntime.ValidateMods(mods);
                Check(ViRuntime.ModOn(ViRuntime.CopySettings(mods),id),"Independent mod "+key);
                mods.Mods[key]=false;
            }
            foreach(string standalone in new[]{"13","17"}){
                mods.Mods[standalone]=true;
                mods.Mods["01"]=true;
                bool rejected=false;
                try{ViRuntime.ValidateMods(mods);}catch(InvalidOperationException){rejected=true;}
                Check(rejected,"Isolate loader for mod "+standalone);
                mods.Mods["01"]=mods.Mods[standalone]=false;
            }
            mods.ModChords["04"]=ViRuntime.ModPad(mods,1);
            bool duplicate=false;
            try{ViRuntime.ValidateMods(mods);}catch(InvalidOperationException){duplicate=true;}
            Check(duplicate,"Reject duplicate trainer binding");
            mods.ModChords.Clear();
            var liveMods=ViRuntime.CopySettings(mods);
            liveMods.Mods["09"]=true;
            Check(ViRuntime.ModOn(ViRuntime.MergeLiveSettings(mods,ViRuntime.CopySettings(mods),liveMods),9),"Keep pending mod change");
            mods.Mods["03"]=mods.Mods["11"]=true;
            bool conflict=false;
            try{ViRuntime.ValidateMods(mods);}catch(InvalidOperationException){conflict=true;}
            Check(conflict,"Protect shared F11 binding");
            foreach(string other in new[]{"03","11"}){
                mods.Mods.Clear();
                mods.Mods["10"]=mods.Mods[other]=true;
                conflict=false;
                try{ViRuntime.ValidateMods(mods);}catch(InvalidOperationException){conflict=true;}
                Check(conflict,"Prevent accidental noclip with mod "+other);
            }
            Check(ViRuntime.TrainerProblem(Path.Combine(root,"no-trainer"))!=null, "Uninstalled trainer is unavailable");
        }
        TestForegroundHandoff(root);
        var launcher = typeof(ViLauncher).Assembly;
        Check(((AssemblyTitleAttribute)Attribute.GetCustomAttribute(launcher,typeof(AssemblyTitleAttribute))).Title=="VI Settings" &&
            ((AssemblyProductAttribute)Attribute.GetCustomAttribute(launcher,typeof(AssemblyProductAttribute))).Product=="VI" &&
            ViRuntime.EngineRuntimeName("current")=="Current VI" && ViRuntime.CurrentRuntime=="current",
            "uppercase VI display branding preserves engine selection keys");
        Check(ViRuntime.NativeV2 && ViRuntime.NativeMode, "explicit metadata selects second native adapter");
        Check(cache == Path.Combine(root,"cache-native-v2"),"new native cache namespace is separate");
        Check(ViRuntime.NativeV2Upscaler("dlaa","series-s")=="quality" &&
            ViRuntime.NativeV2Upscaler("fsr-native","series-s")=="fsr-quality" &&
            ViRuntime.NativeV2Upscaler("dlaa","series-x")=="dlaa","restrict full-resolution upscaler by console profile");
        Check(ViRuntime.NativeV2SettingsKey("object_detail_distance")=="lod_scale" &&
            ViRuntime.NativeV2SettingsKey("water_quality")=="water_quality","restore engine-specific setting name");
        Check(!ViRuntime.NativeOptionSupported("VI_COMPUTE_WAITS") &&
            ViRuntime.NativeOptionSupported("VI_NATIVE_object_detail_distance"),"keep unsupported experimental scheduling disabled");
        Check(!ViRuntime.NativeOptionSupported("VI_PIPELINE_WAIT_MS") &&
            ViRuntime.NormalizeAdvanced(new Dictionary<string,string>{{"VI_PIPELINE_WAIT_MS","16"}})["VI_PIPELINE_WAIT_MS"]=="16",
            "Current VI preserves the saved wait preference for compatible engines without applying it");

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
        s.AdvancedOptions["VI_DS_TOUCHPAD"] = "split";
        s.AdvancedOptions["VI_EXPOSURE"] = "+0.25";
        var ini = ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
        Check(ini["upscaler"]=="dlss" && ini["upscaler_mode"]=="quality" && ini["frame_rate"]=="0","engine INI accepts existing display and frame-rate settings");
        Check(ini["display_mode"]=="windowed" && !ini.ContainsKey("fullscreen") && ini["resolution"]=="1920x1080",
            "use the backend window mode and synchronize the output size passed at launch");
        Check(ViRuntime.NativeOptionSupported("VI_EXPOSURE") && ini["exposure"]=="+0.25",
            "keep the selected EV in settings.ini for F1");
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        start.EnvironmentVariables["LARP_DRIVE_BENCH"]="1";
        start.EnvironmentVariables["VI_EXIT_WHEN"]="stale";
        start.EnvironmentVariables["VI_EXPOSURE"]="+1.0";
        start.EnvironmentVariables["VI_PIPELINE_WAIT_MS"]="4";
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
        Check(ViRuntime.NativeOptionSupported("VI_DS_TOUCHPAD") && start.EnvironmentVariables["VI_DS_TOUCHPAD"]=="split",
            "forward the selected PlayStation touchpad mode");
        Check(start.EnvironmentVariables["VI_PROMPTS"]=="playstation","launch defaults to PlayStation button prompts");
        Check(start.EnvironmentVariables["LARP_DRIVE_BENCH"]==null &&
            start.EnvironmentVariables["VI_EXIT_WHEN"]==null,"remove inherited automation switches");
        Check(start.EnvironmentVariables["VI_EXPOSURE"]==null,"an inherited environment cannot freeze live exposure");
        Check(start.EnvironmentVariables["VI_PIPELINE_WAIT_MS"]==null &&
            start.EnvironmentVariables["LARP_PIPELINE_WAIT_MS"]==null &&
            start.EnvironmentVariables["VI_PRESTART"]=="1",
            "Current VI clears inherited wait overrides and retains strict startup");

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
        TestLemonResume(root,s,cache,bindings);
        TestButtonPrompts(root,cache,bindings);
        TestRestart(root);
        TestRetainedMipCache(game,live,cache,bindings);
        TestVodkaOptions(root,game,cache,bindings);
        TestDualSenseSpeaker(cache,bindings);
        Console.WriteLine("NATIVE_V2_TESTS_OK");
    }

    private static void TestTrainerShortcut(string root)
    {
        const string input="\uFEFF[settings]\r\nopen_key = 118\n[controls]\r\ncontroller_support = true\r\n"+
            "pad_open_combo_enabled = true  ; preserve this\npad_open_combo_mask = 0x0880\n"+
            "pad_open_combo_trigger = 0x0000\r\n[other]\r\npad_open_combo_enabled = true\nnote = \u0633\u0644\u0627\u0645";
        string migrated=input.Replace("true  ;","false  ;");
        string bin=Path.Combine(root,"trainer-fixture","bin");
        string data=Path.Combine(bin,"menyooStuff");
        Directory.CreateDirectory(data);
        string config=Path.Combine(data,"menyooConfig.ini");
        string backup=Path.Combine(data,"vi-trainer-toggle-v1.ini.bak");
        var utf8=new System.Text.UTF8Encoding(false,true);
        Action<string> save=text=>File.WriteAllBytes(config,utf8.GetBytes(text));
        Func<string,string> read=file=>utf8.GetString(File.ReadAllBytes(file));
        var start=new ProcessStartInfo();
        start.EnvironmentVariables["VI_TRAINER_TOGGLE"]="1";
        save(input);
        ViRuntime.ConfigureMenyooForPlay(start,bin,false,null);
        Check(start.EnvironmentVariables["VI_TRAINER_TOGGLE"]==null && start.EnvironmentVariables["VI_NO_MODS"]=="1"
            && read(config)==input && !File.Exists(backup),"disabled trainer drops inherited shortcut");
        Directory.CreateDirectory(Path.Combine(bin,"mods"));
        File.WriteAllText(Path.Combine(bin,"mods","MenyooDX12.dll"),"invalid fixture");
        start.EnvironmentVariables["VI_TRAINER_TOGGLE"]="1";
        ViRuntime.ConfigureMenyooForPlay(start,bin,true,null);
        Check(start.EnvironmentVariables["VI_TRAINER_TOGGLE"]==null && start.EnvironmentVariables["VI_NO_MODS"]=="1"
            && read(config)==input && !File.Exists(backup),"unverified trainer never claims the shortcut");
        var skipped=new Dictionary<string,string>{
            {"disabled shortcut",migrated},
            {"disabled controller",input.Replace("support = true","support = false")},
            {"custom key",input.Replace("118","119")},
            {"custom mask",input.Replace("0880","0480")},
            {"custom trigger",input.Replace("0000","0800")},
            {"invalid mask",input.Replace("0x0880","invalid")},
            {"duplicate",input.Replace("open_key = 118","open_key = 118\nopen_key = 119")},
            {"missing key",input.Replace("open_key = 118","; open_key = 118")}
        };
        foreach(var pair in skipped){
            save(pair.Value);
            Check(!ViRuntime.DelegateTrainerChord(bin) && read(config)==pair.Value && !File.Exists(backup),
                "trainer preserves "+pair.Key);
        }
        save(input);
        Check(ViRuntime.DelegateTrainerChord(bin) && read(config)==migrated && read(backup)==input,
            "delegate only stock combo switch, preserve BOM, comments, other sections and original bytes");
        save(migrated+"\nuser=123");
        Check(ViRuntime.DelegateTrainerChord(bin) && read(config)==migrated+"\nuser=123" && read(backup)==input,
            "repeated Play respects ownership and unrelated edits");
        save(input.Replace("0000","0080"));
        Check(ViRuntime.DelegateTrainerChord(bin) && read(config)==migrated.Replace("0000","0080") && read(backup)==input,
            "stock Down trigger can be re-enabled without replacing the backup");
        save(migrated.Replace("0880","0480"));
        Check(!ViRuntime.DelegateTrainerChord(bin) && read(config)==input.Replace("0880","0480") && !File.Exists(backup)
            && read(Directory.GetFiles(data,"*.retired")[0])==input,"return native switch and keep old backup on rebind");
        save(migrated);
        Check(!ViRuntime.DelegateTrainerChord(bin) && read(config)==migrated,"disabled stock combo stays off after rebind");
        File.WriteAllText(backup,"unknown backup");
        save(input);
        Check(!ViRuntime.DelegateTrainerChord(bin) && read(config)==input && read(backup)=="unknown backup",
            "never overwrite an unrelated shortcut backup");
    }

    private static void TestSpeakerRange()
    {
        const string gain="VI_DS_SPEAKER_GAIN_DB";
        var spec=Array.Find(ViOptionSpec.SpeakerOptions,x=>x.Key==gain);
        Check(spec!=null && spec.Default=="0" && spec.Values.Length==55 &&
            spec.Labels[0]=="-30 dB" && spec.Labels[30]=="0 dB" && spec.Labels[54]=="+24 dB",
            "speaker scale has 55 integer levels, signed display labels and a 0 dB default");
        var settings=ViRuntime.Load();
        int checkedLevels=0;
        for(int db=-30;db<=24;db++){
            string value=db.ToString(System.Globalization.CultureInfo.InvariantCulture);
            settings.AdvancedOptions[gain]=value;
            if(spec.Values[db+30]!=value || ViRuntime.NormalizeAdvanced(settings.AdvancedOptions)[gain]!=value ||
               ViRuntime.NativeAdvancedEnvironment(settings)[gain]!=value)
                throw new Exception("Invalid speaker level "+value);
            checkedLevels++;
        }
        Check(checkedLevels==spec.Values.Length,"all speaker gains pass to the engine as bare integers, including legacy levels");
        foreach(string bad in new[]{"-31","25","+6","6.0","NaN"}){
            settings.AdvancedOptions[gain]=bad;
            Check(ViRuntime.NormalizeAdvanced(settings.AdvancedOptions)[gain]=="0","reject invalid speaker value "+bad);
        }
    }

    private static void TestDualSenseSpeaker(string cache,string bindings)
    {
        const string speaker="VI_DS_SPEAKER", gain="VI_DS_SPEAKER_GAIN_DB", radio="VI_DS_SPEAKER_RADIO";
        var s=ViRuntime.Load();
        var a=s.AdvancedOptions;
        Check(ViRuntime.NativeOptionSupported(speaker) && ViRuntime.NativeOptionSupported(gain) &&
            ViRuntime.NativeOptionSupported(radio) && a[speaker]=="1" && a[gain]=="0" && a[radio]=="1",
            "DualSense speaker defaults to 0 dB and scanner on");
        var test=new Dictionary<string,string>{{speaker,"bad"},{gain,"25"},{radio,""}};
        var defaults=ViRuntime.NormalizeAdvanced(test);
        Check(defaults[speaker]=="1" && defaults[gain]=="0" && defaults[radio]=="1",
            "invalid speaker options restore safe defaults");
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        var env=start.EnvironmentVariables;
        env["LARP_DS_SPEAKER"]="0";
        env[gain]="15";
        a["VI_DS_HAPTICS"]="0";
        a[gain]="-17";
        a[radio]="0";
        ViRuntime.Save(s);
        s=ViRuntime.Load(true);
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(env[speaker]=="1" && env[gain]=="-17" && env[radio]=="0" &&
            env["VI_DS_HAPTICS"]=="0" && env["LARP_DS_SPEAKER"]==null,
            "DualSense speaker preferences survive reload independently of USB haptics");
        s.AdvancedOptions[speaker]="0";
        s.AdvancedOptions["VI_DS_HAPTICS"]="1";
        ViRuntime.Save(s);
        s=ViRuntime.Load(true);
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(env[speaker]=="0" && env[gain]=="-17" && env[radio]=="0" && env["VI_DS_HAPTICS"]=="1",
            "speaker off survives reload without changing haptics or volume preferences");

        string root=AppDomain.CurrentDomain.BaseDirectory;
        string config=Path.Combine(root,"vi-launcher.json");
        string panel=Path.Combine(root,"data","vi-live-settings.txt");
        string written=File.ReadAllText(panel);
        Check(written.Contains(speaker+" = 0") && written.Contains(gain+" = -17") && written.Contains(radio+" = 0"),
            "launcher writes all speaker choices for F1, including disabled settings");
        var serializer=new JavaScriptSerializer();
        var legacy=serializer.Deserialize<Dictionary<string,object>>(File.ReadAllText(config));
        legacy.Remove("SpeakerSettingsVersion");
        var oldOptions=(Dictionary<string,object>)legacy["AdvancedOptions"];
        oldOptions[gain]="-6";
        File.WriteAllText(panel,"CUSTOM_KEEP=7\n");
        File.WriteAllText(config,serializer.Serialize(legacy));
        s=ViRuntime.Load();
        Check(s.AdvancedOptions[gain]=="0" && s.AdvancedOptions[speaker]=="0" && s.AdvancedOptions[radio]=="0" &&
            s.AdvancedOptions["VI_DS_HAPTICS"]=="1","only the old -6 dB default migrates, switches and haptics survive");
        oldOptions[gain]="-14";
        File.WriteAllText(config,serializer.Serialize(legacy));
        Check(ViRuntime.Load().AdvancedOptions[gain]=="-14","older custom gain is respected");
        oldOptions[gain]="-6";
        File.WriteAllText(panel,speaker+"=1\n"+gain+"=6\n"+radio+"=1\nCUSTOM_KEEP=7\n");
        File.SetLastWriteTimeUtc(panel,DateTime.UtcNow.AddMinutes(-3));
        File.WriteAllText(config,serializer.Serialize(legacy));
        s=ViRuntime.Load();
        Check(s.AdvancedOptions[gain]=="6" && s.AdvancedOptions[speaker]=="1" && s.AdvancedOptions[radio]=="1",
            "explicit F1 settings override a pre-upgrade launcher profile");
        File.AppendAllText(panel,"vi_ds_speaker_gain_db=-20\n");
        ViRuntime.Save(s);
        written=File.ReadAllText(panel);
        Check(written.Contains(gain+" = 6") && !written.Contains("+6") && written.Contains("CUSTOM_KEEP=7"),
            "positive gain is written without a plus and unrelated keys are kept");
        Check(!written.Contains("vi_ds_speaker_gain_db") && ViRuntime.Load(true).AdvancedOptions[gain]=="6",
            "launcher removes stale mixed-case duplicate volume entries");
        s.AdvancedOptions[gain]="-6";
        ViRuntime.Save(s);
        File.SetLastWriteTimeUtc(panel,DateTime.UtcNow.AddMinutes(-3));
        Check(ViRuntime.Load().AdvancedOptions[gain]=="-6","explicit -6 dB after migration remains saved");
        File.WriteAllText(panel,speaker+"=0\n"+gain+"=-22\n"+radio+"=0\n");
        File.SetLastWriteTimeUtc(config,DateTime.UtcNow.AddMinutes(-3));
        var fromGame=ViRuntime.Load();
        ViRuntime.ConfigureNativeEnvironment(start,fromGame,cache,bindings);
        Check(env[speaker]=="0" && env[gain]=="-22" && env[radio]=="0","new F1 changes reach the next engine process");
        var edited=ViRuntime.CopySettings(s);
        edited.AdvancedOptions[gain]="4";
        var combined=ViRuntime.MergeLiveSettings(s,edited,fromGame).AdvancedOptions;
        Check(combined[gain]=="4" && combined[speaker]=="0" && combined[radio]=="0",
            "merge keeps edited gain and newer scanner and speaker toggles");
        File.WriteAllText(panel,speaker+"=bad\n"+gain+"=99\n"+radio+"=-1\n");
        var restored=ViRuntime.Load(true).AdvancedOptions;
        Check(restored[gain]=="-6" && restored[speaker]=="1" && restored[radio]=="1",
            "invalid live values cannot override valid speaker preferences");
        foreach(string level in new[]{"6","16","24"}){
            s.AdvancedOptions[gain]=level;
            ViRuntime.Save(s);
            var reloaded=ViRuntime.Load(true);
            ViRuntime.ConfigureNativeEnvironment(start,reloaded,cache,bindings);
            Check(reloaded.AdvancedOptions[gain]==level && env[gain]==level &&
                File.ReadAllText(panel).Contains(gain+" = "+level),
                "saved and live DualSense gain stays at +"+level+" dB");
        }
    }

    private static void TestForegroundHandoff(string root)
    {
        string engine = Path.Combine(root, "bin", "VI-Engine.exe");
        const uint launcher = 10, runner = 20;
        uint granted = 0;
        Action<uint> grant = pid => granted = pid;
        var children = new[] {
            Tuple.Create(uint.MaxValue, runner, engine),
            Tuple.Create(30u, runner, Path.Combine(root, "other", "VI-Engine.exe")),
            Tuple.Create(31u, 21u, engine),
            Tuple.Create(32u, runner, engine.ToLowerInvariant()),
        };
        Action<Func<uint>,Func<IEnumerable<Tuple<uint,uint,string>>>> verify = (foreground, lookup) =>
            ViLaunchHandoff.GrantForegroundIfEligible(runner, engine, launcher, foreground, lookup, grant);

        verify(() => launcher, () => children);
        Check(granted == 32, "foreground grant matches the exact engine path and runner parent");
        granted = 0;
        verify(() => 11u, () => { throw new Exception("looked up a child while the launcher was in the background"); });
        Check(granted == 0, "background launcher does not request foreground access");

        uint owner = launcher;
        verify(() => owner, () => { owner = 11u; return children; });
        Check(granted == 0, "focus change during process lookup cancels the foreground grant");

        var ambiguous = new[] { Tuple.Create(32u, runner, engine), Tuple.Create(33u, runner, engine) };
        verify(() => launcher, () => ambiguous);
        Check(granted == 0, "ambiguous engine children do not receive foreground access");
    }

    private static void TestVodkaOptions(string root,string game,string cache,string bindings)
    {
        var s=ViRuntime.Load();
        s.GamePath=game;
        s.Resolution="2560x1600";
        s.AdvancedOptions["VI_VSYNC"]="1";
        s.AdvancedOptions["VI_GAME_LANGUAGE"]="es-MX";
        s.AdvancedOptions["VI_NATIVE_draw_scale"]="60%";
        s.AdvancedOptions["VI_NATIVE_crowd_density"]="25%";
        s.AdvancedOptions["VI_NATIVE_traffic_density"]="40%";
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_RESOLUTION"]=="2560x1600",
            "Current VI forwards the exact 16:10 output size");
        Check(start.EnvironmentVariables["VI_VSYNC"]=="1" && start.EnvironmentVariables["VI_GAME_LANGUAGE"]=="es-MX",
            "VSync and title locale are passed to the child process");
        var ini=ViRuntime.NativeV2IniValues(s,ViRuntime.NativeAdvancedIni(s));
        Check(ini["draw_scale"]=="60%" && ini["crowd_density"]=="25%" && ini["traffic_density"]=="40%",
            "Current VI writes the world and population values with the native keys");
        Check(!ViRuntime.UpscalerAvailable("xess-quality") && !ViRuntime.FgAvailable("xess"),
            "XeSS features require local runtime files");
        string xess=Path.Combine(root,"bin","engines","vi","xess");
        Directory.CreateDirectory(xess);
        File.WriteAllText(Path.Combine(xess,"libxess.dll"),"fixture inventory");
        Check(ViRuntime.UpscalerAvailable("xess-quality") && !ViRuntime.FgAvailable("xess"),
            "XeSS SR does not imply FG availability");
        File.WriteAllText(Path.Combine(xess,"libxess_fg.dll"),"fixture inventory");
        Check(!ViRuntime.FgAvailable("xess"),"XeSS frame generation also needs the latency DLL");
        File.WriteAllText(Path.Combine(xess,"libxell.dll"),"fixture inventory");
        s.Dlss="xess-ultra quality";
        s.FramegenType="xess";
        s.Framegen=4;
        s.FramegenReady=true;
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        ini=ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080");
        Check(ViRuntime.FgAvailable("xess") && ini["upscaler"]=="xess" && ini["upscaler_mode"]=="ultra quality" &&
            ini["frame_generator"]=="xess" && ini["frame_generation"]=="2x" && start.EnvironmentVariables["VI_XESS_PATH"]==xess &&
            start.EnvironmentVariables["VI_FG_HOTKEY"]=="0",
            "XeSS uses exact native settings and 2x on NVIDIA without a live F2 override");
        s.EngineRuntime=ViRuntime.CurrentRuntime;
        s.Framegen=2;
        ViRuntime.Save(s);
        var saved=ViRuntime.Load(true);
        Check(saved.Resolution=="2560x1600" && saved.Dlss=="xess-ultra quality" && saved.FramegenType=="xess" && saved.Framegen==2 &&
            saved.AdvancedOptions["VI_NATIVE_draw_scale"]=="60%" && saved.AdvancedOptions["VI_GAME_LANGUAGE"]=="es-MX",
            "new graphics and language settings survive a native-authoritative launcher reload");
    }

    private static void TestRetainedMipCache(string game,string live,string cache,string bindings)
    {
        const string key="VI_KEPT_MIPS_MB";
        var s=ViRuntime.Load();
        s.GamePath=game;
        s.EngineRuntime=ViRuntime.CurrentRuntime;
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        foreach(string value in new[]{"0","128","256","512","1024","2048"}){
            s.AdvancedOptions[key]=value;
            start.EnvironmentVariables["LARP_KEPT_MIPS_MB"]="999";
            ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
            Check(start.EnvironmentVariables[key]==value && start.EnvironmentVariables["LARP_KEPT_MIPS_MB"]==null,
                "Current VI forwards the retained mip cache choice "+value);
        }
        File.AppendAllText(live,"\nkept_mips = 1 GB\n");
        ViRuntime.Save(s);
        Check(ViRuntime.Load().AdvancedOptions[key]=="2048" && !File.ReadAllText(live).Contains("kept_mips"),
            "Current VI saves the selected budget and removes the obsolete INI key");
        var constructor=typeof(ViLauncher).GetConstructor(BindingFlags.Instance|BindingFlags.NonPublic,null,new[]{typeof(bool)},null);
        using(var form=(ViLauncher)constructor.Invoke(new object[]{false})){
            var found=form.Controls.Find(key,true);
            var box=found.Length==1?found[0] as ComboBox:null;
            Check(box!=null && box.GetItemText(box.SelectedItem)=="2 GiB",
                "the launcher offers the retained mip cache setting and shows its saved budget");
        }
        foreach(string value in new[]{"default","-1"}){
            s.AdvancedOptions[key]=value;
            start.EnvironmentVariables["LARP_KEPT_MIPS_MB"]="999";
            ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
            Check(start.EnvironmentVariables[key]==null && start.EnvironmentVariables["LARP_KEPT_MIPS_MB"]==null,
                "Current VI leaves retained mip cache Auto for "+value);
        }
    }

    private static void TestFrameRate(string root,string cache,string bindings)
    {
        var s=ViRuntime.Load();
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(s.Fps==1000 && ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080")["frame_rate"]=="1000",
            "a fresh Current VI profile uses the native uncapped frame rate");
        Check(start.EnvironmentVariables["VI_NO_TEARING"]=="0","a fresh profile allows unlocked presentation");
        s.AdvancedOptions["VI_NO_TEARING"]="1";
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_NO_TEARING"]=="1","explicit flicker protection is preserved");
        foreach(int limit in new[]{0,30,60,120,360}){
            s.Fps=limit;
            var ini=ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
            Check(ini["frame_rate"]==limit.ToString(),"Current VI retains explicit frame-rate choice "+limit);
        }
        string seed=File.ReadAllText(Path.Combine(root,"VI-Selected-Profile.ini"));
        Check(seed.Contains("frame_rate = 1000") && !seed.Contains("desired_fps"),"the packaged profile is uncapped and has no unused desired_fps entry");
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
        Check(start.EnvironmentVariables["VI_FG_HOTKEY"]=="1" && start.EnvironmentVariables["VI_FRAME_GENERATION"]==null,
            "enable the F2 preference when the startup generator is unavailable and a compatible one can be selected in F1");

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
        Check(start.EnvironmentVariables["VI_FG_HOTKEY"]=="1",
            "stock upscaling leaves F2 available for subsequent live generator or upscaler changes");

        s.FramegenType="lemon";
        s.AdvancedOptions["VI_HDR"]="0";
        File.Delete(Path.Combine(fsr,"amd_fidelityfx_framegeneration_dx12.dll"));
        Check(ViRuntime.FgAvailable("lemon"),"Lemon is available offline without the FSR FG library");
        Check(String.Join(",",ViRuntime.FramegenMultipliers("lemon"))=="0,2,3,4,5,6",
            "Lemon offers each multiplier from 2x to 6x");
        foreach(string scale in new[]{"off","fsr-quality","quality"}){
            s.Dlss=scale;
            ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
            ini=ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
            Check(ini["frame_generator"]=="lemon" && ini["frame_generation"]=="off" &&
                start.EnvironmentVariables["VI_FG_HOTKEY"]=="1" && start.EnvironmentVariables["VI_FRAME_GENERATION"]==null,
                "Lemon starts Off with live F2 available for upscaler " + scale);
        }
        s.Dlss="off";
        foreach(int factor in new[]{2,3,4,5,6}){
            s.Framegen=factor;
            ini=ViRuntime.NativeV2IniValues(s,ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 3080"));
            Check(ini["upscaler"]=="off" && ini["frame_generation"]==factor+"x",
                "Lemon sends " + factor + "x with stock rendering on an RTX 3080");
        }
        s.Framegen=5;
        Check(ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 5090")["frame_generation"]=="5x",
            "Lemon keeps 5x selected");
        s.Framegen=6;
        s.Dlss="quality";
        s.FramegenType="dlss";
        Check(ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 5090")["frame_generation"]=="4x",
            "DLSS still caps at 4x on the RTX 5090");
        s.FramegenType="fsr";
        Check(ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 5090")["frame_generation"]=="2x",
            "FSR still caps at 2x");
        s.Dlss="off";
        s.FramegenType="lemon";
        s.FramegenReady=false;
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        Check(start.EnvironmentVariables["VI_FG_HOTKEY"]=="0","Lemon respects an explicitly disabled F2");
        s.FramegenReady=true;

        s.AdvancedOptions["VI_HDR"]="1";
        ViRuntime.ConfigureNativeEnvironment(start,s,cache,bindings);
        ini=ViRuntime.NativeIniValues(s,"NVIDIA GeForce RTX 5090");
        Check(ini["frame_generator"]=="lemon" && ini["frame_generation"]=="off" &&
            start.EnvironmentVariables["VI_FG_HOTKEY"]=="1","HDR starts Lemon Off and retains the F2 preference for a compatible live backend");
        string saved=Path.Combine(root,"vi-launcher.json");
        string live=Path.Combine(root,"data","7952987A","settings.ini");
        File.WriteAllText(saved,new JavaScriptSerializer().Serialize(s));
        const string lemonLive="upscaler=off\nupscaler_mode=quality\nframe_generator=lemon\nframe_generation=off\n";
        File.WriteAllText(live,lemonLive+"hdr=on\n");
        var restored=ViRuntime.Load(true);
        Check(restored.FramegenType=="lemon" && restored.Framegen==6 && restored.Dlss=="off" && restored.FramegenReady,
            "HDR preserves the saved Lemon 6x request and F2 preference across reload");
        File.WriteAllText(live,lemonLive+"hdr=off\n");
        restored=ViRuntime.Load(true);
        Check(restored.AdvancedOptions["VI_HDR"]=="0" &&
            ViRuntime.NativeIniValues(restored,"NVIDIA GeForce RTX 5090")["frame_generation"]=="6x",
            "returning to SDR makes the saved Lemon request active");
        File.WriteAllText(saved,new JavaScriptSerializer().Serialize(restored));
        restored=ViRuntime.Load(true);
        Check(restored.Framegen==0 && restored.AdvancedOptions["VI_HDR"]=="0",
            "the launcher restores an actual SDR Off edit from the native menu");
    }

    private static void TestLemonResume(string root,ViSettings s,string cache,string bindings)
    {
        const string resume="VI_FG_RESUME_MULTIPLIER";
        string saved=Path.Combine(root,"vi-launcher.json");
        string live=Path.Combine(root,"data","7952987A","settings.ini");
        string panel=Path.Combine(root,"data","vi-live-settings.txt");
        s.FramegenType="lemon";
        s.AdvancedOptions["VI_HDR"]="0";
        s.Framegen=6;
        File.WriteAllText(saved,new JavaScriptSerializer().Serialize(s));
        File.SetLastWriteTimeUtc(saved,DateTime.UtcNow.AddSeconds(-5));
        File.WriteAllText(live,"upscaler=off\nupscaler_mode=quality\nframe_generator=lemon\nframe_generation=off\nhdr=off\n");
        File.WriteAllText(panel,"VI_FRAMEGEN=0\n");
        var off=ViRuntime.Load();
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        start.EnvironmentVariables[resume]="3";
        ViRuntime.ConfigureNativeEnvironment(start,off,cache,bindings);
        Check(off.Framegen==0 && start.EnvironmentVariables[resume]=="6" && start.EnvironmentVariables["VI_FG_HOTKEY"]=="1" &&
            start.EnvironmentVariables["VI_FRAME_GENERATION"]==null,
            "Lemon migrates the old 6x choice after F2 Off without enabling the generator on startup");

        File.WriteAllText(panel,"VI_FRAMEGEN=0\n"+resume+"=5\n");
        ViRuntime.ConfigureNativeEnvironment(start,ViRuntime.Load(),cache,bindings);
        Check(start.EnvironmentVariables[resume]=="5","F2 restores a saved Lemon 5x setting");

        File.WriteAllText(panel,"VI_FRAMEGEN=0\n"+resume+"=7\n");
        ViRuntime.ConfigureNativeEnvironment(start,ViRuntime.Load(),cache,bindings);
        Check(start.EnvironmentVariables[resume]=="6","an unsupported live factor preserves the last supported Lemon setting");

        File.WriteAllText(panel,"VI_FRAMEGEN=0\n"+resume+"=4\n");
        var latest=ViRuntime.Load();
        ViRuntime.ConfigureNativeEnvironment(start,latest,cache,bindings);
        Check(latest.Framegen==0 && start.EnvironmentVariables[resume]=="4","subsequent runs resume the last factor saved by F2");
        var draft=ViRuntime.CopySettings(off);
        draft.Framegen=6;
        var merged=ViRuntime.MergeLiveSettings(off,draft,latest);
        ViRuntime.Save(merged);
        ViRuntime.ConfigureNativeEnvironment(start,merged,cache,bindings);
        Check(File.ReadAllText(panel).Contains(resume+" = 6") && start.EnvironmentVariables[resume]=="6" &&
            ViRuntime.NativeIniValues(merged,"NVIDIA GeForce RTX 3080")["frame_generation"]=="6x",
            "an explicit launcher factor replaces previous live Lemon memory");

        draft=ViRuntime.CopySettings(off);
        draft.FramegenType="fsr";
        draft.Dlss="quality";
        latest.Framegen=4;
        merged=ViRuntime.MergeLiveSettings(off,draft,latest);
        ViRuntime.Save(merged);
        ViRuntime.ConfigureNativeEnvironment(start,merged,cache,bindings);
        Check(merged.FramegenType=="fsr" && merged.Framegen==0 && start.EnvironmentVariables[resume]=="4",
            "switching generator preserves intentional Off and the separate remembered Lemon factor");
        merged.FramegenType="lemon";
        merged.AdvancedOptions["VI_HDR"]="1";
        ViRuntime.Save(merged);
        merged=ViRuntime.Load();
        ViRuntime.ConfigureNativeEnvironment(start,merged,cache,bindings);
        Check(merged.Framegen==0 && start.EnvironmentVariables[resume]=="4" && start.EnvironmentVariables["VI_FG_HOTKEY"]=="1",
            "HDR keeps Lemon Off and preserves the remembered factor and F2 preference");
        merged.AdvancedOptions["VI_HDR"]="0";
        ViRuntime.Save(merged);
        ViRuntime.ConfigureNativeEnvironment(start,ViRuntime.Load(),cache,bindings);
        Check(start.EnvironmentVariables[resume]=="4" && start.EnvironmentVariables["VI_FG_HOTKEY"]=="1",
            "SDR restores the same F2 resume factor");
    }

    private static void TestButtonPrompts(string root,string cache,string bindings)
    {
        const string key="VI_PROMPTS";
        var choices=new[]{"auto","playstation","xbox","keyboard"};
        var labels=new[]{"Auto","PlayStation","Xbox","Keyboard"};
        string saved=Path.Combine(root,"vi-launcher.json");
        var constructor=typeof(ViLauncher).GetConstructor(BindingFlags.Instance|BindingFlags.NonPublic,null,new[]{typeof(bool)},null);
        var controlsPage=typeof(ViLauncher).GetField("controllerPage",BindingFlags.Instance|BindingFlags.NonPublic);
        var settingsForSave=typeof(ViLauncher).GetMethod("SettingsForSave",BindingFlags.Instance|BindingFlags.NonPublic);
        var start=new ProcessStartInfo(ViRuntime.EnginePath){UseShellExecute=false};
        const string extraBinding="LookLeft = J";
        for(int i=0;i<choices.Length;i++){
            int prior=(i+1)%choices.Length;
            int newer=(i+2)%choices.Length;
            File.SetLastWriteTimeUtc(saved,DateTime.UtcNow.AddSeconds(-5));
            File.WriteAllText(bindings,"Prompts="+choices[prior]+"\n"+extraBinding+"\n");
            using(var form=(ViLauncher)constructor.Invoke(new object[]{false})){
                var input=(Control)controlsPage.GetValue(form);
                var found=input.Controls.Find(key,true);
                Check(!form.Visible && found.Length==1 && found[0] is ComboBox,
                    "the unshown launcher has a Button prompts dropdown on Controls > Controller");
                var box=(ComboBox)found[0];
                Check(box.Items.Count==choices.Length && box.GetItemText(box.Items[i])==labels[i] && box.SelectedIndex==prior,
                    "the launcher dropdown offers " + labels[i] + " and loads the latest F1 choice");
                box.SelectedIndex=i;
                File.WriteAllText(bindings,"Prompts="+choices[newer]+"\n"+extraBinding+"\n");
                var draft=(ViSettings)settingsForSave.Invoke(form,null);
                Check(draft.AdvancedOptions[key]==choices[i],"an explicit " + labels[i] + " selection beats the newer F1 file");
                ViRuntime.Save(draft);
            }
            string text=File.ReadAllText(bindings);
            Check(text.Contains("Prompts = "+choices[i]) && text.Contains(extraBinding),
                labels[i]+" is written to the native bindings file and leaves other bindings intact");
            var reloaded=ViRuntime.Load(true);
            start.EnvironmentVariables[key]="stale";
            ViRuntime.ConfigureNativeEnvironment(start,reloaded,cache,bindings);
            Check(reloaded.AdvancedOptions[key]==choices[i] && start.EnvironmentVariables[key]==choices[i],
                labels[i]+" survives a native-authoritative reload and is sent to the engine");
        }

        string old=Path.Combine(root,"data","gimzzy-bindings.ini");
        File.Move(bindings,bindings+".before-prompt-migration");
        string oldText="Prompts=xbox\n"+extraBinding+"\n";
        File.WriteAllText(old,oldText);
        var migrated=ViRuntime.Load(true);
        migrated.AdvancedOptions[key]="auto";
        ViRuntime.Save(migrated);
        Check(File.ReadAllText(old)==oldText && File.ReadAllText(bindings).Contains(extraBinding) &&
            ViRuntime.Load(true).AdvancedOptions[key]=="auto","prompt migration preserves bindings from the previous file");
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
