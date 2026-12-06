using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
internal static class ViAdaptiveTests {
    static void Check(bool ok,string s){if(!ok)throw new Exception("FAIL "+s);Console.WriteLine("PASS "+s);}
    static void CopyTree(string src,string dst){
        Directory.CreateDirectory(dst);
        foreach(string f in Directory.GetFiles(src))File.Copy(f,Path.Combine(dst,Path.GetFileName(f)));
        foreach(string d in Directory.GetDirectories(src))CopyTree(d,Path.Combine(dst,Path.GetFileName(d)));
    }
    static int Count(string path){
        if(!File.Exists(path))return 0;
        using(var f=File.OpenRead(path))using(var b=new BinaryReader(f)){
            b.ReadBytes(8);int n=0;
            while(f.Position<f.Length){uint k=b.ReadUInt32();if(k==0||k>f.Length-f.Position)throw new IOException("Broken record");f.Position+=k;n++;}
            return n;
        }
    }
    static void Main(string[] a){
        string work=a[0],game=a[1],seed=a[2],scanner=a[3],silent=a[4],partialSeed=a[5];
        Directory.CreateDirectory(work);
        string root=Path.Combine(work,"root with space");string rt=Path.Combine(root,"VI-Runtime"),seedDest=Path.Combine(rt,"VI-CatalogSeed");
        CopyTree(seed,seedDest);File.Copy(scanner,Path.Combine(rt,"VI-CatalogScan.exe"));
        var progress=new List<string>();
        Action<string> report=s=>{progress.Add(s);Console.WriteLine(s);};
        string exact=ViCatalog.Ensure(root,Path.Combine(work,"exact"),game,new string[0],report);
        Check(ViCatalog.HasBooks(exact)&&!ViCatalog.NeedsDiscovery(exact),"exact local title keeps strict precompile");
        Check(Count(Path.Combine(exact,ViCatalog.Recipes))==83654,"complete original recipe set retained");
        Check(Count(Path.Combine(exact,ViCatalog.Shaders))==19108,"complete original shader set retained");
        Check(Count(Path.Combine(exact,"static-discovered-shaders.bin"))==6848,"complete static set retained");
        string receipt=Path.Combine(exact,"catalog-scan.log");
        long oldSize=new FileInfo(receipt).Length;
        ViCatalog.Ensure(root,Path.Combine(work,"exact"),game,new string[0],report);
        Check(new FileInfo(receipt).Length==oldSize,"valid receipt skips repeated scanning");
        File.Copy(Path.Combine(partialSeed,"required-live-hashes.txt"),Path.Combine(seedDest,"required-live-hashes.txt"),true);
        string partial=ViCatalog.Ensure(root,Path.Combine(work,"partial"),game,new string[0],report);
        Check(ViCatalog.NeedsDiscovery(partial),"changed shader set selects adaptive startup");
        Check(Count(Path.Combine(partial,ViCatalog.Recipes))==83653,"only compatible recipes imported");
        Check(Count(Path.Combine(partial,ViCatalog.Shaders))==19107,"missing shader is not invented");
        Check(File.ReadAllText(Path.Combine(partial,"catalog-scan.log")).Contains("VI_ADAPT_RESULT"),"adaptive receipt logged");
        File.Copy(silent,Path.Combine(rt,"VI-CatalogScan.exe"),true);
        string failed=ViCatalog.Ensure(root,Path.Combine(work,"silent-exit"),game,new string[0],report);
        Check(!ViCatalog.HasBooks(failed)&&ViCatalog.NeedsDiscovery(failed),"silent scanner exit does not block actual discovery");
        Check(File.ReadAllText(Path.Combine(failed,"catalog-scan.log")).Contains("exit=5 (0x00000005)"),"silent scanner exit includes exact status");
        File.Copy(Path.Combine(exact,ViCatalog.Recipes),Path.Combine(failed,ViCatalog.Recipes));
        File.Copy(Path.Combine(exact,ViCatalog.Shaders),Path.Combine(failed,ViCatalog.Shaders));
        string failedLog=Path.Combine(failed,"catalog-scan.log");long failedSize=new FileInfo(failedLog).Length;
        ViCatalog.Ensure(root,Path.Combine(work,"silent-exit"),game,new string[0],report);
        Check(new FileInfo(failedLog).Length==failedSize&&ViCatalog.NeedsDiscovery(failed),"recorded local books prevent repeated failing scans");
        File.Delete(Path.Combine(rt,"VI-CatalogScan.exe"));
        string missing=ViCatalog.Ensure(root,Path.Combine(work,"missing-scanner"),game,new string[0],report);
        Check(!ViCatalog.HasBooks(missing)&&ViCatalog.NeedsDiscovery(missing),"missing scanner selects discovery");
        Check(File.ReadAllText(Path.Combine(missing,"catalog-scan.log")).Contains("Win32"),"scanner launch error logged");
        File.Delete(Path.Combine(seedDest,"required-live-hashes.txt"));
        string incomplete=ViCatalog.Ensure(root,Path.Combine(work,"incomplete-seed"),game,new string[0],report);
        Check(!ViCatalog.HasBooks(incomplete)&&ViCatalog.NeedsDiscovery(incomplete),"missing seed selects discovery");
        Console.WriteLine("ADAPTIVE_LAUNCHER_PASS 15");
    }
}