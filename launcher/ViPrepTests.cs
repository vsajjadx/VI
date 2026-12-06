using System;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Windows.Forms;
internal static class ViPrepTests {
 static int count;
 static void Check(bool ok,string name){if(!ok)throw new Exception("FAIL "+name);count++;Console.WriteLine("PASS "+name);}
 static ViPreparationGate Gate(string result,string disk,bool release=true,bool done=true){
  var g=new ViPreparationGate();if(result!=null)g.Observe(result);if(disk!=null)g.Observe(disk);
  if(release)g.Observe("VI_PRESTART_RELEASE");if(done)g.Observe("VI_PRESTART_ONLY_DONE");return g;
 }
 [STAThread] static void Main(string[] args){
  string ok="VI_PRESTART_RESULT total=91705 ready=91705 existing_failures=0 unexpected_failures=0 pending=0";
  string disk="VI_PRESTART_CACHE loaded=91702 compiled=3 written=3 pending=0 write_failed=0 no_blob=0";
  Check(Gate(ok,disk).Accepted(0),"all PSOs ready and saved");
  Check(!Gate(ok,disk).Accepted(1),"failed process cannot start title");
  Check(!Gate(ok,disk,false).Accepted(0),"missing release marker");
  Check(!Gate(ok,disk,true,false).Accepted(0),"missing completion marker");
  Check(!Gate(null,disk).Accepted(0),"missing PSO receipt");
  Check(!Gate(ok,null).Accepted(0),"missing disk receipt");
  Check(!Gate(ok.Replace("ready=91705","ready=91702").Replace("existing_failures=0","existing_failures=3"),disk).Accepted(0),"known failures not hidden");
  Check(!Gate(ok.Replace("unexpected_failures=0","unexpected_failures=1"),disk).Accepted(0),"unexpected failure");
  Check(!Gate(ok.Replace("pending=0","pending=3"),disk).Accepted(0),"compile queue not empty");
  Check(!Gate(ok,disk.Replace("pending=0","pending=1")).Accepted(0),"disk queue not empty");
  Check(!Gate(ok,disk.Replace("write_failed=0","write_failed=1")).Accepted(0),"disk write failure");
  Check(!Gate(ok,disk.Replace("no_blob=0","no_blob=1")).Accepted(0),"missing persisted blob");
  Check(!Gate(ok.Replace("total=91705","total=0").Replace("ready=91705","ready=0"),disk).Accepted(0),"empty recipe set rejected");
  Check(ViRuntime.EffectiveAdvanced(new ViSettings())["LARP_PRELOAD_THREADS"]=="max","maximum workers by default");
  Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
  using(var view=new ViCompileView{Size=new Size(620,430)}){
   view.Reset("Verifying dependencies.");
   view.Observe("VI_STARTUP_PROGRESS 55000 of 60621 pipelines; loaded=100 compiled=54800 cached=100 absent=54800 damaged=0");
   Check(view.Discovery&&view.Total==60621&&view.Done==55000&&view.Loaded==100&&view.Compiled==54800,"cold startup counts and discovery label");
   view.Observe("VI_STARTUP_PROGRESS 55000 of 83487 pipelines; loaded=100 compiled=54800 cached=100 absent=54800 damaged=0");
   Check(view.Total==83487&&view.Done==55000,"growing discovery queue not clamped");
   view.Observe("VI_PRESTART_BEGIN recipes=83487 variants=8218 unique=91705");
   Check(!view.Discovery&&view.Total==91705,"recorded total includes actual variants");
   view.Observe("80000 of 91705 pipelines checked; compiled/loaded 80000; existing failures 0; new failures 0");
   view.Observe(disk);
   Check(view.Loaded==91702&&view.Compiled==3&&view.Written==3,"loaded and new compiles are distinct");
   view.Observe(ok);
   Check(!view.Failed&&view.Done==91705&&view.Total==91705,"complete receipt displayed");
   view.Observe(ok.Replace("ready=91705","ready=91702").Replace("existing_failures=0","existing_failures=3"));
   Check(view.Failed,"failed receipt displayed");
   view.Reset("Local files verified.");
   view.Observe("VI_STARTUP_PROGRESS 67112 of 91705 pipelines; loaded=52018 compiled=15094 cached=0 absent=15094 damaged=0");
   using(var b=new Bitmap(620,430)){view.DrawToBitmap(b,new Rectangle(0,0,620,430));b.Save(args[0]);}
  }
  Console.WriteLine("TOTAL PASS: "+count);
 }
}