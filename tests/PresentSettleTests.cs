using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
internal static class PresentSettleTests{
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static Dictionary<string,string> Read(string path){
  var d=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
  foreach(string line in File.ReadAllLines(path)){
   string t=line.Trim();int i=t.IndexOf('=');
   if(i>0&&!t.StartsWith("#")&&!t.StartsWith(";"))d[t.Substring(0,i).Trim()]=t.Substring(i+1).Trim();
  }return d;
 }
 static void Main(){
  ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
  var defaults=ViRuntime.NormalizeAdvanced(null);
  Check(defaults["LARP_SETTLE_AT_PRESENT"]=="0","opt-in default");
  var s=ViRuntime.Load();
  Check(s.AdvancedOptions["LARP_SETTLE_AT_PRESENT"]=="1","enabled switch persists");
  var start=ViRuntime.StartInfo(s,new string[0],false);
  Check(start.EnvironmentVariables["LARP_SETTLE_AT_PRESENT"]=="1","forwarded to engine");
  Check(start.EnvironmentVariables["LARP_PIPELINE_WAIT_MS"]=="8","skip budget preserved");
  Check(s.Profile=="series-x"&&s.Resolution=="1080"&&s.Dlss=="dlaa"&&s.Framegen==2&&s.FramegenType=="fsr"&&s.Fps==1000,"selected graphics and FPS unchanged");
  Check(s.AdvancedOptions["LARP_REFLEX"]=="boost"&&s.AdvancedOptions["VI_STREAM_BUDGET_MB"]=="5000","Reflex and stream budget preserved");
  foreach(string k in new[]{"LARP_DYNAMIC_DEPTH_BIAS","LARP_TILE_ALLOC_PATCH","LARP_COPY_MEMO","LARP_TEXTURE_AT_CACHE","LARP_CULL_FIRST","LARP_COPY_SLABS","LARP_HEAP_AHEAD","LARP_BUFFER_AHEAD","LARP_ONE_MAKER"})Check(s.AdvancedOptions[k]=="1","preserve "+k);
  string ini=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"data","7952987A","settings.ini");
  var before=Read(ini);
  typeof(ViRuntime).GetMethod("Sync",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});
  var after=Read(ini);
  foreach(var pair in before){
   string value;
   if(!after.TryGetValue(pair.Key,out value)||value!=pair.Value)Console.WriteLine("NATIVE_DIFF "+pair.Key+" "+pair.Value+" -> "+value);
  }
  foreach(var pair in after)if(!before.ContainsKey(pair.Key)&&pair.Value!="default")Console.WriteLine("NEW_NONDEFAULT "+pair.Key+" = "+pair.Value);
  s.AdvancedOptions["LARP_SETTLE_AT_PRESENT"]="0";
  Check(ViRuntime.StartInfo(s,new string[0],false).EnvironmentVariables["LARP_SETTLE_AT_PRESENT"]=="0","explicit disable forwarded");
  Console.WriteLine("TOTAL PASS "+n);
 }
}
