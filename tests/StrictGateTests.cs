using System;
internal static class StrictGateTests{
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static ViPreparationGate G(string result,string disk,bool release=true,bool done=true){var g=new ViPreparationGate();if(result!=null)g.Observe(result);if(disk!=null)g.Observe(disk);if(release)g.Observe("VI_PRESTART_RELEASE");if(done)g.Observe("VI_PRESTART_ONLY_DONE");return g;}
 static void Main(){
 ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
 string ok="VI_PRESTART_RESULT total=83757 ready=83757 existing_failures=0 unexpected_failures=0 pending=0";
 string disk="VI_PRESTART_CACHE loaded=80000 compiled=3757 written=3757 pending=0 write_failed=0 no_blob=0";
 Check(G(ok,disk).Prepared(),"complete PSO and disk receipts");
 Check(G(ok,disk).Accepted(0),"successful preparation-only exit");
 Check(!G(ok,disk).Accepted(1),"failed process");
 Check(!G(ok,disk,false).Prepared(),"missing release");
 Check(!G(ok,disk,true,false).Accepted(0),"missing completion");
 Check(!G(null,disk).Prepared(),"missing PSO receipt");
 Check(!G(ok,null).Prepared(),"missing disk receipt");
 Check(!G(ok.Replace("ready=83757","ready=83756"),disk).Prepared(),"99.99 percent is not 100 percent");
 Check(!G(ok.Replace("existing_failures=0","existing_failures=1"),disk).Prepared(),"known failure");
 Check(!G(ok.Replace("unexpected_failures=0","unexpected_failures=1"),disk).Prepared(),"unexpected failure");
 Check(!G(ok.Replace("pending=0","pending=1"),disk).Prepared(),"pending compile");
 Check(!G(ok,disk.Replace("pending=0","pending=1")).Prepared(),"pending write");
 Check(!G(ok,disk.Replace("write_failed=0","write_failed=1")).Prepared(),"failed write");
 Check(!G(ok,disk.Replace("no_blob=0","no_blob=1")).Prepared(),"missing blob");
 Check(!G(ok.Replace("total=83757","total=0").Replace("ready=83757","ready=0"),disk).Prepared(),"empty queue not success");
 Console.WriteLine("TOTAL PASS "+n);
 }}
