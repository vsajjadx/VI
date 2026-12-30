using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Linq;
using System.Management;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Windows.Forms;

// A successful worker exit alone is not proof that the recorded PSOs or
// their disk writes completed. Require the complete engine receipt.
internal sealed class ViPreparationGate
{
    internal long Total=-1, Ready=-1, KnownFailures=-1, UnexpectedFailures=-1, Pending=-1;
    internal long DiskPending=-1, WriteFailed=-1, NoBlob=-1, Loaded=-1, Compiled=-1, Written=-1;
    internal bool Released, Done, ResultSeen, CacheSeen, BlockedByWindows;
    internal static long Number(string line,string key)
    {
        Match m=Regex.Match(line,@"(?:^|\s)"+Regex.Escape(key)+@"=(\d+)(?:\s|$)");
        long n; return m.Success&&long.TryParse(m.Groups[1].Value,NumberStyles.None,CultureInfo.InvariantCulture,out n)?n:-1;
    }
    internal void Observe(string line)
    {
        if (line.EndsWith("(os error 225)", StringComparison.OrdinalIgnoreCase)) BlockedByWindows = true;
        if(line.StartsWith("VI_PRESTART_RESULT ",StringComparison.Ordinal)){
            ResultSeen=true;Total=Number(line,"total");Ready=Number(line,"ready");
            KnownFailures=Number(line,"existing_failures");UnexpectedFailures=Number(line,"unexpected_failures");Pending=Number(line,"pending");
        }else if(line.StartsWith("VI_PRESTART_CACHE ",StringComparison.Ordinal)){
            CacheSeen=true;DiskPending=Number(line,"pending");WriteFailed=Number(line,"write_failed");NoBlob=Number(line,"no_blob");
            Loaded=Number(line,"loaded");Compiled=Number(line,"compiled");Written=Number(line,"written");
        }else if(line=="VI_PRESTART_RELEASE")Released=true;
        else if(line=="VI_PRESTART_ONLY_DONE")Done=true;
    }
    internal bool Prepared()
    {
        return Released&&ResultSeen&&CacheSeen&&Total>0&&Ready==Total&&
            KnownFailures==0&&UnexpectedFailures==0&&Pending==0&&DiskPending==0&&WriteFailed==0&&NoBlob==0;
    }
    internal bool Accepted(int code){return code==0&&Done&&Prepared();}
    internal string Summary
    {
        get{return "Recorded PSOs ready: "+Ready+"/"+Total+"; existing failures: "+KnownFailures+
            "; unexpected failures: "+UnexpectedFailures+"; compile pending: "+Pending+
            "; disk pending: "+DiskPending+"; failed writes: "+WriteFailed+"; missing blobs: "+NoBlob+
            ". Completion markers: "+(Released&&Done?"received":"missing")+".";}
    }
}

internal static class ViLaunchHandoff
{
    internal const string Marker="VI_PRESTART_UI_HANDOFF";

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentProcessId();

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool AllowSetForegroundWindow(uint processId);

    private static uint ForegroundProcess()
    {
        uint processId;
        return GetWindowThreadProcessId(GetForegroundWindow(), out processId) == 0 ? 0 : processId;
    }

    private static IEnumerable<Tuple<uint,uint,string>> EngineChildren(uint runnerId)
    {
        string wql = "SELECT ProcessId, ParentProcessId, ExecutablePath FROM Win32_Process WHERE ParentProcessId = "
            + runnerId.ToString(CultureInfo.InvariantCulture);
        using (var query = new ManagementObjectSearcher(wql))
        {
            query.Options.Timeout = TimeSpan.FromSeconds(1);
            using (var children = query.Get())
            {
                foreach (ManagementObject child in children)
                {
                    using (child)
                    {
                        uint pid = (child["ProcessId"] as uint?).GetValueOrDefault();
                        uint parent = (child["ParentProcessId"] as uint?).GetValueOrDefault();
                        yield return Tuple.Create(pid, parent, child["ExecutablePath"] as string);
                    }
                }
            }
        }
    }

    internal static void TryGrantForeground(Process runner, string enginePath)
    {
        try
        {
            if (runner.HasExited) return;
            uint runnerId = (uint)runner.Id;
            GrantForegroundIfEligible(runnerId, enginePath, GetCurrentProcessId(), ForegroundProcess,
                () => EngineChildren(runnerId), pid =>
                {
                    if (!runner.HasExited) AllowSetForegroundWindow(pid);
                });
        }
        catch (ManagementException) { }
        catch (COMException) { }
        catch (UnauthorizedAccessException) { }
        catch (System.ComponentModel.Win32Exception) { }
        catch (InvalidOperationException) { }
    }

    internal static void GrantForegroundIfEligible(uint runnerId, string enginePath, uint launcherId,
        Func<uint> foregroundProcess, Func<IEnumerable<Tuple<uint,uint,string>>> findChildren, Action<uint> allowForeground)
    {
        if (foregroundProcess() != launcherId) return;

        uint engineId = 0;
        foreach (var child in findChildren())
        {
            if (child.Item1 == 0 || child.Item1 == uint.MaxValue || child.Item2 != runnerId ||
                !String.Equals(child.Item3, enginePath, StringComparison.OrdinalIgnoreCase))
                continue;
            if (engineId != 0) return;
            engineId = child.Item1;
        }

        // The user can switch apps while the process lookup is in flight.
        if (engineId != 0 && foregroundProcess() == launcherId)
            allowForeground(engineId);
    }

    internal static void Run(Action prepare,Func<bool> active,Action<string> progress,Action start)
    {
        prepare();
        if(active())throw new InvalidOperationException("Preparation process is still active; game was not started.");
        if(progress!=null)progress(Marker);
        start();
    }
    internal static void PublishAcknowledgement(string path)
    {
        string tmp=path+".part-"+Guid.NewGuid().ToString("N");
        try{
            using(var f=new System.IO.FileStream(tmp,System.IO.FileMode.CreateNew,System.IO.FileAccess.Write,System.IO.FileShare.None)){
                byte[] data=System.Text.Encoding.ASCII.GetBytes("VI_UI_HIDDEN_V1");f.Write(data,0,data.Length);f.Flush(true);
            }
            System.IO.File.Move(tmp,path);
        }finally{if(System.IO.File.Exists(tmp))System.IO.File.Delete(tmp);}
    }
    internal static void Dismiss(Form owner,Form preparation,bool hideOwner)
    {
        if(owner==null||owner.IsDisposed||!owner.IsHandleCreated)
            throw new InvalidOperationException("VI preparation window is no longer available.");
        if(owner.InvokeRequired){
            owner.Invoke(new Action(()=>Dismiss(owner,preparation,hideOwner)));
            return;
        }
        if(preparation!=null&&!preparation.IsDisposed){
            preparation.TopMost=false;preparation.Hide();
            if(preparation.Visible)throw new InvalidOperationException("VI preparation window did not hide.");
        }
        if(hideOwner){
            owner.TopMost=false;owner.Hide();
            if(owner.Visible)throw new InvalidOperationException("VI launcher window did not hide.");
        }
    }
}
internal sealed class ViCompileView : UserControl
{
    internal static readonly Color WindowColor=ViDialog.WindowColor;
    internal static readonly Size CompactSize=new Size(420,136);
    private static readonly Color Track=Color.FromArgb(105,60,117), Accent=Color.FromArgb(253,116,175),
        Fore=Color.White, Muted=Color.FromArgb(225,200,232), ErrorColor=Color.FromArgb(255,169,185);
    private readonly Font heading=new Font("Bahnschrift SemiBold Condensed",18),
        normal=new Font("Verdana",10), small=new Font("Verdana",9), gaugeNumber=new Font("Verdana",10,FontStyle.Bold);
    private readonly Stopwatch elapsed=new Stopwatch();
    private long nextSample;
    private ulong lastIdle,lastKernel,lastUser;
    private bool sampledCpu;
    private int cpu=-1,ram=-1;
    internal long Done=-1, Total=-1, Loaded=-1, Compiled=-1;
    internal long FailedPipelines=-1, PendingPipelines=-1;
    internal string Stage="Checking runtime";
    internal bool Discovery, Failed;
    internal ViCompileView(){DoubleBuffered=true;ResizeRedraw=true;BackColor=WindowColor;ForeColor=Fore;AccessibleName="VI pipeline preparation";AccessibleRole=AccessibleRole.ProgressBar;}

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetSystemTimes(out ulong idle,out ulong kernel,out ulong user);

    [StructLayout(LayoutKind.Sequential)]
    private struct MemoryStatus
    {
        internal uint Length,Load;
        internal ulong TotalPhysical,AvailablePhysical,TotalPageFile,AvailablePageFile,TotalVirtual,AvailableVirtual,AvailableExtendedVirtual;
    }

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GlobalMemoryStatusEx(ref MemoryStatus status);

    internal static bool ApplyCaptionTheme(IntPtr window)
    {
        return ViDialog.ApplyCaptionTheme(window);
    }

    internal void Reset()
    {
        Done=Total=Loaded=Compiled=FailedPipelines=PendingPipelines=-1;
        Discovery=false;Failed=false;Stage="Checking runtime";
        elapsed.Restart();
        ResetLoadSample();
        SampleLoad();
        RefreshStatus();
    }
    private static string N(long n){return n<0?"--":n.ToString("N0",CultureInfo.InvariantCulture);}
    internal void Observe(string line)
    {
        if(String.IsNullOrWhiteSpace(line))return;
        if(line.StartsWith("VI_ADAPTIVE_STARTUP ",StringComparison.Ordinal)){
            Discovery=true;Done=0;Total=-1;Stage="Discovering pipelines";
        }else if(line.StartsWith("Reusing ",StringComparison.Ordinal)||line.StartsWith("Restored local PSO candidates:",StringComparison.Ordinal)){
            Stage="Restoring cache";
        }else if(line.StartsWith("VI_PRESTART_BEGIN ",StringComparison.Ordinal)){
            Stage=Discovery?"Discovering pipelines":"Restoring cache";
            Done=0;Total=Discovery?-1:ViPreparationGate.Number(line,"unique");Loaded=Compiled=-1;
        }else if(line.StartsWith("VI_PRESTART_CACHE ",StringComparison.Ordinal)){
            Stage="Saving cache";Loaded=ViPreparationGate.Number(line,"loaded");Compiled=ViPreparationGate.Number(line,"compiled");
        }else if(line.StartsWith("VI_PRESTART_RESULT ",StringComparison.Ordinal)){
            Total=ViPreparationGate.Number(line,"total");Done=ViPreparationGate.Number(line,"ready");
            long a=ViPreparationGate.Number(line,"existing_failures"),b=ViPreparationGate.Number(line,"unexpected_failures");
            FailedPipelines = a >= 0 && b >= 0 && a <= Int64.MaxValue - b ? a + b : -1;
            PendingPipelines = ViPreparationGate.Number(line,"pending");
            Failed=FailedPipelines!=0||PendingPipelines!=0||Total<=0||Done!=Total;
            Stage=Failed?"Preparation incomplete":"Pipelines verified";
            Discovery=false;
        }else if(line=="VI_PRESTART_RELEASE"||line=="VI_PRESTART_ONLY_DONE"){
            if(!Failed)Stage="Preparation complete";
        }else if(line.StartsWith("VI_STARTUP_READY ",StringComparison.Ordinal)){
            if (Failed) return;
            Done=Total=ViPreparationGate.Number(line,"completed");Loaded=ViPreparationGate.Number(line,"loaded");Compiled=ViPreparationGate.Number(line,"compiled");
            PendingPipelines=ViPreparationGate.Number(line,"pending");
            Stage="Pipelines ready";
                }else if(Regex.IsMatch(line,@"(?:^|:\s*)PROGRESS\s+\d+\s*/\s*\d+",RegexOptions.IgnoreCase)){
            Match shader=Regex.Match(line,@"(?:^|:\s*)PROGRESS\s+(\d+)\s*/\s*(\d+)",RegexOptions.IgnoreCase);
            long n,t;
            if(shader.Success&&Int64.TryParse(shader.Groups[1].Value,out n)&&Int64.TryParse(shader.Groups[2].Value,out t)&&t>0){
                Done=n;Total=t;Loaded=-1;Compiled=-1;Discovery=false;Stage="Compiling shaders";
            }
        }else{
            bool startup=line.StartsWith("VI_STARTUP_PROGRESS ",StringComparison.Ordinal);
            string measure=startup?line.Substring("VI_STARTUP_PROGRESS ".Length):line;
            Match m=Regex.Match(measure,@"^\s*(\d+)\s+of\s+(\d+)");
            long n,t;
            if(m.Success&&long.TryParse(m.Groups[1].Value,out n)&&long.TryParse(m.Groups[2].Value,out t)&&t>0){
                if (Failed) return;
                Done=n;Total=startup&&Discovery?-1:t;
                PendingPipelines=startup?ViPreparationGate.Number(line,"pending"):-1;
                if(startup){
                    Loaded=ViPreparationGate.Number(line,"loaded");Compiled=ViPreparationGate.Number(line,"compiled");
                    long optionalTotal=ViPreparationGate.Number(line,"optional_total");
                    long optionalDone=ViPreparationGate.Number(line,"optional_done");
                    if(Discovery)Stage="Discovering pipelines";
                    else if(optionalDone>=0&&optionalTotal>optionalDone&&PendingPipelines==optionalTotal-optionalDone)
                        Stage="Preparing additional pipelines";
                    else Stage=Compiled>0?"Compiling pipelines":"Restoring cache";
                }else{Discovery=false;Stage="Preparing pipelines";}
            }else if(line.StartsWith("Creating a new local pipeline cache",StringComparison.Ordinal)){
                Discovery=true;Done=Total=-1;Stage="Discovering pipelines";
            }else if(line.StartsWith("Starting VI",StringComparison.OrdinalIgnoreCase)||line=="VI_TITLE_STARTED"){
                Done=Total=-1;Stage="Initializing game";
            }else if(line.StartsWith("Validating recorded pipelines",StringComparison.Ordinal)){
                Stage="Preparing pipelines";Done=Total=-1;
            }else return;
        }
        RefreshStatus();
    }
    private string CountText{
        get{string unit=Stage=="Compiling shaders"?"shaders":"pipelines";if(Done<0)return "";if(Total>0){double pct=Math.Max(0,Math.Min(100,100.0*Done/Total));return N(Done)+" / "+N(Total)+" "+unit+" ("+pct.ToString("0.0",CultureInfo.InvariantCulture)+"%)";}return N(Done)+" "+unit+" found";}
    }
    private string SummaryText{
        get{
            if(Failed)return N(FailedPipelines)+" failed  Â·  "+N(PendingPipelines)+" pending";
            var metrics=new List<string>();
            if(Loaded>=0)metrics.Add(N(Loaded)+" cached");
            if(Compiled>=0)metrics.Add(N(Compiled)+" compiled");
            return String.Join("  Â·  ",metrics);
        }
    }
    private void RefreshStatus(){
        AccessibleDescription=String.Join(". ",new[]{Stage,CountText,SummaryText,
            cpu<0?"":"CPU "+cpu+"%",ram<0?"":"RAM "+ram+"%"}.Where(text=>text.Length>0));
        Invalidate();
    }

    internal static int CpuLoad(ulong idle,ulong kernel,ulong user)
    {
        // Windows counts idle time inside kernel time.
        double total=(double)kernel+user;
        return total<=0||idle>total?-1:(int)Math.Round(100*(total-idle)/total);
    }

    private void ResetLoadSample(){nextSample=0;sampledCpu=false;cpu=ram=-1;}

    private void SampleLoad()
    {
        if(!IsDisplayed()||!elapsed.IsRunning||elapsed.ElapsedMilliseconds<nextSample)return;
        nextSample=elapsed.ElapsedMilliseconds+1000;
        ulong idle,kernel,user;
        if(GetSystemTimes(out idle,out kernel,out user)){
            if(sampledCpu&&idle>=lastIdle&&kernel>=lastKernel&&user>=lastUser)
                cpu=CpuLoad(idle-lastIdle,kernel-lastKernel,user-lastUser);
            lastIdle=idle;lastKernel=kernel;lastUser=user;sampledCpu=true;
        }
        var memory=new MemoryStatus{Length=(uint)Marshal.SizeOf(typeof(MemoryStatus))};
        if(GlobalMemoryStatusEx(ref memory))ram=(int)memory.Load;
        RefreshStatus();
    }

    protected override void OnVisibleChanged(EventArgs e)
    {
        base.OnVisibleChanged(e);
        if(!Visible)ResetLoadSample();
    }

    private bool IsDisplayed(){
        if(!Visible)return false;
        var form=FindForm();
        return form==null||form.WindowState!=FormWindowState.Minimized&&
            (form.Owner==null||form.Owner.WindowState!=FormWindowState.Minimized);
    }

    internal void Tick(){
        if(!IsDisplayed()){
            if(sampledCpu||ram>=0)ResetLoadSample();
            return;
        }
        SampleLoad();
        if(Total<=0)Invalidate();
    }
    private static void Draw(Graphics g,string value,Font f,Color color,Rectangle rect,TextFormatFlags flags)
    {TextRenderer.DrawText(g,value,f,rect,color,flags|TextFormatFlags.NoPadding|TextFormatFlags.EndEllipsis);}
    private static void Round(Graphics g,Color c,Rectangle r,int radius)
    {
        if(r.Width<=0||r.Height<=0)return;int d=Math.Max(1,Math.Min(radius*2,Math.Min(r.Width,r.Height)));
        using(var path=new GraphicsPath()){path.AddArc(r.X,r.Y,d,d,180,90);path.AddArc(r.Right-d,r.Y,d,d,270,90);path.AddArc(r.Right-d,r.Bottom-d,d,d,0,90);path.AddArc(r.X,r.Bottom-d,d,d,90,90);path.CloseFigure();using(var b=new SolidBrush(c))g.FillPath(b,path);}
    }
    private void DrawGauge(Graphics g,string label,int value,int x)
    {
        const int centerY=55,diameter=46,startAngle=150,sweepAngle=240;
        int centerX=x+29;
        var dial=new Rectangle(centerX-diameter/2,centerY-diameter/2,diameter,diameter);
        using(var track=new Pen(Track,4))g.DrawArc(track,dial,startAngle,sweepAngle);
        using(var ticks=new Pen(Muted,1)){
            for(int step=0;step<=4;step++){
                double radians=(startAngle+sweepAngle*step/4)*Math.PI/180;
                float dx=(float)Math.Cos(radians),dy=(float)Math.Sin(radians);
                g.DrawLine(ticks,centerX+17*dx,centerY+17*dy,centerX+19*dx,centerY+19*dy);
            }
        }
        if(value>=0){
            using(var fill=new Pen(Accent,4)){
                fill.StartCap=fill.EndCap=LineCap.Round;
                if(value>0)g.DrawArc(fill,dial,startAngle,value*sweepAngle/100f);
                double radians=(startAngle+sweepAngle*value/100d)*Math.PI/180;
                g.DrawLine(fill,centerX,centerY,centerX+11*(float)Math.Cos(radians),centerY+11*(float)Math.Sin(radians));
            }
        }
        Draw(g,value<0?"â€”":value+"%",gaugeNumber,Fore,new Rectangle(x,73,58,21),TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter);
        Draw(g,label,small,Muted,new Rectangle(x,97,58,18),TextFormatFlags.HorizontalCenter);
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);Graphics g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;g.Clear(WindowColor);
        int margin=17,width=ClientSize.Width,inner=Math.Max(1,width-2*margin-142);
        Color active=Failed?ErrorColor:Accent;
        var form=FindForm();
        if(form!=null&&form.Icon!=null)g.DrawIcon(form.Icon,new Rectangle(margin,17,30,30));
        Draw(g,Stage,heading,Failed?ErrorColor:Fore,new Rectangle(margin+40,15,Math.Max(1,inner-40),34),TextFormatFlags.VerticalCenter);
        Rectangle bar=new Rectangle(margin,61,inner,8);Round(g,Track,bar,4);
        if(Total>0&&Done>=0){
            int fill=(int)Math.Min(inner,Math.Max(0,inner*(double)Done/Total));
            if(fill>0)Round(g,active,new Rectangle(bar.X,bar.Y,fill,bar.Height),4);
            int wholePercent=Done>=Total&&!Failed?100:Math.Min(99,(int)(100d*Done/Total));
            string percent=wholePercent.ToString(CultureInfo.InvariantCulture)+"%";
            Draw(g,percent,normal,active,new Rectangle(margin+inner-55,78,55,20),TextFormatFlags.Right|TextFormatFlags.VerticalCenter);
        }else{
            int piece=Math.Max(20,inner/5),offset=(int)((elapsed.ElapsedMilliseconds/9)%(inner+piece))-piece;
            int left=Math.Max(0,offset),right=Math.Min(inner,offset+piece);
            if(right>left)Round(g,active,new Rectangle(margin+left,bar.Y,right-left,bar.Height),4);
        }
        Draw(g,CountText,normal,Fore,new Rectangle(margin,78,Math.Max(1,inner-55),20),TextFormatFlags.VerticalCenter);
        Draw(g,SummaryText,small,Failed?ErrorColor:Muted,new Rectangle(margin,102,inner,19),TextFormatFlags.VerticalCenter);
        DrawGauge(g,"CPU",cpu,width-144);
        DrawGauge(g,"RAM",ram,width-75);
    }
    protected override void Dispose(bool disposing)
    {if(disposing){elapsed.Stop();heading.Dispose();normal.Dispose();small.Dispose();gaugeNumber.Dispose();}base.Dispose(disposing);}
}

