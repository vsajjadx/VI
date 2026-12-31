using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

internal static partial class ViRuntime {
    internal static Process OpenModManager(){
        string root=AppDomain.CurrentDomain.BaseDirectory;
        string script=LocalPath(Path.Combine(root,"VI-Install-Mods.py"));
        if(!File.Exists(script)||!File.Exists(Path.Combine(root,"VI-Mods-Catalog.txt"))||!File.Exists(Path.Combine(root,"VI-Mods-Sources.json")))
            throw new IOException("Install the mod manager files from the current VI release first.");
        string args=Quote(script)+" --gui --target "+Quote(root);
        try { return Process.Start(new ProcessStartInfo("py.exe","-3 "+args){WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true}); }
        catch(System.ComponentModel.Win32Exception){
            try { return Process.Start(new ProcessStartInfo("python.exe",args){WorkingDirectory=root,UseShellExecute=false,CreateNoWindow=true}); }
            catch(System.ComponentModel.Win32Exception){ throw new IOException("Python 3.11 or newer with Tkinter is required to manage optional mod files."); }
        }
    }
    internal static readonly string[] ModNames={
        "Faster Startup","DynamicFPS-VI","Driving Overhaul","VI Trainer 4.3.2",
        "Real Florida Overhaul Lite","Tenet VI","DeepPockets","Better Vitals",
        "Immersion","Friendzone","VItals benchmark","ViceUnleashed",
        "Real Vehicles Pack","Vice Living","Coil FSD","Fight Club VI","LPDFR","Speedometer km/h",
        "GTA6 Director","VI Emotes","Mission Replay","Leonida Collectibles","Rent Mod","Local Radio",
        "Immersive Mod Wheel","VISE Apps Folder","CanvasAPI","ViceCrash","Enhanced Save Manager","gVIro Aim",
        "ViceFixes","Agii Euphoria","Variable Weather","Real Garages VI","TAMED","ExtendedShops",
        "x3GPS","VI Interiors","HelpMe","Vehicle Missions","Immersive Camping","Honest Races",
        "Smart Trunk","Clear Water","Better ATMs","SafeExit","x3Console","ImpulseTriggersVI",
        "Ober Eats","Physique Levels","Show Me The Logos","Better Preview","KeepMyHUD","Retrace",
        "Gallery Exporter","Time Control","No Mans Sea","Native Settings","Fluid Smoke Dynamics","Better Exhaust Flames",
        "Tennis Anyone","Better Shopping","Pool Plus","Street Names","Skip Drive","TrueFastTravel",
        "Immersive Shop Hours","Animal Rescue VI","More Saved Outfits","Immersive Hair Growth","Fish Basket","Serpent",
        "Disc Golf","Surfnida","Living Leonida","Storm Chaser","Flight Controls","Plate Changer",
        "Persistent Cars","CarSleep","Sprint Indoors","Wallpapers Expanded","Maze Speedworks","Meritline",
        "True Hulls","Scooter Fam","Subtitles Plus","Longer Burnout Smoke","Jacket Over Armor","Unrestricted Camera",
        "Tee Time Golf","Yacht Life","Immersive Waiting","Nosee Ink","Running on Fumes","Pop The Trunk",
        "Wait Your Turn","Hitch Your Stash","Merge Da Bags","EatMe","Mobile Mechanic","Better Car Selling",
        "Unlock Doors","Clerk Shop","Rydeme DRIVER","Photo Studio Plus","Hat Mask & Glasses","SKYPORT",
        "Brian's Boatworks","Lively NPCs","Nearby Secrets","Side Mission Markers","Glass Car Screen","DriveView",
        "Persistent Makeup","Wearable Gloves","Mirror Styles","Hair Control","AFK Screen","No Star Glare"
    };
    internal static readonly string[] ModDefaults={
        "create+up","create+triangle","options+square","create+circle","create+down",
        "create+cross","options+up","create+l3","create+r3","options+l3","options+right","options+left",
        "create+left","create+right","options+down","create+square","options+circle","options+cross",
        "options+triangle","options+l1","options+r1","options+r3","options+create","r1+dpad-down",
        "off","off","l1+dpad-right","off","l1+dpad-down","l1+dpad-left","off","r1+dpad-up","off","off","off","r1+dpad-left",
        "l1+dpad-up","off","off","off","off","off","off","r1+dpad-right","off","off","l1+square","off",
        "off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off","off","off","off","off","off","off"
    };
    internal static readonly string[] ModBindings=("off create+up create+down create+left create+right create+triangle create+square create+circle create+cross create+l3 create+r3 options+up options+down options+left options+right options+circle options+square options+cross options+triangle options+l1 options+r1 options+l3 options+r3 options+create r1+dpad-down l1+dpad-up l1+dpad-down l1+dpad-left l1+dpad-right r1+dpad-up r1+dpad-left r1+dpad-right l1+triangle l1+square l1+circle l1+cross r1+triangle r1+square r1+circle r1+cross l3+dpad-up l3+dpad-down l3+dpad-left l3+dpad-right r3+dpad-up r3+dpad-down r3+dpad-left r3+dpad-right").Split(' ');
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
        for(int i=1;i<=ViRuntime.ModNames.Length;i++){
            if(i==4 || !File.Exists(Pending(i)))continue;
            string value=File.ReadAllText(LocalPath(Pending(i))).Trim();
            if(value=="0" || value=="1")s.Mods[ModCode(i)]=value=="1";
        }
    }
    private static void CompleteModChanges(ViSettings s){
        if(s.Mods==null)return;
        for(int i=1;i<=ViRuntime.ModNames.Length;i++)if(File.Exists(Pending(i)))File.Delete(LocalPath(Pending(i)));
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
        for(int i=1;i<=ViRuntime.ModNames.Length;i++)add(ModPad(s,i),ModNames[i-1]);
        if(ModOn(s,76) && s.Framegen>0)throw new InvalidOperationException("Storm Chaser overlays require Frame Generation Off for this session.");
        if(ModOn(s,13) && Enumerable.Range(1,ModNames.Length).Any(i=>i!=4 && i!=13 && ModOn(s,i)))
            throw new InvalidOperationException("Real Vehicles uses OpenSix. Switch off the other mods except VI Trainer.");
        if(ModOn(s,17) && Enumerable.Range(1,ModNames.Length).Any(i=>i!=4 && i!=17 && ModOn(s,i)))
            throw new InvalidOperationException("LPDFR uses its own ViceHook session. Switch off the other mods except VI Trainer.");
        foreach(var pair in new[]{new[]{3,10},new[]{3,11},new[]{3,12},new[]{6,12},new[]{10,11},new[]{10,21},new[]{12,19},new[]{17,20},new[]{3,27},new[]{10,27},new[]{11,27},new[]{12,47},new[]{6,45},new[]{49,40},new[]{49,43},new[]{30,50},new[]{30,59},new[]{20,63},new[]{49,71},new[]{43,71},new[]{37,71},new[]{29,71},new[]{30,71},new[]{3,73},new[]{10,73},new[]{11,73},new[]{27,73},new[]{21,73},new[]{22,73},new[]{56,73},new[]{45,73},new[]{47,74},new[]{44,74},new[]{74,76},new[]{33,76},new[]{37,76},new[]{32,76},new[]{53,76},new[]{50,76},new[]{3,83},new[]{12,83},new[]{34,79},new[]{14,79},new[]{43,79},new[]{71,81},new[]{3,85},new[]{12,85},new[]{27,85},new[]{37,86},new[]{40,86},new[]{59,88},new[]{43,96},new[]{71,96},new[]{79,96},new[]{56,93},new[]{93,95},new[]{14,92},new[]{43,98},new[]{96,98},new[]{49,100},new[]{49,105},new[]{100,105},new[]{76,100},new[]{76,105},new[]{21,105},new[]{38,103},new[]{36,104},new[]{62,104},new[]{19,106},new[]{90,106},new[]{55,106},new[]{78,106},new[]{89,107},new[]{79,108},new[]{14,108},new[]{85,109},new[]{92,109},new[]{34,109},new[]{14,109},new[]{9,110},new[]{75,110},new[]{97,110},new[]{22,111},new[]{22,112},new[]{19,113},new[]{90,113},new[]{106,113},new[]{113,114},new[]{3,114},new[]{19,114},new[]{90,114},new[]{106,114},new[]{36,116},new[]{62,116},new[]{104,116},new[]{76,119},new[]{90,120}}){
            if(ModOn(s,pair[0]) && ModOn(s,pair[1]))
                throw new InvalidOperationException(ModNames[pair[0]-1]+" conflicts with "+ModNames[pair[1]-1]+". Enable only one for this session.");
        }
    }
    // Configuration files installed as defaults are mutable, unlike scripts and binaries.
    private static bool MutableModConfig(string path){
        return new[]{"plugins/GTA6SaveManager.ini","plugins/GyroAim.ini","plugins/VarIableWeather.ini","plugins/mods-tab.ini","plugins/ViceCrash.ini","plugins/real-garages-vi.ini","plugins/x3gps.ini","plugins/x3console.ini","plugins/KeepMyHUD.ini","plugins/TimeControl.ini","plugins/Fluid Smoke Dynamics.ini","plugins/BetterExhaustFlames.ini","plugins/PoolPlus.ini","plugins/saved_outfits.txt","plugins/SprintIndoorsHotelFastTravel.ini","plugins/SprintIndoorsHotelFastTravel-hotels.ini","plugins/PersistentCars/PersistentCars.ini","plugins/MazeSpeedworks.ini","plugins/LongerBurnoutSmoke.ini","plugins/SubtitlesPlus/SubtitlesPlus.ini","plugins/Better car selling.ini","plugins/hat_mask_combo.toml","plugins/BriansMarina.ini","plugins/car_screen.txt","plugins/DriveView/DriveView.ini","plugins/tie_up_hair.txt"}.Contains(path.Replace('\\','/'),StringComparer.OrdinalIgnoreCase);
    }
    private static string ConfigureMods(ViSettings s,ProcessStartInfo start,string original,Action<string> progress,bool stage=true){
        ValidateMods(s);
        var env=start.EnvironmentVariables;
        var ids=Enumerable.Range(1,ModNames.Length).ToArray();
        // Only next-launch switches should consume input when their mod is inactive.
        var switches=new[]{1,5,8,9,13,14,16,18,23,24,25,26,28,31,33,34,35,38,39,41,42,43,45,46,48,49,50,51,52,54,55,57,58,59,61,62,64,65,66,67,68,69,70,72,73,74,75,76,77,78,79,80,81,82,83,84,85,86,87,88,89,90,91,92,93,94,95,96,97,98,99,100,101,102,103,104,105,106,107,108,109,110,111,112,113,114,115,116,117,118,119,120};
        env["VI_MOD_CHORDS"]=String.Join(",",ids.Select(i=>ModOn(s,i)||switches.Contains(i)?ModPad(s,i):"off"));
        env["VI_MOD_ACTIVE"]=String.Concat(ids.Select(i=>ModOn(s,i)?"1":"0"));
        env["VI_TRAINER_CHORD"]=ModPad(s,4);
        var wanted=ids.Where(i=>i!=4 && ModOn(s,i)).Select(ModCode).ToList();
        if(wanted.Count==0)return original;
        if(progress!=null)progress("Preparing selected single-player mods...");
        bool vehicles=wanted.Contains("13");
        bool police=wanted.Contains("17");
        if(!vehicles && !police)wanted.Add(ids.Any(i=>i>=49 && ModOn(s,i))?"core2":"core");
        if(ModOn(s,19)||ModOn(s,76))env["VI_F2_FG"]="0";
        if(ModOn(s,76))env["VI_FG_HOTKEY"]="0";
        string library=LocalPath(Path.Combine(ModHome,"library"));
        string catalog=LocalPath(Path.Combine(ModHome,"catalog.txt"));
        if(!File.Exists(catalog)||!String.Equals(Hash(catalog),"709A82A29A5F7A81EF2A985EDD91F2D1427369B349E2BC04496014063D72BEC6",StringComparison.OrdinalIgnoreCase))
            throw new IOException("This VI Mods library is missing or outdated.");
        // Precompile and play must use the same application path for the driver cache.
        string run=LocalPath(Path.Combine(ModHome,vehicles?"vehicles":police?"police":wanted.Contains("core2")?"play122":"play"));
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
            var chosenHash=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            foreach(string line in File.ReadLines(catalog)){
                string entry=line.Substring(65);
                int sep=entry.IndexOf('/');
                string key=entry.Substring(0,sep);
                string relative=entry.Substring(sep+1);
                if(vehicles!=(key=="13") || police!=(key=="17"))continue;
                all[relative]=line.Substring(0,64);
                if(wanted.Contains(key)){
                    // When VISE 1.2.2 is selected, its newer VFS and texture modules replace the optional older pair.
                    if(chosen.ContainsKey(relative) && !(key=="core2" && chosen[relative].StartsWith("05/",StringComparison.Ordinal)))throw new IOException("Conflicting mod file: "+relative);
                    chosen[relative]=entry;chosenHash[relative]=line.Substring(0,64);
                }
            }
            foreach(string key in wanted)if(!chosen.Values.Any(v=>v.StartsWith(key+"/",StringComparison.Ordinal)))throw new IOException("Missing mod "+key);
            foreach(var item in all){
                string path=Path.Combine(run,item.Key);
                if(!chosen.ContainsKey(item.Key) && File.Exists(path) && !MutableModConfig(item.Key)){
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
                if(exists && (MutableModConfig(item.Key) || String.Equals(Hash(path),chosenHash[item.Key],StringComparison.OrdinalIgnoreCase)))continue;
                if(!String.Equals(Hash(from),chosenHash[item.Key],StringComparison.OrdinalIgnoreCase))throw new IOException("Mod file verification failed: "+item.Key);
                if(exists){
                    string copy=LocalPath(Path.Combine(ModHome,"backups",Guid.NewGuid().ToString("N"),item.Key));
                    Directory.CreateDirectory(Path.GetDirectoryName(copy));
                    File.Move(path,copy);
                }
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.Copy(from,path,true);
            }
            // Nosee Ink generates game-local stream overrides on first launch. Keep them out of the VFS when disabled, but retain the player's tattoos and generated studio files.
            string inkStream=LocalPath(Path.Combine(run,"mods","stream","nosee_ink"));
            string inkParked=LocalPath(Path.Combine(ModHome,"generated-offline",Path.GetFileName(run),"nosee_ink"));
            if(Directory.Exists(inkStream)&&Directory.Exists(inkParked))throw new IOException("Two Nosee Ink stream directories exist; back up the duplicate before changing selection.");
            if(wanted.Contains("94")&&Directory.Exists(inkParked)){
                Directory.CreateDirectory(Path.GetDirectoryName(inkStream));Directory.Move(inkParked,inkStream);
            }else if(!wanted.Contains("94")&&Directory.Exists(inkStream)){
                Directory.CreateDirectory(Path.GetDirectoryName(inkParked));Directory.Move(inkStream,inkParked);
            }
            if(!wanted.Contains("29")){
                // Save Manager creates this companion script at runtime. Move it out of the active
                // script directory when disabled, so a saved autosave preference cannot run by itself.
                string auto=LocalPath(Path.Combine(run,"scripts","gta6_save_manager_autosave.luau"));
                if(File.Exists(auto)){
                    string backup=LocalPath(Path.Combine(ModHome,"backups",Guid.NewGuid().ToString("N"),"gta6_save_manager_autosave.luau"));
                    Directory.CreateDirectory(Path.GetDirectoryName(backup));
                    File.Move(auto,backup);
                }
            }
            if(wanted.Contains("32")){
                // Seed only a new VISE settings store; do not overwrite a player's changes.
                string cfg=LocalPath(Path.Combine(run,"scripts",".data","agiis_euphoria.json"));
                if(!File.Exists(cfg)){
                    Directory.CreateDirectory(Path.GetDirectoryName(cfg));
                    File.WriteAllText(cfg,"{\"menu_vk\":119,\"pad_open\":1}");
                }
            }
            if(wanted.Contains("25")){
                // Render only the shortcut entries whose mods were selected, without modifying the verified library.
                string wheel=LocalPath(Path.Combine(run,"scripts","mod_wheel.luau"));
                string template=LocalPath(Path.Combine(library,"25","scripts","mod_wheel.luau"));
                var rows=File.ReadAllLines(template);
                for(int i=0;i<rows.Length;i++){
                    int marker=rows[i].IndexOf("-- VI_MOD_",StringComparison.Ordinal);
                    int mod;
                    if(marker>=0 && Int32.TryParse(rows[i].Substring(marker+10),out mod) && mod>0){
                        rows[i]=rows[i].Replace("on = false","on = "+(ModOn(s,mod)?"true":"false"));
                    }
                }
                File.WriteAllLines(wheel,rows);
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
        for(int i=1;i<=ViRuntime.ModNames.Length;i++){
            string k=ViRuntime.ModCode(i);
            modChecks[k].Checked=ViRuntime.ModOn(settings,i);
            SelectValue(modChords[k],ViRuntime.ModPad(settings,i));
        }
    }
    private void BuildModsPage(ViSettings settings){
        string[] actions={"Next launch","FPS panel","Driving menu","Trainer menu","Next launch","Hold to rewind","Inventory","Next launch","Next launch","Co-op menu","Benchmark menu","Vehicle menu",
            "Next launch","Next launch","FSD panel","Next launch","Police menu","Next launch",
            "Director editor","Hold for wheel","Mission list","Collectibles","Next launch","Next launch",
            "Next launch","Next launch","HUD layout (F11)","Next launch","Save manager (Insert)","Gyro settings (F4)",
            "Next launch","Euphoria menu (F8)","Next launch","Next launch","Next launch","Style menu (Ctrl+M)",
            "GPS menu (F9)","Next launch","Next launch","Jobs menu (M)","Next launch","Next launch",
            "Next launch","Toggle water (U)","Next launch","Next launch","Console (F12)","Next launch",
            "Next launch","Next launch","Next launch","Next launch","HUD menu (Ctrl+F7)","Next launch","Next launch","Time menu (PgUp)","Next launch","Next launch","Next launch","Flames menu (Shift+L)",
            "Next launch","Next launch","Pool camera (B)","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Basket menu (J)","Next launch",
            "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch",
            "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch",
            "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch",
            "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch"};
        string[] notes={"Skips the intro and camera flight.","Adaptive draw distance and detail.","Uses F11. Conflicts with Friendzone, VItals and ViceUnleashed.","Same switch as VI Trainer. F3 opens the trainer.","Real names, signs and textures. Adds loading time.","Hold the shortcut. Uses the ViceUnleashed downshift key.","Equipment, inventory and outfits.","Automatic HUD follows the radar.","Fair Cops, Motel Sleep, World Seating, Partner Hurry and Snappy Menus.","Local co-op needs a second controller. F11 conflicts with Driving Overhaul and VItals.","F11 opens the benchmark. Conflicts with Driving Overhaul and Friendzone.","Manual shifting and rally. Conflicts with Driving Overhaul and Tenet.",
            "OpenSix session. Only VI Trainer can be combined with this pack.","Use the in-game phone for homes and businesses.","Home opens FSD settings. Numpad 1 starts driving with a waypoint.","Visit the club markers at night.","M opens the police menu. Only VI Trainer can be combined with LPDFR.","Speed and speed limit in km/h near the radar.",
            "F2 opens the editor instead of changing frame generation. Disable VI Trainer for F3 playback.","Hold B for the wheel. Release to play. Animation only.","F5 opens mission replay. Avoid Friendzone.","End opens lists and map markers.","Use the Properties phone app.","Add local files in subfolders using Radio folder.",
            "Native MODS tab in the L1 wheel. Only enabled mod actions are shown.","Mod apps folder on the phone.","HUD arrangement. Shares F11 with Driving, Co-op and VItals.","Crash reports remain local; D3D debug layer off.","Save manager. Automatic saving disabled by default; choose your own interval.","Motion controller gyro and tilt; actual sensor testing needs a controller.","Eleven optional corrections in native Settings.","Ragdoll physics. Menu moved to F8; protection for missions remains on.","Dynamic weather; applies on the next launch.","Sunshine vehicle registry and garage app.","PETS tab in the L1 wheel.","New shop styles; remove mod styles before uninstalling. Menu Ctrl+M.",
            "Multi-stop GPS, route arrows and intersection assistance; F9.","Generates local interior packs from the user game; first start and restart may be required.","Emergency services from the phone.","Vehicle jobs in free roam; M while driving.","Camping and RV interaction using native game controls.","Fair race opponent speeds; operates during races.","Native trunk interaction; automatic mode optional.","U cycles clarity modes.","Native ATM interaction. Shares Page Down with Tenet.","Protects accidental window close; confirmation may be needed to exit.","In-game log and diagnostics; F12, conflicts with ViceUnleashed.","Xbox impulse-trigger haptics; actual compatible hardware required.",
            "Delivery phone app; avoid Vehicle Missions and Smart Trunk; speech assets omitted.","Visual strength and weight levels via VISE Extensions.","District logo on every entry.","Trunk outfit preview.","Original HUD controls; Ctrl+F7 menu.","Route history on pause map.","Exports in-game photographs to data/Gallery Exporter.","Clock speed; Page Up menu; default game speed.","Removes offshore boundary; offline only.","Native visual settings; LARP-only options may not apply to VI.","Requires a camera in the DLSS/RR path; stock smoke kept; optional.","Visual exhaust effects; Shift+L menu; optional.",
            "Enter a court and use the native PLAY TENNIS prompt; sounds omitted.","Owned clothing and shop completion checkmarks.","Native pool camera R3/B and 8/9-ball mode; conflicts with Emotes B.","Street names on HUD, also in vehicles.","Story partner chauffeur only; beta; controller LT then Y.","Native map Travel Point signpost; confirm while on foot.","Time-based shop opening hours.","Injured animal marker and clinic interaction.","Saved outfits rename and 20 slots by default. Removing/reducing can lose extra outfits at next save.","Hair growth over elapsed game time.","J basket, O eat; native L1+D-pad. Avoid conflicting trunk, GPS, save and gyro mods. Sounds omitted.","Native phone Snake game; D-pad moves. Sounds omitted.",
            "Disc Golf phone app; Num7 next disc, Num9 restart round; basket built from local game.","F12 beach, Num4 surf menu. Locally generated waves; updater and external audio omitted.","Crew phone app; meet and recruit story companions.","F6 HQ, F8 chase vehicle, F9 storm. Frame Generation Off; no Twitch integration.","Aircraft flight keyboard controls.","Workshop Cosmetics > Plates; edit and save plate.","Num0 keep cars; avoid other garage and trunk mods.","Rear seat of a parked owned car; choose wake time.","Ctrl+F settings; hotel prompts J/K; unavailable in missions.","Phone Wallpapers app; add your own PNG/JPG/GIF locally.","Performance workshop upgrades; avoid other handling mods.","Achievement overlay; separate local progress store and settings.",
            "Real boat handling; Num5 sliders. LB+D-pad right; avoid other boat handling.","Scooter Fam phone app; go off duty before missions.","Extra dialogue and radio subtitles; game subtitles On. Online update checks off.","Adjust live in LongerBurnoutSmoke.ini; conflicts with other smoke effects.","Keeps recognized jackets on with armor. Standalone plugin.","Camera settings for specific constrained scenarios through VISE Extensions.","Tee Time phone app; golf rounds with your story partner.","Phone app and floating home; shared ownership across local saves.","Rest first, then hold T or D-pad Left. Do not use during missions.","Phone app and two tattoo studios; builds studio from your own game files.","Refuel at marina, airfield or helipad. E/H/Delete, version 1.0.3.","G or D-pad Down at your owned car trunk. Store fuel cans.",
            "Traffic yielding in story mode.","Keep a stash on a hitched trailer.","Num2 merges nearby stash bags. VISE version only.","Phone and food store interactions. Avoid Ober Eats or Rydeme.","Phone contact for a roadside mechanic. Voice and ring samples omitted; text remains.","Vehicle sale options via plugin INI; built from official source.","Native door interaction E/Y; diagnostic report Num3.","Clerk and rack shopping. Avoid other shop overlays.","Phone driver jobs; F5/F6 offers. Avoid EatMe, Storm Chaser and Mission Replay.","Extended native photo mode; use without conflicting camera mods.","Wear compatible hat, mask and glasses together.","SKYPORT phone app; hangars and aircraft in separate story progress.",
            "Register, customize and store boats at the marina. Double-tap Right.","Offline-tested experimental VISE 1.6.0 NPC simulation.","Lookout phone contact for nearby collectibles and secrets.","Side mission markers and native description cards.","Dashboard touch UI in four supported cars. F7 or LB+RB; audio off by default.","Driving camera; Num6 menu; keep launcher FOV default.","Keeps makeup on Lucia after sink, shower and sleeping.","Buy gloves at clothing counters; wardrobe Accessories.","Previously bought styles at safehouse mirrors.","Num8 or Outfits wheel to tie/untie compatible hair.","Idle stats overlay; free fonts; game is not paused.","Ctrl+L cycles flare and bloom modes."};
        var outer=PageList(modsPage);
        var body=Section("Single-player mods");
        body.Controls.Add(Caption("Save or Play applies changes on the next launch. Create = Xbox View. Configure F1 under Controls > Shortcuts."),0,1);
        var first=Grid(3);
        var second=Grid(3);
        var third=Grid(3);
        var fourth=Grid(3);
        var fifth=Grid(3);
        var sixth=Grid(3);
        var seventh=Grid(3);
        var eighth=Grid(3);
        var ninth=Grid(3);
        var tenth=Grid(3);
        foreach(var grid in new[]{first,second,third,fourth,fifth,sixth,seventh,eighth,ninth,tenth}){
        foreach(float w in new[]{38f,28f,34f})grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,w));
        grid.Controls.Add(Caption("Enabled"),0,0);
        grid.Controls.Add(Caption("Shortcut action"),1,0);
        grid.Controls.Add(Caption("Controller shortcut"),2,0);
        }
        for(int i=1;i<=ViRuntime.ModNames.Length;i++){
            string k=ViRuntime.ModCode(i);
            var grid=i<=12?first:i<=24?second:i<=36?third:i<=48?fourth:i<=60?fifth:i<=72?sixth:i<=84?seventh:i<=96?eighth:i<=108?ninth:tenth;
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
        body.Controls.Add(third,0,4);
        body.Controls.Add(fourth,0,5);
        body.Controls.Add(fifth,0,6);
        body.Controls.Add(sixth,0,7);
        body.Controls.Add(seventh,0,8);
        body.Controls.Add(eighth,0,9);
        body.Controls.Add(ninth,0,10);
        body.Controls.Add(tenth,0,11);
        var grids=new[]{first,second,third,fourth,fifth,sixth,seventh,eighth,ninth,tenth};
        Action<int> showPage=selected=>{for(int p=0;p<grids.Length;p++)grids[p].Visible=p==selected;};
        showPage(0);
        var row=ButtonRow();
        AddAction(row,"01 - 12",()=>showPage(0));
        AddAction(row,"13 - 24",()=>showPage(1));
        AddAction(row,"25 - 36",()=>showPage(2));
        AddAction(row,"37 - 48",()=>showPage(3));
        AddAction(row,"49 - 60",()=>showPage(4));
        AddAction(row,"61 - 72",()=>showPage(5));
        AddAction(row,"73 - 84",()=>showPage(6));
        AddAction(row,"85 - 96",()=>showPage(7));
        AddAction(row,"97 - 108",()=>showPage(8));
        AddAction(row,"109 - 120",()=>showPage(9));
        body.Controls.Add(row,0,12);
        var installRow=ButtonRow();
        AddAction(installRow,"Radio folder",()=>{
            var dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","VI-Mods",Enumerable.Range(49,72).Any(i=>modChecks[ViRuntime.ModCode(i)].Checked)?"play122":"play","plugins","stations");
            Directory.CreateDirectory(dir);
            Process.Start(new ProcessStartInfo(dir){UseShellExecute=true});
        });
        AddAction(installRow,"All off",()=>{foreach(var box in modChecks.Values)box.Checked=false;});
        AddAction(installRow,"Reset shortcuts",()=>{for(int i=1;i<=ViRuntime.ModNames.Length;i++)SelectValue(modChords[ViRuntime.ModCode(i)],ViRuntime.ModDefaults[i-1]);});
        AddAction(installRow,"Download / Offline Mods...",()=>{
            try {
                var manager=ViRuntime.OpenModManager();
                if(manager!=null){
                    manager.EnableRaisingEvents=true;
                    manager.Exited+=(o,e)=>{try{BeginInvoke(new Action(()=>{RefreshTrainer();status.Text="Mod manager closed. Select only verified installed mods.";}));}catch(InvalidOperationException){}finally{manager.Dispose();}};
                }
            }catch(Exception e){ShowError(e);}
        });
        body.Controls.Add(installRow,0,13);
        body.Controls.Add(Caption("Next launch shortcuts toggle that mod for the next run. Menu shortcuts require the mod to be enabled."),0,14);
        outer.Controls.Add(body,0,0);
        modChecks["04"].CheckedChanged+=(o,e)=>trainerEnabled.Checked=modChecks["04"].Checked;
        trainerEnabled.CheckedChanged+=(o,e)=>modChecks["04"].Checked=trainerEnabled.Checked;
        LoadMods(settings);
    }
}
