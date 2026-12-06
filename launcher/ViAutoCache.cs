using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Management;
using System.Diagnostics;
using System.Collections.Generic;
using System.Security.Cryptography;

internal static class ViAutoCache
{
    internal sealed class Disk { public int Number, Bus, Media; public string Serial; }
    internal sealed class Volume { public string Root,Path; public int DiskNumber,Rank; public long Free; public double Speed; }
    private const long GiB=1024L*1024*1024;
    private static string Text(object o){return Convert.ToString(o,System.Globalization.CultureInfo.InvariantCulture).Trim();}
    private static List<Dictionary<string,object>> Query(string sql){
        var rows=new List<Dictionary<string,object>>();
        using(var query=new ManagementObjectSearcher(@"root\Microsoft\Windows\Storage",sql)){
            query.Options.Timeout=TimeSpan.FromSeconds(8);
            using(var all=query.Get())foreach(ManagementObject x in all)using(x){
                var row=new Dictionary<string,object>(StringComparer.OrdinalIgnoreCase);
                foreach(PropertyData p in x.Properties)row[p.Name]=p.Value;
                rows.Add(row);
            }
        }
        return rows;
    }
    private static int Int(object o){return o==null?-1:Convert.ToInt32(o);}
    internal static int Rank(int bus,int media){
        if(bus==17)return 3; // NVMe
        if(media!=4)return 0; // confirmed SSD only
        return bus==7?1:2; // external SSD after internal SSD
    }
    internal static Volume Best(IEnumerable<Volume> volumes,int gameDisk,long need){
        return volumes.Where(v=>v.DiskNumber!=gameDisk&&v.Rank>0&&v.Free>=need&&v.Speed>0)
            .OrderByDescending(v=>v.Rank).ThenByDescending(v=>v.Speed).ThenByDescending(v=>v.Free).ThenBy(v=>v.Root,StringComparer.OrdinalIgnoreCase).FirstOrDefault();
    }
    private static string Id(string path){
        using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(Path.GetFullPath(path).TrimEnd('\\').ToUpperInvariant()))).Replace("-","").Substring(0,20);
    }
    private static double Measure(string path){
        // Bounded local write-through probe; no disk-wide benchmark or network I/O.
        string file=Path.Combine(path,".vi-speed-"+Guid.NewGuid().ToString("N"));
        var b=new byte[1024*1024];new Random(317).NextBytes(b);
        try{
            Directory.CreateDirectory(path);
            ViRuntime.LocalPath(path);
            var sw=Stopwatch.StartNew();
            using(var f=new FileStream(file,FileMode.CreateNew,FileAccess.Write,FileShare.None,b.Length,FileOptions.WriteThrough)){
                for(int i=0;i<16;i++)f.Write(b,0,b.Length);
                f.Flush(true);
            }
            return 16.0/Math.Max(0.001,sw.Elapsed.TotalSeconds);
        }catch(IOException){return 0;}catch(UnauthorizedAccessException){return 0;}
        finally{if(File.Exists(file))File.Delete(file);}
    }
    internal static string Select(string game,string instance,string previous,long existingBytes,Action<string> progress){
        var physical=Query("SELECT SerialNumber,MediaType,BusType FROM MSFT_PhysicalDisk");
        var disks=new Dictionary<int,Disk>();
        foreach(var d in Query("SELECT Number,SerialNumber,BusType,IsOffline,IsReadOnly FROM MSFT_Disk")){
            if(Convert.ToBoolean(d["IsOffline"])||Convert.ToBoolean(d["IsReadOnly"]))continue;
            string serial=Text(d["SerialNumber"]);int bus=Int(d["BusType"]),media=-1;
            var matching=physical.Where(p=>serial.Length>0&&String.Equals(Text(p["SerialNumber"]),serial,StringComparison.OrdinalIgnoreCase)).ToArray();
            if(matching.Length==1)media=Int(matching[0]["MediaType"]);
            int number=Int(d["Number"]);disks[number]=new Disk{Number=number,Bus=bus,Media=media,Serial=serial};
        }
        var partitions=new Dictionary<string,int>(StringComparer.OrdinalIgnoreCase);
        foreach(var part in Query("SELECT DiskNumber,DriveLetter FROM MSFT_Partition")){
            string letter=Text(part["DriveLetter"]);
            if(letter.Length==1&&Char.IsLetter(letter[0]))partitions[letter+@":\"]=Int(part["DiskNumber"]);
        }
        string gameRoot=Path.GetPathRoot(game);int gameDisk;
        if(!partitions.TryGetValue(gameRoot,out gameDisk))throw new IOException("Cannot verify the physical disk containing the game; automatic cache placement stopped.");
        string suffix=Id(instance)+"-"+ViCatalog.TitleId(game).Substring(0,16);
        string previousFull=Path.GetFullPath(previous).TrimEnd('\\');
        var candidates=new List<Volume>();
        foreach(var drive in DriveInfo.GetDrives()){
            int number;Disk disk;
            if(!drive.IsReady||(drive.DriveType!=DriveType.Fixed&&drive.DriveType!=DriveType.Removable)||!partitions.TryGetValue(drive.RootDirectory.FullName,out number)||number==gameDisk||!disks.TryGetValue(number,out disk))continue;
            int rank=Rank(disk.Bus,disk.Media);if(rank==0)continue;
            // Keep at least 8 GiB headroom for new pipeline/texture data.
            string[] paths={Path.Combine(drive.RootDirectory.FullName,"VI-PipelineCache",suffix),Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"VI","HostCache",suffix)};
            foreach(string path in paths.Distinct(StringComparer.OrdinalIgnoreCase)){
                if(!String.Equals(Path.GetPathRoot(path),drive.RootDirectory.FullName,StringComparison.OrdinalIgnoreCase))continue;
                bool same=String.Equals(previousFull,path,StringComparison.OrdinalIgnoreCase);
                long need=checked((same?0:existingBytes)+8*GiB);
                if(drive.AvailableFreeSpace<need)continue;
                if(progress!=null)progress("Checking local SSD cache: "+drive.Name);
                double speed=Measure(path);
                if(speed<=0)continue;
                candidates.Add(new Volume{Root=drive.RootDirectory.FullName,Path=path,DiskNumber=number,Rank=rank,Speed=speed,Free=drive.AvailableFreeSpace});break;
            }
        }
        // Each candidate was already checked against its own migration requirement.
        var best=Best(candidates,gameDisk,0);
        if(best!=null){
            if(progress!=null)progress("Selected separate SSD cache: "+best.Path+" ("+best.Speed.ToString("F0",System.Globalization.CultureInfo.InvariantCulture)+" MiB/s probe).");
            return ViRuntime.LocalPath(best.Path);
        }
        string fallback=String.Equals(Path.GetPathRoot(previousFull),gameRoot,StringComparison.OrdinalIgnoreCase)
            ?previousFull:Path.Combine(Path.GetDirectoryName(game),"VI-PipelineCache",suffix);
        if(progress!=null)progress("No separate writable SSD with sufficient free space; using local game disk.");
        return ViRuntime.LocalPath(fallback);
    }
    internal static void CopyVerified(string src,string dst,Action<string> progress){
        src=ViRuntime.LocalPath(src);dst=ViRuntime.LocalPath(dst);
        if(String.Equals(src,dst,StringComparison.OrdinalIgnoreCase)||!Directory.Exists(src))return;
        if(dst.StartsWith(src.TrimEnd('\\')+"\\",StringComparison.OrdinalIgnoreCase)||src.StartsWith(dst.TrimEnd('\\')+"\\",StringComparison.OrdinalIgnoreCase))throw new IOException("Cache migration paths overlap.");
        Directory.CreateDirectory(dst);
        int copied=0,existing=0;
        var dirs=new Stack<string>();dirs.Push(src);
        while(dirs.Count>0){
            string d=dirs.Pop();ViRuntime.LocalPath(d);
            string relative=d.Substring(src.Length).TrimStart('\\');string dest=Path.Combine(dst,relative);
            Directory.CreateDirectory(dest);ViRuntime.LocalPath(dest);
            foreach(string dir in Directory.EnumerateDirectories(d)){ViRuntime.LocalPath(dir);dirs.Push(dir);}
            foreach(string f in Directory.EnumerateFiles(d)){
                ViRuntime.LocalPath(f);
                if(Path.GetFileName(f).Contains(".part-")||f.EndsWith(".tmp",StringComparison.OrdinalIgnoreCase))continue;
                string to=Path.Combine(dest,Path.GetFileName(f));
                if(File.Exists(to)){
                    ViRuntime.LocalPath(to);
                    // Existing destination may be newer. Do not overwrite it;
                    // a different entry is retained at the original location.
                    existing++;continue;
                }
                string temp=to+".vi-migrate-"+Guid.NewGuid().ToString("N");
                try{
                    File.Copy(f,temp,false);
                    if(new FileInfo(f).Length!=new FileInfo(temp).Length||ViCatalog.HashFile(f)!=ViCatalog.HashFile(temp))
                        throw new IOException("Cache copy verification failed: "+f);
                    File.Move(temp,to);copied++;
                }finally{if(File.Exists(temp))File.Delete(temp);}
                if(copied%5000==0&&progress!=null)progress("Migrated and verified "+copied+" cache files.");
            }
        }
        if(progress!=null)progress("Cache migration: "+copied+" copied, "+existing+" existing; original preserved until validation.");
    }
}