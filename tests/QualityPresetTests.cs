using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
using System.Web.Script.Serialization;
internal static class QualityPresetTests {
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static void Sync(ViSettings s){typeof(ViRuntime).GetMethod("Sync",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});}
 static void Main(){
  ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
  var root=AppDomain.CurrentDomain.BaseDirectory;
  var s=new ViSettings{GamePath=Path.Combine(root,"fixture","game_scarlett_master.exe"),CacheDirectory=Path.Combine(root,"cache")};
  Directory.CreateDirectory(Path.GetDirectoryName(s.GamePath));File.WriteAllBytes(s.GamePath,new byte[0]);
  var a=ViRuntime.NormalizeAdvanced(null);s.AdvancedOptions=a;s.MouseBindings=ViRuntime.DefaultMouseBindings();
  Check(ViQuality.Rows.Length==74&&ViQuality.Rows.Select(x=>x.Key).Distinct().Count()==74,"74 unique graphics controls");
  Check(ViQuality.Rows.All(r=>ViOptionSpec.All.Count(x=>x.Key==r.Key)==1),"all preset controls have real native specs");
  Check(ViQuality.Groups.All(g=>ViQuality.Rows.Any(r=>r.Group==g)),"five complete quality groups");
  a["LARP_PIPELINE_WAIT_MS"]="8";a["VI_STREAM_BUDGET_MB"]="5000";a["LARP_REFLEX"]="boost";
  a["LARP_HEAP_AHEAD"]="1";a["LARP_BUFFER_AHEAD"]="1";a["LARP_MFG_UNLOCKER"]="0";
  foreach(string preset in ViQuality.Names){
   ViQuality.Apply(a,preset);
   Check(ViQuality.Detect(a)==preset,"preset identity "+preset);
   Check(ViQuality.Rows.All(r=>ViOptionSpec.All.Single(x=>x.Key==r.Key).Values.Contains(a[r.Key])),"valid engine values "+preset);
   Check(ViQuality.Rows.All(r=>a[r.Key]==ViQuality.Value(r,preset)),"all 74 rows change "+preset);
   Check(s.Resolution=="1080"&&s.Dlss=="dlaa"&&s.Framegen==2&&s.Fps==1000&&a["LARP_REFLEX"]=="boost","independent display and frame settings "+preset);
  }
  ViQuality.Apply(a,"high");a["VI_NATIVE_global_illumination_quality"]="medium";
  Check(ViQuality.Detect(a)=="custom","manual change sets Custom");
  ViQuality.Apply(a,"optimized");
  Check(a["VI_NATIVE_global_illumination_quality"]=="low"&&a["VI_NATIVE_grass_lod"]=="0.5"&&a["LARP_TEXTURE_DETAIL"]=="full","optimized selected baseline restored");
  Check(a["LARP_HEAP_AHEAD"]=="1"&&a["LARP_BUFFER_AHEAD"]=="1"&&a["VI_STREAM_BUDGET_MB"]=="5000"&&a["LARP_PIPELINE_WAIT_MS"]=="8","performance switches unchanged");
  Sync(s);
  string ini=Path.Combine(root,"data","7952987A","settings.ini");
  string cfg=Path.Combine(root,"vi-launcher.json");
  string text=File.ReadAllText(ini);
  Check(text.Contains("global_illumination_quality = low")&&text.Contains("tex_lod_scale_global = default"),"optimized values written to native file");
  File.AppendAllText(ini,"\r\n# preserve this comment\r\nunknown_custom_setting = 123\r\n");
  ViQuality.Apply(a,"medium");Sync(s);
  text=File.ReadAllText(ini);
  Check(text.Contains("global_illumination_quality = medium")&&text.Contains("grass_lod = 0.75")&&text.Contains("texture_detail = 1 level down"),"quality changes actual native file");
  Check(text.Contains("unknown_custom_setting = 123")&&text.Contains("# preserve this comment"),"unrelated settings retained");
  File.WriteAllText(cfg,new JavaScriptSerializer().Serialize(s));
  var loaded=ViRuntime.Load();
  Check(ViQuality.Detect(loaded.AdvancedOptions)=="medium","preset survives save/load");
  Check(loaded.AdvancedOptions["LARP_HEAP_AHEAD"]=="1"&&loaded.AdvancedOptions["LARP_BUFFER_AHEAD"]=="1","hidden options survive round trip");
  Check(loaded.Dlss=="dlaa"&&loaded.Framegen==2&&loaded.Fps==1000,"previous display profile survives");
  Console.WriteLine("TOTAL PASS "+n);
 }
}
