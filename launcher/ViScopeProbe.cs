using System;
using System.Reflection;
using System.Diagnostics;
internal static class ViScopeProbe{
 static void Main(){
  var s=ViRuntime.Load();
  var info=(ProcessStartInfo)typeof(ViRuntime).GetMethod("StartInfo",BindingFlags.NonPublic|BindingFlags.Static).Invoke(null,new object[]{s,new string[0],false,false});
  Console.WriteLine("SCOPE="+info.EnvironmentVariables["LARP_VI_CACHE_SCOPE"]);
  Console.WriteLine("CACHE="+info.EnvironmentVariables["LARP_CACHE_DIR"]);
 }
}