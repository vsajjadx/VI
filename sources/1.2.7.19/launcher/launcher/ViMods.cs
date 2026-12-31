using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

internal static partial class ViRuntime {
    internal static readonly string[] ModNames={
        "Faster Startup","DynamicFPS-VI","Driving Overhaul","VI Trainer 4.3.2",
        "Real Florida Overhaul Lite","Tenet VI","DeepPockets","Better Vitals",
        "Immersion","Friendzone","VItals benchmark","ViceUnleashed"
    };
    internal static readonly string[] ModDefaults={
        "create+up","create+triangle","options+square","create+circle","create+down",
        "create+cross","options+up","create+l3","create+r3","options+l3","options+right","options+left"
    };
    internal static readonly string[] ModBindings=("off create+up create+down create+left create+right create+triangle create+square create+circle create+cross create+l3 create+r3 options+up options+down options+left options+right options+circle options+square options+cross options+triangle options+l1 options+r1 options+l3 options+r3").Split(' ');
    internal static string ModCode(int id){return id.ToString("00",System.Globalization.CultureInfo.InvariantCulture);}
    internal static string ModPad(ViSettings s,int id){
        string v;
        return s.ModChords!=null && s.ModChords.TryGetValue(ModCode(id),out v) && ModBindings.Contains(v) ? v : ModDefaults[id-1];
    }
    internal static bool ModOn(ViSettings s,int id){
        bool enabled;
        if(id==4)return s.MenyooEnabled;
        return s.Mods!=null && s.Mods.TryGetValue(ModCode(id),out enabled) && enabled;
    }
    private static readonly string ModHome=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","VI-Mods");
    private static string Pending(int i){return Path.Combine(ModHome,"pending",ModCode(i)+".txt");}
    private static void ReadModChanges(ViSettings s){
        if(s.Mods==null)s.Mods=new Dictionary<string,bool>();
        for(int i=1;i<=12;i++){
            if(i==4 || !File.Exists(Pending(i)))continue;
            string value=File.ReadAllText(LocalPath(Pending(i))).Trim();
            if(value=="0" || value=="1")s.Mods[ModCode(i)]=value=="1";
        }
    }
    private static void CompleteModChanges(ViSettings s){
        if(s.Mods==null)return;
        for(int i=1;i<=12;i++)if(File.Exists(Pending(i)))File.Delete(LocalPath(Pending(i)));
    }
    internal static void ValidateMods(ViSettings s){
        var bindings=new Dictionary<string,string>();
        Action<string,string> add=(chord,name)=>{
            if(String.IsNullOrEmpty(chord)||chord=="off"||chord=="default")return;
            string other;
            if(bindings.TryGetValue(chord,out other))throw new InvalidOperationException(chord+" is assigned to "+other+" and "+name+". Choose another shortcut.");
            bindings.Add(chord,name);
        };
        var profile=EngineSettingsFor(s,"vi");
        foreach(var item in new[]{"menu","fps","fg","first_person"}){
            string value;
            if(profile.TryGetValue("vi_"+item+"_pad_chord",out value))add(value,item.Replace('_',' '));
        }
        for(int i=1;i<=12;i++)add(ModPad(s,i),ModNames[i-1]);
        foreach(var pair in new[]{new[]{3,10},new[]{3,11},new[]{3,12},new[]{6,12},new[]{10,11}}){
            if(ModOn(s,pair[0]) && ModOn(s,pair[1]))
                throw new InvalidOperationException(ModNames[pair[0]-1]+" conflicts with "+ModNames[pair[1]-1]+". Enable only one for this session.");
        }
    }
    private static string ConfigureMods(ViSettings s,ProcessStartInfo start,string original,Action<string> progress,bool stage=true){
        ValidateMods(s);
        var env=start.EnvironmentVariables;
        var ids=Enumerable.Range(1,12).ToArray();
        env["VI_MOD_CHORDS"]=String.Join(",",ids.Select(i=>ModPad(s,i)));
        env["VI_MOD_ACTIVE"]=String.Concat(ids.Select(i=>ModOn(s,i)?"1":"0"));
        env["VI_TRAINER_CHORD"]=ModPad(s,4);
        var wanted=ids.Where(i=>i!=4 && ModOn(s,i)).Select(ModCode).ToList();
        if(wanted.Count==0)return original;
        if(progress!=null)progress("Preparing selected single-player mods...");
        wanted.Add("core");
        string library=LocalPath(Path.Combine(ModHome,"library"));
        string catalog=LocalPath(Path.Combine(ModHome,"catalog.txt"));
        if(!File.Exists(catalog)||!String.Equals(Hash(catalog),"93BBEB5817E1590602862A15CD78CB313FD4B04BD2B3F26E120DD9E80A9DF698",StringComparison.OrdinalIgnoreCase))
            throw new IOException("This VI Mods library is missing or outdated.");
        // Precompile and play must use the same application path for the driver cache.
        string run=LocalPath(Path.Combine(ModHome,"play"));
        Directory.CreateDirectory(run);
        string exe=Path.Combine(run,Path.GetFileName(original));
        if(!stage){
            if(Hash(exe)!=Hash(original))throw new IOException("VI renderer changed after preparation.");
            env["VI_MOD_SESSION"]=String.Join(",",wanted);
            return exe;
        }
        using(var guard=new FileStream(Path.Combine(ModHome,"staging.lock"),FileMode.OpenOrCreate,FileAccess.Write,FileShare.None)){
            if(Process.GetProcessesByName(Path.GetFileNameWithoutExtension(original)).Length>0)
                throw new IOException("Close VI before changing the mod selection.");
            var all=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            var chosen=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            foreach(string line in File.ReadLines(catalog)){
                string entry=line.Substring(65);
                int sep=entry.IndexOf('/');
                string key=entry.Substring(0,sep);
                string relative=entry.Substring(sep+1);
                all[relative]=line.Substring(0,64);
                if(wanted.Contains(key))chosen.Add(relative,entry);
            }
            foreach(string key in wanted)if(!chosen.Values.Any(v=>v.StartsWith(key+"/",StringComparison.Ordinal)))throw new IOException("Missing mod "+key);
            foreach(var item in all){
                string path=Path.Combine(run,item.Key);
                if(!chosen.ContainsKey(item.Key) && File.Exists(path)){
                    path=LocalPath(path);
                    if(!String.Equals(Hash(path),item.Value,StringComparison.OrdinalIgnoreCase)){
                        string copy=LocalPath(Path.Combine(ModHome,"backups",Guid.NewGuid().ToString("N"),item.Key));
                        Directory.CreateDirectory(Path.GetDirectoryName(copy));
                        File.Move(path,copy);
                    }else File.Delete(path);
                }
            }
            foreach(var item in chosen){
                string path=LocalPath(Path.Combine(run,item.Key));
                if(File.Exists(path) && String.Equals(Hash(path),all[item.Key],StringComparison.OrdinalIgnoreCase))continue;
                string from=LocalPath(Path.Combine(library,item.Value));
                if(!String.Equals(Hash(from),all[item.Key],StringComparison.OrdinalIgnoreCase))throw new IOException("Mod file verification failed: "+item.Key);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.Copy(from,path,true);
            }
            string source=Path.GetDirectoryName(original);
            foreach(string from in Directory.EnumerateFiles(source,"*",SearchOption.AllDirectories)){
                string rel=from.Substring(source.Length+1);
                string output=LocalPath(Path.Combine(run,rel));
                if(File.Exists(output)&&Hash(output)==Hash(from))continue;
                Directory.CreateDirectory(Path.GetDirectoryName(output));
                File.Copy(from,output,true);
            }
            if(Hash(exe)!=Hash(original))throw new IOException("VI renderer verification failed.");
        }
        env["VI_MOD_SESSION"]=String.Join(",",wanted);
        return exe;
    }
}

internal sealed partial class ViLauncher {
    private readonly Button modsTab=MenuTab("Mods");
    private readonly Panel modsPage=SettingsPage();
    private readonly Dictionary<string,CheckBox> modChecks=new Dictionary<string,CheckBox>();
    private readonly Dictionary<string,ComboBox> modChords=new Dictionary<string,ComboBox>();
    private static string PadTitle(string s){
        return String.Join(" + ",s.Split('+').Select(x=>Char.ToUpperInvariant(x[0])+x.Substring(1)));
    }
    private void LoadMods(ViSettings settings){
        for(int i=1;i<=12;i++){
            string k=ViRuntime.ModCode(i);
            modChecks[k].Checked=ViRuntime.ModOn(settings,i);
            SelectValue(modChords[k],ViRuntime.ModPad(settings,i));
        }
    }
    private void BuildModsPage(ViSettings settings){
        string[] actions={"Next launch","FPS panel","Driving menu","Trainer menu","Next launch","Hold to rewind","Inventory","Next launch","Next launch","Co-op menu","Benchmark menu","Vehicle menu"};
        string[] notes={"Skips the intro and camera flight.","Adaptive draw distance and detail.","Uses F11. Conflicts with Friendzone, VItals and ViceUnleashed.","Same switch as VI Trainer. F3 opens the trainer.","Real names, signs and textures. Adds loading time.","Hold the shortcut. Uses the ViceUnleashed downshift key.","Equipment, inventory and outfits.","Automatic HUD follows the radar.","Fair Cops, Motel Sleep, World Seating, Partner Hurry and Snappy Menus.","Local co-op needs a second controller. F11 conflicts with Driving Overhaul and VItals.","F11 opens the benchmark. Conflicts with Driving Overhaul and Friendzone.","Manual shifting and rally. Conflicts with Driving Overhaul and Tenet."};
        var outer=PageList(modsPage);
        var body=Section("Single-player mods");
        body.Controls.Add(Caption("Save or Play applies changes on the next launch. Create = Xbox View. Configure F1 under Controls > Shortcuts."),0,1);
        var grid=Grid(3);
        foreach(float w in new[]{38f,28f,34f})grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,w));
        grid.Controls.Add(Caption("Enabled"),0,0);
        grid.Controls.Add(Caption("Shortcut action"),1,0);
        grid.Controls.Add(Caption("Controller shortcut"),2,0);
        for(int i=1;i<=12;i++){
            string k=ViRuntime.ModCode(i);
            var enabled=Toggle(k+"   "+ViRuntime.ModNames[i-1]);
            enabled.Name="Mod"+k;
            string title=enabled.Text;
            enabled.Appearance=Appearance.Button;
            enabled.AutoSize=false;
            enabled.Height=26;
            enabled.Anchor=AnchorStyles.Left|AnchorStyles.Right;
            enabled.Margin=new Padding(0,1,8,1);
            enabled.TextAlign=ContentAlignment.MiddleLeft;
            enabled.FlatAppearance.BorderSize=0;
            Action refresh=()=>{
                enabled.Text=(enabled.Checked?" ON    ":" OFF  ")+title;
                enabled.BackColor=enabled.Checked?Accent:Field;
                enabled.FlatAppearance.CheckedBackColor=Accent;
                enabled.ForeColor=enabled.Checked?AccentInk:Foreground;
            };
            enabled.CheckedChanged+=(o,e)=>refresh();
            refresh();
            var chord=Choice(ViRuntime.ModBindings.Select(x=>new Option(PadTitle(x),x)).ToArray());
            chord.Name="Pad"+k;
            chord.AccessibleName=ViRuntime.ModNames[i-1]+" shortcut";
            chord.Margin=new Padding(0,1,4,1);
            modChecks.Add(k,enabled);modChords.Add(k,chord);
            var label=Caption(actions[i-1]);
            help.SetToolTip(enabled,notes[i-1]);help.SetToolTip(label,notes[i-1]);
            grid.Controls.Add(enabled,0,i);grid.Controls.Add(label,1,i);grid.Controls.Add(chord,2,i);
        }
        body.Controls.Add(grid,0,2);
        var row=ButtonRow();
        AddAction(row,"All off",()=>{foreach(var box in modChecks.Values)box.Checked=false;});
        AddAction(row,"Reset shortcuts",()=>{for(int i=1;i<=12;i++)SelectValue(modChords[ViRuntime.ModCode(i)],ViRuntime.ModDefaults[i-1]);});
        body.Controls.Add(row,0,3);
        body.Controls.Add(Caption("Next launch shortcuts toggle that mod for the next run. Menu shortcuts require the mod to be enabled."),0,4);
        outer.Controls.Add(body,0,0);
        modChecks["04"].CheckedChanged+=(o,e)=>trainerEnabled.Checked=modChecks["04"].Checked;
        trainerEnabled.CheckedChanged+=(o,e)=>modChecks["04"].Checked=trainerEnabled.Checked;
        LoadMods(settings);
    }
}
