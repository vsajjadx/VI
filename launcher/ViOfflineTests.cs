using System;
using System.IO;
using System.Linq;
using System.Collections;
using System.Collections.Generic;
using System.Reflection;
using System.Windows.Forms;
using System.Web.Script.Serialization;
internal static class ViOfflineTests {
    static int checks;
    static void Check(bool ok,string name){if(!ok)throw new Exception("FAIL: "+name);checks++;Console.WriteLine("PASS: "+name);}
    static object Invoke(string name,params object[] args){return typeof(ViRuntime).GetMethod(name,BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,args);}
    static IEnumerable<Control> Walk(Control root){yield return root;foreach(Control c in root.Controls)foreach(Control child in Walk(c))yield return child;}
    [STAThread] static void Main(string[] args){
        string root=AppDomain.CurrentDomain.BaseDirectory;
        string fixture=args[0];Directory.CreateDirectory(fixture);string game=Path.Combine(fixture,"game_scarlett_master.exe");File.WriteAllText(game,"synthetic fixture only");
        string cfg=Path.Combine(fixture,"settings.json");Environment.SetEnvironmentVariable("VI_LAUNCHER_CONFIG",cfg);
        var s=new ViSettings{GamePath=game,CacheDirectory=Path.Combine(fixture,"cache"),Profile="series-x",Resolution="4k",BoosterEnabled=false};
        File.WriteAllText(cfg,new JavaScriptSerializer().Serialize(s));
        ViRuntime.NormalizeProfile(s);Check(s.Profile=="series-x"&&s.Resolution=="4k","Series X with 4K retained");
        var cli=((IEnumerable<string>)Invoke("PlayArgs",s)).ToArray();int at=Array.IndexOf(cli,"--console");Check(at>=0&&cli[at+1]=="series-x","Series X argument reaches engine");
        Check(ViRuntime.EffectiveCache(s).EndsWith("-series-x"),"Series X separate cache");
        s.Profile="series-s";ViRuntime.NormalizeProfile(s);Check(s.Resolution=="s-1440","Series S rejects 4K");cli=((IEnumerable<string>)Invoke("PlayArgs",s)).ToArray();at=Array.IndexOf(cli,"--console");Check(at>=0&&cli[at+1]=="series-s","Series S argument preserved");
        Check(!ViRuntime.EffectiveCache(s).EndsWith("-series-x"),"Series S original cache retained");
        Check(ViRuntime.CanStartCold(s),"New empty cache permits offline first start");Directory.CreateDirectory(s.CacheDirectory);File.WriteAllText(Path.Combine(s.CacheDirectory,"old-format.bin"),"fixture");Check(!ViRuntime.CanStartCold(s),"Incompatible nonempty cache rejected");File.Delete(Path.Combine(s.CacheDirectory,"old-format.bin"));
        Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
        using(var form=(Form)Activator.CreateInstance(typeof(VisionLauncher),BindingFlags.Instance|BindingFlags.NonPublic,null,new object[]{false},null)){
            var labels=Walk(form).Select(x=>x.Text??"").ToArray();Check(!labels.Any(x=>x.IndexOf("Ghosting",StringComparison.OrdinalIgnoreCase)>=0),"Ghosting absent from UI");Check(!labels.Any(x=>x.IndexOf("Runtime dependencies",StringComparison.OrdinalIgnoreCase)>=0),"Runtime dependencies absent from UI");
            var profile=(ComboBox)typeof(VisionLauncher).GetField("profile",BindingFlags.Instance|BindingFlags.NonPublic).GetValue(form);
            Check(profile.Items.Cast<object>().Any(x=>x.ToString().Contains("Series X"))&&profile.Items.Cast<object>().Any(x=>x.ToString().Contains("Series S")),"Both profiles visible");
            profile.SelectedIndex=1;var res=(ComboBox)typeof(VisionLauncher).GetField("resolution",BindingFlags.Instance|BindingFlags.NonPublic).GetValue(form);Check(res.Items.Cast<object>().Any(x=>x.ToString().Contains("4K")),"4K visible for Series X");
            profile.SelectedIndex=0;Check(!res.Items.Cast<object>().Any(x=>x.ToString().Contains("4K")),"4K absent for Series S");
        }
        Invoke("CheckEngine");Check(true,"Engine hash matches manifest");
        Action<string> report=line=>Console.WriteLine(line);Invoke("RepairDependencies",report);Check(true,"Complete offline restore from package");
        string core=Path.Combine(root,"VI-Runtime","VI-Core","dlss","nvngx_dlss.dll");File.Delete(core);Invoke("RepairDependencies",report);Check(File.Exists(core),"Missing installed DLSS restored automatically");
        string target=Path.Combine(root,"VI-Runtime","VI-Core","fsr","amd_fidelityfx_loader_dx12.dll");File.WriteAllText(target,"corrupt");Invoke("RepairDependencies",report);Check(new FileInfo(target).Length==39184,"Corrupt FSR loader restored automatically");
        string bundle=Path.Combine(root,"VI-Runtime","VI-Offline","dlss","nvngx_dlss.dll");string hold=bundle+".test-hold";File.Move(bundle,hold);try{bool rejected=false;try{Invoke("RepairDependencies",report);}catch(TargetInvocationException ex){rejected=ex.InnerException is InvalidOperationException&&ex.InnerException.Message.Contains("local dependency");}Check(rejected,"Incomplete offline bundle rejected without import or download");}finally{File.Move(hold,bundle);}
        Invoke("RepairDependencies",report);Check(true,"Complete bundle revalidated");Console.WriteLine("TOTAL PASS: "+checks);
    }
}