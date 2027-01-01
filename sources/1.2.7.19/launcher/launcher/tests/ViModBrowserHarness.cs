using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Windows.Forms;
using System.Text;
using System.Web.Script.Serialization;

internal static class ViModBrowserHarness {
    private static readonly BindingFlags Flags=BindingFlags.Instance|BindingFlags.NonPublic;
    private static void Assert(bool yes,string message){if(!yes)throw new Exception(message);}
    private static T Field<T>(object form,string name){return (T)typeof(ViLauncher).GetField(name,Flags).GetValue(form);}
    private static object Invoke(object form,string method,params object[] args){return typeof(ViLauncher).GetMethod(method,Flags).Invoke(form,args);}
    private static string Hash(byte[] b){using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(b)).Replace("-","").ToLowerInvariant();}
    private static void FixtureFile(string root,string path){string p=Path.Combine(root,path.Replace('/',Path.DirectorySeparatorChar));Directory.CreateDirectory(Path.GetDirectoryName(p));File.WriteAllText(p,"fixture");}
    private static void SetupLibrary(string root){
        var names=new[]{"01/plugins/a.asi","02/scripts/a.luau","02/scripts/b.luau","03/plugins/drive.asi",
            "10/plugins/friendzone.asi","13/overlay.dll","49/plugins/eat.asi","57/scripts/ocean.luau","172/native-features/no_compile_bar.json","208/plugins/quicksilver.asi","core/runner.dll","core2/runner.dll"};
        var bytes=Encoding.UTF8.GetBytes(String.Join("\n",names.Select(x=>Hash(Encoding.UTF8.GetBytes("fixture"))+" "+x))+"\n");
        File.WriteAllBytes(Path.Combine(root,"VI-Mods-Catalog.txt"),bytes);
        string home=Path.Combine(root,"bin","VI-Mods");Directory.CreateDirectory(home);
        File.WriteAllBytes(Path.Combine(home,"catalog.txt"),bytes);
        var recipe=new Dictionary<string,object>{
            {"catalog_sha256",Hash(bytes)},
            {"supported",new Dictionary<string,object>{{"01",1},{"02",1},{"03",1},{"10",1},{"49",1},{"172",1},{"208",1}}},
            {"manual",new Dictionary<string,object>{{"13","overlay"},{"57","boundary"}}},{"native",new Dictionary<string,object>{{"172","built-in"}}},
            {"vehicles",new Dictionary<string,object>{{"files",new Dictionary<string,object>{{"overlay.dat","fake"}}}}}
        };
        File.WriteAllText(Path.Combine(root,"VI-Mods-Sources.json"),new JavaScriptSerializer().Serialize(recipe));
        foreach(var route in new[]{"01/plugins/a.asi","02/scripts/a.luau","03/plugins/drive.asi","10/plugins/friendzone.asi","13/overlay.dll","57/scripts/ocean.luau","172/native-features/no_compile_bar.json","208/plugins/quicksilver.asi","core/runner.dll"})
            FixtureFile(home,"library/"+route);
        // Core2 intentionally absent; 49 also missing its own file. 13 overlay missing.
    }
    [STAThread] private static void Main(){
        Application.EnableVisualStyles();
        string root=AppDomain.CurrentDomain.BaseDirectory;
        SetupLibrary(root);
        int count=ViRuntime.ModNames.Length;
        Assert(count>=120,"all historical IDs present");
        Assert(Enumerable.Range(1,count).All(i=>ViModBrowserCatalog.Category(i)!="Other / new"),"every current ID categorized");
        Assert(ViModBrowserCatalog.Category(count+1)=="Other / new"&&ViModBrowserCatalog.Action(count+1)=="Next launch","future IDs stable");
        Assert(ViModBrowserCatalog.Category(38)=="Map & world"&&ViModBrowserCatalog.Category(57)=="Map & world","map routes");
        var status=ViModBrowserCatalog.Inspect(root,root);
        Assert(status.Count==count,"status covers all IDs");
        Assert(status[172].CanEnable&&status[172].Route=="Native feature","native feature ready without VISE");
        Assert(!status[208].CanEnable&&status[208].State=="Unsupported"&&status[208].Route=="Author download only","unsupported official file never selectable");
        Assert(!status[211].CanEnable&&status[211].Route=="Licensed local","paid mod missing until official local import");
        Assert(status[1].CanEnable&&status[1].Route=="Download"&&status[1].State=="Files present","direct route prepared");
        Assert(!status[2].CanEnable&&status[2].State=="Incomplete","partial not enableable");
        Assert(!status[4].CanEnable&&status[4].Route=="Download","trainer separate");
        Assert(!status[13].CanEnable&&status[13].Route=="Offline pack"&&status[13].Detail.Contains("overlay"),"overlay not installed");
        Assert(!status[49].CanEnable&&status[49].State=="Missing","missing direct route");
        Assert(!status[57].CanEnable&&status[57].Detail.Contains("VISE")&&status[57].Route=="Offline pack","modern route missing dependency");
        FixtureFile(root,"mods/overlay.dat");
        FixtureFile(Path.Combine(root,"bin","VI-Mods"),"library/core2/runner.dll");
        FixtureFile(Path.Combine(root,"bin","VI-Mods"),"library/211/plugins/fa_persian.asi");
        string paidHash=Path.Combine(root,"bin","VI-Mods","library","211","fa_persian.sha256");
        File.WriteAllText(paidHash,Hash(Encoding.UTF8.GetBytes("fixture")));
        status=ViModBrowserCatalog.Inspect(root,root);
        Assert(status[211].CanEnable&&status[211].Route=="Licensed local","authorized local file recognized");
        File.WriteAllText(paidHash,new string('0',64));
        Assert(!ViModBrowserCatalog.Inspect(root,root)[211].CanEnable,"modified licensed file cannot be selected");
        File.WriteAllText(paidHash,Hash(Encoding.UTF8.GetBytes("fixture")));
        var bundled=new ViSettings{Mods=new Dictionary<string,bool>()};
        Assert(!ViRuntime.ApplyBundledPersianDefault(root,bundled),"core distribution has no implicit paid selection");
        File.WriteAllText(Path.Combine(root,"VI-PERSIAN-BUNDLE.txt"),"VI-PERSIAN-BUNDLE-1");
        Assert(ViRuntime.ApplyBundledPersianDefault(root,bundled)&&ViRuntime.ModOn(bundled,211),"full package defaults verified Persian ON");
        bundled.Mods["211"]=false;
        Assert(!ViRuntime.ApplyBundledPersianDefault(root,bundled)&&!ViRuntime.ModOn(bundled,211),"explicit OFF preserved across reload");
        bundled.Mods=new Dictionary<string,bool>{{"87",true}};
        Assert(!ViRuntime.ApplyBundledPersianDefault(root,bundled)&&!ViRuntime.ModOn(bundled,211),"conflicting subtitles preserved without forcing Persian");
        bundled.Mods=new Dictionary<string,bool>{{"13",true}};
        Assert(!ViRuntime.ApplyBundledPersianDefault(root,bundled),"isolated game profile preserved");
        bundled.Mods.Clear();
        File.WriteAllText(paidHash,new string('0',64));
        Assert(!ViRuntime.ApplyBundledPersianDefault(root,bundled),"damaged licensed file never auto-enabled");
        File.WriteAllText(paidHash,Hash(Encoding.UTF8.GetBytes("fixture")));
        Assert(status[13].CanEnable&&status[57].CanEnable,"local overlay and core2 preparation recognized");
        string local=Path.Combine(root,"bin","VI-Mods","catalog.txt");
        var previous=File.ReadAllBytes(local);File.WriteAllText(local,"old");
        var stale=ViModBrowserCatalog.Inspect(root,root);
        Assert(!stale[1].CanEnable&&stale[1].State=="Catalog update","stale local library is not selectable");
        File.WriteAllBytes(local,previous);
        Console.WriteLine("PASS category and install-state inspection (missing, partial, offline, overlay, dependency, stale, trainer)");
        using(var form=(Form)Activator.CreateInstance(typeof(ViLauncher),Flags,null,new object[]{false},null)){
            var checks=Field<Dictionary<string,bool>>(form,"modDraftSelections");
            var chords=Field<Dictionary<string,string>>(form,"modDraftChords");
            var search=Field<TextBox>(form,"modsSearch");
            var categories=Field<Dictionary<string,Button>>(form,"modsCategoryTabs");
            var filter=Field<ComboBox>(form,"modsFilter");var results=Field<Panel>(form,"modsResults");
            var next=Field<Button>(form,"modsNext");var page=Field<Label>(form,"modsPageNumber");
            Assert(checks.Count==count&&chords.Count==count,"all draft selections and bindings initialized");
            Assert(results.Controls.OfType<CheckBox>().Count()==0,"no native mod controls constructed on startup");
            Func<int,CheckBox> rowCheck=id=>results.Controls.OfType<CheckBox>().Single(x=>x.Tag is int&&(int)x.Tag==id);
            Func<int,Button> rowChord=id=>results.Controls.OfType<Button>().Single(x=>x.Tag is int&&(int)x.Tag==id);
            Func<int> rowCount=()=>results.Controls.OfType<CheckBox>().Count(x=>x.Tag is int);
            // Retest with a known synthetic local inspection rather than opening a window.
            typeof(ViLauncher).GetField("modInstall",Flags).SetValue(form,status);
            for(int i=1;i<=count;i++)Invoke(form,"UpdateModRow",i);
            Invoke(form,"RenderMods");
            Assert(Field<string>(form,"modsActiveCategory")=="Performance & fixes","default is a real category, not a global list");
            Assert(categories.ContainsKey("all")&&categories.Count==13,"12 nonempty category tabs plus All mods");
            var covered=new HashSet<int>();
            foreach(string group in ViModBrowserCatalog.BrowserCategories){
                var expected=Enumerable.Range(1,count).Where(i=>!ViRuntime.ModRetired(i)&&ViModBrowserCatalog.BrowserCategory(i)==group).ToArray();
                if(expected.Length==0){Assert(!categories.ContainsKey(group),"empty category omitted");continue;}
                Assert(categories.ContainsKey(group),"visible tab "+group);
                Invoke(form,"SelectModCategory",group);
                var actual=Field<int[]>(form,"modsMatches");
                Assert(actual.OrderBy(i=>i).SequenceEqual(expected),group+" category membership");
                Assert(rowCount()==expected.Length,group+" entire category visible in scrolling body");
                foreach(int i in actual)Assert(covered.Add(i),"mod in two tabs: "+i);
            }
            Assert(covered.Count==count-1&&!covered.Contains(210),"all 210 visible mods exactly once, retired slot hidden");
            Assert(results.Controls.OfType<CheckBox>().Count()==42,"reused pool is bounded by largest category, not 211 routes");
            Invoke(form,"SelectModCategory","Language & subtitles");
            Assert(Field<int[]>(form,"modsMatches").OrderBy(i=>i).SequenceEqual(new[]{87,211}),"translation and subtitles in Language tab");
            Invoke(form,"SelectModCategory","Map & world");
            Assert(Field<int[]>(form,"modsMatches").Contains(37)&&Field<int[]>(form,"modsMatches").Contains(54),"GPS and route history mapped");
            // Global search is explicit; ordinary category tabs do not expose unrelated mods.
            Invoke(form,"SelectModCategory","all");
            Assert(Field<int[]>(form,"modsMatches").Length==count-1&&!Field<int[]>(form,"modsMatches").Contains(210),"all active routes searchable; old Persian localization hidden");
            Console.WriteLine("PASS all {0} category tabs, {1} active mods exactly once, correct language and map groups",categories.Count-1,covered.Count);
            Assert(rowCount()==10,"page bounded");
            Assert(next.Enabled&&page.Text.Contains("Page 1 /"),"pagination");
            typeof(ViLauncher).GetField("modsPageIndex",Flags).SetValue(form,1);
            Invoke(form,"RenderMods");
            Assert(page.Text.Contains("Page 2 /"),"next page rendered");
            search.Text="glass car screen";
            Assert(Field<int[]>(form,"modsMatches").SequenceEqual(new[]{113}),"search exact name");
            search.Text="113";
            Assert(Field<int[]>(form,"modsMatches").SequenceEqual(new[]{113}),"search exact id");
            search.Text="route-that-does-not-exist";
            Assert(Field<int[]>(form,"modsMatches").Length==0&&!next.Enabled,"empty query");
            search.Clear();Invoke(form,"SelectModCategory","Map & world");
            Assert(Field<int[]>(form,"modsMatches").All(i=>ViModBrowserCatalog.BrowserCategory(i)=="Map & world"),"map tab");
            search.Text="glass car screen";Assert(Field<int[]>(form,"modsMatches").Length==0,"search stays within active category");
            Invoke(form,"SelectModCategory","Vehicles & travel");Assert(search.Text==""&&filter.SelectedIndex==0&&Field<int[]>(form,"modsMatches").Contains(113),"category switch resets its scoped filters");
            Invoke(form,"SelectModCategory","all");filter.SelectedIndex=5;
            Assert(Field<int[]>(form,"modsMatches").Contains(13)&&Field<int[]>(form,"modsMatches").Contains(57)
                &&!Field<int[]>(form,"modsMatches").Contains(1),"offline route filter");
            filter.SelectedIndex=2;
            Assert(Field<int[]>(form,"modsMatches").Contains(1)&&Field<int[]>(form,"modsMatches").Contains(13)
                &&!Field<int[]>(form,"modsMatches").Contains(2),"installed filter");
            filter.SelectedIndex=0;search.Text="faster startup";
            var box=rowCheck(1);var chord=rowChord(1);
            string savedChord=chords["01"],alternative=savedChord=="off"?ViRuntime.ModBindings[1]:"off";
            box.Checked=true;
            Invoke(form,"SetDraftChord",1,alternative);
            Assert(checks["01"]&&chords["01"]==alternative,"visible row edits draft");
            Invoke(form,"RenderMods");
            Invoke(form,"SelectModCategory","Vehicles & travel");
            Assert(checks["01"]&&chords["01"]==alternative&&!results.Controls.OfType<CheckBox>().Any(x=>x.Tag is int&&(int)x.Tag==1),"hidden category state preserved");
            Invoke(form,"SelectModCategory","Performance & fixes");
            search.Text="faster startup";
            Assert(rowCheck(1).Checked&&rowChord(1).Text==(string)typeof(ViLauncher).GetMethod("PadTitle",BindingFlags.Static|BindingFlags.NonPublic).Invoke(null,new object[]{alternative})&&chords["01"]==alternative,"rebound row preserves draft");
            var draft=(ViSettings)Invoke(form,"ReadSettings");
            Assert(draft.Mods["01"]&&draft.ModChords["01"]==alternative&&draft.Mods.Count==count,"read settings includes all hidden drafts");
            search.Clear();
            Assert(!rowCheck(2).Enabled,"missing checkbox blocked");
            Invoke(form,"SetDraftSelection",2,true);
            Assert(rowCheck(2).Enabled,"saved incomplete route removable");
            Invoke(form,"SetDraftSelection",2,false);
            Assert(!rowCheck(2).Enabled,"disabled incomplete route cannot reenable");
            Invoke(form,"SetDraftSelection",1,false);Invoke(form,"SetDraftChord",1,savedChord);
            Invoke(form,"SetDraftSelection",3,true);Invoke(form,"SetDraftSelection",10,true);
            Invoke(form,"CheckDraftMods","Friendzone",(Action)(()=>Invoke(form,"SetDraftSelection",10,false)));
            Assert(checks["03"]&&!checks["10"]&&Field<Label>(form,"modsWarning").Text.Contains("conflicts"),"cross-category conflict rejected without altering other selected route");
            Invoke(form,"SetDraftSelection",3,false);
            Invoke(form,"SelectModCategory","Tools & frameworks");
            Invoke(form,"SetDraftSelection",4,true);
            Assert(Field<CheckBox>(form,"trainerEnabled").Checked&&rowCheck(4).Checked,"trainer synced from draft");
            Field<CheckBox>(form,"trainerEnabled").Checked=false;
            Assert(!checks["04"],"trainer tab updates shared draft");
            Invoke(form,"RenderMods");
            Assert(!rowCheck(4).Checked,"trainer visible row rebind");
            Console.WriteLine("PASS zero startup mod controls, bounded 42-row pool, preserved 211 route drafts and trainer sync");
            Console.WriteLine("PASS actual ViLauncher form, all {0} switch/chord drafts, search/category/status, bounded pages, hidden drafts, missing gate and compatibility",count);
        }
    }
}