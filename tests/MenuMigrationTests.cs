using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
using System.Web.Script.Serialization;
internal static class MenuMigrationTests {
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static void Sync(ViSettings s){
   // Test fixture only. Do not call Save while the unrelated benchmark
   // engine is running; paths derive from this test executable's own root.
   typeof(ViRuntime).GetMethod("Sync",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});
 }
 static void Main(){ ViRuntime.ProfileOverride=null; ViRuntime.KeepIntro=false;
   var root=AppDomain.CurrentDomain.BaseDirectory;
   var s=new ViSettings();
   s.GamePath=Path.Combine(root,"fixture","game_scarlett_master.exe");
   Directory.CreateDirectory(Path.GetDirectoryName(s.GamePath));
   File.WriteAllBytes(s.GamePath,new byte[0]); // never executed
   s.CacheDirectory=Path.Combine(root,"cache");
   s.AdvancedOptions=ViRuntime.NormalizeAdvanced(null);
   var keys=ViOptionSpec.All.Where(x=>x.Key.StartsWith("VI_NATIVE_")&&!x.Key.StartsWith("VI_NATIVE_CONTROL_")).ToArray();
   Check(new[]{"VI_NATIVE_nvapi_cvv","VI_NATIVE_scaling_mode","VI_NATIVE_taa","VI_NATIVE_motion_blur","VI_NATIVE_sync_interval","VI_NATIVE_directional_shadow_quality","VI_NATIVE_global_illumination_quality","VI_NATIVE_local_shadow_quality","VI_NATIVE_mirror_quality","VI_NATIVE_reflection_quality","VI_NATIVE_subsurface_scatter_quality","VI_NATIVE_decoration_texture_shift","VI_NATIVE_deepsurface_quality","VI_NATIVE_shadow_soft_shadows","VI_NATIVE_volumetrics_lighting_quality","VI_NATIVE_volumetrics_raymarch_resolution_unclamped","VI_NATIVE_water_lighting_quality","VI_NATIVE_water_simulation_quality"}.All(k=>keys.Any(x=>x.Key==k)),"all 18 native restart rows remain present");
   Check(keys.Select(x=>x.Key).Distinct().Count()==keys.Length,"unique native settings");
   Check(ViRuntime.RenamedNativeKeys.Count==21,"all upstream key renames accounted for");
   var legacy=new Dictionary<string,string>();
   legacy["VI_NATIVE_lod_scale"]="1.5";
   legacy["VI_NATIVE_tex_lod_scale_global"]="0.75";
   var migrated=ViRuntime.NormalizeAdvanced(legacy);
   Check(migrated["VI_NATIVE_object_detail_distance"]=="1.5"&&migrated["VI_NATIVE_texture_distance_all"]=="0.75","old JSON graphics keys migrate");
   legacy["VI_NATIVE_texture_distance_all"]="1";
   Check(ViRuntime.NormalizeAdvanced(legacy)["VI_NATIVE_texture_distance_all"]=="1","canonical JSON value takes precedence");
   s.AdvancedOptions["VI_NATIVE_global_illumination_quality"]="high";
   s.AdvancedOptions["VI_NATIVE_CONTROL_keyboard_driving"]="1";
   s.AdvancedOptions["VI_NATIVE_CONTROL_vehicle_auto_center"]="auto";
   var start=ViRuntime.StartInfo(s,new string[0],false);
   Check(start.EnvironmentVariables["LARP_FRAME_RATE"]=="1000"&&start.EnvironmentVariables["LARP_PIPELINE_WAIT_MS"]=="8","selected cap and skip preserved");
   Sync(s);
   string ini=Path.Combine(root,"data","7952987A","settings.ini");
   string control=Path.Combine(root,"data","vi-controls.ini");
   string panel=Path.Combine(root,"data","vi-live-settings.txt");
   string config=Path.Combine(root,"vi-launcher.json");
   var js=new JavaScriptSerializer();
   File.WriteAllText(config,js.Serialize(s));
   Check(File.ReadAllText(ini).Contains("global_illumination_quality = high"),"restart choice written into native INI");
   Check(File.ReadAllText(ini).Contains("frame_rate = 1000")&&File.ReadAllText(ini).Contains("upscaler_mode = native"),"DLAA and uncapped native values");
   Check(File.ReadAllText(ini).Contains("grass_lod = 0.5"),"unrelated selected settings preserved");
   Check(File.ReadAllText(control).Contains("keyboard_driving = 1")&&File.ReadAllText(control).Contains("vehicle_auto_center = auto"),"startup control keys mapped to correct file");
   Check(!File.ReadAllText(ini).Contains("CONTROL_")&&!File.ReadAllText(control).Contains("LAYOUT ="),"no accidental metadata keys");
   Check(File.ReadAllText(panel).Contains("VI_MENU_SCHEMA = 2"),"new menu persistence schema");
   File.AppendAllText(ini,"\r\nlod_scale = 1.5\r\ntex_lod_scale_global = 0.75\r\n");
   File.AppendAllText(Path.Combine(root,"data","7952987A","menu_style.ini"),"\r\nds_trigger_strength = weak\r\nds_lightbar = blue\r\nhaptics_gain = 12\r\n");
   File.AppendAllText(ini,"\r\n# test-marker\r\nframe_rate = 120\r\nexposure = +0.25\r\nreflex = boost\r\n");
   File.AppendAllText(panel,"\r\nVI_BINDINGS = 65:LeftLeft,66:A\r\nVI_PERF_SIZE = 2\r\nVI_FULLSCREEN = 0\r\n");
   File.SetLastWriteTimeUtc(config,DateTime.UtcNow.AddMinutes(-1));
   var loaded=ViRuntime.Load();
   Check(loaded.Fps==120&&loaded.AdvancedOptions["LARP_EXPOSURE"]=="+0.25","live native settings restored on next launch");
   Check(loaded.AdvancedOptions["VI_PERF_SIZE"]=="2"&&loaded.AdvancedOptions["VI_FULLSCREEN"]=="0","live HUD and window mode persisted");
   Check(loaded.MouseBindings["A"].SequenceEqual(new[]{66})&&loaded.MouseBindings["LeftLeft"].SequenceEqual(new[]{65}),"live VI bindings persist");
   Check(loaded.AdvancedOptions["VI_NATIVE_global_illumination_quality"]=="high","restart settings round-trip");
   Check(loaded.AdvancedOptions["VI_NATIVE_object_detail_distance"]=="1.5"&&loaded.AdvancedOptions["VI_NATIVE_texture_distance_all"]=="0.75","old INI names migrate on load");
   Check(loaded.AdvancedOptions["LARP_DS_TRIGGER_STRENGTH"]=="weak"&&loaded.AdvancedOptions["LARP_DS_LIGHTBAR"]=="blue"&&loaded.AdvancedOptions["LARP_HAPTICS_GAIN_DB"]=="12","F1 controller edits persist in launcher");
   Check(ViRuntime.DecodeMouseBindings("65:A,65:B")==null&&ViRuntime.DecodeMouseBindings("112:A")==null,"reject duplicate and reserved bindings");
   Sync(loaded);
   Check(File.ReadAllText(ini).Contains("# test-marker"),"unrelated comments preserved");
   start=ViRuntime.StartInfo(loaded,new string[0],false);
   Check(start.EnvironmentVariables["LARP_PERF_OVERLAY"]=="medium"&&start.EnvironmentVariables["LARP_VI_BINDINGS"]=="66:A,65:LeftLeft","runtime receives saved live values");
   using(var view=new ViCompileView()){
     view.Observe("VI_STARTUP_PROGRESS 3 of 10 pipelines; loaded=1 compiled=2 cached=0");
     Check(view.Stage=="Compiling and restoring pipelines","preparation label distinguishes new compiles");
   }
   Console.WriteLine("TOTAL PASS "+n);
 }
}
