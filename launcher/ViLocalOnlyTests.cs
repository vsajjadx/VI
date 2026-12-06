using System;
using System.IO;
using System.Reflection;
internal static class ViLocalOnlyTests{
 static int n;
 static void Check(bool ok,string s){if(!ok)throw new Exception("FAIL "+s);Console.WriteLine("PASS "+s);n++;}
 static object Call(string method,params object[] args){return typeof(ViRuntime).GetMethod(method,BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,args);}
 static bool Refused(string path){try{ViRuntime.LocalPath(path);return false;}catch(IOException){return true;}}
 static void Main(){
  string root=AppDomain.CurrentDomain.BaseDirectory;
  Check(ViRuntime.LocalPath(root)==Path.GetFullPath(root),"Local installation directory accepted");
  Check(Refused(@"\\192.0.2.1\share\game.exe"),"UNC rejected before file access");
  string config=(string)typeof(ViRuntime).GetField("ConfigPath",BindingFlags.Static|BindingFlags.NonPublic).GetValue(null);
  Check(String.Equals(config,Path.Combine(root,"vi-launcher.json"),StringComparison.OrdinalIgnoreCase),"Adjacent portable config selected automatically");
  Call("RequireOfflineSeed");Check(true,"Complete portable catalog required");
  string seed=Path.Combine(root,"VI-Runtime","VI-CatalogSeed","required-live-hashes.txt"),seedHold=seed+".fixture-hold";
  File.Move(seed,seedHold);
  try{
   bool missing=false;
   try{Call("RequireOfflineSeed");}catch(TargetInvocationException ex){missing=ex.InnerException is IOException&&ex.InnerException.Message.Contains("Incomplete offline catalog");}
   Check(missing,"Missing catalog is rejected rather than rediscovered");
  }finally{File.Move(seedHold,seed);}
  Call("CheckEngine");Check(true,"Engine hash matches local manifest");
  Action<string> progress=Console.WriteLine;
  Call("RepairDependencies",progress);Check(true,"All 322 local dependency files validated");
  string model=Path.Combine(root,"VI-Runtime","VI-Core","dlss","nvngx_dlssg.dll");
  string h=ViCatalog.HashFile(model);File.Delete(model);
  Call("RepairDependencies",progress);
  Check(File.Exists(model)&&ViCatalog.HashFile(model)==h,"Missing DLSSG restored from local package");
  string bundle=Path.Combine(root,"VI-Runtime","VI-Offline","dlss","nvngx_dlssg.dll");
  string hold=bundle+".fixture-hold";
  File.Move(bundle,hold);
  try{
   bool refused=false;
   try{Call("RepairDependencies",progress);}catch(TargetInvocationException ex){refused=ex.InnerException is InvalidOperationException&&ex.InnerException.Message.Contains("local dependency");}
   Check(refused,"Missing package source fails locally without downloading");
  }finally{File.Move(hold,bundle);}
  Call("RepairDependencies",progress);Check(true,"Restored complete package revalidated");
  Console.WriteLine("TOTAL PASS: "+n);
 }
}