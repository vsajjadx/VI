using System;
using System.IO;
using System.Reflection;
using System.Collections.Generic;
using System.Linq;
using System.Windows.Forms;

internal static class ViParityHarness {
    static void Assert(bool ok,string label){ if(!ok)throw new Exception(label); }
    [STAThread] static void Main(){
        Application.EnableVisualStyles();
        var schema=ViRuntime.LoadEngineSettingsSchema("vi");
        var s=ViRuntime.Load();
        Assert(ViRuntime.EffectiveEngineOptions(s)["rt_local_shadows"]=="low","fresh local shadows");
        string title=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"data","7952987A");
        Directory.CreateDirectory(title);
        File.WriteAllText(Path.Combine(title,"settings.ini"),"rt_local_shadows = high\nrt_dynamic_shadows = on\nlocal_shadow_quality = high\n");
        var upgrade=ViRuntime.Load();
        var effective=ViRuntime.EffectiveEngineOptions(upgrade);
        Assert(upgrade.AdvancedOptions["VI_NATIVE_rt_local_shadows"]=="high","imported High");
        Assert(effective["rt_local_shadows"]=="low" && effective["rt_dynamic_shadows"]=="on" &&
               effective["local_shadow_quality"]=="high","street shadow profile");
        upgrade.EngineSettings["vi"]["rt_local_shadows"]="ultra";
        File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"vi-launcher.json"),
            new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(upgrade));
        Assert(ViRuntime.EffectiveEngineOptions(ViRuntime.Load())["rt_local_shadows"]=="ultra","explicit choice");
        Console.WriteLine("PASS fresh, inherited and explicit local shadow settings");
        File.WriteAllText(Path.Combine(title,"settings.ini"),"frame_generator = mvfg\nframe_generation = 5x\nhdr = off\n");
        var menuSettings=ViRuntime.Load(true);
        Assert(menuSettings.FramegenType=="lemon" && menuSettings.Framegen==5,"F1 Lemon 5x import");
        var menuEnv=ViRuntime.StartInfo(menuSettings,new[]{"run"},true).EnvironmentVariables;
        Assert(menuEnv["VI_LEMON_FG"]=="1" && menuEnv["VI_F1_FG_LIMITS"].EndsWith(",6"),"F1 Lemon launch");
        Console.WriteLine("PASS F1 Lemon 5x restart");
        var pc=ViRuntime.CopySettings(menuSettings);
        pc.AdvancedOptions["VI_MOUSE_RESPONSE"]="balanced";
        pc.AdvancedOptions["VI_MOUSE_CAPTURE"]="1";
        pc.AdvancedOptions["VI_MOUSE_CAMERA"]="direct";
        pc.AdvancedOptions["VI_CONTROL_LAYOUT"]="vi";
        pc.AdvancedOptions["VI_PROMPTS"]="keyboard";
        pc.MouseKeyboard=true;pc.MouseSensitivity=55;pc.MouseAimSensitivity=70;
        pc.MouseBindings=ViRuntime.RecommendedPcBindings();
        var codes=pc.MouseBindings.SelectMany(v=>v.Value).ToArray();
        Assert(codes.Distinct().Count()==codes.Length && !codes.Any(ViNativeControls.Reserved),"PC mapping has no duplicate or reserved keys");
        var ini=ViRuntime.LarpBindingText(pc);
        Assert(ini.Contains("Sensitivity = 0.55\r\n")&&ini.Contains("ads_sensitivity = 0.7\r\n"),"precision actual engine calibration");
        Assert(ini.Contains("MoveUp = 0x57")&&ini.Contains("Y = 0x46")&&ini.Contains("DpadRight = 0x27, 0x45"),"recommended PC movement and interaction");
        var penv=ViRuntime.StartInfo(pc,new[]{"run"},true).EnvironmentVariables;
        Assert(penv["SUSPECT_RAWINPUT_THREAD"]=="1"&&penv["SUSPECT_MOUSE_SMOOTH"]=="auto"&&penv["SUSPECT_CONTROLS"]=="mnk"&&penv["SUSPECT_MOUSE_CAMERA"]=="direct"&&penv["SUSPECT_PROMPTS"]=="keys","precision native pipeline");
        pc.AdvancedOptions["VI_MOUSE_RESPONSE"]="raw";
        Assert(ViRuntime.StartInfo(pc,new[]{"run"},true).EnvironmentVariables["SUSPECT_MOUSE_SMOOTH"]=="off","raw mode bypasses smoothing");
        pc.AdvancedOptions["VI_MOUSE_CAPTURE"]="auto";
        Assert(ViRuntime.StartInfo(pc,new[]{"run"},true).EnvironmentVariables["SUSPECT_CONTROLS"]=="auto","automatic controller input");
        pc.AdvancedOptions["VI_MOUSE_CAPTURE"]="0";
        Assert(ViRuntime.StartInfo(pc,new[]{"run"},true).EnvironmentVariables["SUSPECT_CONTROLS"]=="pad","controller-only capture");
        ViRuntime.ImportPrecisionMouse(pc,new Dictionary<string,string>{{"Sensitivity","0.72"},{"ads_sensitivity","0.85"}});
        Assert(pc.MouseSensitivity==72&&pc.MouseAimSensitivity==85,"precision F1 roundtrip");
        ViRuntime.ImportPrecisionMouse(pc,new Dictionary<string,string>{{"Sensitivity","NaN"},{"ads_sensitivity","9000"}});
        Assert(pc.MouseSensitivity==72&&pc.MouseAimSensitivity==85,"invalid sensitivity ignored");
        pc.AdvancedOptions["VI_MOUSE_RESPONSE"]="legacy";pc.MouseSensitivity=100;pc.MouseAimSensitivity=70;
        Assert(ViRuntime.LarpBindingText(pc).Contains("Sensitivity = 0.045\r\n"),"legacy calibration unchanged");
        Console.WriteLine("PASS PC precision modes, input source, reserved shortcuts and F1 calibration");
        var flags=BindingFlags.Instance|BindingFlags.NonPublic;
        using(var form=(Form)Activator.CreateInstance(typeof(ViLauncher),flags,null,new object[]{false},null)){
            var editors=(Dictionary<string,Control>)typeof(ViLauncher).GetField("engineOptionControls",flags).GetValue(form);
            var visible=schema.settings.Where(ViLauncher.VisibleEngineOption).ToArray();
            var read=typeof(ViLauncher).GetMethod("ReadSettings",flags);
            var draftBefore=(ViSettings)read.Invoke(form,null);
            Assert(editors.Count==0,"advanced engine editor widgets deferred");
            var nativeButtons=(Dictionary<string,Button>)typeof(ViLauncher).GetField("nativeBindingButtons",flags).GetValue(form);
            Assert(nativeButtons.Count==0,"native binding widgets deferred");
            typeof(ViLauncher).GetMethod("EnsureAllEngineAreas",flags).Invoke(form,null);
            typeof(ViLauncher).GetMethod("EnsureNativeBindingsPage",flags).Invoke(form,null);
            var draftAfter=(ViSettings)read.Invoke(form,null);
            Assert(draftBefore.EngineSettings["vi"].OrderBy(x=>x.Key).SequenceEqual(draftAfter.EngineSettings["vi"].OrderBy(x=>x.Key)),"visiting lazy pages does not edit the saved engine draft");
            Assert(draftBefore.NativeBindings.OrderBy(x=>x.Key).SequenceEqual(draftAfter.NativeBindings.OrderBy(x=>x.Key)),"building native key page preserves bindings");
            Assert(editors.Count==visible.Length,"visible engine controls count");
            Assert(nativeButtons.Count==ViNativeControls.Rows.Length,"all native binding editors built");
            var quick=ViQuickPlay.ReadLaunchProfile();
            var ui=(ViSettings)typeof(ViLauncher).GetMethod("SettingsForSave",flags).Invoke(form,null);
            var quickEffective=ViRuntime.EffectiveEngineOptions(quick);
            var uiEffective=ViRuntime.EffectiveEngineOptions(ui);
            Assert(quickEffective.OrderBy(x=>x.Key).SequenceEqual(uiEffective.OrderBy(x=>x.Key)),"direct Play matches Settings effective engine options");
            Assert(Enumerable.Range(1,ViRuntime.ModNames.Length).All(i=>ViRuntime.ModOn(quick,i)==ViRuntime.ModOn(ui,i)&&ViRuntime.ModPad(quick,i)==ViRuntime.ModPad(ui,i)),"direct Play matches every mod and shortcut");
            Assert(quick.NativeBindings.OrderBy(x=>x.Key).SequenceEqual(ui.NativeBindings.OrderBy(x=>x.Key)),"direct Play matches native controls");
            Console.WriteLine("PASS lazy options preserve all drafts; direct Play matches Settings engine, mods and bindings");
            Assert(!schema.settings.Any(o=>ViRuntime.RetiredOption(o.key)), "retired settings");
            Assert(visible.Any(o=>o.key=="fg_camera") && visible.Any(o=>o.key=="audio_output"),"launcher-only controls");
            var areas=(Dictionary<string,TableLayoutPanel>)typeof(ViLauncher).GetField("optionAreas",flags).GetValue(form);
            foreach(var opt in visible){
                var parent=areas[ViLauncher.OptionArea(opt)];
                Assert(parent.Contains(editors["vi:"+opt.key]),opt.key+" is outside its tab");
            }
            foreach(var key in new[]{"VI_DS_SPEAKER","VI_DS_SPEAKER_GAIN_DB","VI_DS_SPEAKER_RADIO"})
                Assert(areas["Audio"].Controls.Find(key,true).Length==1,"audio "+key);
            foreach(var pair in new Dictionary<string,string>{
                {"frame_generator","Frame generation"},{"fg_camera","Frame generation"},{"audio_output","Audio"},
                {"ray_tracing","Shadows & ray tracing"},{"vi_picture_mode","Display"},{"upscaler","Upscaling"},
                {"ds_effects","Controller"},{"vi_menu_pad_chord","Shortcuts"},{"panel_scale","Monitoring"},
                {"first_person_fov","Gameplay"},{"vi_card_budget_mb","Performance"},{"mixed_input","Mouse & keyboard"}})
                Assert(editors.ContainsKey("vi:"+pair.Key) && areas[pair.Value].Contains(editors["vi:"+pair.Key]),"tab for "+pair.Key);
            Assert(ViLauncher.OptionArea(schema.settings.Single(o=>o.key=="rr_mode"))=="Upscaling","RR mode for supported devices");
            Console.WriteLine("PASS topic routing and DualSense speaker placement");
            int choices=0;
            foreach(var opt in visible){
                var ctrl=editors["vi:"+opt.key] as ComboBox;
                Assert(ctrl!=null && ctrl.Items.Count>1,opt.key+" has no choices");
                for(int i=0;i<ctrl.Items.Count;i++) {
                    ctrl.SelectedIndex=i;
                    Assert(ctrl.SelectedIndex==i && !String.IsNullOrWhiteSpace(ctrl.GetItemText(ctrl.SelectedItem)),opt.key+" selection");
                    choices++;
                }
                ctrl.SelectedIndex=0;
            }
            Console.WriteLine("PASS {0} editors, {1} selections, {2} groups",editors.Count, choices,visible.Select(a=>a.group).Distinct().Count());
        }
        s.EngineSettings["vi"]["vi_picture_mode"]="native-1440p";
        var picture=ViRuntime.EffectiveEngineOptions(s);
        Assert(picture["resolution"]=="2560x1440" && picture["upscaler"]=="off" && picture["frame_generation"]=="off","picture mode");
        s.EngineSettings["vi"].Remove("vi_picture_mode");
        // Simulate a portable upgrade over a previous launcher installation.
        string root=AppDomain.CurrentDomain.BaseDirectory;
        string legacy=Directory.CreateDirectory(Path.Combine(root,"bin","shader-replace")).FullName;
        string local=Path.Combine(root,"bin","engines","vi","shader-replace");
        foreach(string verb in new[]{"precompile","run"}){
            var env=ViRuntime.StartInfo(s,new[]{verb},true).EnvironmentVariables;
            Assert(Directory.Exists(local)&&local!=legacy&&env["SUSPECT_SHADER_REPLACE"]==local&&env["LARP_SHADER_REPLACE"]==local,
                verb+" must not search for legacy shader overrides");
        }
        Console.WriteLine("PASS legacy shader override isolation for precompile and run");
        s.EngineSettings["vi"]=new Dictionary<string,string>();
        s.FramegenType="lemon";s.FramegenReady=true;s.AdvancedOptions["VI_HDR"]="0";
        foreach(int n in new[]{2,3,4,5,6}){
            s.Framegen=n;
            var options=ViRuntime.EffectiveEngineOptions(s);
            Assert(options["frame_generation"]==n+"x","factor "+n);
            var env=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
            Assert(env["VI_FG_RESUME_MULTIPLIER"]==n.ToString() && env["VI_LEMON_FG"]=="1","resume "+n);
        }
        Console.WriteLine("PASS Lemon 2x through 6x, saved resume multiplier");
        s.AdvancedOptions["VI_DS_SPEAKER_RADIO"]="0";s.AdvancedOptions["VI_DS_TOUCHPAD"]="0";s.FramegenReady=false;
        var quiet=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
        Assert(quiet["SUSPECT_DS_POLICE_RADIO"]=="0"&&quiet["SUSPECT_DS_TOUCHPAD_MAP"]=="0"&&quiet["VI_F2_FG"]=="0","disabled switches");
        s.AdvancedOptions["VI_DS_SPEAKER_RADIO"]="1";s.AdvancedOptions["VI_DS_TOUCHPAD"]="split";
        var live=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
        Assert(live["SUSPECT_DS_POLICE_RADIO"]=="1"&&live["SUSPECT_DS_TOUCHPAD_MAP"]=="1"&&live["SUSPECT_DS_TOUCHPAD"]=="split","controller switches");
        Console.WriteLine("PASS police radio, touchpad split and disable, F2 preference");
        foreach(var style in new[]{"auto","keyboard","playstation","xbox"}){
            s.AdvancedOptions["VI_PROMPTS"]=style;
            var promptEnv=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
            string expected=style=="auto"?null:style=="keyboard"?"keys":style;
            Assert(promptEnv["SUSPECT_PROMPTS"]==expected,style+" prompt selection");
        }
        Console.WriteLine("PASS auto, keyboard, PlayStation and Xbox prompts");
        var advanced=new Dictionary<string,string>{
            {"VI_MAP_MOUSE","wheel"},{"VI_NATIVE_hud_scale","125%"},
            {"VI_NATIVE_hud_placement","screen edges"},{"VI_NATIVE_nvapi_cvv","on"}
        };
        foreach(var pair in advanced){
            Assert(ViRuntime.NativeOptionSupported(pair.Key),pair.Key+" hidden");
            s.AdvancedOptions[pair.Key]=pair.Value;
        }
        var selected=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
        foreach(var pair in advanced){
            string key=ViRuntime.ViAdvancedLaunchOptions[pair.Key];
            Assert(selected[key]==(pair.Key=="VI_NATIVE_nvapi_cvv"?"1":pair.Value),key+" not applied");
            s.AdvancedOptions[pair.Key]="default";
        }
        var restored=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
        foreach(string key in ViRuntime.ViAdvancedLaunchOptions.Values)Assert(restored[key]==null,key+" default override");
        Console.WriteLine("PASS map wheel, HUD scale and placement, NVAPI CVV and defaults");
        foreach(var item in ViRuntime.ViLaunchOptions) {
            var opt=schema.settings.Single(x=>x.key==item.Key);
            var choice=opt.choices.First(v=>v!="default"&&v!=opt.@default);
            s.EngineSettings["vi"][item.Key]=choice;
            var env=ViRuntime.StartInfo(s,new string[]{"run"},true).EnvironmentVariables;
            Assert(!string.IsNullOrEmpty(env[item.Value]),item.Key+" missing from launch");
        }
        Console.WriteLine("PASS {0} controller, monitor and graphics option routes",ViRuntime.ViLaunchOptions.Count);
    }
}
