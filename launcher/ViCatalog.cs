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
    internal static bool HasRecords(string file){return File.Exists(file)&&new FileInfo(file).Length>8;}
    internal static bool HasBooks(string dir){return HasRecords(Path.Combine(dir,Recipes))&&HasRecords(Path.Combine(dir,Shaders));}
    private const string AdaptiveFile="adaptive-catalog-v1.txt";
    internal static bool NeedsDiscovery(string dir){return File.Exists(Path.Combine(dir,AdaptiveFile))||!HasBooks(dir);}
    private static void Adaptive(string master,string reason){File.WriteAllText(Path.Combine(master,AdaptiveFile),reason,Utf8);}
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
    // Same-directory atomic replacement; a redundant backup suffix can exceed
    // the .NET Framework path limit on ordinary long user profiles.
    private static void Commit(string tmp,string dst){
        if(File.Exists(dst))File.Replace(tmp,dst,null);
        else File.Move(tmp,dst);
    }
    private static string TempFor(string dst){return Path.Combine(Path.GetDirectoryName(dst),"v-"+Guid.NewGuid().ToString("N").Substring(0,12)+".tmp");}
    internal static int MergeBook(string dst,string tag,IEnumerable<string> sources){
        Directory.CreateDirectory(Path.GetDirectoryName(dst));CheckLocal(Path.GetDirectoryName(dst));CheckLocal(dst);
        string tmp=TempFor(dst);var seen=new HashSet<string>(StringComparer.Ordinal);int before=0;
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
        string tmp=TempFor(dst);try{using(var f=new FileStream(tmp,FileMode.CreateNew,FileAccess.Write))using(var w=new StreamWriter(f,Utf8)){foreach(string key in seen)w.WriteLine(key);w.Flush();f.Flush(true);}Commit(tmp,dst);}finally{if(File.Exists(tmp))File.Delete(tmp);}return seen.Count;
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
            string[] lines=file.Lines.ToArray();if(lines.Length==0)continue;
            string dst=Path.Combine(master,file.Name);
            if(File.Exists(dst)&&File.ReadLines(dst).SequenceEqual(lines,StringComparer.Ordinal))continue;
            string tmp=TempFor(dst);
            try{File.WriteAllLines(tmp,lines,Utf8);Commit(tmp,dst);}finally{if(File.Exists(tmp))File.Delete(tmp);}
        }
    }
    private static string Quote(string s){
        if(s.IndexOfAny(new[]{'\0','\r','\n'})>=0)throw new IOException("Invalid scanner argument.");
        return "\""+System.Text.RegularExpressions.Regex.Replace(s,"(\\\\*)(\"|$)",m=>m.Groups[1].Value+m.Groups[1].Value+(m.Groups[2].Length==0?"":"\\\""))+"\"";
    }
    private static void ScanLog(string log,string text){
        File.AppendAllText(log,DateTime.UtcNow.ToString("o")+" "+text+Environment.NewLine,Utf8);
    }
    private static void Scanner(string root,string log,Action<string> progress,params string[] args){
        string executable=Path.Combine(root,"VI-Runtime","VI-CatalogScan.exe");
        var info=new ProcessStartInfo(executable){
            Arguments=String.Join(" ",args.Select(Quote)),WorkingDirectory=Path.GetDirectoryName(executable),
            UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true};
        ScanLog(log,"scanner: "+executable+" "+info.Arguments);
        try{
            using(var p=Process.Start(info)){
                if(p==null)throw new IOException("Scanner process did not start.");
                var stdout=p.StandardOutput.ReadToEndAsync();var stderr=p.StandardError.ReadToEndAsync();
                p.WaitForExit();string output=stdout.GetAwaiter().GetResult(),error=stderr.GetAwaiter().GetResult();
                string status="exit="+p.ExitCode+" (0x"+unchecked((uint)p.ExitCode).ToString("X8")+")";
                ScanLog(log,status+Environment.NewLine+"stdout: "+output+Environment.NewLine+"stderr: "+error);
                if(p.ExitCode!=0){
                    string detail=String.IsNullOrWhiteSpace(error)?output.Trim():error.Trim();
                    if(String.IsNullOrWhiteSpace(detail))detail="Process returned no diagnostic text.";
                    throw new IOException("Local shader scanner "+status+": "+detail+" Log: "+log);
                }
                if(progress!=null&&!String.IsNullOrWhiteSpace(output))progress(output.Trim().Split('\n').Last().Trim());
            }
        }catch(System.ComponentModel.Win32Exception e){
            ScanLog(log,"start error "+e.NativeErrorCode+": "+e);
            throw new IOException("Cannot start local shader scanner (Win32 "+e.NativeErrorCode+"). Log: "+log,e);
        }
    }
    private static void RestoreBooks(string root,string gameDir,string seed,string stage,string log,Action<string> progress){
        Scanner(root,log,progress,"restore",gameDir,Path.Combine(seed,"full-title-index.tsv"),Path.Combine(seed,"required-live-hashes.txt"),Path.Combine(stage,Shaders));
        Scanner(root,log,progress,"restore",gameDir,Path.Combine(seed,"static-discovered-index.tsv"),Path.Combine(seed,"static-required-hashes.txt"),Path.Combine(stage,"static-discovered-shaders.bin"));
    }
    private static bool SeedComplete(string seed){
        return new[]{Recipes,"required-live-hashes.txt","full-title-index.tsv","static-required-hashes.txt","static-discovered-index.tsv","game-sha256.txt"}.All(n=>File.Exists(Path.Combine(seed,n)));
    }
    private static void AddSource(string gameDir,string rel,SortedSet<string> files){
        if(Path.IsPathRooted(rel)||rel.Contains(":")||rel.Split('\\','/').Any(y=>y==".."||y=="."||y.Length==0))throw new IOException("Unsafe local shader index path: "+rel);
        string candidate=Path.Combine(gameDir,rel);if(!File.Exists(candidate))return;
        CheckLocal(gameDir);string part=gameDir;
        foreach(string component in rel.Split('\\','/')){part=Path.Combine(part,component);CheckLocal(part);}
        files.Add(rel);
    }
    private static SortedSet<string> LocalFiles(string gameDir,string seed){
        var files=new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(string name in new[]{"full-title-index.tsv","static-discovered-index.tsv"}){
            string index=Path.Combine(seed,name);if(!File.Exists(index))continue;
            foreach(string line in File.ReadLines(index).Skip(1)){
                string[] x=line.Split('\t');if(x.Length!=6)throw new IOException("Invalid portable shader index.");
                AddSource(gameDir,x[4],files);
            }
        }
        // Discover local shader-bearing files that are not in the old index.
        // Do not scan unrelated large textures, movies, saves or host runtime.
        foreach(string f in Directory.GetFiles(gameDir)){
            string n=Path.GetFileName(f),ext=Path.GetExtension(f).ToLowerInvariant();
            if(n.StartsWith("VI-",StringComparison.OrdinalIgnoreCase)||n.Equals("GTA-VI.exe",StringComparison.OrdinalIgnoreCase))continue;
            if(ext==".exe"||ext==".dll"||ext==".sgd5"||n.IndexOf("shader",StringComparison.OrdinalIgnoreCase)>=0)AddSource(gameDir,n,files);
        }
        string pack=Path.Combine(gameDir,"pack");
        if(Directory.Exists(pack)){
            var pending=new Stack<string>();pending.Push(pack);
            while(pending.Count!=0){
                string dir=pending.Pop();if((File.GetAttributes(dir)&FileAttributes.ReparsePoint)!=0)continue;
                foreach(string child in Directory.GetDirectories(dir))pending.Push(child);
                foreach(string f in Directory.GetFiles(dir)){
                    string n=Path.GetFileName(f);
                    if(Path.GetExtension(n).Equals(".sgd5",StringComparison.OrdinalIgnoreCase)||n.IndexOf("shader",StringComparison.OrdinalIgnoreCase)>=0)
                        AddSource(gameDir,f.Substring(gameDir.TrimEnd('\\','/').Length+1),files);
                }
            }
        }
        return files;
    }
    private static string SourceSignature(string gameDir,SortedSet<string> files){
        var lines=files.Select(n=>{var f=new FileInfo(Path.Combine(gameDir,n));return n+"|"+f.Length+"|"+f.LastWriteTimeUtc.Ticks;});
        using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(Utf8.GetBytes(String.Join("\n",lines)))).Replace("-","");
    }
    private static Dictionary<string,long> AdaptReceipt(string stage){
        string text=File.ReadAllText(Path.Combine(stage,"adaptive-result.txt")).Trim();
        if(!text.StartsWith("VI_ADAPT_RESULT ",StringComparison.Ordinal))throw new IOException("Invalid adaptive scanner receipt.");
        var r=new Dictionary<string,long>(StringComparer.Ordinal);
        foreach(string term in text.Split(' ').Skip(1)){
            string[] x=term.Split('=');long n;if(x.Length!=2||!Int64.TryParse(x[1],out n)||n<0||r.ContainsKey(x[0]))throw new IOException("Invalid adaptive scan count.");
            r.Add(x[0],n);
        }
        foreach(string key in new[]{"seed_recipes","recipes","matched","missing","static","missing_static","files_ok","files_failed","materialize_failed","ambiguous"})
            if(!r.ContainsKey(key))throw new IOException("Incomplete adaptive scanner receipt: "+key);
        if(r["recipes"]>r["seed_recipes"]||(r["recipes"]>0&&!HasBooks(stage)))throw new IOException("Adaptive scanner book/count mismatch.");
        return r;
    }
    internal static string Ensure(string root,string data,string game,IEnumerable<string> cacheRoots,Action<string> progress){
        string id=TitleId(game),master=Master(data,game),seed=Path.Combine(root,"VI-Runtime","VI-CatalogSeed");
        Directory.CreateDirectory(master);CheckLocal(master);
        bool hasSeed=SeedComplete(seed),sameTitle=hasSeed&&MatchesSeedTitle(root,game);
        var caches=cacheRoots.Where(x=>!String.IsNullOrWhiteSpace(x)&&(sameTitle?!ForeignScopedCache(x,id):ScopedCache(x,id))).Select(x=>Path.Combine(x,"pipelines")).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
        var books=caches.Where(HasBooks).ToList();
        string stage=null,stamp=null,seedId=null,verifiedSeed=null,localReceipt=Path.Combine(master,"local-source-id-v1.txt");
        string log=Path.Combine(master,"catalog-scan.log");
        bool staged=false,full=false;
        try{
            if(hasSeed){
                seedId=String.Join("-",new[]{Recipes,"required-live-hashes.txt","full-title-index.tsv",Quads,"static-required-hashes.txt","static-discovered-index.tsv","game-sha256.txt"}.Where(name=>File.Exists(Path.Combine(seed,name))).Select(name=>HashFile(Path.Combine(seed,name))));
                stamp=Path.Combine(master,"seed-id.txt");string gameDir=Path.GetDirectoryName(game);
                SortedSet<string> files=null;string signature=null;
                try{files=LocalFiles(gameDir,seed);signature=SourceSignature(gameDir,files);}
                catch(Exception e){
                    if(!(e is IOException)&&!(e is UnauthorizedAccessException))throw;
                    ScanLog(log,"source discovery: "+e);if(progress!=null)progress("Local source enumeration failed; actual startup can still discover pipelines. Log: "+log);
                }
                string scannerPath=Path.Combine(root,"VI-Runtime","VI-CatalogScan.exe"),failureReceipt=Path.Combine(master,"scan-failure-id-v1.txt");
                string scannerId="missing";
                try{if(File.Exists(scannerPath))scannerId=HashFile(scannerPath);}catch(IOException){scannerId="unreadable";}catch(UnauthorizedAccessException){scannerId="unreadable";}
                string attempt=signature==null?null:seedId+"|"+signature+"|"+scannerId;
                bool previous=File.Exists(stamp)&&File.ReadAllText(stamp).Trim()==seedId&&signature!=null&&File.Exists(localReceipt)&&File.ReadAllText(localReceipt).Trim()==signature;
                bool previouslyFailed=attempt!=null&&HasBooks(master)&&File.Exists(Path.Combine(master,AdaptiveFile))&&File.Exists(failureReceipt)&&File.ReadAllText(failureReceipt).Trim()==attempt;
                if(previous&&(HasBooks(master)||File.Exists(Path.Combine(master,AdaptiveFile)))){
                    full=sameTitle&&!File.Exists(Path.Combine(master,AdaptiveFile));
                    if(full)verifiedSeed=seed;
                }else if(previouslyFailed){
                    if(progress!=null)progress("Using recorded local pipelines; scanner inputs are unchanged since the previous failed attempt.");
                }else{
                    stage=Path.Combine(master,"st-"+Guid.NewGuid().ToString("N").Substring(0,12));Directory.CreateDirectory(stage);
                    try{
                        if(progress!=null)progress("Verifying portable shader content from local title files.");
                        if(files==null)throw new IOException("Local shader source validation failed.");
                        RestoreBooks(root,gameDir,seed,stage,log,progress);
                        File.Copy(Path.Combine(seed,Recipes),Path.Combine(stage,Recipes));
                        if(File.Exists(Path.Combine(seed,Quads)))File.Copy(Path.Combine(seed,Quads),Path.Combine(stage,Quads));
                        full=true;staged=true;
                    }catch(Exception first){
                        if(!(first is IOException)&&!(first is UnauthorizedAccessException)&&!(first is InvalidOperationException))throw;
                        ScanLog(log,"exact restoration failed: "+first);if(progress!=null)progress("Exact portable restoration did not match; recovering compatible recipes locally.");
                        Directory.Delete(stage,true);Directory.CreateDirectory(stage);
                        try{
                            if(files==null||files.Count==0)throw new IOException("No accessible indexed shader source files.");
                            string list=Path.Combine(stage,"local-files.txt");File.WriteAllLines(list,files,Utf8);
                            Scanner(root,log,progress,"adapt",gameDir,list,seed,stage);
                            var result=AdaptReceipt(stage);
                            full=result["recipes"]==result["seed_recipes"]&&result["missing"]==0&&result["missing_static"]==0&&result["files_failed"]==0&&result["materialize_failed"]==0&&result["ambiguous"]==0;
                            if(File.Exists(Path.Combine(seed,Quads)))File.Copy(Path.Combine(seed,Quads),Path.Combine(stage,Quads));
                            staged=true;
                            if(progress!=null)progress("Local compatible recipes: "+result["recipes"]+"/"+result["seed_recipes"]+"; new/unmatched shaders: "+result["static"]+"; remaining PSOs learned at title startup.");
                        }catch(Exception second){
                            if(!(second is IOException)&&!(second is UnauthorizedAccessException)&&!(second is InvalidOperationException))throw;
                            ScanLog(log,"adaptive scan failed: "+second);
                            if(progress!=null)progress("Scanner unavailable or local files differ. Starting local title discovery instead. Details: "+log);
                            Directory.Delete(stage,true);stage=null;
                            if(attempt!=null)File.WriteAllText(failureReceipt,attempt,Utf8);
                        }
                    }
                    if(staged){
                        if(File.Exists(failureReceipt))File.Delete(failureReceipt);
                        if(HasRecords(Path.Combine(stage,"static-discovered-shaders.bin")))
                            MergeBook(Path.Combine(master,"static-discovered-shaders.bin"),"VICPSHD1",new[]{Path.Combine(stage,"static-discovered-shaders.bin")});
                        if(HasBooks(stage))books.Add(stage);
                        else if(HasRecords(Path.Combine(stage,Shaders)))
                            MergeBook(Path.Combine(master,Shaders),Magic(Shaders),new[]{Path.Combine(stage,Shaders)});
                    }
                    // Full restoration alone proves seed recipe coverage, not
                    // that a different executable never creates new pipelines.
                    if(!full||!sameTitle)Adaptive(master,"Local title startup discovery is required. "+log);
                    else{
                        string marker=Path.Combine(master,AdaptiveFile);
                        if(File.Exists(marker))File.Delete(marker);
                        verifiedSeed=seed;
                    }
                    if(staged&&signature!=null){
                        // Publish the receipt only after the books have been merged.
                        if(books.Count!=0){
                            int n=MergeBook(Path.Combine(master,Shaders),Magic(Shaders),books.Select(x=>Path.Combine(x,Shaders)));
                            int r=MergeBook(Path.Combine(master,Recipes),Magic(Recipes),books.Select(x=>Path.Combine(x,Recipes)));
                            if(n==0||r==0)throw new IOException("Empty compatible recipe merge.");
                            MergeQuads(Path.Combine(master,Quads),books.Select(x=>Path.Combine(x,Quads)));
                            books.Clear();
                        }
                        File.WriteAllText(stamp,seedId,Utf8);File.WriteAllText(localReceipt,signature,Utf8);
                    }
                }
            }else{
                Adaptive(master,"Portable seed incomplete or missing; local title discovery required.");
                if(progress!=null)progress("Portable seed incomplete. Using local title discovery; no dependency downloads.");
            }
            if(books.Count!=0){
                int n=MergeBook(Path.Combine(master,Shaders),Magic(Shaders),books.Select(x=>Path.Combine(x,Shaders)));
                int r=MergeBook(Path.Combine(master,Recipes),Magic(Recipes),books.Select(x=>Path.Combine(x,Recipes)));
                if(n==0||r==0)throw new IOException("Empty compatible recipe merge.");
                MergeQuads(Path.Combine(master,Quads),books.Select(x=>Path.Combine(x,Quads)));
                if(progress!=null)progress("Permanent catalog: "+r+" recipes, "+n+" shader containers.");
            }
            if(HasBooks(master))MergeRetentionHints(master,verifiedSeed??"",caches);
            else Adaptive(master,"No recorded local recipes yet; actual title initialization will discover them.");
            return master;
        }finally{if(stage!=null&&Directory.Exists(stage))Directory.Delete(stage,true);}
    }
}
