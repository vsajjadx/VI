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
        return active.Length>=113 && active[112]=='1';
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
                candidate.WaitForExit(1200);
                // A helper may exit before its browser descendants. Do not skip their cleanup.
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

    // The bundled scrcpy adb server intentionally detaches from its transient parent. Once the
    // game exits, Windows otherwise locks this exact file and the next mod profile cannot stage.
    // Only match the isolated executable and a process born during this run; never kill the global
    // adb server by port/name or a user-owned adb from another tool.
    internal static void CloseGlassAdb(string enginePath,DateTime launched,TextWriter log) {
        string expected=Path.GetFullPath(Path.Combine(Path.GetDirectoryName(enginePath),"car-screen","scrcpy","adb.exe"));
        foreach(var candidate in Process.GetProcessesByName("adb"))using(candidate)try {
            if(candidate.StartTime<launched ||
                !String.Equals(Path.GetFullPath(candidate.MainModule.FileName),expected,StringComparison.OrdinalIgnoreCase))continue;
            candidate.Kill();
            if(!candidate.WaitForExit(2500))throw new IOException("Glass Car Screen's ADB process did not exit.");
            lock(log)log.WriteLine("VI Glass Car Screen: closed this game's detached ADB server.");
        }catch(InvalidOperationException){}catch(System.ComponentModel.Win32Exception error){lock(log)log.WriteLine("VI Glass Car Screen ADB cleanup: "+error.Message);}catch(ArgumentException){}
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
                    // Any plugin can leave a child with inherited stdout/stderr handles. Wait for the
                    // actual title process independently of EOF, then bound both async pipe drains.
                    // Do not terminate unrelated helpers (Glass has its own scoped cleanup).
                    bool glass=GlassSelected();
                    while(!engine.WaitForExit(1000)){}
                    if(glass) {
                        CloseGlassScreen(engine,args[0],launched,writer);
                        CloseGlassAdb(args[0],launched,writer);
                    }
                    string exitContext=glass?"Glass Car Screen exit.":"title exit.";
                    if(!stdoutDone.Wait(3000)) { engine.CancelOutputRead(); lock(writer)writer.WriteLine("VI runner: bounded stdout drain after "+exitContext); }
                    if(!stderrDone.Wait(3000)) { engine.CancelErrorRead(); lock(writer)writer.WriteLine("VI runner: bounded stderr drain after "+exitContext); }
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
    private static bool[] Selection(string active,string dir,string sidecar,out bool? framegen){
        var choices=active.Select(x=>x=='1').ToArray();framegen=null;
        if(!String.IsNullOrEmpty(sidecar)&&File.Exists(sidecar))try{
            string[] lines=File.ReadAllLines(sidecar);
            if(lines.Length==3&&lines[0]=="VI-MOD-SELECTION-1"&&(lines[1]=="0"||lines[1]=="1")&&
                lines[2].Length==choices.Length&&lines[2].All(c=>c=='0'||c=='1')){
                choices=lines[2].Select(x=>x=='1').ToArray();framegen=lines[1]=="1";
            }
        }catch(IOException){}catch(UnauthorizedAccessException){}
        for(int i=1;i<=choices.Length;i++)try{
            if(i==4)continue;
            string path=Path.Combine(dir,i.ToString("00",System.Globalization.CultureInfo.InvariantCulture)+".txt");
            if(File.Exists(path)){
                string value=File.ReadAllText(path).Trim();
                if(value=="0"||value=="1")choices[i-1]=value=="1";
            }
        }catch(IOException){}catch(UnauthorizedAccessException){}
        return choices;
    }
    private static int[] Ids(string text){
        return text.Split(',').Select(x=>{int n;return Int32.TryParse(x,out n)?n:0;}).Where(n=>n>0).ToArray();
    }
    internal static bool QueueToggle(string active,string manifest,string dir,string sidecar,int id,out string result){
        result="Invalid or missing mod catalog; use F1 Mods or VI Settings.";
        if(id<1||id==4||id>active.Length||active.Length>512||active.Any(c=>c!='0'&&c!='1'))return false;
        var rows=new System.Collections.Generic.Dictionary<int,string[]>();
        foreach(string row in (manifest??"").Split('\n')){
            string[] fields=row.TrimEnd('\r').Split('\t');int n;
            if(fields.Length<10||!Int32.TryParse(fields[0],out n)||n<1||n>active.Length||rows.ContainsKey(n))return false;
            rows[n]=fields;
        }
        if(rows.Count!=active.Length||!rows.ContainsKey(id))return false;
        bool? fg;bool[] choices;
        try{choices=Selection(active,dir,sidecar,out fg);}catch(IOException e){result=e.Message;return false;}
        bool enable=!choices[id-1];string[] target=rows[id];
        if(enable){
            if(target[3]!="1"){result="Prepare "+target[1]+" in VI Settings before enabling.";return false;}
            if(id==76?(fg??target[9]=="1"):target[9]=="1"){result="Turn Frame Generation off before enabling "+target[1]+".";return false;}
            foreach(int other in Ids(target[8]))if(other<=choices.Length&&choices[other-1]){result="Conflicts with "+rows[other][1]+".";return false;}
            if(target.Length>=12)foreach(int req in Ids(target[11]))if(req>choices.Length||!choices[req-1]){result="Enable the required route first: "+(rows.ContainsKey(req)?rows[req][1]:req.ToString())+".";return false;}
        }else{
            foreach(var pair in rows)if(pair.Key!=id&&choices[pair.Key-1]&&pair.Value.Length>=12&&Ids(pair.Value[11]).Contains(id)){result="Disable dependent "+pair.Value[1]+" first.";return false;}
        }
        Directory.CreateDirectory(dir);
        string path=Path.Combine(dir,id.ToString("00",System.Globalization.CultureInfo.InvariantCulture)+".txt");
        string temp=path+"."+Guid.NewGuid().ToString("N")+".tmp";
        try {
            File.WriteAllText(temp,enable?"1":"0");
            if(File.Exists(path))File.Replace(temp,path,null);
            else try{File.Move(temp,path);}catch(IOException){if(File.Exists(path))File.Replace(temp,path,null);else throw;}
        }finally{if(File.Exists(temp))File.Delete(temp);}
        result=target[1]+" next launch: "+(enable?"On":"Off");return true;
    }
    private static string Manifest(){
        string text=Environment.GetEnvironmentVariable("VI_MOD_MENU_V1")??"";
        int count;
        if(!Int32.TryParse(Environment.GetEnvironmentVariable("VI_MOD_MENU_CHUNKS"),out count))count=1;
        if(count<1||count>32)return "";
        for(int i=1;i<count;i++)text+="\n"+(Environment.GetEnvironmentVariable("VI_MOD_MENU_V1_"+i.ToString(System.Globalization.CultureInfo.InvariantCulture))??"");
        return text;
    }
    internal void Handle(string message,TextWriter log){
        try {
            string[] parts=message.Split(' ');
            int id;
            if(parts.Length!=3 || !Int32.TryParse(parts[1],out id) || id<1 || id>active.Length || id==4 || active.Length<1 || active.Length>512 || active.Any(c=>c!='0' && c!='1'))return;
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
            byte vk=id<key.Length?key[id]:(byte)0;
            if(vk==0){
                string dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"VI-Mods","pending");
                string result;
                bool queued=QueueToggle(active,Manifest(),dir,Environment.GetEnvironmentVariable("VI_MOD_SELECTION"),id,out result);
                log.WriteLine("VI mod "+id+(queued?": ": " rejected: ")+result);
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
