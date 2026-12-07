using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
using System.Web.Script.Serialization;
internal static class F1ParityTests {
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static void Sync(ViSettings s){
   typeof(ViRuntime).GetMethod("Normalize",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});
   typeof(ViRuntime).GetMethod("Sync",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{s});
 }
 static ViNativeControls.Row Row(string k){return ViNativeControls.Rows.Single(r=>r.Key==k);}
 static void Main(){
  ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
  var root=AppDomain.CurrentDomain.BaseDirectory;
  var s=new ViSettings{GamePath=Path.Combine(root,"fixture","game_scarlett_master.exe"),CacheDirectory=Path.Combine(root,"cache")};
  Directory.CreateDirectory(Path.GetDirectoryName(s.GamePath));File.WriteAllBytes(s.GamePath,new byte[0]);
  s.MouseBindings=ViRuntime.DefaultMouseBindings();s.NativeBindings=ViNativeControls.Copy(null);s.AdvancedOptions=ViRuntime.NormalizeAdvanced(null);
  Check(ViNativeControls.Rows.Length==40&&ViNativeControls.Rows.Select(r=>r.Key).Distinct().Count()==40,"all 40 native F1 binding rows");
  Check(ViNativeControls.Value(Row("move_up"),s.NativeBindings)=="W","native default");
  ViNativeControls.ApplyProfile(s.NativeBindings,"classic");
  Check(ViNativeControls.Value(Row("sprint"),s.NativeBindings)=="SPACE"&&ViNativeControls.Value(Row("flight_fire"),s.NativeBindings)=="SPACE, NUM0","actual classic mapping");
  ViNativeControls.ApplyProfile(s.NativeBindings,"custom");
  Check(ViNativeControls.Value(Row("flight_fire"),s.NativeBindings)=="SPACE, NUM0","custom does not clear bindings");
  s.NativeBindings["moveup"]="Z";
  ViNativeControls.Bind(s.NativeBindings,Row("move_up"),65);
  Check(!s.NativeBindings.ContainsKey("moveup")&&s.NativeBindings["move_up"]=="0x41","canonical key rebind removes alias");
  ViNativeControls.Bind(s.NativeBindings,Row("horn"),null);
  Check(s.NativeBindings["horn"]=="none","clear native binding");
  Check(ViNativeControls.Reserved(112)&&ViNativeControls.Reserved(122)&&!ViNativeControls.Reserved(65),"reserved F1/F11 protection");
  s.AdvancedOptions["VI_CONTROL_LAYOUT"]="native";
  s.AdvancedOptions["LARP_PANEL_COLOR"]="plum";
  s.AdvancedOptions["LARP_PANEL_CORNER"]="bottom-right";
  s.AdvancedOptions["LARP_PANEL_SCALE"]="120";
  s.AdvancedOptions["LARP_PANEL_OPACITY"]="75";
  s.AdvancedOptions["LARP_PANEL_SMALL_DETAIL"]="0";
  s.AdvancedOptions["VI_FULLSCREEN"]="0";
  s.AdvancedOptions["LARP_EXPOSURE"]="default";
  s.AdvancedOptions["LARP_TEXTURE_DETAIL"]="default";
  s.AdvancedOptions["LARP_REFLEX"]="default";
  Sync(s);
  string control=Path.Combine(root,"data","vi-controls.ini"),ini=Path.Combine(root,"data","7952987A","settings.ini"),menu=Path.Combine(root,"data","7952987A","menu_style.ini"),panel=Path.Combine(root,"data","vi-live-settings.txt"),cfg=Path.Combine(root,"vi-launcher.json");
  string c=File.ReadAllText(control),style=File.ReadAllText(menu);
  Check(c.Contains("move_up = 0x41")&&c.Contains("horn = none")&&c.Contains("profile = custom"),"native file matches selected bindings");
  Check(style.Contains("panel_color = plum")&&style.Contains("panel_corner = bottom-right")&&style.Contains("panel_scale = 120")&&style.Contains("panel_opacity = 75")&&style.Contains("panel_small_detail = 0")&&style.Contains("display_mode = windowed"),"launcher updates F1 style file");
  string i=File.ReadAllText(ini);
  Check(i.Contains("exposure = default")&&i.Contains("texture_detail = default")&&i.Contains("reflex = default"),"F1 default choices preserved");
  var start=ViRuntime.StartInfo(s,new string[0],false);
  Check(!start.EnvironmentVariables.ContainsKey("LARP_VI_BINDINGS"),"native layout activates native bindings");
  var js=new JavaScriptSerializer();File.WriteAllText(cfg,js.Serialize(s));File.SetLastWriteTimeUtc(cfg,DateTime.UtcNow.AddMinutes(-2));
  var baseline=ViRuntime.Load();
  Check(baseline.NativeBindings["move_up"]=="0x41","native binding file loads");
  var draft=ViRuntime.CopySettings(baseline);
  draft.AdvancedOptions["VI_NATIVE_grass_lod"]="1";
  draft.MouseSensitivity=375;
  ViNativeControls.Bind(draft.NativeBindings,Row("horn"),72);
  File.AppendAllText(ini,"\r\nframe_rate = 144\r\nframe_generation = 3x\r\nframe_generator = mvfg\r\nlighting_quality = high\r\n");
  File.AppendAllText(control,"\r\nmove_up = Z\r\nads_sensitivity = 1.25\r\n");
  File.AppendAllText(menu,"\r\npanel_color = navy\r\npanel_scale = 90\r\n");
  File.AppendAllText(panel,"\r\nVI_PERF_SIZE = 2\r\nVI_FULLSCREEN = 1\r\nVI_BINDINGS = 65:A,66:B\r\n");
  var live=ViRuntime.Load();
  var merged=ViRuntime.MergeLiveSettings(baseline,draft,live);
  Check(merged.Fps==144&&merged.Framegen==2&&merged.FramegenType=="fsr","migrate legacy FG and clamp to repaired 2x");
  Check(merged.MouseSensitivity==375&&merged.MouseAimSensitivity==125,"merge independent sensitivities");
  Check(merged.AdvancedOptions["VI_NATIVE_grass_lod"]=="1"&&merged.AdvancedOptions["VI_NATIVE_lighting_quality"]=="high","merge native graphics changes");
  Check(merged.AdvancedOptions["LARP_PANEL_COLOR"]=="navy"&&merged.AdvancedOptions["LARP_PANEL_SCALE"]=="90"&&merged.AdvancedOptions["VI_PERF_SIZE"]=="2"&&merged.AdvancedOptions["VI_FULLSCREEN"]=="1","merge overlay changes from F1");
  Check(merged.NativeBindings["move_up"]=="Z"&&merged.NativeBindings["horn"]=="0x48","merge independent native bindings");
  Check(merged.MouseBindings["A"].SequenceEqual(new[]{65})&&merged.MouseBindings["B"].SequenceEqual(new[]{66}),"merge VI slot bindings");
  File.AppendAllText(control,"\r\n# keep this comment\r\nunknown_preference = keep\r\n");
  Sync(merged);
  Check(File.ReadAllText(control).Contains("unknown_preference = keep")&&File.ReadAllText(control).Contains("# keep this comment"),"preserve unrelated control values");
  ViNativeControls.Reset(merged.NativeBindings,true);Sync(merged);
  c=File.ReadAllText(control);
  Check(c.Contains("sprint = Ctrl")&&c.Contains("crouch = Shift")&&!c.Contains("move_up = Z")&&!c.Contains("horn = 0x48"),"standard FPS reset removes stale native bindings");
  ViNativeControls.Reset(merged.NativeBindings,false);Sync(merged);
  c=File.ReadAllText(control);
  Check(c.Contains("profile = modern")&&!c.Contains("sprint = Ctrl")&&!c.Contains("crouch = Shift")&&c.Contains("unknown_preference = keep"),"modern reset preserves unrelated settings");
  Check(merged.Resolution==baseline.Resolution&&merged.Dlss==baseline.Dlss,"resolution and upscaler unaffected");
  Console.WriteLine("TOTAL PASS "+n);
 }
}
