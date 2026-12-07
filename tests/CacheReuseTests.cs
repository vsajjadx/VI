using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
internal static class CacheReuseTests {
    static int n;
    static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
    static void Book(string file,string tag){
        Directory.CreateDirectory(Path.GetDirectoryName(file));
        using(var b=new BinaryWriter(File.Create(file))){b.Write(Encoding.ASCII.GetBytes(tag));b.Write((uint)3);b.Write(new byte[]{1,2,3});}
    }
    static void Catalog(string root){
        Book(Path.Combine(root,"pipelines","created-pipelines.bin"),"VICPSOS1");
        Book(Path.Combine(root,"pipelines","created-shaders.bin"),"VICPSHD1");
    }
    static string Scope(char key){return "blobs-windows-v1-"+new string(key,64)+"-0020000000100863-plain";}
    static string Blob(string root,string scope,char prefix,char name,byte value,bool good){
        var p=Path.Combine(root,"pipelines",scope,new string(prefix,2),new string(name,30));
        Directory.CreateDirectory(Path.GetDirectoryName(p));
        using(var b=new BinaryWriter(File.Create(p))){b.Write(Encoding.ASCII.GetBytes(good?"VICBLOB1":"INVALID!"));b.Write((ulong)1);b.Write(new byte[16]);b.Write(value);}
        return p;
    }
    static string To(string source,string from,string dest){return dest+source.Substring(from.Length);}
    static void Main(){
        ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
        var root=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"fixture");
        string a=Path.Combine(root,"old"), b=Path.Combine(root,"new"), fresh=Path.Combine(root,"fresh");
        Catalog(a);Catalog(b);
        Check(ViCacheReuse.HasCatalog(a),"recognize VI catalog pair");
        Check(!ViCacheReuse.HasCatalog(fresh),"absent catalog not recognized");
        Check(ViRuntime.SelectCacheLocation(a)==a,"selected existing cache preserved");
        Check(ViRuntime.SelectCacheLocation(fresh)==Path.Combine(fresh,"VI-cache"),"new cache name version independent");
        var legacy=Path.Combine(root,"legacy-parent","VI-1.2.3-cache");Catalog(legacy);
        Check(ViRuntime.SelectCacheLocation(Path.GetDirectoryName(legacy))==legacy,"legacy cache reused by selection");
        Check(ViCacheReuse.Sources(b,new[]{a,a,b,Path.Combine(b,"child"),root}).SequenceEqual(new[]{a}),"deduplicate sources and refuse nested roots");
        var old1=Blob(a,Scope('a'),'0','1',21,true);
        var old2=Blob(a,Scope('a'),'0','2',22,true);
        var old3=Blob(a,Scope('a'),'0','3',23,false);
        var old4=Blob(a,Scope('b'),'0','4',24,true);
        var old5=Blob(a,"blobs-unscoped",'0','5',25,true);
        var dst2=Blob(b,Scope('a'),'0','2',99,true);
        var before=File.ReadAllBytes(Path.Combine(b,"pipelines","created-pipelines.bin"));
        var result=ViCacheReuse.Import(a,b,null);
        Check(result.Copied==2&&result.Existing==1&&result.Skipped==1,"copy only scoped candidates, skip invalid header and existing");
        Check(File.Exists(To(old1,a,b))&&File.ReadAllBytes(To(old1,a,b)).SequenceEqual(File.ReadAllBytes(old1)),"copied content identical");
        Check(File.ReadAllBytes(dst2).Last()==99,"new destination blob not overwritten");
        Check(!File.Exists(To(old3,a,b))&&!File.Exists(To(old5,a,b)),"reject malformed and unscoped blobs");
        Check(File.Exists(To(old4,a,b))&&!File.Exists(Path.Combine(b,"pipelines",Scope('a'),"00",new string('4',30))),"driver scopes isolated");
        Check(result.Books==0&&before.SequenceEqual(File.ReadAllBytes(Path.Combine(b,"pipelines","created-pipelines.bin"))),"existing catalog preserved");
        var again=ViCacheReuse.Import(a,b,null);
        Check(again.Copied==0&&again.Existing==3,"idempotent import");
        var f=ViCacheReuse.Import(a,fresh,null);
        Check(f.Books==2&&ViCacheReuse.HasCatalog(fresh),"empty destination receives paired catalog");
        var partial=Path.Combine(root,"partial");
        Book(Path.Combine(partial,"pipelines","created-pipelines.bin"),"VICPSOS1");
        Check(ViCacheReuse.Import(a,partial,null).Books==0&&!File.Exists(Path.Combine(partial,"pipelines","created-shaders.bin")),"partial destination not mixed");
        var broken=Path.Combine(root,"broken");Catalog(broken);
        File.AppendAllText(Path.Combine(broken,"pipelines","created-pipelines.bin"),"x");
        var empty=Path.Combine(root,"empty");
        Check(ViCacheReuse.Import(broken,empty,null).Books==0&&!ViCacheReuse.HasCatalog(empty),"truncated source catalog not seeded");
        var configPath=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"vi-launcher.json");
        var s=new ViSettings{GamePath=Path.Combine(root,"game_scarlett_master.exe"),CacheDirectory=a};
        File.WriteAllBytes(s.GamePath,new byte[0]);
        ViRuntime.Save(s);
        var selected=ViRuntime.Load();
        Check(selected.CacheDirectory==a,"ordinary update preserves selected cache path");
        selected.CacheDirectory=b;ViRuntime.Save(selected);
        Check(ViRuntime.Load().PreviousCacheDirectories.SequenceEqual(new[]{a}),"cache move persists previous source");
        var draft=ViRuntime.Load();draft.PreviousCacheDirectories=null;
        var merged=ViRuntime.MergeLiveSettings(draft,draft,ViRuntime.Load());
        Check(merged.PreviousCacheDirectories.SequenceEqual(new[]{a}),"launcher draft preserves import source");
        Check(File.Exists(configPath),"configuration persisted");
        var v=new ViCompileView();v.Observe("Reusing compatible local cache namespaces.");
        Check(v.Stage=="Reusing previous cache","preparation UI reflects cache reuse");
        v.Dispose();
        Console.WriteLine("TOTAL PASS "+n);
    }
}
