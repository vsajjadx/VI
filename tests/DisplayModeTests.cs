using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
using System.Web.Script.Serialization;
internal static class DisplayModeTests {
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static void Sync(ViSettings s){typeof(ViRuntime).GetMethod("Normalize",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});typeof(ViRuntime).GetMethod("Sync",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});}
 static void Main(){
  ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
  var root=AppDomain.CurrentDomain.BaseDirectory;
  var s=new ViSettings{GamePath=Path.Combine(root,"fixture","game_scarlett_master.exe"),CacheDirectory=Path.Combine(root,"cache")};
  Directory.CreateDirectory(Path.GetDirectoryName(s.GamePath));File.WriteAllBytes(s.GamePath,new byte[0]);
  s.MouseBindings=ViRuntime.DefaultMouseBindings();s.AdvancedOptions=ViRuntime.NormalizeAdvanced(null);
  ViQuality.Apply(s.AdvancedOptions,"optimized");
  s.AdvancedOptions["LARP_PIPELINE_WAIT_MS"]="8";
  s.AdvancedOptions["LARP_REFLEX"]="boost";
  Check(ViRuntime.OutputModes.Length==7&&ViRuntime.OutputModes.Select(m=>m[1]).Distinct().Count()==7,"all seven native output modes");
  string ini=Path.Combine(root,"data","7952987A","settings.ini"),cfg=Path.Combine(root,"vi-launcher.json");
  var js=new JavaScriptSerializer();
  foreach(string profile in new[]{"series-x","series-s"}){
   foreach(var mode in ViRuntime.OutputModes){
    s.Profile=profile;s.Resolution=mode[0];Sync(s);
    Check(s.Resolution==mode[0]&&ViRuntime.Resolution(s.Resolution)==mode[1]&&ViRuntime.ResolutionKey(mode[1])==mode[0],"normalize and map "+profile+" "+mode[1]);
    Check(File.ReadAllText(ini).Contains("resolution = "+mode[1]),"write native resolution "+mode[1]);
    File.WriteAllText(cfg,js.Serialize(s));File.SetLastWriteTimeUtc(cfg,DateTime.UtcNow.AddMinutes(-1));
    var got=ViRuntime.Load();
    Check(got.Profile==profile&&got.Resolution==mode[0],"read back "+profile+" "+mode[1]);
    Check(got.Dlss=="dlaa"&&got.Framegen==2&&got.Fps==1000&&got.AdvancedOptions["LARP_PIPELINE_WAIT_MS"]=="8","selected profile retained "+mode[1]);
   }
  }
  Check(ViRuntime.ResolutionKey("1440")=="s-1440"&&ViRuntime.ResolutionKey("1080to1440")=="s-1440"&&ViRuntime.ResolutionKey("2160p")=="4k","legacy aliases");
  Console.WriteLine("TOTAL PASS "+n);
 }
}
