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
        var flags=BindingFlags.Instance|BindingFlags.NonPublic;
        using(var form=(Form)Activator.CreateInstance(typeof(ViLauncher),flags,null,new object[]{false},null)){
            var editors=(Dictionary<string,Control>)typeof(ViLauncher).GetField("engineOptionControls",flags).GetValue(form);
            Assert(editors.Count==schema.settings.Length,"engine controls count");
            int choices=0;
            foreach(var opt in schema.settings){
                var ctrl=editors["vi:"+opt.key] as ComboBox;
                Assert(ctrl!=null && ctrl.Items.Count>1,opt.key+" has no choices");
                for(int i=0;i<ctrl.Items.Count;i++) {
                    ctrl.SelectedIndex=i;
                    Assert(ctrl.SelectedIndex==i,opt.key+" selection");
                    choices++;
                }
                ctrl.SelectedIndex=0;
            }
            Console.WriteLine("PASS {0} editors, {1} selections, {2} groups",editors.Count, choices,schema.settings.Select(a=>a.group).Distinct().Count());
        }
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
