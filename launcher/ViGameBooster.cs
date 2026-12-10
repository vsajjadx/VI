using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;

// No service changes, process kills, priority changes, memory trimming, or elevation.
// The allowlist is deliberately limited to interactive desktop programs.
internal static class ViGameBooster
{
    internal enum Group { None, Browser, Media, Storefront }
    private static readonly Dictionary<string,Group> Allowed=new Dictionary<string,Group>(StringComparer.OrdinalIgnoreCase) {
        {"chrome",Group.Browser},{"msedge",Group.Browser},{"firefox",Group.Browser},{"brave",Group.Browser},
        {"opera",Group.Browser},{"vivaldi",Group.Browser},{"vivaldi-bin",Group.Browser},
        {"vlc",Group.Media},{"spotify",Group.Media},{"foobar2000",Group.Media},
        {"steam",Group.Storefront},{"EpicGamesLauncher",Group.Storefront},{"EADesktop",Group.Storefront},
        {"upc",Group.Storefront},{"GalaxyClient",Group.Storefront},{"Battle.net",Group.Storefront}
    };
    private static readonly Dictionary<string,string[]> InstallPaths=new Dictionary<string,string[]>(StringComparer.OrdinalIgnoreCase) {
        {"chrome",new[]{@"Google\Chrome\Application\chrome.exe"}},
        {"msedge",new[]{@"Microsoft\Edge\Application\msedge.exe"}},
        {"firefox",new[]{@"Mozilla Firefox\firefox.exe"}},
        {"brave",new[]{@"BraveSoftware\Brave-Browser\Application\brave.exe"}},
        {"opera",new[]{@"Opera\opera.exe",@"Opera GX\opera.exe"}},
        {"vivaldi",new[]{@"Vivaldi\Application\vivaldi.exe"}},
        {"vivaldi-bin",new[]{@"Vivaldi\Application\vivaldi-bin.exe"}},
        {"vlc",new[]{@"VideoLAN\VLC\vlc.exe"}},
        {"spotify",new[]{@"Spotify\Spotify.exe"}},
        {"foobar2000",new[]{@"foobar2000\foobar2000.exe"}},
        {"steam",new[]{@"Steam\steam.exe"}},
        {"EpicGamesLauncher",new[]{@"Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",@"Epic Games\Launcher\Portal\Binaries\Win32\EpicGamesLauncher.exe"}},
        {"EADesktop",new[]{@"Electronic Arts\EA Desktop\EA Desktop\EADesktop.exe"}},
        {"upc",new[]{@"Ubisoft\Ubisoft Game Launcher\upc.exe"}},
        {"GalaxyClient",new[]{@"GOG Galaxy\GalaxyClient.exe"}},
        {"Battle.net",new[]{@"Battle.net\Battle.net.exe"}}
    };
    internal static Group Classify(string name,string path,int session,int ownSession,int pid,int ownPid)
    {
        if(pid==ownPid || session!=ownSession || session==0 || String.IsNullOrWhiteSpace(path)) return Group.None;
        Group g;if(!Allowed.TryGetValue(name,out g))return Group.None;
        if(!String.Equals(Path.GetFileName(path),name+".exe",StringComparison.OrdinalIgnoreCase))return Group.None;
        // A matching executable basename alone is insufficient. Require an
        // exact, known application installation path; skip portable/unknown
        // copies, temporary files, and all other processes.
        string full;
        try{full=Path.GetFullPath(path);}catch{return Group.None;}
        string local=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        string[] roots={Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                        Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),local,
                        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                        String.IsNullOrEmpty(local)?"":Path.Combine(local,"Programs")};
        string[] paths;
        if(!InstallPaths.TryGetValue(name,out paths))return Group.None;
        return roots.Any(root=>!String.IsNullOrWhiteSpace(root)&&paths.Any(rel=>String.Equals(full,Path.Combine(root,rel),StringComparison.OrdinalIgnoreCase)))?g:Group.None;
    }
    internal static bool Selected(Group g,bool browsers,bool media,bool stores)
    {return g==Group.Browser?browsers:g==Group.Media?media:g==Group.Storefront&&stores;}
    internal static bool Busy(long workingBytes,double cpuPercent)
    {return workingBytes>=128L*1024*1024 || cpuPercent>=1.0;}
    private sealed class Sample
    {
        public Process Process;
        public string Name,Path;
        public Group Group;
        public DateTime Started;
        public long Bytes;
        public double Cpu;
    }
    private static List<Sample> Snapshot(bool browsers,bool media,bool stores)
    {
        var list=new List<Sample>();
        using(var own=Process.GetCurrentProcess()) foreach(var p in Process.GetProcesses())
        {
            bool keep=false;
            try {
                string name=p.ProcessName;Group g;
                if(!Allowed.TryGetValue(name,out g)||!Selected(g,browsers,media,stores))continue;
                string path=p.MainModule.FileName;
                g=Classify(name,path,p.SessionId,own.SessionId,p.Id,own.Id);
                if(!Selected(g,browsers,media,stores))continue;
                list.Add(new Sample{Process=p,Name=name,Path=path,Group=g,Started=p.StartTime,Bytes=p.WorkingSet64,Cpu=p.TotalProcessorTime.TotalMilliseconds});
                keep=true;
            }catch(System.ComponentModel.Win32Exception){}catch(InvalidOperationException){}catch(NotSupportedException){}
            finally{if(!keep)p.Dispose();}
        }
        return list;
    }
    private static bool Same(Sample s)
    {
        try{s.Process.Refresh();return !s.Process.HasExited && s.Process.StartTime==s.Started &&
            String.Equals(s.Process.MainModule.FileName,s.Path,StringComparison.OrdinalIgnoreCase);}
        catch{return false;}
    }
    internal static string[] Plan(bool browsers,bool media,bool stores)
    { return Allowed.Where(x=>Selected(x.Value,browsers,media,stores)).Select(x=>x.Key).OrderBy(x=>x).ToArray(); }
    internal static void Run(bool browsers,bool media,bool stores,string logDirectory,Action<string> progress)
    {
        var messages=new List<string>();
        var timer=Stopwatch.StartNew();
        var samples=new List<Sample>();
        var requested=new List<Sample>();
        try {
            if(progress!=null)progress("VI Game Booster: checking background CPU and RAM...");
            samples=Snapshot(browsers,media,stores);
            Thread.Sleep(350);
            double elapsed=Math.Max(1.0,timer.Elapsed.TotalMilliseconds);
            foreach(var group in samples.GroupBy(x=>x.Name,StringComparer.OrdinalIgnoreCase))
            {
                var live=group.Where(Same).ToArray();
                long bytes=0;double cpu=0;
                foreach(var s in live) try{s.Process.Refresh();bytes+=s.Process.WorkingSet64;cpu+=Math.Max(0,s.Process.TotalProcessorTime.TotalMilliseconds-s.Cpu);}catch{}
                double percent=100.0*cpu/(elapsed*Math.Max(1,Environment.ProcessorCount));
                if(!Busy(bytes,percent)){messages.Add(group.Key+": skipped (low usage)");continue;}
                bool any=false;
                foreach(var s in live)
                {
                    if(!Same(s))continue;
                    try{
                        if(s.Process.MainWindowHandle==IntPtr.Zero)continue;
                        // Normal WM_CLOSE only. It can show an app's unsaved-work prompt.
                        if(s.Process.CloseMainWindow()){requested.Add(s);any=true;}
                    }catch(Exception e){messages.Add(group.Key+": close request failed: "+e.GetType().Name);}
                }
                messages.Add(String.Format(System.Globalization.CultureInfo.InvariantCulture,
                    "{0}: {1:F0} MiB, CPU {2:F1}% -- {3}",group.Key,bytes/1048576.0,percent,any?"normal close requested":"no closeable window; left running"));
            }
            // One shared deadline, not a blocking wait per browser child.
            var wait=Stopwatch.StartNew();
            while(requested.Any(Same)&&wait.ElapsedMilliseconds<2500)Thread.Sleep(100);
            foreach(var s in requested)messages.Add(s.Name+" PID "+s.Process.Id+": "+(Same(s)?"still running; no forced close":"closed"));
            if(progress!=null)progress("VI Game Booster: "+requested.Count+" close request(s); continuing with pipeline preparation.");
        }catch(Exception e){messages.Add("Booster skipped remaining work: "+e.GetType().Name+": "+e.Message);}
        finally{
            foreach(var s in samples)s.Process.Dispose();
            try{
                Directory.CreateDirectory(logDirectory);
                File.WriteAllLines(Path.Combine(logDirectory,"vi-booster-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmssfff")+".log"),
                    new[]{"Vi Game Booster (normal close only)","Selected: "+String.Join(", ",Plan(browsers,media,stores))}.Concat(messages),Encoding.UTF8);
            }catch{}
        }
    }
}
