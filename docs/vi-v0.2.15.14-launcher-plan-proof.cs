using System; using System.IO; using System.Linq; using System.Collections.Generic; using System.Reflection; using System.Diagnostics; using System.Runtime.CompilerServices;
class TexturePlanProof {
 static BindingFlags All=BindingFlags.Public|BindingFlags.NonPublic|BindingFlags.Static|BindingFlags.Instance;
 static object Call(Type t,string n,object o,params object[] a){return t.GetMethod(n,All).Invoke(o,a);}
 static void Must(bool b,string s){if(!b)throw new Exception(s);}
 static object Get(object o,string k){return o.GetType().GetProperty(k,All).GetValue(o,null);}
 static void Set(object o,string k,object v){o.GetType().GetProperty(k,All).SetValue(o,v,null);}
 static int Main(string[] a){try{
  string exe=Path.GetFullPath(a[0]), home=Path.GetFullPath(a[1]);
  var asm=Assembly.LoadFrom(exe);var rt=asm.GetType("ViRuntime",true);RuntimeHelpers.RunClassConstructor(rt.TypeHandle);
  rt.GetField("Root",All).SetValue(null,Path.GetDirectoryName(exe)+Path.DirectorySeparatorChar);
  rt.GetField("ConfigPath",All).SetValue(null,Path.Combine(home,"launcher.json"));rt.GetField("LegacyConfig",All).SetValue(null,Path.Combine(home,"absent.json"));
  Environment.SetEnvironmentVariable("VICTORY_HOME",home);Environment.SetEnvironmentVariable("VI_HOME",home);Environment.SetEnvironmentVariable("VICTORY_CACHE_DIR",Path.Combine(home,"cache"));Environment.SetEnvironmentVariable("VI_CACHE_DIR",Path.Combine(home,"cache"));
  var settings=Call(rt,"Load",null);string gpu=(string)rt.GetProperty("GpuName",All).GetValue(null,null);Console.WriteLine("GPU="+gpu);
  foreach(int fg in new[]{2,0}){
   Set(settings,"Framegen",fg);Set(settings,"FramegenReady",fg!=0);Set(settings,"Resolution","1080");Set(settings,"Profile","series-s");Set(settings,"Dlss","quality");
   string[] args=((IEnumerable<string>)Call(rt,"PlayArgs",null,settings)).ToArray();args[0]="launcher-plan";
   var info=(ProcessStartInfo)Call(rt,"StartInfo",null,settings,args,true,false);
   using(var p=Process.Start(info)){
    var ot=p.StandardOutput.ReadToEndAsync();var et=p.StandardError.ReadToEndAsync();Must(p.WaitForExit(20000),"plan timeout");Must(p.ExitCode==0,"plan failed "+et.Result);
    string output=ot.Result;File.WriteAllText(Path.Combine(home,Path.GetFileName(exe)+"-fg"+fg+".plan.txt"),output+"\r\n"+et.Result);
    var v=new Dictionary<string,string>();foreach(var line in output.Split('\n')){int i=line.IndexOf('=');if(i>0)v[line.Substring(0,i)]=line.Substring(i+1).TrimEnd('\r');}
    Console.WriteLine(Path.GetFileName(exe)+" FG="+fg);foreach(var key in new[]{"VICTORY_CARD_ROOM_FOR_TARGETS_MB","VICTORY_HEAP_TWIN","VICTORY_PAGE_BUFFERS","VICTORY_TEXTURE_ROOM_PERCENT","VICTORY_FSR_FRAMEGEN","VICTORY_FRAMEGEN_X","VICTORY_MENU_S_OUT","VICTORY_DLSS_MODE"}){string val;Console.WriteLine(key+"="+(v.TryGetValue(key,out val)?val:"<unset>"));}
    Must(v.ContainsKey("VICTORY_CARD_ROOM_FOR_TARGETS_MB")&&v["VICTORY_CARD_ROOM_FOR_TARGETS_MB"]=="2048","reserve missing");Must(v.ContainsKey("VICTORY_PAGE_BUFFERS")&&v["VICTORY_PAGE_BUFFERS"]=="3","pagebuf missing");Must(v.ContainsKey("VICTORY_HEAP_TWIN")&&v["VICTORY_HEAP_TWIN"]=="1","twin missing");
    Must(v["VICTORY_SHADER_OPT"]==(fg==0?"831":"63"),"optimizer flag mismatch");Must(v["VICTORY_APU_ASYNC"]==(fg==0?"1":"0"),"APU flag mismatch"); var prep=(ProcessStartInfo)Call(rt,"StartInfo",null,settings,new string[]{"preload"},true,false);Must(prep.EnvironmentVariables["VICTORY_SHADER_OPT"]==(fg==0?"831":"63"),"prep shader key mismatch");Must(prep.EnvironmentVariables["VICTORY_APU_ASYNC"]==(fg==0?"1":"0"),"prep APU mismatch"); Console.WriteLine("SHADER_OPT="+v["VICTORY_SHADER_OPT"]+" APU_ASYNC="+v["VICTORY_APU_ASYNC"]); Must(v["VICTORY_DSTORAGE_ORDER"]==(fg==0?"oldest":"fair"),"storage policy mismatch");Must(v["VICTORY_DSP_ASYNC"]=="0","DSP must stay synchronous");Must(prep.EnvironmentVariables["VICTORY_DSTORAGE_ORDER"]==(fg==0?"oldest":"fair"),"prep storage mismatch");Must(prep.EnvironmentVariables["VICTORY_DSP_ASYNC"]=="0","prep DSP mismatch");Console.WriteLine("STORAGE="+v["VICTORY_DSTORAGE_ORDER"]+" DSP_ASYNC="+v["VICTORY_DSP_ASYNC"]); if(fg==2){Must(v["VICTORY_TEXTURE_ROOM_PERCENT"]=="80","FG budget safety limit changed");Must(v["VICTORY_FSR_FRAMEGEN"]=="1","FSR changed");}Must(v["VICTORY_MENU_S_OUT"]=="1080","output changed");Must(v["VICTORY_DLSS_MODE"]=="quality","DLSS changed");
   }
  }Console.WriteLine("ALL_PLAN_TESTS_PASS");return 0;
 }catch(Exception e){Console.Error.WriteLine(e);return 1;}}
}