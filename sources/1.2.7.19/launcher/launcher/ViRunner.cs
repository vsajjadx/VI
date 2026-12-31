using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;

#if VI_RUNNER
[assembly: System.Reflection.AssemblyTitle("VI")]
#endif

internal static class ViRunner
{
    private static string Quote(string value)
    {
        return "\"" + Regex.Replace(value, "(\\\\*)(\"|$)", m =>
            m.Groups[1].Value + m.Groups[1].Value + (m.Groups[2].Length == 0 ? "" : "\\\"")) + "\"";
    }

    internal static bool ShouldReportExit(bool titleStarted, bool waitsForHandoff, bool acknowledged, bool discovery)
    {
        return titleStarted && !discovery && (!waitsForHandoff || acknowledged);
    }

    private static bool HasSetting(string suffix)
    {
        return !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("VI_" + suffix))
            || !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("LARP_VI_" + suffix));
    }

    [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential, CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    private struct ProcessEntry {
        public uint size, usage, pid;
        public UIntPtr heap;
        public uint module, threads, parent;
        public int priority;
        public uint flags;
        [System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.ByValTStr,SizeConst=260)] public string exe;
    }
    [System.Runtime.InteropServices.DllImport("kernel32.dll",SetLastError=true)]
    private static extern IntPtr CreateToolhelp32Snapshot(uint flags,uint pid);
    [System.Runtime.InteropServices.DllImport("kernel32.dll",CharSet=System.Runtime.InteropServices.CharSet.Unicode,SetLastError=true)]
    private static extern bool Process32FirstW(IntPtr snapshot,ref ProcessEntry entry);
    [System.Runtime.InteropServices.DllImport("kernel32.dll",CharSet=System.Runtime.InteropServices.CharSet.Unicode,SetLastError=true)]
    private static extern bool Process32NextW(IntPtr snapshot,ref ProcessEntry entry);
    [System.Runtime.InteropServices.DllImport("kernel32.dll")]
    private static extern bool CloseHandle(IntPtr handle);
    private static System.Collections.Generic.Dictionary<int,int> ProcessParents() {
        var parents=new System.Collections.Generic.Dictionary<int,int>();
        IntPtr handle=CreateToolhelp32Snapshot(2,0);
        if(handle==new IntPtr(-1))return parents;
        try {
            var entry=new ProcessEntry{size=(uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(ProcessEntry))};
            if(Process32FirstW(handle,ref entry))do { parents[(int)entry.pid]=(int)entry.parent; }while(Process32NextW(handle,ref entry));
        }finally{CloseHandle(handle);}
        return parents;
    }
    private static bool GlassSelected() {
        string active=Environment.GetEnvironmentVariable("VI_MOD_ACTIVE")??"";
        return active.Length==120 && active[112]=='1';
    }
    internal static void CloseGlassScreen(Process engine,string enginePath,DateTime launched,TextWriter log) {
        string expected=Path.GetFullPath(Path.Combine(Path.GetDirectoryName(enginePath),"car-screen","car-screen.exe"));
        var parents=ProcessParents();
        foreach(var candidate in Process.GetProcessesByName("car-screen"))using(candidate) {
            try {
                int parent;
                if(!parents.TryGetValue(candidate.Id,out parent)||parent!=engine.Id||candidate.StartTime<launched||
                    !String.Equals(Path.GetFullPath(candidate.MainModule.FileName),expected,StringComparison.OrdinalIgnoreCase))continue;
                // The author helper has its own browser profile; only browser processes descended from this exact helper are owned by this game.
                var tree=new System.Collections.Generic.List<int>{candidate.Id};
                for(int i=0;i<tree.Count && tree.Count<512;i++)foreach(var pair in parents)if(pair.Value==tree[i]&&!tree.Contains(pair.Key))tree.Add(pair.Key);
                DateTime began=candidate.StartTime;
                candidate.CloseMainWindow();
                if(candidate.WaitForExit(1200)){lock(log)log.WriteLine("VI Glass Car Screen: helper closed after game exit.");continue;}
                for(int i=tree.Count-1;i>0;i--)try{
                    using(var child=Process.GetProcessById(tree[i])){
                        string name=child.ProcessName.ToLowerInvariant();
                        if(child.StartTime>=began && (name=="chrome"||name=="msedge"||name=="msedgewebview2"||name=="brave"||name=="vivaldi"||name=="opera"||name=="chromium"))child.Kill();
                    }
                }catch(ArgumentException){}catch(InvalidOperationException){}catch(System.ComponentModel.Win32Exception){}
                if(!candidate.HasExited){candidate.Kill();candidate.WaitForExit(2000);}
                lock(log)log.WriteLine("VI Glass Car Screen: closed this game's helper process after exit.");
            }catch(InvalidOperationException){}catch(System.ComponentModel.Win32Exception error){lock(log)log.WriteLine("VI Glass Car Screen cleanup: "+error.Message);}catch(ArgumentException){}
        }
    }

    [STAThread]
    private static int Main(string[] args)
    {
        if (args.Length < 3) return 2;
        string log = args[1];
        try
        {
            using (var writer = new StreamWriter(log, false, new UTF8Encoding(false)))
            {
                writer.AutoFlush = true;
                writer.WriteLine("VI executable: " + Path.GetFullPath(args[0]));
                writer.WriteLine("VI executable version: " + FileVersionInfo.GetVersionInfo(args[0]).FileVersion);
                string launchTiming = Environment.GetEnvironmentVariable("VI_LAUNCH_TIMING");
                if (!String.IsNullOrEmpty(launchTiming))
                    writer.WriteLine("VI_LAUNCH_TIMING " + launchTiming + " runner_utc=" + DateTime.UtcNow.ToString("O"));
                var info = new ProcessStartInfo(args[0])
                {
                    Arguments = String.Join(" ", args.Skip(2).Select(Quote)),
                    WorkingDirectory = Path.GetDirectoryName(args[0]),
                    UseShellExecute = false,
                    CreateNoWindow = true,
                    RedirectStandardOutput = true,
                    RedirectStandardError = true
                };
                using (var engine = new Process { StartInfo = info })
                {
                    var pad=new ModPad(engine);
                    bool titleStarted = false, acknowledged = false;
                    var restart = new ViRestart();
                    var stdoutDone=new System.Threading.ManualResetEventSlim(false);
                    var stderrDone=new System.Threading.ManualResetEventSlim(false);
                    Action<string, bool> line = (data, stdout) =>
                    {
                        if (data == null) { if(stdout)stdoutDone.Set();else stderrDone.Set();return; }
                        lock (writer)
                        {
                            writer.WriteLine(data);
                            if(!stdout && data.StartsWith("VI_PAD_MOD ",StringComparison.Ordinal))pad.Handle(data,writer);
                            if (data == "VI_TITLE_STARTED") titleStarted = true;
                            if (data == "VI_PRESTART_UI_ACKNOWLEDGED") acknowledged = true;
                            if (stdout) restart.ObserveStdout(data);
                        }
                    };
                    engine.OutputDataReceived += (sender, e) => line(e.Data, true);
                    engine.ErrorDataReceived += (sender, e) => line(e.Data, false);
                    engine.Start();
                    DateTime launched=engine.StartTime;
                    engine.BeginOutputReadLine();
                    engine.BeginErrorReadLine();
                    if(GlassSelected()) {
                        // A child helper can inherit both redirected pipes. Wait for the actual engine, not for the children's EOF.
                        while(!engine.WaitForExit(1000)){}
                        CloseGlassScreen(engine,args[0],launched,writer);
                        if(!stdoutDone.Wait(3000)) { engine.CancelOutputRead(); lock(writer)writer.WriteLine("VI runner: bounded stdout drain after Glass Car Screen exit."); }
                        if(!stderrDone.Wait(3000)) { engine.CancelErrorRead(); lock(writer)writer.WriteLine("VI runner: bounded stderr drain after Glass Car Screen exit."); }
                    } else engine.WaitForExit();
                    pad.Release();
                    int code = engine.ExitCode;
                    uint raw = unchecked((uint)code);
                    writer.WriteLine("VI exit: " + code + " (0x" + raw.ToString("X8") + ")" +
                        (raw == 0xC000001DU ? " STATUS_ILLEGAL_INSTRUCTION" : ""));
                    bool discovery = Environment.GetEnvironmentVariable("VI_DISCOVERY_ONLY") == "1"
                        || Environment.GetEnvironmentVariable("LARP_VI_DISCOVERY_ONLY") == "1";
                    bool managedPlay = Environment.GetEnvironmentVariable(ViRestart.Enabled) == "1"
                        && Environment.GetEnvironmentVariable("VI_PRESTART") == "1"
                        && !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("VI_START_ACK"));
                    if (restart.Accepted(code, managedPlay, discovery, HasSetting("PREPARE_ONLY")))
                    {
                        try
                        {
                            ViRestart.StartLauncher(Application.ExecutablePath, args[0], log,
                                Environment.GetEnvironmentVariable("VI_START_ACK"),
                                Environment.GetEnvironmentVariable(ViRestart.LauncherHash));
                            writer.WriteLine("VI restart: started the verified launcher for a new preparation and handoff.");
                            return 0;
                        }
                        catch (Exception error)
                        {
                            writer.WriteLine("VI restart failed: " + error.Message);
                        }
                    }
                    if (code != 0 && ShouldReportExit(titleStarted, HasSetting("START_ACK"), acknowledged, discovery))
                        ViDialog.Show("VI exited with code " + code + ".\n\nLog file\n" + log, "VI",
                            MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return code;
                }
            }
        }
        catch (Exception ex)
        {
            try { File.AppendAllText(log, ex.ToString()); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return 1;
        }
    }
}

#if VI_RUNNER
// Only accept the fixed set of mod actions from this runner's foreground game.
internal sealed class ModPad {
    [System.Runtime.InteropServices.DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [System.Runtime.InteropServices.DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
    [System.Runtime.InteropServices.DllImport("user32.dll")] private static extern void keybd_event(byte vk,byte scan,uint flags,UIntPtr extra);
    [System.Runtime.InteropServices.DllImport("user32.dll")] private static extern uint MapVirtualKey(uint key,uint kind);
    private readonly Process game;
    private readonly string active=Environment.GetEnvironmentVariable("VI_MOD_ACTIVE")??"";
    private static readonly byte[] key={0,0,0x13,0x7a,0,0,0x22,0x4e,0,0,0x76,0x7a,0x7b,0,0,0x24,0,0x4d,0,0x71,0x42,0x74,0x23,0,0,0,0,0x7a,0,0x2d,0x73,0,0x77,0,0,0,0x4d,0x78,0,0,0x4d,0,0,0,0x55,0,0,0x7b,0,0,0,0,0,0x76,0,0,0x21,0,0,0,0x4c,0,0,0x42,0,0,0,0,0,0,0,0x4a,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0};
    private bool rewind,wheel,hudChord;
    internal ModPad(Process p){game=p;}
    private bool Focused(){
        uint pid;
        return !game.HasExited && GetWindowThreadProcessId(GetForegroundWindow(),out pid)!=0 && pid==game.Id;
    }
    private static void Key(byte v,bool down){
        uint flags=v==0x21||v==0x22||v==0x23||v==0x24||v==0x2d?1u:0u;
        keybd_event(v,(byte)MapVirtualKey(v,0),down?flags:flags|2u,UIntPtr.Zero);
    }
    internal void Release(){
        if(rewind){Key(0x22,false);rewind=false;}
        if(wheel){Key(0x42,false);wheel=false;}
    }
    internal void Handle(string message,TextWriter log){
        try {
            string[] parts=message.Split(' ');
            int id;
            if(parts.Length!=3 || !Int32.TryParse(parts[1],out id) || id<1 || id>120 || id==4 || active.Length!=120)return;
            if(id==53){
                if(parts[2]=="1"){hudChord=Focused() && active[id-1]=='1';return;}
                if(parts[2]!="0" || !hudChord)return;
                hudChord=false;
                if(!Focused())return;
                // KeepMyHUD reads host pad input directly. Wait for the chord to be released.
                System.Threading.Thread.Sleep(70);
                if(!Focused())return;
            }else{
                if(parts[2]=="0"){if(id==6||id==20)Release();return;}
                if(parts[2]!="1"||!Focused())return;
            }
            byte vk=key[id];
            if(vk==0){
                string dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"VI-Mods","pending");
                Directory.CreateDirectory(dir);
                string path=Path.Combine(dir,id.ToString("00",System.Globalization.CultureInfo.InvariantCulture)+".txt");
                bool was=File.Exists(path)?File.ReadAllText(path).Trim()=="1":active[id-1]=='1';
                File.WriteAllText(path,was?"0":"1");
                log.WriteLine("VI mod "+id+" next launch: "+(!was));
                return;
            }
            if(active[id-1]!='1')return;
            if(id==20){if(!wheel){Key(vk,true);wheel=true;}return;}
            if(id==6){if(!rewind){Key(vk,true);rewind=true;}return;}
            bool ctrl=id==36||id==53;bool shift=id==60;
            if(ctrl)Key(0x11,true);if(shift)Key(0x10,true);
            Key(vk,true);
            try {System.Threading.Thread.Sleep(110);} finally {Key(vk,false);if(ctrl)Key(0x11,false);if(shift)Key(0x10,false);}
        }catch(Exception e){log.WriteLine("Controller action failed: "+e.Message);}
    }
}
#endif
