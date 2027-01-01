using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading;
using System.Windows.Forms;

internal static class LauncherStabilityHarness {
    static readonly string Root=AppDomain.CurrentDomain.BaseDirectory;
    static readonly string Config=Path.Combine(Root,"vi-launcher.json");
    static readonly BindingFlags Flags=BindingFlags.Instance|BindingFlags.NonPublic;
    static int failed=0, passed=0;
    static void Assert(bool yes,string message){if(!yes)throw new Exception(message);}
    static void Check(string title,Action a){
        try{a();Console.WriteLine("PASS "+title);passed++;}
        catch(Exception e){failed++;Console.WriteLine("FAIL "+title+": "+e.ToString());}
    }
    static Form Make(){return (Form)Activator.CreateInstance(typeof(ViLauncher),Flags,null,new object[]{false},null);}
    static void SetBusy(Form f,bool busy){typeof(ViLauncher).GetMethod("SetBusy",Flags).Invoke(f,new object[]{busy});}
    static Control Field(Form f,string name){return (Control)typeof(ViLauncher).GetField(name,Flags).GetValue(f);}
    static void Write(string text){File.WriteAllText(Config,text);}
    static string Hash(string file){using(var h=SHA256.Create())using(var f=File.OpenRead(file))return BitConverter.ToString(h.ComputeHash(f));}
    [STAThread] static int Main(){
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Write("{}");
        Check("fresh startup, all nine tabs and valid settings read",()=>{
            using(var f=Make()){
                f.Show();Application.DoEvents();
                foreach(string tab in new[]{"debugTab","graphicsTab","mouseTab","soundTab","gameTab","monitorTab","modsTab","trainerTab","savesTab"}){
                    ((Button)Field(f,tab)).PerformClick();Application.DoEvents();
                }
                var s=(ViSettings)typeof(ViLauncher).GetMethod("ReadSettings",Flags).Invoke(f,null);
                Assert(s!=null,"settings read");f.Close();
            }
        });
        Check("rapid close while background library scans are pending",()=>{
            for(int i=0;i<3;i++){
                using(var f=Make()){
                    f.Show();Application.DoEvents();
                    ((Button)Field(f,"modsTab")).PerformClick();
                    f.Close();
                }
            }
            Application.DoEvents();Thread.Sleep(300);Application.DoEvents();
        });
        Check("all top-level pages inaccessible during worker activity",()=>{
            using(var f=Make()){
                f.Show();Application.DoEvents();SetBusy(f,true);
                foreach(string page in new[]{"graphicsWorkspace","mousePage","soundPage","gameplayPage","monitorPage","modsPage","trainerPage","savesPage","debugPage"})
                    Assert(!Field(f,page).Enabled,page+" is still enabled");
                SetBusy(f,false);
                foreach(string page in new[]{"graphicsWorkspace","mousePage","soundPage","gameplayPage","monitorPage","modsPage","trainerPage","savesPage","debugPage"})
                    Assert(Field(f,page).Enabled,page+" did not re-enable");
                f.Close();
            }
        });
        Check("startup and saving survive malformed JSON preserving original bytes",()=>{
            Write("{\"Fps\":");string old=Hash(Config);
            var s=ViRuntime.Load();
            using(var f=Make()){Assert(f!=null,"form unavailable");}
            ViRuntime.Save(s);
            Assert(ViRuntime.Load()!=null,"saved settings unreadable");
            Assert(Directory.GetFiles(Root,"vi-launcher.json.corrupt-*.bak").Any(p=>Hash(p)==old),"original bytes not retained");
        });
        Check("valid but wrong top-level JSON safely recovers",()=>{
            foreach(string bad in new[]{"null","[]","\"unexpected\"","{\"Fps\":\"bad\"}"}){
                Write(bad);string old=Hash(Config);var s=ViRuntime.Load();Assert(s!=null,"not recovered "+bad);
                ViRuntime.Save(s);Assert(Directory.GetFiles(Root,"vi-launcher.json.corrupt-*.bak").Any(p=>Hash(p)==old),"backup missing for "+bad);
            }
        });
        Write("{}");
        Check("save refused while another launch owns mutex",()=>{
            var s=ViRuntime.Load();s.Fps=30;string before=Hash(Config);
            using(var held=new ManualResetEvent(false))using(var release=new ManualResetEvent(false)){
                var worker=new Thread(()=>{using(var m=new Mutex(false,ViRestart.LaunchMutex)){m.WaitOne();try{held.Set();release.WaitOne();}finally{m.ReleaseMutex();}}});worker.IsBackground=true;worker.Start();
                Assert(held.WaitOne(5000),"mutex not acquired");
                bool blocked=false;
                try{try{ViRuntime.Save(s);}catch(InvalidOperationException){blocked=true;}}
                finally{release.Set();worker.Join();}
                Assert(blocked&&Hash(Config)==before,"save changed settings during launch");
            }
        });
        Write("{}");
        Check("prepare refuses an active installer lock",()=>{
            string guard=Path.Combine(Root,"vi-mod-install.lock");
            Directory.CreateDirectory(guard);
            try{
                bool refused=false;
                try{ViRuntime.Prepare(ViRuntime.Load(),null,false);}
                catch(InvalidOperationException e){refused=e.Message.Contains("installation is in progress");}
                Assert(refused,"active installation was not blocked");
            }finally{Directory.Delete(guard);}
        });
        Check("failed save export has no partial visible ZIP",()=>{
            var saves=Path.Combine(Root,"data","7952987A","saves");Directory.CreateDirectory(saves);
            File.WriteAllText(Path.Combine(saves,"fixture.dat"),"original");
            string folder=ViRuntime.SavesFolder(ViRuntime.Load());Directory.CreateDirectory(folder);
            int count=Directory.GetFiles(folder,"*.zip").Length;bool rejected=false;
            using(var locked=new FileStream(Path.Combine(saves,"fixture.dat"),FileMode.Open,FileAccess.ReadWrite,FileShare.None)){
                try{ViRuntime.ExportSave(ViRuntime.Load(),null);}catch(IOException){rejected=true;}
            }
            Assert(rejected&&Directory.GetFiles(folder,"*.zip").Length==count,"partial archive left behind after failure");
        });
        Check("save export/import preserves prior save and rejects traversal",()=>{
            var s=ViRuntime.Load();var saves=Path.Combine(Root,"data","7952987A","saves");Directory.CreateDirectory(saves);string file=Path.Combine(saves,"fixture.dat");
            File.WriteAllText(file,"original");string zip=null;ViRuntime.ExportSave(s,p=>zip=p);Assert(File.Exists(zip),"export missing");File.WriteAllText(file,"new");
            ViRuntime.ImportSave(s,zip,null);Assert(File.ReadAllText(file)=="original","restore wrong");
            Assert(Directory.GetDirectories(Path.Combine(Root,"data"),"vi-save-backup-*").Any(p=>File.Exists(Path.Combine(p,"saves","fixture.dat"))&&File.ReadAllText(Path.Combine(p,"saves","fixture.dat"))=="new"),"prior save not preserved");
            string bad=Path.Combine(Root,"bad-save.zip");using(var z=ZipFile.Open(bad,ZipArchiveMode.Create)){using(var w=new StreamWriter(z.CreateEntry("saves/../escape.txt").Open()))w.Write("invalid");}
            bool rejected=false;try{ViRuntime.ImportSave(s,bad,null);}catch(IOException){rejected=true;}
            Assert(rejected&&File.ReadAllText(file)=="original","invalid archive altered save");
        });
        Console.WriteLine("STABILITY result passed="+passed+" failed="+failed);
        return failed==0?0:1;
    }
}
