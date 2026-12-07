using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
internal static class SelectedProfileTests {
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static void Main(){
  ViRuntime.ProfileOverride=null; ViRuntime.KeepIntro=false;
  var s=new ViSettings();
  Check(s.Profile=="series-x"&&s.Resolution=="1080"&&s.Dlss=="dlaa"&&s.Framegen==2&&s.FramegenType=="fsr"&&s.FramegenReady,"selected display and FG");
  Check(s.Fps==1000&&s.MouseSensitivity==467&&s.MouseAimSensitivity==150,"uncapped and selected mouse sensitivity");
  s.AdvancedOptions=ViRuntime.NormalizeAdvanced(null);
  Check(s.AdvancedOptions["LARP_PIPELINE_WAIT_MS"]=="8"&&s.AdvancedOptions["LARP_REFLEX"]=="boost"&&s.AdvancedOptions["VI_STREAM_BUDGET_MB"]=="5000","selected advanced defaults");
  Check(s.AdvancedOptions["VI_MOUSE_CAPTURE"]=="auto"&&s.AdvancedOptions["LARP_PROMPTS"]=="playstation","input defaults");
  var root=AppDomain.CurrentDomain.BaseDirectory;
  s.GamePath=Path.Combine(root,"fixture","game_scarlett_master.exe");
  s.CacheDirectory=Path.Combine(root,"cache");
  Directory.CreateDirectory(Path.GetDirectoryName(s.GamePath));
  File.WriteAllBytes(s.GamePath,new byte[0]); // never executed
  var args=new string[0];
  var start=ViRuntime.StartInfo(s,args,false);
  Check(start.EnvironmentVariables["LARP_FRAME_RATE"]=="1000"&&start.EnvironmentVariables["LARP_PIPELINE_WAIT_MS"]=="8","effective env uncapped and skip 8 ms");
  Check(start.EnvironmentVariables["LARP_VI_F2_FG"]=="1","FG toggle available");
  ViRuntime.Save(s);
  var ini=Path.Combine(root,"data","7952987A","settings.ini");
  string content=File.ReadAllText(ini);
  Check(content.Contains("upscaler_mode = native")&&content.Contains("frame_generation = 2x")&&content.Contains("reflex = boost"),"selected graphics seeded");
  Check(content.Contains("global_illumination_quality = high")&&content.Contains("lighting_quality = high")&&content.Contains("vrs_enabled = on")&&content.Contains("grass_lod = 0.5"),"selected native quality settings seeded");
  File.AppendAllText(ini,"\r\n# test-marker\r\n");
  ViRuntime.Save(s);
  Check(File.ReadAllText(ini).Contains("# test-marker"),"existing native settings preserved");
  var old=ViRuntime.NormalizeAdvanced(new Dictionary<string,string>{{"LARP_PIPELINE_WAIT_MS","0"},{"LARP_REFLEX","off"},{"VI_STREAM_BUDGET_MB","2500"}});
  Check(old["LARP_PIPELINE_WAIT_MS"]=="0"&&old["LARP_REFLEX"]=="off"&&old["VI_STREAM_BUDGET_MB"]=="2500","existing advanced preferences preserved");
  Check(ViRuntime.DefaultMouseBindings()["A"].SequenceEqual(new[]{32,13,71}),"selected key mapping");
  Console.WriteLine("TOTAL PASS "+n);
 }
}
