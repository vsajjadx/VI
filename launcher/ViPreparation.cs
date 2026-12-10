using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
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
    private static readonly Color Bg=Color.FromArgb(69,36,86), Surface=Color.FromArgb(90,46,99),
        Track=Color.FromArgb(105,60,117), Accent=Color.FromArgb(253,116,175),
        Fore=Color.FromArgb(255,255,255), Muted=Color.FromArgb(220,192,226);
    private readonly Font brand=new Font("Bahnschrift SemiBold Condensed",24), heading=new Font("Bahnschrift SemiBold Condensed",17),
        countFont=new Font("Bahnschrift SemiBold Condensed",29), normal=new Font("Verdana",11), small=new Font("Verdana",9);
    private Stopwatch elapsed=new Stopwatch();
    internal long Done=-1, Total=-1, Loaded=-1, Compiled=-1, Cached=-1, Written=-1;
    internal long FailedPipelines=-1, PendingPipelines=-1;
    internal string Stage="Checking local runtime", Detail="All processing takes place on this PC.";
    internal bool Discovery, Failed;
    internal ViCompileView(){DoubleBuffered=true;ResizeRedraw=true;BackColor=Bg;ForeColor=Fore;AccessibleName="VI offline pipeline preparation";}
    internal void Reset(string text)
    {
        Done=Total=Loaded=Compiled=Cached=Written=FailedPipelines=PendingPipelines=-1;
        Discovery=false;Failed=false;Stage="Checking local runtime";Detail=text;elapsed.Restart();Invalidate();
    }
    private static string N(long n){return n<0?"--":n.ToString("N0",CultureInfo.InvariantCulture);}
    internal void Observe(string line)
    {
        if(String.IsNullOrWhiteSpace(line))return;
        if(line.StartsWith("VI_ADAPTIVE_STARTUP ",StringComparison.Ordinal)){
            Discovery=true;Done=0;Total=-1;Stage="Discovering local pipelines";
            Detail="The complete startup count is not known until the title finishes creating pipelines.";
        }else if(line.StartsWith("Reusing ",StringComparison.Ordinal)||line.StartsWith("Restored local PSO candidates:",StringComparison.Ordinal)){
            Stage="Reusing previous cache";Detail=line;
        }else if(line.StartsWith("VI_PRESTART_BEGIN ",StringComparison.Ordinal)){
            Stage=Discovery?"Discovering local pipelines":"Checking local PSO index";Done=0;Total=Discovery?-1:ViPreparationGate.Number(line,"unique");Loaded=Compiled=Cached=Written=-1;
            Detail=Discovery?"Learning the real local title's pipeline set.":"Reusing verified disk entries; only missing or needed resident objects are made.";
        }else if(line.StartsWith("VI_PRESTART_CACHE ",StringComparison.Ordinal)){
            Stage="Saving persistent cache";Loaded=ViPreparationGate.Number(line,"loaded");Compiled=ViPreparationGate.Number(line,"compiled");Written=ViPreparationGate.Number(line,"written");
            Detail="Checking disk writes before game launch.";
        }else if(line.StartsWith("VI_PRESTART_RESULT ",StringComparison.Ordinal)){
            Total=ViPreparationGate.Number(line,"total");Done=ViPreparationGate.Number(line,"ready");
            long a=ViPreparationGate.Number(line,"existing_failures"),b=ViPreparationGate.Number(line,"unexpected_failures");
            FailedPipelines = a >= 0 && b >= 0 && a <= Int64.MaxValue - b ? a + b : -1;
            PendingPipelines = ViPreparationGate.Number(line,"pending");
            Failed=FailedPipelines!=0||PendingPipelines!=0||Total<=0||Done!=Total;
            Stage=Failed?"Preparation incomplete":Discovery?"Observed startup pipelines verified":"Recorded pipelines verified";
            Detail=Failed?"Failed: "+N(FailedPipelines)+". Pending: "+N(PendingPipelines)+". The game will not start.":Discovery?"All observed startup pipelines are ready; later scenes may add more.":"All recorded pipelines are ready; completing preparation.";
            Discovery=false;
        }else if(line=="VI_PRESTART_RELEASE"||line=="VI_PRESTART_ONLY_DONE"){
            if(!Failed){Stage="Finishing local preparation";Detail="Completing the validated local handoff.";}
        }else if(line.StartsWith("VI_STARTUP_READY ",StringComparison.Ordinal)){
            if (Failed) return;
            Done=Total=ViPreparationGate.Number(line,"completed");Loaded=ViPreparationGate.Number(line,"loaded");Compiled=ViPreparationGate.Number(line,"compiled");Cached=ViPreparationGate.Number(line,"cached");
            PendingPipelines=ViPreparationGate.Number(line,"pending");
            Stage="Initial startup ready";Detail="Startup queue drained. New scene-specific pipelines may still be discovered.";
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
                    Loaded=ViPreparationGate.Number(line,"loaded");Compiled=ViPreparationGate.Number(line,"compiled");Cached=ViPreparationGate.Number(line,"cached");
                    Stage=Discovery?"Discovering local pipelines":Compiled>0?"Compiling and restoring pipelines":"Restoring local cache";
                    Detail=Discovery?"Observed count is growing; real startup must finish before completion.":Compiled>0?"Missing or changed pipelines are being compiled and saved to the local cache.":"Recreating cached pipeline objects; no new compiles reported.";
                }else{Discovery=false;Stage="Preparing recorded pipelines";Detail="Verifying the known set before starting the game.";}
            }else if(line.StartsWith("Creating a new local pipeline cache",StringComparison.Ordinal)){
                Discovery=true;Done=Total=-1;Stage="First-run cache discovery";Detail="A fresh cache learns the title's pipelines during initialization.";
            }else if(line.StartsWith("Starting VI",StringComparison.OrdinalIgnoreCase)||line=="VI_TITLE_STARTED"){
                Done=Total=-1;Stage="Initializing game";Detail="The engine is preparing the initial title startup.";
            }else if(line.StartsWith("Offline dependencies verified",StringComparison.Ordinal)){
                Stage="Offline runtime ready";Detail=line;
            }else if(line.StartsWith("Validating recorded pipelines",StringComparison.Ordinal)){
                Stage="Preparing recorded pipelines";Detail="Loading all known recipes from the existing local cache.";Done=Total=-1;
            }else if(!line.StartsWith("Restored local ",StringComparison.Ordinal)){
                Detail=line;
            }
        }
        Invalidate();
    }
    internal void Tick(){Invalidate();}
    private static void Draw(Graphics g,string value,Font f,Color color,Rectangle rect,TextFormatFlags flags)
    {TextRenderer.DrawText(g,value,f,rect,color,flags|TextFormatFlags.NoPadding|TextFormatFlags.EndEllipsis);}
    private static void Round(Graphics g,Color c,Rectangle r,int radius)
    {
        if(r.Width<=0||r.Height<=0)return;int d=Math.Max(1,Math.Min(radius*2,Math.Min(r.Width,r.Height)));
        using(var path=new GraphicsPath()){path.AddArc(r.X,r.Y,d,d,180,90);path.AddArc(r.Right-d,r.Y,d,d,270,90);path.AddArc(r.Right-d,r.Bottom-d,d,d,0,90);path.AddArc(r.X,r.Bottom-d,d,d,90,90);path.CloseFigure();using(var b=new SolidBrush(c))g.FillPath(b,path);}
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);Graphics g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;g.Clear(Bg);
        int w=ClientSize.Width,h=ClientSize.Height,m=26,inner=Math.Max(1,w-m*2);
        Draw(g,"VI",brand,Accent,new Rectangle(m,17,100,38),TextFormatFlags.Left|TextFormatFlags.VerticalCenter);
        Draw(g,ViRuntime.GraphicsAdapterLabel,small,Muted,new Rectangle(m+72,18,Math.Max(1,inner-72),36),TextFormatFlags.Right|TextFormatFlags.VerticalCenter);
        Draw(g,Stage,heading,Fore,new Rectangle(m,70,inner,36),TextFormatFlags.Left|TextFormatFlags.VerticalCenter);
        long remain=PendingPipelines>=0?PendingPipelines:!Failed&&Total>0&&Done>=0?Math.Max(0,Total-Done):-1;
        string percent=Total>0&&Done>=0?Math.Min(100.0,100.0*Done/Total).ToString("0.0",CultureInfo.InvariantCulture)+"%":"--";
        Draw(g,percent,countFont,Accent,new Rectangle(m,110,inner/2,50),TextFormatFlags.Left|TextFormatFlags.VerticalCenter);
        Draw(g,N(Done)+" / "+N(Total),normal,Fore,new Rectangle(m,112,inner,38),TextFormatFlags.Right|TextFormatFlags.VerticalCenter);
        Draw(g,Discovery?"CURRENT STARTUP QUEUE":"RECORDED PIPELINE QUEUE",small,Muted,new Rectangle(m,151,inner,20),TextFormatFlags.Right|TextFormatFlags.VerticalCenter);
        Rectangle bar=new Rectangle(m,184,inner,14);Round(g,Track,bar,7);
        if(Total>0&&Done>=0){int fill=(int)Math.Min(inner,Math.Max(0,inner*(double)Done/Total));if(fill>0)Round(g,Failed?Color.IndianRed:Accent,new Rectangle(bar.X,bar.Y,fill,bar.Height),7);}
        else{int piece=Math.Max(20,inner/5),offset=(int)((elapsed.ElapsedMilliseconds/9)%Math.Max(1,inner+piece))-piece;int x=Math.Max(0,offset),right=Math.Min(inner,offset+piece);if(right>x)Round(g,Accent,new Rectangle(m+x,184,right-x,14),7);}
        Round(g,Surface,new Rectangle(m,218,inner,94),10);
        string[] labels={"CACHE LOADED","NEW COMPILES",Failed?"FAILED":"PENDING"};
        string[] values={N(Loaded),N(Compiled),N(Failed?FailedPipelines:remain)};
        for(int i=0;i<3;i++){int x=m+14+i*(inner-24)/3;int cw=Math.Max(1,(inner-32)/3);Draw(g,labels[i],small,Muted,new Rectangle(x,230,cw,22),TextFormatFlags.Left|TextFormatFlags.VerticalCenter);Draw(g,values[i],heading,Fore,new Rectangle(x,254,cw,34),TextFormatFlags.Left|TextFormatFlags.VerticalCenter);}
        Draw(g,Detail,normal,Muted,new Rectangle(m,328,inner,52),TextFormatFlags.WordBreak|TextFormatFlags.Left);
        Draw(g,"Elapsed  "+elapsed.Elapsed.ToString(@"hh\:mm\:ss",CultureInfo.InvariantCulture),small,Muted,new Rectangle(m,Math.Max(389,h-35),inner,22),TextFormatFlags.Left);
        Draw(g,Environment.ProcessorCount.ToString(CultureInfo.InvariantCulture)+" logical CPUs",small,Muted,new Rectangle(m,Math.Max(389,h-35),inner,22),TextFormatFlags.Right);
    }
    protected override void Dispose(bool disposing)
    {if(disposing){brand.Dispose();heading.Dispose();countFont.Dispose();normal.Dispose();small.Dispose();}base.Dispose(disposing);}
}
