using System;using System.IO;using System.Text;using System.Linq;using System.Collections.Generic;
internal static class ViCatalogTests {
 static void Book(string file,string tag,params byte[][] records){
  using(var f=File.Create(file))using(var w=new BinaryWriter(f)){w.Write(Encoding.ASCII.GetBytes(tag));foreach(var b in records){w.Write((uint)b.Length);w.Write(b);}}
 }
 static void Check(bool ok,string s){if(!ok)throw new Exception("FAIL "+s);Console.WriteLine("PASS "+s);}
 static void Main(string[] args){
  string r=args[0];Directory.CreateDirectory(r);
  string a=Path.Combine(r,"a.bin"),b=Path.Combine(r,"b.bin"),c=Path.Combine(r,"c.bin");
  var x=new byte[]{1,2,3};var y=new byte[]{4,5,6};var z=new byte[]{7,8,9};
  Book(a,"VICPSOS1",x,y);Book(b,"VICPSOS1",y,z);Book(c,"VICPSOS1",x);
  Check(ViCatalog.MergeBook(a,"VICPSOS1",new[]{b})==3,"union preserves old and new exact records");
  string h=ViCatalog.HashFile(a);
  Check(ViCatalog.MergeBook(a,"VICPSOS1",new[]{c})==3&&ViCatalog.HashFile(a)==h,"smaller seed cannot reduce catalog");
  File.AppendAllText(b,"torn");
  bool refused=false;try{ViCatalog.MergeBook(a,"VICPSOS1",new[]{b});}catch(IOException){refused=true;}
  Check(refused&&ViCatalog.HashFile(a)==h,"torn input rejected without replacing master");
  string q=Path.Combine(r,"q.txt"),q2=Path.Combine(r,"q2.txt");
  File.WriteAllText(q,new string('1',32)+"\n"+new string('2',32)+"\n");File.WriteAllText(q2,new string('2',32)+"\n"+new string('3',32)+"\n");
  Check(ViCatalog.MergeQuads(q,new[]{q2})==3,"quad variants monotonic union");
  Check(ViCatalog.MergeQuads(q,new[]{q2})==3,"repeat is idempotent");
  string executable=Path.Combine(r,"game.exe");File.WriteAllBytes(executable,x);
  string id=ViCatalog.TitleId(executable);File.AppendAllText(executable,"changed");
  string changed=ViCatalog.TitleId(executable);
  Check(id!=changed,"title identity refreshed when same path changes");
  string scoped=ViCatalog.IsolateCache(Path.Combine(r,"cache"),changed);
  Check(ViCatalog.ScopedCache(scoped,changed)&&ViCatalog.IsolateCache(scoped,changed)==scoped,"alternative title cache path is isolated and idempotent");
  Check(!ViCatalog.ScopedCache(scoped,id)&&!ViCatalog.ScopedCache(Path.Combine(r,"cache"),changed),"foreign and unscoped caches are excluded");
  Check(ViCatalog.ForeignScopedCache(scoped,id)&&ViCatalog.IsolateCache(scoped,id)==ViCatalog.IsolateCache(Path.Combine(r,"cache"),id),"switching titles cannot nest or reuse foreign cache paths");
  string empty=Path.Combine(r,"empty-catalog");Directory.CreateDirectory(empty);
  Book(Path.Combine(empty,ViCatalog.Recipes),"VICPSOS1");
  Book(Path.Combine(empty,ViCatalog.Shaders),"VICPSHD1");
  Check(!ViCatalog.HasBooks(empty)&&ViCatalog.NeedsDiscovery(empty),"empty books require real title discovery");
  Console.WriteLine("TOTAL PASS: 10");
 }
}