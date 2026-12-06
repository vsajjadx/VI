using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Diagnostics;

// Local, monotonic title catalog. Never distribute the original shader book:
// release seeds may reconstruct containers from a matching locally installed title.
internal static class ViCatalog
{
    internal const string Recipes="created-pipelines.bin", Shaders="created-shaders.bin", Quads="quad-pipelines.txt";
    private const int MaxRecord=64*1024*1024;
    private static readonly UTF8Encoding Utf8=new UTF8Encoding(false);
    private static readonly Dictionary<string,Tuple<long,long,string>> Ids=new Dictionary<string,Tuple<long,long,string>>(StringComparer.OrdinalIgnoreCase);
    internal static string HashFile(string path){using(var h=SHA256.Create())using(var f=File.OpenRead(path))return BitConverter.ToString(h.ComputeHash(f)).Replace("-","");}
    internal static string TitleId(string game){
        game=Path.GetFullPath(game);var f=new FileInfo(game);
        lock(Ids){
            Tuple<long,long,string> entry;
            if(!Ids.TryGetValue(game,out entry)||entry.Item1!=f.Length||entry.Item2!=f.LastWriteTimeUtc.Ticks){
                entry=Tuple.Create(f.Length,f.LastWriteTimeUtc.Ticks,HashFile(game));Ids[game]=entry;
            }
            return entry.Item3;
        }
    }
    internal static bool MatchesSeedTitle(string root,string game){
        string title=Path.Combine(root,"VI-Runtime","VI-CatalogSeed","game-sha256.txt");
        return File.Exists(title)&&String.Equals(File.ReadAllText(title).Trim(),TitleId(game),StringComparison.OrdinalIgnoreCase);
    }
    private static string CacheScope(string root){
        string leaf=Path.GetFileName(Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar,Path.AltDirectorySeparatorChar));
        foreach(string variant in new[]{"-series-x-dxc19","-series-x","-dxc19"})
            if(leaf.EndsWith(variant,StringComparison.OrdinalIgnoreCase)){leaf=leaf.Substring(0,leaf.Length-variant.Length);break;}
        int at=leaf.LastIndexOf('-');string scope=at<0?"":leaf.Substring(at+1);
        return scope.Length==16&&scope.All(Uri.IsHexDigit)?scope:null;
    }
    internal static bool ScopedCache(string root,string id){
        return String.Equals(CacheScope(root),id.Substring(0,16),StringComparison.OrdinalIgnoreCase);
    }
    internal static bool ForeignScopedCache(string root,string id){
        string scope=CacheScope(root);return scope!=null&&!String.Equals(scope,id.Substring(0,16),StringComparison.OrdinalIgnoreCase);
    }
    internal static string IsolateCache(string root,string id){
        if(ScopedCache(root,id))return root;
        string leaf=Path.GetFileName(root),old=CacheScope(root);
        if(old!=null)leaf=leaf.Substring(0,leaf.LastIndexOf("-"+old,StringComparison.OrdinalIgnoreCase));
        return Path.Combine(Path.GetDirectoryName(root),leaf+"-"+id.Substring(0,16));
    }
    internal static string Master(string data,string game){return Path.Combine(data,"pipeline-catalog",TitleId(game));}
    internal static bool HasBooks(string dir){return File.Exists(Path.Combine(dir,Recipes))&&File.Exists(Path.Combine(dir,Shaders));}
    private static void CheckLocal(string path){if((File.Exists(path)||Directory.Exists(path))&&(File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException("Redirected catalog path: "+path);}
    private static string Magic(string file){return file==Shaders?"VICPSHD1":"VICPSOS1";}
    private static void ReadBook(string path,string tag,Action<byte[]> record){
        CheckLocal(path);using(var f=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read))using(var b=new BinaryReader(f)){
            if(Encoding.ASCII.GetString(b.ReadBytes(8))!=tag)throw new IOException("Invalid catalog header: "+path);
            while(f.Position<f.Length){
                if(f.Length-f.Position<4)throw new IOException("Torn catalog length: "+path);
                uint n=b.ReadUInt32();if(n==0||n>MaxRecord||n>(ulong)(f.Length-f.Position))throw new IOException("Torn/oversized catalog record: "+path);
                var body=b.ReadBytes((int)n);if(body.Length!=n)throw new IOException("Incomplete catalog record: "+path);
                record(body);
            }
        }
    }
    private static void Commit(string tmp,string dst){
        if(File.Exists(dst)){string old=dst+".vi-catalog-transaction-"+Guid.NewGuid().ToString("N");File.Replace(tmp,dst,old);File.Delete(old);}
        else File.Move(tmp,dst);
    }
    internal static int MergeBook(string dst,string tag,IEnumerable<string> sources){
        Directory.CreateDirectory(Path.GetDirectoryName(dst));CheckLocal(Path.GetDirectoryName(dst));CheckLocal(dst);
        string tmp=dst+".part-"+Guid.NewGuid().ToString("N");var seen=new HashSet<string>(StringComparer.Ordinal);int before=0;
        try{
            using(var h=SHA256.Create())using(var f=new FileStream(tmp,FileMode.CreateNew,FileAccess.Write,FileShare.None))using(var w=new BinaryWriter(f)){
                w.Write(Encoding.ASCII.GetBytes(tag));
                Action<byte[]> add=body=>{string key=Convert.ToBase64String(h.ComputeHash(body));if(seen.Add(key)){w.Write((uint)body.Length);w.Write(body);}};
                if(File.Exists(dst)){ReadBook(dst,tag,add);before=seen.Count;}
                foreach(string src in sources.Where(x=>!String.IsNullOrEmpty(x)&&File.Exists(x)&&!String.Equals(Path.GetFullPath(x),Path.GetFullPath(dst),StringComparison.OrdinalIgnoreCase)).Distinct(StringComparer.OrdinalIgnoreCase))ReadBook(src,tag,add);
                w.Flush();f.Flush(true);
            }
            if(seen.Count==0){File.Delete(tmp);return 0;}
            if(File.Exists(dst)&&seen.Count==before){File.Delete(tmp);return seen.Count;}
            Commit(tmp,dst);return seen.Count;
        }catch{if(File.Exists(tmp))File.Delete(tmp);throw;}
    }
    internal static int MergeQuads(string dst,IEnumerable<string> sources){
        var seen=new SortedSet<string>(StringComparer.Ordinal);
        foreach(var src in new[]{dst}.Concat(sources).Where(File.Exists).Distinct(StringComparer.OrdinalIgnoreCase)){
            CheckLocal(src);foreach(var line in File.ReadLines(src)){string x=line.Trim();if(x.Length==0)continue;if(x.Length!=32||x.Any(c=>!Uri.IsHexDigit(c)))throw new IOException("Invalid quad key in "+src);seen.Add(x.ToLowerInvariant());}
        }
        if(seen.Count==0)return 0;
        if(File.Exists(dst)&&new HashSet<string>(File.ReadLines(dst).Select(x=>x.Trim()),StringComparer.Ordinal).SetEquals(seen))return seen.Count;
        string tmp=dst+".part-"+Guid.NewGuid().ToString("N");try{using(var f=new FileStream(tmp,FileMode.CreateNew,FileAccess.Write))using(var w=new StreamWriter(f,Utf8)){foreach(string key in seen)w.WriteLine(key);w.Flush();f.Flush(true);}Commit(tmp,dst);}finally{if(File.Exists(tmp))File.Delete(tmp);}return seen.Count;
    }
    internal static void MergeRetentionHints(string master,string seed, IEnumerable<string> caches){
        string usedName="vi-used-graphics-v1.txt",slowName="vi-slow-graphics-v1.txt";
        var dirs=new[]{seed}.Concat(caches).Concat(new[]{master}).Where(Directory.Exists).Distinct(StringComparer.OrdinalIgnoreCase);
        var used=new List<string>();var known=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var slow=new Dictionary<string,long>(StringComparer.OrdinalIgnoreCase);
        foreach(string dir in dirs){
            string use=Path.Combine(dir,usedName),wait=Path.Combine(dir,slowName);
            if(File.Exists(use))foreach(string line in File.ReadLines(use)){
                string k=line.Trim().ToLowerInvariant();if(k.Length!=32||k.Any(c=>!Uri.IsHexDigit(c)))throw new IOException("Invalid observed PSO key");
                if(known.Add(k))used.Add(k);
            }
            if(File.Exists(wait))foreach(string line in File.ReadLines(wait)){
                string[] x=line.Split(' ');long ms;if(x.Length!=2||x[0].Length!=32||x[0].Any(c=>!Uri.IsHexDigit(c))||!Int64.TryParse(x[1],out ms)||ms<0)throw new IOException("Invalid slow PSO record");
                long before;slow.TryGetValue(x[0],out before);slow[x[0].ToLowerInvariant()]=Math.Max(before,Math.Min(60000,ms));
            }
        }
        foreach(var file in new[]{new{ Name=usedName,Lines=(IEnumerable<string>)used},new{Name=slowName,Lines=slow.OrderByDescending(x=>x.Value).ThenBy(x=>x.Key,StringComparer.Ordinal).Select(x=>x.Key+" "+x.Value)}}){
            if(!file.Lines.Any())continue;
            string dst=Path.Combine(master,file.Name),tmp=dst+".part-"+Guid.NewGuid().ToString("N");
            try{File.WriteAllLines(tmp,file.Lines,Utf8);Commit(tmp,dst);}finally{if(File.Exists(tmp))File.Delete(tmp);}
        }
    }
    private static string Quote(string s){return "\""+s.Replace("\"","\\\"")+"\"";}
    private static void Scanner(string root,Action<string> progress,params string[] args){
        var info=new ProcessStartInfo(Path.Combine(root,"VI-Runtime","VI-CatalogScan.exe")){
            Arguments=String.Join(" ",args.Select(Quote)),UseShellExecute=false,CreateNoWindow=true,
            RedirectStandardOutput=true,RedirectStandardError=true};
        using(var p=Process.Start(info)){
            var stdout=p.StandardOutput.ReadToEndAsync();var stderr=p.StandardError.ReadToEndAsync();
            p.WaitForExit();string output=stdout.GetAwaiter().GetResult(),error=stderr.GetAwaiter().GetResult();
            if(p.ExitCode!=0)throw new IOException("Local shader catalog verification failed: "+error.Trim());
            if(progress!=null)progress(output.Trim());
        }
    }
    private static void RestoreBooks(string root,string gameDir,string seed,string stage,string liveIndex,string staticIndex,Action<string> progress){
        Scanner(root,progress,"restore",gameDir,liveIndex,Path.Combine(seed,"required-live-hashes.txt"),Path.Combine(stage,Shaders));
        string hashes=Path.Combine(seed,"static-required-hashes.txt");
        if(File.Exists(staticIndex)&&File.Exists(hashes)){
            Scanner(root,progress,"restore",gameDir,staticIndex,hashes,Path.Combine(stage,"static-discovered-shaders.bin"));
        }
    }
    // The portable file offsets are hints, not an executable build whitelist.
    // Reindex only the local title files referenced by the two portable indexes.
    // The scanner verifies every required full BLAKE3 hash before writing a book.
    private static string Reindex(string root,string gameDir,string seed,string stage,Action<string> progress){
        var files=new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(string name in new[]{"full-title-index.tsv","static-discovered-index.tsv"}){
            string index=Path.Combine(seed,name);if(!File.Exists(index))continue;
            foreach(string line in File.ReadLines(index).Skip(1)){
                string[] x=line.Split('\t');if(x.Length!=6)throw new IOException("Invalid portable shader index.");
                string rel=x[4];if(Path.IsPathRooted(rel)||rel.Contains(":")||rel.Split('\\','/').Any(y=>y==".."||y=="."||y.Length==0))throw new IOException("Unsafe local shader index path.");
                string candidate=Path.Combine(gameDir,rel);if(!File.Exists(candidate))continue;
                CheckLocal(gameDir);string part=gameDir;
                foreach(string component in rel.Split('\\','/')){part=Path.Combine(part,component);CheckLocal(part);}
                files.Add(rel);
            }
        }
        if(files.Count==0)throw new IOException("No local shader source files found for this installation.");
        string list=Path.Combine(stage,"local-files.txt"),output=Path.Combine(stage,"local-index.tsv");
        File.WriteAllLines(list,files,Utf8);
        if(progress!=null)progress("Portable offsets did not match; indexing local shader files offline.");
        Scanner(root,progress,gameDir,output,list);
        return output;
    }
    internal static string Ensure(string root,string data,string game,IEnumerable<string> cacheRoots,Action<string> progress){
        string id=TitleId(game),master=Master(data,game),seed=Path.Combine(root,"VI-Runtime","VI-CatalogSeed");
        Directory.CreateDirectory(master);CheckLocal(master);
        bool hasSeed=Directory.Exists(seed),sameTitle=!hasSeed||MatchesSeedTitle(root,game);
        var caches=cacheRoots.Where(x=>!String.IsNullOrWhiteSpace(x)&&(sameTitle?!ForeignScopedCache(x,id):ScopedCache(x,id))).Select(x=>Path.Combine(x,"pipelines")).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
        var books=caches.Where(HasBooks).ToList();
        string stage=null,stamp=null,seedId=null,verifiedSeed=null;
        try{
            if(hasSeed){
                string title=Path.Combine(seed,"game-sha256.txt");if(!File.Exists(title))throw new IOException("Portable catalog title identity missing.");
                string recipes=Path.Combine(seed,Recipes),required=Path.Combine(seed,"required-live-hashes.txt"),index=Path.Combine(seed,"full-title-index.tsv");
                if(!File.Exists(recipes)||!File.Exists(required)||!File.Exists(index))throw new IOException("Incomplete portable catalog.");
                seedId=String.Join("-",new[]{Recipes,"required-live-hashes.txt","full-title-index.tsv",Quads,"static-required-hashes.txt","static-discovered-index.tsv","game-sha256.txt"}.Where(name=>File.Exists(Path.Combine(seed,name))).Select(name=>HashFile(Path.Combine(seed,name))));stamp=Path.Combine(master,"seed-id.txt");
                if(!HasBooks(master)||!File.Exists(stamp)||File.ReadAllText(stamp).Trim()!=seedId){
                    if(!sameTitle&&progress!=null)progress("Executable build differs; verifying actual local shader content instead.");
                    stage=Path.Combine(master,"seed-stage-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(stage);
                    string gameDir=Path.GetDirectoryName(game),staticIndex=Path.Combine(seed,"static-discovered-index.tsv");
                    try{
                        if(progress!=null)progress("Reconstructing portable shader catalog from local game files.");
                        RestoreBooks(root,gameDir,seed,stage,index,staticIndex,progress);
                    }catch(IOException first){
                        if(progress!=null)progress(first.Message);
                        Directory.Delete(stage,true);Directory.CreateDirectory(stage);
                        try{
                            string localIndex=Reindex(root,gameDir,seed,stage,progress);
                            RestoreBooks(root,gameDir,seed,stage,localIndex,File.Exists(staticIndex)?localIndex:staticIndex,progress);
                        }catch(IOException second){
                            string message="The local shader content does not reproduce the complete portable recipe set. No incompatible portable cache was imported. "+second.Message;
                            if(!sameTitle&&(HasBooks(master)||books.Count!=0)){
                                // A catalog independently recorded for this title can still
                                // be prepared. Do not mix in any seed data or claim coverage
                                // of recipes that were never recorded for this title.
                                if(progress!=null)progress(message+" Using only the existing title-scoped local catalog.");
                                Directory.Delete(stage,true);stage=null;
                            }else throw new IOException(message,second);
                        }
                    }
                    if(stage!=null){
                        File.Copy(recipes,Path.Combine(stage,Recipes));if(File.Exists(Path.Combine(seed,Quads)))File.Copy(Path.Combine(seed,Quads),Path.Combine(stage,Quads));
                        books.Add(stage);verifiedSeed=seed;
                    }
                }else verifiedSeed=seed;
            }
            if(books.Count==0){
                if(HasBooks(master)){
                    MergeRetentionHints(master,verifiedSeed??"",caches);
                    if(progress!=null)progress("Existing permanent catalog retained; no redundant merge.");
                }
                return master;
            }
            if(progress!=null)progress("Merging permanent catalog without removing any known recipes.");
            // Publish shader bytes before recipes referring to them, only after both restores succeeded.
            if(stage!=null&&File.Exists(Path.Combine(stage,"static-discovered-shaders.bin")))
                MergeBook(Path.Combine(master,"static-discovered-shaders.bin"),"VICPSHD1",new[]{Path.Combine(stage,"static-discovered-shaders.bin")});
            int shaders=MergeBook(Path.Combine(master,Shaders),Magic(Shaders),books.Select(x=>Path.Combine(x,Shaders)));
            int recipesCount=MergeBook(Path.Combine(master,Recipes),Magic(Recipes),books.Select(x=>Path.Combine(x,Recipes)));
            int variants=MergeQuads(Path.Combine(master,Quads),books.Select(x=>Path.Combine(x,Quads)));
            if(shaders==0||recipesCount==0)throw new IOException("Empty permanent catalog.");
            MergeRetentionHints(master,verifiedSeed??"",caches);
            if(stage!=null)File.WriteAllText(stamp,seedId,Utf8);
            if(progress!=null)progress("Permanent catalog: "+recipesCount+" recipes, "+shaders+" shader containers, "+variants+" variant keys.");
            return master;
        }finally{if(stage!=null&&Directory.Exists(stage))Directory.Delete(stage,true);}
    }
}
