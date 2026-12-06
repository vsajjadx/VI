using System;using System.IO;using System.Linq;using System.Collections.Generic;using System.Windows.Forms;
internal static class ViSingleStartTests{
 static int n;
 static void Check(bool ok,string s){if(!ok)throw new Exception("FAIL "+s);Console.WriteLine("PASS "+s);n++;}
 [STAThread] static void Main(string[] a){
  var gate=new ViPreparationGate();
  gate.Observe("VI_PRESTART_RESULT total=95275 ready=95275 existing_failures=0 unexpected_failures=0 pending=0");
  gate.Observe("VI_PRESTART_CACHE loaded=91939 compiled=3336 written=3252 pending=0 write_failed=0 no_blob=0");
  Check(!gate.Prepared(),"no release marker means no UI handoff");
  gate.Observe("VI_PRESTART_RELEASE");
  Check(gate.Prepared()&&!gate.Accepted(0),"same-process preparation accepted without worker exit");
  gate.Observe("VI_PRESTART_RESULT total=95275 ready=95274 existing_failures=0 unexpected_failures=1 pending=0");
  Check(!gate.Prepared(),"failed pipeline blocks game");
  gate.Observe("VI_PRESTART_RESULT total=95275 ready=95275 existing_failures=0 unexpected_failures=0 pending=0");
  gate.Observe("VI_PRESTART_CACHE loaded=91939 compiled=3336 written=3252 pending=1 write_failed=0 no_blob=0");
  Check(!gate.Prepared(),"pending cache write blocks game");
  string file=Path.Combine(a[0],"test-"+Guid.NewGuid().ToString("N")+".ack");
  ViLaunchHandoff.PublishAcknowledgement(file);
  Check(File.ReadAllText(file)=="VI_UI_HIDDEN_V1","exact complete local acknowledgement");
  bool refused=false;try{ViLaunchHandoff.PublishAcknowledgement(file);}catch(IOException){refused=true;}
  Check(refused,"existing acknowledgement never overwritten");
  File.Delete(file);
  var v=new[]{
    new ViAutoCache.Volume{Root="G",DiskNumber=4,Rank=3,Free=100,Speed=9999},
    new ViAutoCache.Volume{Root="C",DiskNumber=3,Rank=3,Free=100,Speed=2000},
    new ViAutoCache.Volume{Root="H",DiskNumber=5,Rank=3,Free=20,Speed=3000},
    new ViAutoCache.Volume{Root="E",DiskNumber=1,Rank=2,Free=100,Speed=600},
    new ViAutoCache.Volume{Root="D",DiskNumber=0,Rank=0,Free=100,Speed=1000}};
  Check(ViAutoCache.Best(v,4,50).Root=="C","same physical game disk and insufficient space excluded");
  Check(ViAutoCache.Best(v,4,10).Root=="H","fastest measured eligible NVMe selected");
  Check(ViAutoCache.Best(v.Where(x=>x.Root=="G"||x.Root=="D"),4,50)==null,"no eligible SSD gives explicit fallback");
  Check(ViAutoCache.Rank(11,4)==2&&ViAutoCache.Rank(17,0)==3&&ViAutoCache.Rank(11,3)==0,"SSD/NVMe classification");
  using(var owner=new Form{TopMost=true})using(var progress=new Form{TopMost=true}){
   owner.Show();progress.Show(owner);Application.DoEvents();ViLaunchHandoff.Dismiss(owner,progress,true);
   Check(!owner.Visible&&!progress.Visible,"both real windows hidden before acknowledgement");
  }
  Console.WriteLine("TOTAL PASS "+n);
 }
}