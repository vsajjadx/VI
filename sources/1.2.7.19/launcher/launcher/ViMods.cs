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
        "Immersion","Friendzone","VItals benchmark","ViceUnleashed",
        "Real Vehicles Pack","Vice Living","Coil FSD","Fight Club VI","LPDFR","Speedometer km/h",
        "GTA6 Director","VI Emotes","Mission Replay","Leonida Collectibles","Rent Mod","Local Radio"
    };
    internal static readonly string[] ModDefaults={
        "create+up","create+triangle","options+square","create+circle","create+down",
        "create+cross","options+up","create+l3","create+r3","options+l3","options+right","options+left",
        "create+left","create+right","options+down","create+square","options+circle","options+cross",
        "options+triangle","options+l1","options+r1","options+r3","options+create","r1+dpad-down"
    };
    internal static readonly string[] ModBindings=("off create+up create+down create+left create+right create+triangle create+square create+circle create+cross create+l3 create+r3 options+up options+down options+left options+right options+circle options+square options+cross options+triangle options+l1 options+r1 options+l3 options+r3 options+create r1+dpad-down").Split(' ');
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
        for(int i=1;i<=24;i++){
            if(i==4 || !File.Exists(Pending(i)))continue;
            string value=File.ReadAllText(LocalPath(Pending(i))).Trim();
            if(value=="0" || value=="1")s.Mods[ModCode(i)]=value=="1";
        }
    }
    private static void CompleteModChanges(ViSettings s){
        if(s.Mods==null)return;
        for(int i=1;i<=24;i++)if(File.Exists(Pending(i)))File.Delete(LocalPath(Pending(i)));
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
        for(int i=1;i<=24;i++)add(ModPad(s,i),ModNames[i-1]);
        if(ModOn(s,13) && Enumerable.Range(1,24).Any(i=>i!=4 && i!=13 && ModOn(s,i)))
            throw new InvalidOperationException("Real Vehicles uses OpenSix. Switch off the other mods except VI Trainer.");
        if(ModOn(s,17) && Enumerable.Range(1,24).Any(i=>i!=4 && i!=17 && ModOn(s,i)))
            throw new InvalidOperationException("LPDFR uses its own ViceHook session. Switch off the other mods except VI Trainer.");
        foreach(var pair in new[]{new[]{3,10},new[]{3,11},new[]{3,12},new[]{6,12},new[]{10,11},new[]{10,21},new[]{12,19},new[]{17,20}}){
            if(ModOn(s,pair[0]) && ModOn(s,pair[1]))
                throw new InvalidOperationException(ModNames[pair[0]-1]+" conflicts with "+ModNames[pair[1]-1]+". Enable only one for this session.");
        }
    }
    private static string ConfigureMods(ViSettings s,ProcessStartInfo start,string original,Action<string> progress,bool stage=true){
        ValidateMods(s);
        var env=start.EnvironmentVariables;
        var ids=Enumerable.Range(1,24).ToArray();
        // Only next-launch switches should consume input when their mod is inactive.
        var switches=new[]{1,5,8,9,13,14,16,18,23,24};
        env["VI_MOD_CHORDS"]=String.Join(",",ids.Select(i=>ModOn(s,i)||switches.Contains(i)?ModPad(s,i):"off"));
        env["VI_MOD_ACTIVE"]=String.Concat(ids.Select(i=>ModOn(s,i)?"1":"0"));
        env["VI_TRAINER_CHORD"]=ModPad(s,4);
        var wanted=ids.Where(i=>i!=4 && ModOn(s,i)).Select(ModCode).ToList();
        if(wanted.Count==0)return original;
        if(progress!=null)progress("Preparing selected single-player mods...");
        bool vehicles=wanted.Contains("13");
        bool police=wanted.Contains("17");
        if(!vehicles && !police)wanted.Add("core");
        if(ModOn(s,19))env["VI_F2_FG"]="0";
        string library=LocalPath(Path.Combine(ModHome,"library"));
        string catalog=LocalPath(Path.Combine(ModHome,"catalog.txt"));
        if(!File.Exists(catalog)||!String.Equals(Hash(catalog),"8BCA3A7ECB02B4333CD66F8C0BBDEA21534510D4C328080334D59F5E0CBDB4E8",StringComparison.OrdinalIgnoreCase))
            throw new IOException("This VI Mods library is missing or outdated.");
        // Precompile and play must use the same application path for the driver cache.
        string run=LocalPath(Path.Combine(ModHome,vehicles?"vehicles":police?"police":"play"));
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
                if(vehicles!=(key=="13") || police!=(key=="17"))continue;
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
                string from=LocalPath(Path.Combine(library,item.Value));
                bool exists=File.Exists(path);
                if(exists && String.Equals(Hash(path),all[item.Key],StringComparison.OrdinalIgnoreCase))continue;
                if(!String.Equals(Hash(from),all[item.Key],StringComparison.OrdinalIgnoreCase))throw new IOException("Mod file verification failed: "+item.Key);
                if(exists){
                    string copy=LocalPath(Path.Combine(ModHome,"backups",Guid.NewGuid().ToString("N"),item.Key));
                    Directory.CreateDirectory(Path.GetDirectoryName(copy));
                    File.Move(path,copy);
                }
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.Copy(from,path,true);
            }
            if(wanted.Contains("17")){
                string config=LocalPath(Path.Combine(run,"mods","lpdfr","lpdfr.ini"));
                if(!File.Exists(config))File.WriteAllText(config,"player_count=0\r\ndiscord_presence=0\r\ncheck_updates=0\r\n");
            }
            if(wanted.Contains("24"))Directory.CreateDirectory(LocalPath(Path.Combine(run,"plugins","stations")));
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
        for(int i=1;i<=24;i++){
            string k=ViRuntime.ModCode(i);
            modChecks[k].Checked=ViRuntime.ModOn(settings,i);
            SelectValue(modChords[k],ViRuntime.ModPad(settings,i));
        }
    }
    private void BuildModsPage(ViSettings settings){
        string[] actions={"Next launch","FPS panel","Driving menu","Trainer menu","Next launch","Hold to rewind","Inventory","Next launch","Next launch","Co-op menu","Benchmark menu","Vehicle menu",
            "Next launch","Next launch","FSD panel","Next launch","Police menu","Next launch",
            "Director editor","Hold for wheel","Mission list","Collectibles","Next launch","Next launch"};
        string[] notes={"Skips the intro and camera flight.","Adaptive draw distance and detail.","Uses F11. Conflicts with Friendzone, VItals and ViceUnleashed.","Same switch as VI Trainer. F3 opens the trainer.","Real names, signs and textures. Adds loading time.","Hold the shortcut. Uses the ViceUnleashed downshift key.","Equipment, inventory and outfits.","Automatic HUD follows the radar.","Fair Cops, Motel Sleep, World Seating, Partner Hurry and Snappy Menus.","Local co-op needs a second controller. F11 conflicts with Driving Overhaul and VItals.","F11 opens the benchmark. Conflicts with Driving Overhaul and Friendzone.","Manual shifting and rally. Conflicts with Driving Overhaul and Tenet.",
            "OpenSix session. Only VI Trainer can be combined with this pack.","Use the in-game phone for homes and businesses.","Home opens FSD settings. Numpad 1 starts driving with a waypoint.","Visit the club markers at night.","M opens the police menu. Only VI Trainer can be combined with LPDFR.","Speed and speed limit in km/h near the radar.",
            "F2 opens the editor instead of changing frame generation. Disable VI Trainer for F3 playback.","Hold B for the wheel. Release to play. Animation only.","F5 opens mission replay. Avoid Friendzone.","End opens lists and map markers.","Use the Properties phone app.","Add local files in subfolders using Radio folder."};
        var outer=PageList(modsPage);
        var body=Section("Single-player mods");
        body.Controls.Add(Caption("Save or Play applies changes on the next launch. Create = Xbox View. Configure F1 under Controls > Shortcuts."),0,1);
        var first=Grid(3);
        var second=Grid(3);
        foreach(var grid in new[]{first,second}){
        foreach(float w in new[]{38f,28f,34f})grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,w));
        grid.Controls.Add(Caption("Enabled"),0,0);
        grid.Controls.Add(Caption("Shortcut action"),1,0);
        grid.Controls.Add(Caption("Controller shortcut"),2,0);
        }
        for(int i=1;i<=24;i++){
            string k=ViRuntime.ModCode(i);
            var grid=i<=12?first:second;
            int line=(i-1)%12+1;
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
            grid.Controls.Add(enabled,0,line);grid.Controls.Add(label,1,line);grid.Controls.Add(chord,2,line);
        }
        body.Controls.Add(first,0,2);
        body.Controls.Add(second,0,3);
        second.Visible=false;
        var row=ButtonRow();
        AddAction(row,"01 - 12",()=>{second.Visible=false;first.Visible=true;});
        AddAction(row,"13 - 24",()=>{first.Visible=false;second.Visible=true;});
        AddAction(row,"Radio folder",()=>{
            var dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","VI-Mods","play","plugins","stations");
            Directory.CreateDirectory(dir);
            Process.Start(new ProcessStartInfo(dir){UseShellExecute=true});
        });
        AddAction(row,"All off",()=>{foreach(var box in modChecks.Values)box.Checked=false;});
        AddAction(row,"Reset shortcuts",()=>{for(int i=1;i<=24;i++)SelectValue(modChords[ViRuntime.ModCode(i)],ViRuntime.ModDefaults[i-1]);});
        body.Controls.Add(row,0,4);
        body.Controls.Add(Caption("Next launch shortcuts toggle that mod for the next run. Menu shortcuts require the mod to be enabled."),0,5);
        outer.Controls.Add(body,0,0);
        modChecks["04"].CheckedChanged+=(o,e)=>trainerEnabled.Checked=modChecks["04"].Checked;
        trainerEnabled.CheckedChanged+=(o,e)=>modChecks["04"].Checked=trainerEnabled.Checked;
        LoadMods(settings);
    }
}
