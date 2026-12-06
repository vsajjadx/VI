using System;
using System.IO;
using System.Reflection;
using System.Diagnostics;
using System.Collections.Generic;
internal static class ViRuntimeReceiptTests{
 static int n;
 static void Check(bool ok,string s){if(!ok)throw new Exception("FAIL "+s);Console.WriteLine("PASS "+s);n++;}
 static string Verify(){
  var messages=new List<string>();var sw=Stopwatch.StartNew();
  typeof(ViRuntime).GetMethod("RepairDependencies",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{(Action<string>)(x=>messages.Add(x))});
  string last=messages[messages.Count-1];Console.WriteLine(last+" elapsed_ms="+sw.ElapsedMilliseconds);return last;
 }
 static void Main(){
  var root=AppDomain.CurrentDomain.BaseDirectory;
  Check(Verify().Contains("644 hashes, 0 receipt hits"),"first pass hashes all 322 pairs");
  Check(Verify().Contains("0 hashes, 644 receipt hits"),"second pass reads zero dependency payloads");
  string target=Path.Combine(root,"VI-Runtime","VI-Core","dlss","nvngx_dlssg.dll");
  string before=ViCatalog.HashFile(target);
  using(var f=new FileStream(target,FileMode.Open,FileAccess.ReadWrite)){int b=f.ReadByte();f.Position=0;f.WriteByte((byte)(b^255));f.Flush(true);}
  File.SetLastWriteTimeUtc(target,DateTime.UtcNow.AddSeconds(3));
  Check(Verify().Contains("1 restored locally; 1 hashes, 643 receipt hits")&&ViCatalog.HashFile(target)==before,"one changed file is rehashed and repaired locally");
  File.Delete(target);
  Check(Verify().Contains("1 restored locally; 0 hashes, 643 receipt hits")&&ViCatalog.HashFile(target)==before,"missing target repaired without full verification");
  string bundle=Path.Combine(root,"VI-Runtime","VI-Offline","dlss","nvngx_dlssg.dll");
  File.Move(bundle,bundle+".hold");
  bool refused=false;try{Verify();}catch(TargetInvocationException ex){refused=ex.InnerException is InvalidOperationException&&ex.InnerException.Message.Contains("local dependency");}finally{File.Move(bundle+".hold",bundle);}
  Check(refused,"missing offline source refused");
  string receipt=Path.Combine(root,"VI-Data","vi-runtime-verified-v1.json");
  File.WriteAllText(receipt,"invalid");
  Check(Verify().Contains("644 hashes, 0 receipt hits"),"invalid receipt forces one complete local verification");
  Check(Verify().Contains("0 hashes, 644 receipt hits"),"valid receipt reused again");
  Console.WriteLine("TOTAL PASS "+n);
 }
}