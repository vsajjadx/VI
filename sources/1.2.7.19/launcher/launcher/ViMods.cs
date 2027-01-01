using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

internal static partial class ViRuntime {
    internal static Process OpenModManager(string ids="all",string gamePath=null){
        string root=AppDomain.CurrentDomain.BaseDirectory;
        string script=LocalPath(Path.Combine(root,"VI-Install-Mods.py"));
        if(!File.Exists(script)||!File.Exists(Path.Combine(root,"VI-Mods-Catalog.txt"))||!File.Exists(Path.Combine(root,"VI-Mods-Sources.json")))
            throw new IOException("Install the mod manager files from the current VI release first.");
        string args=Quote(script)+" --gui --target "+Quote(root)+" --ids "+Quote(ids); if(!String.IsNullOrWhiteSpace(gamePath)){try{string game=LocalPath(gamePath); if(!Directory.Exists(game))game=Path.GetDirectoryName(game); if(!String.IsNullOrEmpty(game))args+=" --game-dir "+Quote(game);}catch(IOException){}catch(ArgumentException){}}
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
        "Persistent Makeup","Wearable Gloves","Mirror Styles","Hair Control","AFK Screen","No Star Glare",
        "Skip Checkpoint","Cooldown Manager","Individual Accessories","Immersive Keep Outfit","Nosee Flash to Pass","Window Title","DualSense Lightbar Indicator","More Save Slots","Leonida Motels","Home Sweet Home","Sit Anywhere","VI-CopBlips","Sorry Officer","Karma Control","Prone Restored","Load Where Saved (guarded)","Auto Loot","Relationship Editor","RealDeath","Better Crims","Leaveret QoL","Increased Stash Bag Size","Configurable Police Dispatch","Extended Trunk Outfits","Barber Unlocked","Outfit Order","Clean-Shaven Jason","Car Trunk Wardrobe","Immersive Lights","AutoIndicators","VI-Stance","Enhanced Triggers","Lightbar","RubbleRollback","Trailer Hoes","WAiNK Scanner","Vehicle Care","Race Rewind","Car Names","VolumeTiers","KeepHeadphones","RadioHaptics","Native First Person","No Filter","Phone2D","Backseat Cam","Phone Camera","Extras Menu","OneBind","Mod Settings","VI DualSense Audio","NoCompileBar (native: already default)","Open All Interiors","Bank Heist","Perpetuity","VI Interiors 147 Homes","VI Interiors Shops","Contractor","Honor Editor","Police Ecology Optimize","Home Invasions","Vice Wars","enRAGE VI","Diamond Casino","Back Seat Bags","Child Friendly","Knockouts Don't Count","Leonida Maps","Disguise","Vices","Vice Rewind","VISE Context Controls","Wardrobe Freedom","ReCast","Islamic GTA","AllGarages99","Palmshift","Flying Cars","Kickback","No Flying Altitude Restrictions","GlideLine","Vice Editor","Golden Hour Director","AutoDriveView","Epilogue VI",
        "Ofhorse (stock-assets local fork)","Leonida Account","QuicksilverVI (unsupported on VI)","PhoneKit Framework","Retired localization slot (not selectable)","PersianLingo Farsi v1.6 (licensed local)"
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
        "off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off",
        "off","off","off","off","off","off"
    };
    internal static readonly string[] ModBindings=("off create+up create+down create+left create+right create+triangle create+square create+circle create+cross create+l3 create+r3 options+up options+down options+left options+right options+circle options+square options+cross options+triangle options+l1 options+r1 options+l3 options+r3 options+create r1+dpad-down l1+dpad-up l1+dpad-down l1+dpad-left l1+dpad-right r1+dpad-up r1+dpad-left r1+dpad-right l1+triangle l1+square l1+circle l1+cross r1+triangle r1+square r1+circle r1+cross l3+dpad-up l3+dpad-down l3+dpad-left l3+dpad-right r3+dpad-up r3+dpad-down r3+dpad-left r3+dpad-right").Split(' ');
    internal static string ModCode(int id){return id.ToString("00",System.Globalization.CultureInfo.InvariantCulture);}
    internal static bool ModRetired(int id){return id==210;}
    internal static string ModPad(ViSettings s,int id){
        if(ModRetired(id))return "off";
        string v;
        return s.ModChords!=null && s.ModChords.TryGetValue(ModCode(id),out v) && ModBindings.Contains(v) ? v : ModDefaults[id-1];
    }
    internal static bool ModOn(ViSettings s,int id){
        if(ModRetired(id))return false;
        bool enabled;
        if(id==4)return s.MenyooEnabled;
        return s.Mods!=null && s.Mods.TryGetValue(ModCode(id),out enabled) && enabled;
    }
    private static readonly string ModHome=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","VI-Mods");
    private static string Pending(int i){return Path.Combine(ModHome,"pending",ModCode(i)+".txt");}
    // Remember the exact pending requests observed by this launcher. A newer in-game request
    // that arrived while Settings was open must not be erased by saving an unrelated setting.
    private static readonly Dictionary<int,string> ObservedPending=new Dictionary<int,string>();
    private static string PendingSignature(string path,string value){
        return File.GetLastWriteTimeUtc(path).Ticks.ToString(System.Globalization.CultureInfo.InvariantCulture)+":"+value;
    }
    private static void ReadModChanges(ViSettings s){
        if(s.Mods==null)s.Mods=new Dictionary<string,bool>();
        ObservedPending.Clear();
        for(int i=1;i<=ViRuntime.ModNames.Length;i++){
            string path=LocalPath(Pending(i));
            if(!File.Exists(path))continue;
            try {
                string value=File.ReadAllText(path).Trim();
                ObservedPending[i]=PendingSignature(path,value);
                if(i!=4 && !ModRetired(i) && (value=="0" || value=="1"))s.Mods[ModCode(i)]=value=="1";
            }catch(IOException){}catch(UnauthorizedAccessException){}
        }
    }
    private static void CompleteModChanges(ViSettings s){
        if(s.Mods==null)return;
        for(int i=1;i<=ViRuntime.ModNames.Length;i++){
            string path=LocalPath(Pending(i));if(!File.Exists(path))continue;
            string parked=path+"."+Guid.NewGuid().ToString("N")+".consumed";
            try {
                string value=File.ReadAllText(path).Trim();
                string signature=PendingSignature(path,value),observed;
                if(i!=4 && value!=(ModOn(s,i)?"1":"0") &&
                    (!ObservedPending.TryGetValue(i,out observed)||observed!=signature))continue;
                // Rename before consuming. If a writer won the race, restore its newer request
                // unless a still newer one already occupies the original name.
                File.Move(path,parked);
                string moved=File.ReadAllText(parked).Trim();
                if(PendingSignature(parked,moved)!=signature && i!=4 && moved!=(ModOn(s,i)?"1":"0")){
                    try {File.Move(parked,path);}catch(IOException){if(File.Exists(path))File.Delete(parked);}
                }else File.Delete(parked);
            }catch(IOException){}catch(UnauthorizedAccessException){}
        }
        ObservedPending.Clear();
    }
    internal static readonly int[][] ModConflictPairs=new[]{new[]{2,141},new[]{3,10},new[]{3,11},new[]{3,12},new[]{3,27},new[]{3,73},new[]{3,83},new[]{3,85},new[]{3,114},new[]{6,12},new[]{6,45},new[]{6,158},new[]{6,191},new[]{6,208},new[]{9,110},new[]{9,129},new[]{10,11},new[]{10,21},new[]{10,27},new[]{10,73},new[]{10,140},new[]{11,27},new[]{11,73},new[]{12,19},new[]{12,47},new[]{12,83},new[]{12,85},new[]{14,79},new[]{14,92},new[]{14,108},new[]{14,109},new[]{14,130},new[]{14,207},new[]{17,20},new[]{17,132},new[]{17,133},new[]{17,140},new[]{17,143},new[]{17,180},new[]{19,106},new[]{19,113},new[]{19,114},new[]{20,63},new[]{20,122},new[]{21,73},new[]{21,105},new[]{22,73},new[]{22,111},new[]{22,112},new[]{24,162},new[]{25,141},new[]{25,169},new[]{25,192},new[]{27,73},new[]{27,85},new[]{29,71},new[]{29,128},new[]{29,136},new[]{29,191},new[]{30,50},new[]{30,59},new[]{30,71},new[]{30,169},new[]{32,76},new[]{32,208},new[]{33,76},new[]{33,122},new[]{33,203},new[]{34,79},new[]{34,109},new[]{34,151},new[]{34,196},new[]{34,197},new[]{36,104},new[]{36,116},new[]{37,71},new[]{37,76},new[]{37,86},new[]{37,188},new[]{38,103},new[]{38,130},new[]{38,141},new[]{38,173},new[]{40,49},new[]{40,86},new[]{40,157},new[]{42,158},new[]{43,49},new[]{43,71},new[]{43,79},new[]{43,96},new[]{43,98},new[]{43,142},new[]{43,185},new[]{44,74},new[]{45,73},new[]{45,207},new[]{46,128},new[]{47,74},new[]{47,170},new[]{48,127},new[]{48,152},new[]{48,162},new[]{48,171},new[]{48,199},new[]{49,71},new[]{49,100},new[]{49,105},new[]{50,76},new[]{53,76},new[]{55,106},new[]{56,73},new[]{56,93},new[]{56,208},new[]{59,88},new[]{62,104},new[]{62,116},new[]{64,125},new[]{64,141},new[]{64,159},new[]{64,188},new[]{67,177},new[]{69,124},new[]{69,144},new[]{69,146},new[]{69,148},new[]{69,193},new[]{69,194},new[]{70,145},new[]{70,147},new[]{71,81},new[]{71,96},new[]{71,122},new[]{71,123},new[]{74,76},new[]{75,110},new[]{76,100},new[]{76,105},new[]{76,119},new[]{76,164},new[]{76,203},new[]{77,206},new[]{78,106},new[]{79,96},new[]{79,108},new[]{85,109},new[]{89,107},new[]{89,124},new[]{90,106},new[]{90,113},new[]{90,114},new[]{90,120},new[]{90,163},new[]{90,166},new[]{90,167},new[]{90,204},new[]{92,109},new[]{93,95},new[]{96,98},new[]{97,110},new[]{97,125},new[]{97,150},new[]{100,105},new[]{104,116},new[]{106,113},new[]{106,114},new[]{107,123},new[]{107,193},new[]{110,133},new[]{110,180},new[]{113,114},new[]{114,163},new[]{114,166},new[]{114,204},new[]{115,195},new[]{117,147},new[]{117,193},new[]{118,123},new[]{118,145},new[]{118,147},new[]{121,136},new[]{121,191},new[]{123,193},new[]{124,144},new[]{124,148},new[]{124,193},new[]{124,194},new[]{124,195},new[]{125,149},new[]{125,150},new[]{125,151},new[]{127,152},new[]{127,153},new[]{127,171},new[]{127,199},new[]{128,136},new[]{128,191},new[]{128,205},new[]{128,207},new[]{129,130},new[]{129,175},new[]{130,136},new[]{131,135},new[]{132,133},new[]{132,143},new[]{132,180},new[]{133,143},new[]{133,180},new[]{134,138},new[]{134,179},new[]{134,187},new[]{134,190},new[]{134,194},new[]{135,178},new[]{135,192},new[]{135,206},new[]{135,208},new[]{136,191},new[]{136,205},new[]{136,207},new[]{137,140},new[]{137,180},new[]{138,179},new[]{139,187},new[]{139,191},new[]{140,143},new[]{140,174},new[]{140,180},new[]{140,186},new[]{141,170},new[]{142,185},new[]{143,180},new[]{144,146},new[]{144,148},new[]{144,193},new[]{145,147},new[]{146,148},new[]{146,193},new[]{148,193},new[]{149,150},new[]{150,151},new[]{151,156},new[]{151,157},new[]{151,196},new[]{151,197},new[]{151,198},new[]{152,162},new[]{152,171},new[]{152,199},new[]{153,180},new[]{154,155},new[]{154,157},new[]{155,157},new[]{155,185},new[]{156,157},new[]{156,159},new[]{156,197},new[]{157,197},new[]{158,191},new[]{158,208},new[]{160,161},new[]{160,162},new[]{160,171},new[]{161,171},new[]{162,171},new[]{162,199},new[]{163,164},new[]{163,166},new[]{163,167},new[]{163,204},new[]{164,167},new[]{164,203},new[]{165,167},new[]{165,183},new[]{165,188},new[]{165,209},new[]{166,167},new[]{166,204},new[]{167,209},new[]{168,170},new[]{169,192},new[]{169,208},new[]{171,199},new[]{173,176},new[]{173,177},new[]{173,181},new[]{174,180},new[]{174,184},new[]{175,178},new[]{175,182},new[]{175,183},new[]{175,190},new[]{175,205},new[]{176,181},new[]{177,181},new[]{178,182},new[]{178,183},new[]{178,189},new[]{179,187},new[]{179,190},new[]{180,181},new[]{180,182},new[]{182,183},new[]{182,205},new[]{183,190},new[]{186,195},new[]{189,193},new[]{191,205},new[]{191,207},new[]{191,208},new[]{192,208},new[]{193,194},new[]{193,195},new[]{194,195},new[]{196,197},new[]{198,200},new[]{198,201},new[]{200,201},new[]{202,203},new[]{87,210},new[]{87,211},new[]{210,211}};
    internal static readonly int[][] ModDependencyPairs=new[]{new[]{176,38},new[]{177,38},new[]{181,38},new[]{183,209}};
    internal static bool ModBlocked(int id){return id==208;}
    internal static void ValidateMods(ViSettings s){
        if(ModOn(s,208))throw new InvalidOperationException("QuicksilverVI v0.3.0 is unsupported on this VI runner. Disable it; only the original official personal-use download is available.");
        foreach(var pair in ModDependencyPairs)if(ModOn(s,pair[0]) && !ModOn(s,pair[1]))throw new InvalidOperationException(ModNames[pair[0]-1]+" requires "+ModNames[pair[1]-1]+". Enable the requirement first.");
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
        foreach(var pair in ModConflictPairs){
            if(ModOn(s,pair[0]) && ModOn(s,pair[1]))
                throw new InvalidOperationException(ModNames[pair[0]-1]+" conflicts with "+ModNames[pair[1]-1]+". Enable only one for this session.");
        }
    }
    // Configuration files installed as defaults are mutable, unlike scripts and binaries.
    private static bool MutableModConfig(string path){
        return new[]{"plugins/GTA6SaveManager.ini","plugins/GyroAim.ini","plugins/VarIableWeather.ini","plugins/mods-tab.ini","plugins/ViceCrash.ini","plugins/real-garages-vi.ini","plugins/x3gps.ini","plugins/x3console.ini","plugins/KeepMyHUD.ini","plugins/TimeControl.ini","plugins/Fluid Smoke Dynamics.ini","plugins/BetterExhaustFlames.ini","plugins/PoolPlus.ini","plugins/saved_outfits.txt","plugins/SprintIndoorsHotelFastTravel.ini","plugins/SprintIndoorsHotelFastTravel-hotels.ini","plugins/PersistentCars/PersistentCars.ini","plugins/MazeSpeedworks.ini","plugins/LongerBurnoutSmoke.ini","plugins/SubtitlesPlus/SubtitlesPlus.ini","plugins/Better car selling.ini","plugins/hat_mask_combo.toml","plugins/BriansMarina.ini","plugins/car_screen.txt","plugins/DriveView/DriveView.ini","plugins/tie_up_hair.txt","plugins/ArrestNPC.ini","plugins/ChildFriendly.ini","plugins/DualSense Lightbar Indicator.ini","plugins/FlyingCars/FlyingCars.ini","plugins/HomeInvasions.ini","plugins/HomeSweetHome.early.ini","plugins/HomeSweetHome.ini","plugins/Kickback.ini","plugins/NativeFirstPerson.ini","plugins/NpcCrimeReport.ini","plugins/PoliceAiFix.ini","plugins/PursuitDispatch.ini","plugins/SkipCheckpoint.ini","plugins/VI-CopBlips.ini","plugins/VI-DualSenseAudio.ini","plugins/callVCPD.ini","plugins/car_wardrobe_vise.ini","plugins/knockouts-dont-count.ini","plugins/load-where-saved.ini","plugins/police_response_time.ini","plugins/race-rewind.ini","plugins/vehicle-care.ini","plugins/vise-ctx.ini","quicksilver.ini","plugins/persian_subtitles.ini"}.Contains(path.Replace('\\','/'),StringComparer.OrdinalIgnoreCase);
    }
    // Repair a detached bundled ADB left by earlier VI releases before deleting its verified
    // staged copy. This applies only to this installation's confirmed mod payload, never external ADB.
    internal static void CloseStaleGlassAdb(string run,string expectedHash) {
        string expected=LocalPath(Path.Combine(run,"car-screen","scrcpy","adb.exe"));
        if(!File.Exists(expected) || !String.Equals(Hash(expected),expectedHash,StringComparison.OrdinalIgnoreCase))return;
        string helper=LocalPath(Path.Combine(run,"car-screen","car-screen.exe"));
        foreach(var p in Process.GetProcessesByName("car-screen"))using(p)try {
            if(String.Equals(Path.GetFullPath(p.MainModule.FileName),helper,StringComparison.OrdinalIgnoreCase))
                throw new IOException("Close this installation's Glass Car Screen before switching mod profiles.");
        }catch(InvalidOperationException){}catch(System.ComponentModel.Win32Exception){}
        foreach(var p in Process.GetProcessesByName("adb"))using(p)try {
            if(!String.Equals(Path.GetFullPath(p.MainModule.FileName),expected,StringComparison.OrdinalIgnoreCase))continue;
            p.Kill();
            if(!p.WaitForExit(2500))throw new IOException("Glass Car Screen ADB is still running. Close it before switching mod profiles.");
        }catch(InvalidOperationException){}catch(System.ComponentModel.Win32Exception error){throw new IOException("Cannot close this installation's detached Glass Car Screen ADB. "+error.Message,error);}
    }
    internal static string LicensedPersianHash(string root,bool verify){
        string local=LocalPath(Path.Combine(root,"bin","VI-Mods","library","211"));
        string path=LocalPath(Path.Combine(local,"plugins","fa_persian.asi"));
        string manifest=LocalPath(Path.Combine(local,"fa_persian.sha256"));
        if(!File.Exists(path)||!File.Exists(manifest)||new FileInfo(manifest).Length>128)return null;
        string hash=File.ReadAllText(manifest).Trim();
        if(hash.Length!=64||!hash.All(c=>Uri.IsHexDigit(c)))return null;
        if(verify&&!String.Equals(Hash(path),hash,StringComparison.OrdinalIgnoreCase))return null;
        return hash.ToUpperInvariant();
    }
    // Full-package marker is deliberately absent from the standard distribution.
    // A fresh full package may select the verified local licensed route without
    // re-running the external installer. Never override a previous user choice,
    // an isolated profile or a conflicting subtitle plugin.
    internal static bool ApplyBundledPersianDefault(string root,ViSettings s) {
        if(s.Mods!=null&&s.Mods.ContainsKey("211"))return false;
        try {
            string marker=LocalPath(Path.Combine(root,"VI-PERSIAN-BUNDLE.txt"));
            if(!File.Exists(marker)||new FileInfo(marker).Length>128||
                File.ReadAllText(marker).Trim()!="VI-PERSIAN-BUNDLE-1")return false;
            if(ModOn(s,13)||ModOn(s,17)||ModOn(s,87))return false;
            ViModBrowserCatalog.Installation info;
            if(!ViModBrowserCatalog.Inspect(root,s.GamePath).TryGetValue(211,out info)||!info.CanEnable)return false;
            if(s.Mods==null)s.Mods=new Dictionary<string,bool>();
            s.Mods["211"]=true;
            return true;
        }catch(IOException){}catch(UnauthorizedAccessException){}catch(ArgumentException){}
        return false;
    }
    private static string ConfigureMods(ViSettings s,ProcessStartInfo start,string original,Action<string> progress,bool stage=true){
        ValidateMods(s);
        var env=start.EnvironmentVariables;
        var ids=Enumerable.Range(1,ModNames.Length).ToArray();
        // Only next-launch switches should consume input when their mod is inactive.
        var switches=new[]{1,5,8,9,13,14,16,18,23,24,25,26,28,31,33,34,35,38,39,41,42,43,45,46,48,49,50,51,52,54,55,57,58,59,61,62,64,65,66,67,68,69,70,72,73,74,75,76,77,78,79,80,81,82,83,84,85,86,87,88,89,90,91,92,93,94,95,96,97,98,99,100,101,102,103,104,105,106,107,108,109,110,111,112,113,114,115,116,117,118,119,120};
        env["VI_MOD_CHORDS"]=String.Join(",",ids.Select(i=>ModOn(s,i)||switches.Contains(i)||i>120?ModPad(s,i):"off"));
        env["VI_MOD_ACTIVE"]=String.Concat(ids.Select(i=>ModOn(s,i)?"1":"0"));
        env["VI_TRAINER_CHORD"]=ModPad(s,4);
        if(ModOn(s,172)){env["SUSPECT_COMPILE_BANNER"]="0";env["SUSPECT_SHADER_TOAST"]="0";} // native equivalent, no plugin payload
        var wanted=ids.Where(i=>i!=4 && i!=172 && ModOn(s,i)).Select(ModCode).ToList();
        if(wanted.Count==0)return original;
        if(progress!=null)progress("Preparing selected single-player mods...");
        bool vehicles=wanted.Contains("13");
        bool police=wanted.Contains("17");
        if(!vehicles && !police)wanted.Add(ids.Any(i=>i>=49 && ModOn(s,i))?"core2":"core");
        if(ModOn(s,19)||ModOn(s,76))env["VI_F2_FG"]="0";
        if(ModOn(s,76))env["VI_FG_HOTKEY"]="0";
        string library=LocalPath(Path.Combine(ModHome,"library"));
        string catalog=LocalPath(Path.Combine(ModHome,"catalog.txt"));
        if(!File.Exists(catalog)||!String.Equals(Hash(catalog),"CD8222D6E1913B16CC2D9CFB513D0F004D6AD7B54574EEEFE29B43D6B99212C4",StringComparison.OrdinalIgnoreCase))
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
            // The licensed route has an install-local integrity record. Never put the
            // paid binary, user's licensing information or specific hash into the public catalog.
            if(!vehicles&&!police){
                const string fa="plugins/fa_persian.asi";
                bool paid=wanted.Contains("211");
                string hash=LicensedPersianHash(AppDomain.CurrentDomain.BaseDirectory,paid);
                all[fa]=hash??"";
                // Only one of the identical author extension variants is ever staged.
                all["plugins/fa_persian.dll"]=hash??"";
                if(paid){
                    if(hash==null)throw new IOException("Import the officially activated PersianLingo file first (licensed local mod #211).");
                    chosen[fa]="211/"+fa;chosenHash[fa]=hash;
                }
            }
            foreach(string key in wanted)if(!chosen.Values.Any(v=>v.StartsWith(key+"/",StringComparison.Ordinal)))throw new IOException("Missing mod "+key);
            string glassAdbHash;
            if(!wanted.Contains("113") && all.TryGetValue("car-screen/scrcpy/adb.exe",out glassAdbHash))
                CloseStaleGlassAdb(run,glassAdbHash);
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

internal static class ViModBrowserCatalog {
    internal static readonly string[] Categories={
        "Performance & fixes","Graphics & camera","Map & world","Vehicles & travel","Activities & jobs",
        "Character & wardrobe","Immersion & life","Missions & saves","Tools, HUD & controls","Audio & radio","Other / new"
    };
    private static readonly int[][] CategoryIds={
        new[]{1,2,28,31,46,141,172},
        new[]{19,44,59,60,88,90,106,120,163,164,165,166,167,203,204},
        new[]{5,33,38,57,64,74,75,76,110,132,173,176,177,188},
        new[]{3,12,13,15,18,34,43,65,66,77,78,79,80,83,85,92,95,96,98,102,103,108,109,113,114,125,149,150,151,153,154,155,156,157,159,185,196,197,198,200,201,206},
        new[]{16,17,40,41,42,49,61,63,68,71,72,73,86,91,100,101,105,158,174,178,181,182,184,207},
        new[]{20,36,50,52,62,69,70,89,94,107,115,116,117,118,123,124,134,135,138,142,144,145,146,147,148,179,189,193,194,195},
        new[]{8,9,14,23,35,45,56,67,81,93,97,99,104,129,130,131,133,137,140,143,180,183,186,187,190},
        new[]{6,21,22,29,84,111,112,121,128,136,139,175,191,205},
        new[]{4,7,10,11,25,26,27,30,32,37,39,47,51,53,54,55,58,82,119,122,126,127,152,168,169,170,192,199,202,208,209,210,211},
        new[]{24,48,87,160,161,162,171}
    };
    // Existing action/help text follows the numeric route identity, never its display order.
    private static readonly string[] actions={"Next launch","FPS panel","Driving menu","Trainer menu","Next launch","Hold to rewind","Inventory","Next launch","Next launch","Co-op menu","Benchmark menu","Vehicle menu",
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
            "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch",
        "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch","Next launch",
        "Next launch","Next launch","Next launch","Next launch","Next launch","Next launch"
    };
    private static readonly string[] notes={"Skips the intro and camera flight.","Adaptive draw distance and detail.","Uses F11. Conflicts with Friendzone, VItals and ViceUnleashed.","Same switch as VI Trainer. F3 opens the trainer.","Real names, signs and textures. Adds loading time.","Hold the shortcut. Uses the ViceUnleashed downshift key.","Equipment, inventory and outfits.","Automatic HUD follows the radar.","Fair Cops, Motel Sleep, World Seating, Partner Hurry and Snappy Menus.","Local co-op needs a second controller. F11 conflicts with Driving Overhaul and VItals.","F11 opens the benchmark. Conflicts with Driving Overhaul and Friendzone.","Manual shifting and rally. Conflicts with Driving Overhaul and Tenet.",
            "OpenSix session. Only VI Trainer can be combined with this pack.","Use the in-game phone for homes and businesses.","Home opens FSD settings. Numpad 1 starts driving with a waypoint.","Visit the club markers at night.","M opens the police menu. Only VI Trainer can be combined with LPDFR.","Speed and speed limit in km/h near the radar.",
            "F2 opens the editor instead of changing frame generation. Disable VI Trainer for F3 playback.","Hold B for the wheel. Release to play. Animation only.","F5 opens mission replay. Avoid Friendzone.","End opens lists and map markers.","Use the Properties phone app.","Add local files in subfolders using Radio folder.",
            "Native MODS tab in the L1 wheel. Only enabled mod actions are shown.","Mod apps folder on the phone.","HUD arrangement. Shares F11 with Driving, Co-op and VItals.","Crash reports remain local; D3D debug layer off.","Save manager. Automatic saving disabled by default; choose your own interval.","Motion controller gyro and tilt; actual sensor testing needs a controller.","Eleven optional corrections in native Settings.","Ragdoll physics. Menu moved to F8; protection for missions remains on.","Dynamic weather; applies on the next launch.","Sunshine vehicle registry and garage app.","PETS tab in the L1 wheel.","New shop styles; remove mod styles before uninstalling. Menu Ctrl+M.",
            "Multi-stop GPS, route arrows and intersection assistance; F9.","Generates local interior packs from the user game; first start and restart may be required.","Emergency services from the phone.","Vehicle jobs in free roam; M while driving.","Camping and RV interaction using native game controls.","Fair race opponent speeds; operates during races.","Native trunk interaction; automatic mode optional.","U cycles clarity modes.","Native ATM interaction. Shares Page Down with Tenet.","Protects accidental window close; confirmation may be needed to exit.","In-game log and diagnostics; F12, conflicts with ViceUnleashed.","Xbox impulse-trigger haptics; actual compatible hardware required.",
            "Delivery phone app; avoid Vehicle Missions and Smart Trunk; speech assets omitted.","Visual strength and weight levels via VISE Extensions.","District logo on every entry.","Trunk outfit preview.","Original HUD controls; Ctrl+F7 menu.","Route history on pause map.","Exports in-game photographs to data/Gallery Exporter.","Clock speed; Page Up menu; default game speed.","Removes offshore boundary; offline only.","Native visual settings; LARP-only options may not apply to VI.","Requires a camera in the DLSS/RR path; stock smoke kept; optional.","Visual exhaust effects; Shift+L menu; optional.",
            "Enter a court and use the native PLAY TENNIS prompt; sounds omitted.","Owned clothing and shop completion checkmarks.","Native pool camera R3/B and 8/9-ball mode; conflicts with Emotes B.","Street names on HUD, also in vehicles.","Story partner chauffeur only; beta; controller LT then Y.","Native map Travel Point signpost; confirm while on foot.","Time-based shop opening hours.","Injured animal marker and clinic interaction.","Saved outfits rename and 20 slots by default. Removing/reducing can lose extra outfits at next save.","Hair growth over elapsed game time.","J basket, O eat; native L1+D-pad. Avoid conflicting trunk, GPS, save and gyro mods. Sounds omitted.","Native phone Snake game; D-pad moves. Sounds omitted.",
            "Disc Golf phone app; Num7 next disc, Num9 restart round; basket built from local game.","F12 beach, Num4 surf menu. Locally generated waves; updater and external audio omitted.","Crew phone app; meet and recruit story companions.","F6 HQ, F8 chase vehicle, F9 storm. Frame Generation Off; no Twitch integration.","Aircraft flight keyboard controls.","Workshop Cosmetics > Plates; edit and save plate.","Num0 keep cars; avoid other garage and trunk mods.","Rear seat of a parked owned car; choose wake time.","Ctrl+F settings; hotel prompts J/K; unavailable in missions.","Phone Wallpapers app; add your own PNG/JPG/GIF locally.","Performance workshop upgrades; avoid other handling mods.","Achievement overlay; separate local progress store and settings.",
            "Real boat handling; Num5 sliders. LB+D-pad right; avoid other boat handling.","Scooter Fam phone app; go off duty before missions.","Extra dialogue and radio subtitles; game subtitles On. Online update checks off.","Adjust live in LongerBurnoutSmoke.ini; conflicts with other smoke effects.","Keeps recognized jackets on with armor. Standalone plugin.","Camera settings for specific constrained scenarios through VISE Extensions.","Tee Time phone app; golf rounds with your story partner.","Phone app and floating home; shared ownership across local saves.","Rest first, then hold T or D-pad Left. Do not use during missions.","Phone app and two tattoo studios; builds studio from your own game files.","Refuel at marina, airfield or helipad. E/H/Delete, version 1.0.3.","G or D-pad Down at your owned car trunk. Store fuel cans.",
            "Traffic yielding in story mode.","Keep a stash on a hitched trailer.","Num2 merges nearby stash bags. VISE version only.","Phone and food store interactions. Avoid Ober Eats or Rydeme.","Phone contact for a roadside mechanic. Voice and ring samples omitted; text remains.","Vehicle sale options via plugin INI; built from official source.","Native door interaction E/Y; diagnostic report Num3.","Clerk and rack shopping. Avoid other shop overlays.","Phone driver jobs; F5/F6 offers. Avoid EatMe, Storm Chaser and Mission Replay.","Extended native photo mode; use without conflicting camera mods.","Wear compatible hat, mask and glasses together.","SKYPORT phone app; hangars and aircraft in separate story progress.",
            "Register, customize and store boats at the marina. Double-tap Right.","Offline-tested experimental VISE 1.6.0 NPC simulation.","Lookout phone contact for nearby collectibles and secrets.","Side mission markers and native description cards.","Dashboard touch UI in four supported cars. F7 or LB+RB; audio off by default.","Driving camera; Num6 menu; keep launcher FOV default.","Keeps makeup on Lucia after sink, shower and sleeping.","Buy gloves at clothing counters; wardrobe Accessories.","Previously bought styles at safehouse mirrors.","Num8 or Outfits wheel to tie/untie compatible hair.","Idle stats overlay; free fonts; game is not paused.","Ctrl+L cycles flare and bloom modes.",
        "Adds the skip-checkpoint option to the pause menu; use a copied manual save because this beta changes mission progression.","One VISE overlay for hideout, shop, loot and gym cooldowns.","Separate hats and glasses for the current character or both via the game item wheel.","Preserves the characters' outfits when a story save is loaded.","Headlight signal asks traffic ahead to yield; B or D-pad Down.","Window title and optional frame-rate label. Does not modify actual performance.","DualSense indicator colors; physical compatible controller required. Verified private source-build pack.","Additional manual save pages using bumper navigation. Back up saves before enabling.","Makes additional motel rooms rentable, with functioning doors, beds and wardrobes.","Restores the Key Lento home after its story damage, on save load.","Native rest interaction sits on additional surfaces and available seating.","Nearby police markers on the minimap and pause map.","Traffic-stop roleplay with ticket interactions; applies to free-roam driving.","View and adjust character karma using the VISE menu.","Restores prone movement using game animations; first-person and scoped functions remain limited.","Guarded MIT source build: ordinary saves keep vanilla loading; valid current-generation mod location may restore after load, with bounded spawn guard. Extra screen cover off. Private offline pack.","Collect nearby NPC loot automatically in story mode. Verified private source-build pack.","Choose and retain the characters' relationship state in the VISE menu.","Alternative medical rescue/respawn sequence. Copied saves recommended.","Optional partner-following, contextual interaction and first-person enhancements.","Independent quality-of-life controls, including custom map markers and local settings.","Larger stash-bag capacity without changing item values.","Configurable fictional police-response timing; F7 menu.","Additional trunk accessory and outfit slots; retain the local config and save backups.","Makes existing barber and salon styles available across shops.","Keeps outfit position and order in the trunk item wheel.","Mirror option to shave Jason; alpha. Only enable after exact runtime compatibility is established.","Open the native wardrobe at a supported parked vehicle trunk.","Automatic indicators respond to the navigation route; author toggle Ctrl+Shift+I.","Adjust in-game radio volume with native wheel controls; no music provided.","Vehicle stance tuning through the Apex shop panel; alpha build.","Optional DualSense adaptive-trigger behavior, requiring compatible controller hardware.","Separates game emergency lights and siren into sequential button states.","Rollback truck car carrier uses the existing game loading and tie-down interactions.","Phone trailer purchases, delivery and persistent parked trailers.","Native vehicle scanner and garage comparison enhancements.","Preserves vehicle engine/body damage and fuel across storage, delivery and save load. Verified private source-build pack.","Rewind race progress using the author's story-mode script.","Custom display names for game and add-on vehicles.","Additional volume tiers for game audio settings.","Keeps headphones on when entering vehicles with radios.","Controller haptics based on game radio activity; no music supplied.","Alternative native first-person camera implementation.","Optional visual filtering changes; game rendering compatibility required.","Third-person phone overlay with native phone controls; keep conflicting camera routes off.","Vehicle back-seat camera view.","Extended photo and framing behavior for the native phone camera.","Vehicle extras choices via the native menu.","F6 lists supported installed mod menus and opens the selected one.","Shared mod-settings menu for supported plugins.","DualSense audio tooling; physical compatible hardware required. No soundtrack media bundled.","VI already hides the gameplay compile banner by default. Native equivalent, no larp-specific ASI; boot readiness remains visible. Selection reinforces that session behavior.","Opens additional existing game interiors; not a new world map.","Optional story-mode bank activity mod.","Experimental persistent NPC campaign and territory system; use a separate save.","Existing game home interiors; local game-owned assets must be generated on the user's installation. Requires #38.","Existing game shop interiors; local game-owned assets must be generated on the user's installation. Requires #38.","Extra story-mode phone contracts and progression.","Choose a character honor profile via the mod menu.","Additional fictional police NPC simulation options; test separately from related mods.","Home invasion activity and access features; test with interior mods disabled. Requires #38.","Free-roam territory/encounter activities.","Additional story-mode NPC encounter and grudge progression. Requires PhoneKit #209 for the GRUDGE app; F4/F8 remains fallback.","Casino activity mod; only within the fictional game.","Storage-bag interactions in supported vehicles.","Optional content filtering for single-player gameplay. Verified private source-build pack.","Changes the game's handling of NPC knockout statistics.","Phone transport route planning, including bus and rail; uses existing map.","Experimental NPC outfit disguise mechanics. Verified private source-build pack.","Optional fictional character consequences and habit progression.","Alternative Vice Rewind; hold LB+RB or Page Down. In VI QA plugin initialized, but visual rewind effect/player-copy path was unavailable. Do not combine with Tenet VI; full rewind gameplay not yet verified.","Context-specific input bindings for supported VISE scripts.","Additional native wardrobe access and options.","Replace story protagonists with compatible game characters; experimental and save-sensitive.","Optional NPC and protagonist clothing changes for a modest appearance.","More garage storage slots; exact game layout and save compatibility required.","Phone vehicle purchasing and garage management; experimental, use a copied save.","Optional fictional flying-vehicle behavior.","DualSense driving trigger behavior based on vehicle characteristics; physical controller required.","Removes the game's flight-height restriction.","Bike gliding behavior using the existing game vehicle physics.","Offline scene recording and replay editor; external export options are separate.","Curated visual looks and photo-mode controls; avoid overlapping camera and lighting mods.","Auto driving-camera behavior; keep other camera modifications disabled.","Additional post-story progression; keep a separate save.",
        "Stock-assets-only experimental Ofhorse: H/D-pad Left calls, F/Y mounts, P/D-pad Right cycles stock poses. Bounded ground spawn and 5-second discovery; no custom animations, reins or external streams. Physical ride needs verification.","Bank teller F / native prompt, phone tile. Untouched default release scripts; extra cap-breaking OPTIONAL BUCKME omitted. Current runner VISE save blob installed and new generation observed. Default off; copied save only, verify exact balance conservation and reload. Overlaps Better ATMs/Vice Living.","Official v0.3.0 cannot find the game image on VI/Suspect Native; author issue #8 confirms it. No compatible release or permitted binary modification. Original personal-use download only; activation disabled.","Phone tile from installed app; framework starts host only when opening app. MIT or Apache-2.0. Host path plugins/PhoneKit/phone-kit-host.exe --vise <runner bin> --pid <game PID>. Child job and parent PID lifetime, scoped shutdown. Local app origin https://app.phone-kit/ only; GRUDGE no external references. Shared %LOCALAPPDATA%/phone-kit/WebView2 profile; do not globally kill WebView2 or delete profile. Required by enRAGE VI; no example wallet/VI-menu installed.","Retired; use licensed PersianLingo #211. Historical ID and catalog entries reserved for safe cleanup of old installations.","PersianLingo Farsi v1.6: verified local plugin. Included unchanged in the full bundle or imported into standard VI. Do not combine with #87 or retired #210. VI checks local file integrity every launch."
    };
    internal static string Category(int id){
        for(int i=0;i<CategoryIds.Length;i++)if(CategoryIds[i].Contains(id))return Categories[i];
        return Categories[Categories.Length-1];
    }
    // Settings uses richer sub-tabs; retain Category()'s stable names for the
    // existing in-game manifest and F1 parser (no renderer change required).
    internal static readonly string[] BrowserCategories={
        "Performance & fixes","Graphics & camera","Map & world","Vehicles & travel","Activities & jobs",
        "Character & wardrobe","Immersion & life","Missions & saves","HUD & controls","Audio & radio",
        "Language & subtitles","Tools & frameworks","Other / new"
    };
    internal static readonly string[] BrowserTabLabels={
        "Performance","Graphics","Map & World","Vehicles","Activities","Character","Immersion",
        "Missions & Saves","HUD & Controls","Audio & Radio","Language","Tools & Frameworks","Other"
    };
    private static readonly Dictionary<int,string> BrowserOverrides=new Dictionary<int,string>{
        {11,"Performance & fixes"},
        {55,"Graphics & camera"},{202,"Graphics & camera"},
        {37,"Map & world"},{51,"Map & world"},{54,"Map & world"},{66,"Map & world"},
        {101,"Vehicles & travel"},{168,"Vehicles & travel"},
        {10,"Activities & jobs"},{74,"Activities & jobs"},{76,"Activities & jobs"},
        {7,"Character & wardrobe"},
        {32,"Immersion & life"},{39,"Immersion & life"},{75,"Immersion & life"},{110,"Immersion & life"},
        {142,"Immersion & life"},{206,"Immersion & life"},{207,"Immersion & life"},
        {25,"HUD & controls"},{27,"HUD & controls"},{30,"HUD & controls"},{48,"HUD & controls"},
        {53,"HUD & controls"},{58,"HUD & controls"},{82,"HUD & controls"},{119,"HUD & controls"},
        {126,"HUD & controls"},{127,"HUD & controls"},{152,"HUD & controls"},{169,"HUD & controls"},
        {192,"HUD & controls"},{199,"HUD & controls"},
        {87,"Language & subtitles"},{210,"Language & subtitles"},{211,"Language & subtitles"}
    };
    internal static string BrowserCategory(int id){
        string value;if(BrowserOverrides.TryGetValue(id,out value))return value;
        string stable=Category(id);return stable=="Tools, HUD & controls"?"Tools & frameworks":stable;
    }
    internal static string Action(int id){return id>0&&id<=actions.Length?actions[id-1]:"Next launch";}
    internal static string Note(int id){return id>0&&id<=notes.Length?notes[id-1]:"See MODS.md for this route's requirements. Files are prepared for the next launch.";}

    internal sealed class Installation {
        internal readonly string State,Route,Detail;
        internal readonly bool CanEnable;
        internal Installation(string state,string route,string detail,bool canEnable){
            State=state;Route=route;Detail=detail;CanEnable=canEnable;
        }
    }

    private static string[] Keys(Dictionary<string,object> obj,string key){
        object value;var entries=obj.TryGetValue(key,out value)?value as Dictionary<string,object>:null;
        return entries==null?new string[0]:entries.Keys.ToArray();
    }
    private static string Checksum(byte[] bytes){
        using(var sha=System.Security.Cryptography.SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(bytes)).Replace("-","").ToLowerInvariant();
    }
    private static bool Present(string folder,string relative){
        if(String.IsNullOrWhiteSpace(relative)||relative.IndexOf(':')>=0||Path.IsPathRooted(relative)||
           relative.Split('/','\\').Any(p=>p==".."||p=="."||p==""))return false;
        return File.Exists(Path.Combine(folder,relative.Replace('/',Path.DirectorySeparatorChar)));
    }
    private static bool VehicleOverlay(string root,string gamePath,Dictionary<string,object> recipe){
        object node;
        if(!recipe.TryGetValue("vehicles",out node))return false;
        var spec=node as Dictionary<string,object>;
        if(spec==null)return false;
        string[] files=Keys(spec,"files");
        if(files.Length==0)return false;
        string dir=String.IsNullOrWhiteSpace(gamePath)?root:ViRuntime.LocalPath(gamePath);
        if(!Directory.Exists(dir))dir=Path.GetDirectoryName(dir);
        if(String.IsNullOrEmpty(dir))return false;
        dir=ViRuntime.LocalPath(Path.Combine(dir,"mods"));
        return files.All(name=>Present(dir,name));
    }

    // This is intentionally a read-only *presence* inspection, not a promise that
    // modified files pass SHA-256. The installer/staging path retains full validation.
    // Caller supplies the selected installation and game path; run on a worker.
    internal static Dictionary<int,Installation> Inspect(string root,string gamePath){
        var result=new Dictionary<int,Installation>();
        string[] direct=new string[0],manual=new string[0],native=new string[0];
        try {
            root=ViRuntime.LocalPath(root);
            var parser=new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=Int32.MaxValue};
            var recipe=parser.Deserialize<Dictionary<string,object>>(File.ReadAllText(ViRuntime.LocalPath(Path.Combine(root,"VI-Mods-Sources.json"))));
            direct=Keys(recipe,"supported");manual=Keys(recipe,"manual");native=Keys(recipe,"native");
            var bytes=File.ReadAllBytes(ViRuntime.LocalPath(Path.Combine(root,"VI-Mods-Catalog.txt")));
            object expected;
            if(!recipe.TryGetValue("catalog_sha256",out expected)||!String.Equals(expected as string,Checksum(bytes),StringComparison.OrdinalIgnoreCase))
                throw new IOException("Packaged catalog does not match its source manifest.");
            string home=ViRuntime.LocalPath(Path.Combine(root,"bin","VI-Mods"));
            string library=ViRuntime.LocalPath(Path.Combine(home,"library"));
            string installed=ViRuntime.LocalPath(Path.Combine(home,"catalog.txt"));
            bool hasCatalog=File.Exists(installed);
            bool current=hasCatalog&&bytes.SequenceEqual(File.ReadAllBytes(installed));
            var total=new Dictionary<string,int>();var present=new Dictionary<string,int>();
            foreach(string raw in System.Text.Encoding.UTF8.GetString(bytes).Split('\n')){
                string line=raw.TrimEnd('\r');if(line.Length==0)continue;
                int slash=line.IndexOf('/',65);
                if(line.Length<=65||line[64]!=' '||slash<=65)throw new IOException("Invalid packaged catalog entry.");
                string id=line.Substring(65,slash-65),rel=line.Substring(65);
                int count;
                total.TryGetValue(id,out count);total[id]=count+1;
                if(Present(library,rel)){present.TryGetValue(id,out count);present[id]=count+1;}
            }
            Func<string,bool> all=id=>total.ContainsKey(id)&&present.ContainsKey(id)&&total[id]==present[id];
            Func<int,string> route=id=>ViRuntime.ModBlocked(id)?"Author download only":native.Contains(ViRuntime.ModCode(id))?"Native feature":manual.Contains(ViRuntime.ModCode(id))?"Offline pack":direct.Contains(ViRuntime.ModCode(id))?"Download":"Unknown";
            var vehiclesOkay=false;
            try{vehiclesOkay=VehicleOverlay(root,gamePath,recipe);}catch(Exception){/* Invalid/missing selected game path means overlay is not prepared. */}
            for(int id=1;id<=ViRuntime.ModNames.Length;id++){
                string code=ViRuntime.ModCode(id),source=route(id);
                if(ViRuntime.ModRetired(id)){result[id]=new Installation("Removed","Retired","Historical slot retained only for safe migration. Use licensed route #211.",false);continue;}
                if(id==211){
                    bool installedPaid=false; try{installedPaid=ViRuntime.LicensedPersianHash(root,true)!=null;}catch(IOException){}catch(UnauthorizedAccessException){}
                    bool readyPaid=installedPaid&&current&&all("core2");
                    result[id]=new Installation(readyPaid?"Files present":installedPaid?"Incomplete":"Missing","Licensed local",
                        readyPaid?"PersianLingo local file and SHA-256 verified. Full bundle or licensed import.":installedPaid?"Prepare the current catalog and core2 runtime.":"Import fa_persian.asi from the official PersianLingo installer after license activation.",readyPaid);
                    continue;
                }
                if(id==4)continue;
                if(ViRuntime.ModBlocked(id)){result[id]=new Installation("Unsupported",source,"Official plugin initialization fails on VI/Suspect Native; author issue #8. Original personal-use download only; activation is blocked.",false);continue;}
                int needed,have;total.TryGetValue(code,out needed);present.TryGetValue(code,out have);
                var missingTip=source=="Native feature"?"Prepare the local catalog marker (no download).":source=="Offline pack"?"Import a compatible private offline pack.":"Open the download manager and prepare this ID.";
                if(needed==0){
                    result[id]=new Installation("Unknown",source,"No packaged catalog entries for this route.",false);continue;
                }
                if(have<needed){
                    result[id]=new Installation(have==0?"Missing":"Incomplete",source,have+" of "+needed+" route files found. "+missingTip,false);continue;
                }
                if(!current){
                    result[id]=new Installation("Catalog update",source,hasCatalog?"The local catalog must be upgraded before launch.":"The local catalog is missing. Re-run the mod installer.",false);continue;
                }
                if(id==13&&!vehiclesOkay){
                    result[id]=new Installation("Incomplete",source,"The separate Real Vehicles game overlay is missing. Import the matching private pack for the selected game.",false);continue;
                }
                if(source!="Native feature"&&id!=13&&id!=17&&!all(id>=49?"core2":"core")){
                    result[id]=new Installation("Incomplete",source,"Required VISE runtime files are missing. Prepare this route again.",false);continue;
                }
                result[id]=new Installation("Files present",source,source=="Native feature"?"Built into VI already; marker verified by the installer. No external plugin.":"All listed files and the local catalog are present. File integrity is checked by the installer and session staging.",true);
            }
        }catch(Exception ex){
            for(int id=1;id<=ViRuntime.ModNames.Length;id++){
                if(id==4)continue;
                string k=ViRuntime.ModCode(id);
                result[id]=new Installation("Unknown",native.Contains(k)?"Native feature":manual.Contains(k)?"Offline pack":direct.Contains(k)?"Download":"Unknown",
                    "Could not read the mod catalog: "+ex.Message,false);
            }
        }
        try{
            var issue=ViRuntime.TrainerProblem(Path.Combine(root,"bin"));
            result[4]=new Installation(issue==null?"Files present":"Missing","Download",issue??"Single-player trainer passed its local verification.",issue==null);
        }catch(Exception ex){result[4]=new Installation("Unknown","Download",ex.Message,false);}
        return result;
    }
}

internal sealed partial class ViLauncher {
    private sealed class ModToggle : CheckBox {
        protected override void OnPaint(PaintEventArgs e){
            if(Enabled){base.OnPaint(e);return;}
            using(var brush=new SolidBrush(Field))e.Graphics.FillRectangle(brush,ClientRectangle);
            TextRenderer.DrawText(e.Graphics,Text,Font,Rectangle.Inflate(ClientRectangle,-6,0),Muted,
                TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.NoPrefix);
        }
    }
    private readonly Button modsTab=MenuTab("Mods");
    private readonly Panel modsPage=SettingsPage();
    // Persist every route in a lightweight draft. Only the visible rows have
    // WinForms controls; switching categories must not recreate/reparent 844 controls.
    private readonly Dictionary<string,bool> modDraftSelections=new Dictionary<string,bool>();
    private readonly Dictionary<string,string> modDraftChords=new Dictionary<string,string>();
    private sealed class ModVisualRow {
        internal int Id;
        internal ModToggle Box;
        internal Button Chord;
        internal Label State,Action;
        internal Control[] Controls;
    }
    private readonly List<ModVisualRow> modRowPool=new List<ModVisualRow>();
    private readonly Dictionary<int,ModVisualRow> modRowsById=new Dictionary<int,ModVisualRow>();
    private bool modRowsBinding,modsDirty=true;
    // One actual combo editor, opened only for the selected shortcut cell.
    // The row face preserves the original dropdown affordance without 42 sets
    // of native ComboBox item handles and per-row owner-draw handlers.
    private ComboBox modChordEditor;
    private int modEditingId;
    private sealed class ModChordButton:Button {
        internal ModChordButton(){
            FlatStyle=FlatStyle.Flat;FlatAppearance.BorderSize=0;BackColor=Field;ForeColor=Foreground;
            TextAlign=ContentAlignment.MiddleLeft;UseMnemonic=false;AutoEllipsis=true;
            AccessibleRole=AccessibleRole.ComboBox;Cursor=Cursors.Hand;
            DoubleBuffered=true;
        }
        protected override void OnPaint(PaintEventArgs e){
            using(var brush=new SolidBrush(Field))e.Graphics.FillRectangle(brush,ClientRectangle);
            TextRenderer.DrawText(e.Graphics,Text,Font,new Rectangle(8,0,Math.Max(1,Width-28),Height),Foreground,
                TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.NoPrefix);
            int x=Width-13,y=Height/2;
            using(var pen=new Pen(Foreground,1.3f)){e.Graphics.DrawLine(pen,x-4,y-2,x,y+2);e.Graphics.DrawLine(pen,x,y+2,x+4,y-2);}
            if(Focused)ControlPaint.DrawFocusRectangle(e.Graphics,Rectangle.Inflate(ClientRectangle,-2,-2),Foreground,Field);
        }
    }
    private static readonly Option[] ModChordOptions=ViRuntime.ModBindings.Select(x=>new Option(PadTitle(x),x)).ToArray();
    private Dictionary<int,ViModBrowserCatalog.Installation> modInstall=new Dictionary<int,ViModBrowserCatalog.Installation>();
    private readonly TextBox modsSearch=new TextBox{Name="ModsSearch"};
    private readonly Dictionary<string,Button> modsCategoryTabs=new Dictionary<string,Button>(StringComparer.Ordinal);
    private string modsActiveCategory=ViModBrowserCatalog.BrowserCategories[0];
    private readonly Panel modsCategoryContent=SettingsPage();
    private Label modsCategoryTitle,modsSearchCaption;
    private readonly ComboBox modsFilter=Choice();
    private readonly Label modsSummary=Caption("");
    private readonly Label modsPageNumber=Caption("");
    private readonly Label modsDetail=new Label{AutoSize=false,Height=46,Dock=DockStyle.Top,ForeColor=Muted,UseMnemonic=false,AutoEllipsis=true,Margin=new Padding(0,2,0,4)};
    private readonly Label modsWarning=new Label{AutoSize=false,Height=38,Dock=DockStyle.Top,ForeColor=Accent,UseMnemonic=false,AutoEllipsis=true,Margin=Padding.Empty};
    private sealed class ModGridPanel : Panel {
        internal ModGridPanel(){DoubleBuffered=true;ResizeRedraw=true;BackColor=Color.Transparent;}
    }
    private readonly Panel modsResults=new ModGridPanel{Dock=DockStyle.Top,Height=24,Margin=Padding.Empty};
    private Label[] modGridHeaders;
    private readonly Label modsEmpty=Caption("No mods match these filters. Clear the search or choose another category.");
    private string modScannedPath;
    private DateTime modScanCompletedUtc=DateTime.MinValue;
    private Button modsPrevious,modsNext,modsRefresh,modsManageMatches,modsImportLicensed;
    private Process modsManager;
    private bool modsLoading,modsScanning,modsInitialized,modsRefreshPending,modsImporting;
    private int modsPageIndex,modsScanGeneration;
    private int[] modsMatches=new int[0],modsRendered=new int[0];
    private bool modsGridBuilt;
    private const int ModsPageLimit=10;
    private const int ModsCategoryLimit=60; // individual categories scroll; only huge lists page
    private int ModPageLimit{get{return modsActiveCategory=="all"?ModsPageLimit:ModsCategoryLimit;}}
    private static readonly Lazy<Dictionary<string,int[]>> SortedModCategories=new Lazy<Dictionary<string,int[]>>(()=>{
        var all=Enumerable.Range(1,ViRuntime.ModNames.Length).Where(i=>!ViRuntime.ModRetired(i))
            .OrderBy(i=>Array.IndexOf(ViModBrowserCatalog.BrowserCategories,ViModBrowserCatalog.BrowserCategory(i)))
            .ThenBy(i=>ViRuntime.ModNames[i-1],StringComparer.OrdinalIgnoreCase).ThenBy(i=>i).ToArray();
        var result=new Dictionary<string,int[]>(StringComparer.Ordinal){{"all",all}};
        foreach(string group in ViModBrowserCatalog.BrowserCategories)
            result[group]=all.Where(i=>ViModBrowserCatalog.BrowserCategory(i)==group).ToArray();
        return result;
    });
    private int[] ModsInCategory(string category){
        int[] ids;return SortedModCategories.Value.TryGetValue(category,out ids)?ids:new int[0];
    }
    private void SelectModCategory(string category){
        if(busy||!modsCategoryTabs.ContainsKey(category)||category==modsActiveCategory)return;
        modsLoading=true;
        try{
            modsActiveCategory=category;
            modsSearch.Clear();modsFilter.SelectedIndex=0;modsPageIndex=0;
            foreach(var pair in modsCategoryTabs)SelectTab(pair.Value,pair.Key==category);
        }finally{modsLoading=false;}
        RenderMods();
        if(modsCategoryContent.AutoScrollPosition!=Point.Empty)modsCategoryContent.AutoScrollPosition=Point.Empty;
    }
    private static string PadTitle(string s){
        return String.Join(" + ",s.Split('+').Where(x=>x.Length>0).Select(x=>Char.ToUpperInvariant(x[0])+x.Substring(1)));
    }
    private ViModBrowserCatalog.Installation InstallationOf(int id){
        ViModBrowserCatalog.Installation v;
        return modInstall.TryGetValue(id,out v)?v:new ViModBrowserCatalog.Installation("Checking","Unknown","Checking the local library...",false);
    }
    private void LoadMods(ViSettings settings){
        modsLoading=true;
        try {
            for(int i=1;i<=ViRuntime.ModNames.Length;i++){
                string k=ViRuntime.ModCode(i);
                modDraftSelections[k]=ViRuntime.ModOn(settings,i);
                modDraftChords[k]=ViRuntime.ModPad(settings,i);
            }
            trainerEnabled.Checked=ModSelected(4);
        } finally {modsLoading=false;}
        if(modsPage.Visible||modsGridBuilt)RenderMods();
    }
    private bool ModSelected(int id){bool on;return modDraftSelections.TryGetValue(ViRuntime.ModCode(id),out on)&&on;}
    private string ModBinding(int id){string value;return modDraftChords.TryGetValue(ViRuntime.ModCode(id),out value)?value:ViRuntime.ModDefaults[id-1];}
    private void SetDraftSelection(int id,bool on){
        modDraftSelections[ViRuntime.ModCode(id)]=on;
        if(id==4&&trainerEnabled.Checked!=on){
            bool old=modRowsBinding;modRowsBinding=true;
            try{trainerEnabled.Checked=on;}finally{modRowsBinding=old;}
        }
        UpdateModRow(id);
    }
    private void SetDraftChord(int id,string value){
        modDraftChords[ViRuntime.ModCode(id)]=value;
        UpdateModRow(id);
    }
    private void UpdateModRow(int id){
        ModVisualRow row;if(!modRowsById.TryGetValue(id,out row))return;
        var v=InstallationOf(id);bool on=ModSelected(id);
        string k=ViRuntime.ModCode(id);
        bool binding=modRowsBinding;modRowsBinding=true;
        try{
            row.Box.Checked=on;
            row.Box.Text=(on?"ON  ":"OFF ")+k+"  "+ViRuntime.ModNames[id-1];
            row.Box.Enabled=on||v.CanEnable;
            row.Box.BackColor=on?Accent:Field;
            row.Box.ForeColor=on?AccentInk:Foreground;
            row.State.Text=v.State+"\n"+v.Route;
            row.State.ForeColor=v.CanEnable?Color.FromArgb(188,244,215):Muted;
            row.Chord.Text=PadTitle(ModBinding(id));
            // Tooltips are assigned on demand when the cursor enters a row.
            // Registering hundreds of native tooltip windows on every switch is costly.
        }finally{modRowsBinding=binding;}
    }
    private void SetModTooltip(Control control,string tip){
        if(help.GetToolTip(control)!=tip)help.SetToolTip(control,tip);
    }
    private ModVisualRow CreateModVisualRow(int index){
        var row=new ModVisualRow();
        var box=new ModToggle{FlatStyle=FlatStyle.Flat,ForeColor=Foreground,Appearance=Appearance.Button,AutoSize=false,Dock=DockStyle.Fill,Height=37,AutoEllipsis=true};
        box.FlatAppearance.BorderColor=Border;box.FlatAppearance.CheckedBackColor=Accent;box.FlatAppearance.BorderSize=0;
        box.Margin=new Padding(0,1,8,2);box.TextAlign=ContentAlignment.MiddleLeft;
        var chord=new ModChordButton();
        chord.Anchor=AnchorStyles.Top|AnchorStyles.Left;chord.Margin=new Padding(0,2,0,2);
        var state=new Label{AutoSize=false,Dock=DockStyle.Fill,Height=37,TextAlign=ContentAlignment.MiddleLeft,Margin=new Padding(0,1,4,1),ForeColor=Muted,UseMnemonic=false,AutoEllipsis=true};
        var action=new Label{AutoSize=false,Height=37,Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,AutoEllipsis=true,Margin=new Padding(0,1,4,1),ForeColor=Muted,UseMnemonic=false};
        row.Box=box;row.Chord=chord;row.State=state;row.Action=action;row.Controls=new Control[]{box,state,action,chord};
        foreach(var ctrl in row.Controls){
            ctrl.Dock=DockStyle.None;ctrl.Anchor=AnchorStyles.Top|AnchorStyles.Left;
            ctrl.Enter+=(o,e)=>{if(!modRowsBinding&&row.Id>0)ShowModDetail(row.Id);};
            ctrl.MouseEnter+=(o,e)=>{
                if(modRowsBinding||row.Id<=0)return;
                ShowModDetail(row.Id);
                SetModTooltip(ctrl,ViModBrowserCatalog.Note(row.Id)+"\n"+InstallationOf(row.Id).Detail);
            };
        }
        box.CheckedChanged+=(o,e)=>{
            if(!modRowsBinding&&row.Id>0)SetDraftSelection(row.Id,box.Checked);
        };
        box.Click+=(o,e)=>{
            if(modRowsBinding||row.Id<=0)return;int id=row.Id;
            if(box.Checked){
                if(!InstallationOf(id).CanEnable){SetDraftSelection(id,false);SetModWarning(InstallationOf(id).Detail);RenderMods();return;}
                CheckDraftMods(ViRuntime.ModNames[id-1],()=>SetDraftSelection(id,false));
            }else{SetModWarning("");RenderMods();}
            ShowModDetail(id);
        };
        chord.Click+=(o,e)=>{if(!modRowsBinding&&row.Id>0)OpenModChordEditor(row.Id);};
        foreach(var c in row.Controls)c.Visible=false;
        modsResults.Controls.AddRange(row.Controls);
        return row;
    }
    private void CloseModChordEditor(bool restoreFocus){
        if(modChordEditor==null||modEditingId==0)return;
        int id=modEditingId;modEditingId=0;
        modChordEditor.DroppedDown=false;modChordEditor.Visible=false;
        ModVisualRow row;
        if(restoreFocus&&modRowsById.TryGetValue(id,out row)&&row.Chord.Visible)row.Chord.Focus();
    }
    private void OpenModChordEditor(int id){
        ModVisualRow row;if(busy||!modRowsById.TryGetValue(id,out row))return;
        CloseModChordEditor(false);
        if(modChordEditor==null){
            modChordEditor=Choice(ModChordOptions);modChordEditor.Name="ModsShortcutEditor";
            modChordEditor.Dock=DockStyle.None;modChordEditor.Anchor=AnchorStyles.Top|AnchorStyles.Left;
            modChordEditor.Visible=false;
            modChordEditor.SelectionChangeCommitted+=(o,e)=>{
                int edited=modEditingId;if(edited<=0)return;
                string old=ModBinding(edited),value=Value(modChordEditor);
                CloseModChordEditor(true);
                if(value==null)return;
                SetDraftChord(edited,value);
                CheckDraftMods(ViRuntime.ModNames[edited-1],()=>SetDraftChord(edited,old));
                ShowModDetail(edited);
            };
            modChordEditor.DropDownClosed+=(o,e)=>CloseModChordEditor(true);
            modsResults.Controls.Add(modChordEditor);
        }
        modEditingId=id;SelectValue(modChordEditor,ModBinding(id));
        modChordEditor.AccessibleName=ViRuntime.ModNames[id-1]+" shortcut";
        modChordEditor.Bounds=row.Chord.Bounds;modChordEditor.BringToFront();
        modChordEditor.Visible=true;modChordEditor.Focus();modChordEditor.DroppedDown=true;
    }
    private void LayoutModGrid(){
        if(modGridHeaders==null)return;
        int width=Math.Max(4,modsResults.ClientSize.Width);
        int[] edge={0,(int)(width*.36),(int)(width*.57),(int)(width*.76),width};
        for(int col=0;col<4;col++)modGridHeaders[col].Bounds=new Rectangle(edge[col],0,Math.Max(1,edge[col+1]-edge[col]-8),24);
        for(int i=0;i<modRowPool.Count;i++){
            var row=modRowPool[i];if(row.Id<=0)continue;
            int y=24+i*40;
            for(int col=0;col<4;col++){
                int gap=col==3?0:8;
                row.Controls[col].Bounds=new Rectangle(edge[col],y+1,Math.Max(1,edge[col+1]-edge[col]-gap),37);
            }
        }
        ModVisualRow edit;
        if(modEditingId>0&&modRowsById.TryGetValue(modEditingId,out edit))modChordEditor.Bounds=edit.Chord.Bounds;
    }
    private void BindModRows(int[] shown){
        // Suspend the entire AutoSize ancestor chain once. Rows stay in their
        // original cells and are rebound rather than detached/reattached.
        CloseModChordEditor(false);
        var layouts=new List<Control>();
        for(Control parent=modsResults;parent!=null&&parent!=this;parent=parent.Parent){layouts.Add(parent);parent.SuspendLayout();}
        modRowsBinding=true;
        try{
            if(!modsGridBuilt){
                string[] headers={"Mod / next launch","Library status","Shortcut action","Controller shortcut"};
                modGridHeaders=headers.Select(name=>new Label{Text=name,AutoSize=false,ForeColor=Muted,TextAlign=ContentAlignment.MiddleLeft,UseMnemonic=false}).ToArray();
                modsResults.Controls.AddRange(modGridHeaders);
                modsResults.Resize+=(o,e)=>{if(!modRowsBinding)LayoutModGrid();};
            }
            while(modRowPool.Count<shown.Length)modRowPool.Add(CreateModVisualRow(modRowPool.Count));
            modRowsById.Clear();
            for(int i=0;i<modRowPool.Count;i++){
                var row=modRowPool[i];int id=i<shown.Length?shown[i]:0;
                if(id==0){row.Id=0;foreach(var c in row.Controls){c.Tag=null;c.Visible=false;}continue;}
                if(row.Id!=id){
                    row.Id=id;string k=ViRuntime.ModCode(id),name=ViRuntime.ModNames[id-1];
                    row.Box.Name="Mod"+k;row.Box.AccessibleName=name+" enable for next launch";
                    row.Chord.Name="Pad"+k;row.Chord.AccessibleName=name+" shortcut";
                    row.State.Name="ModStatus"+k;row.Action.Text=ViModBrowserCatalog.Action(id);
                    foreach(var c in row.Controls){c.Tag=id;if(!String.IsNullOrEmpty(help.GetToolTip(c)))help.SetToolTip(c,null);}
                }
                modRowsById.Add(id,row);
                UpdateModRow(id);
                foreach(var c in row.Controls)c.Visible=true;
            }
            modsResults.Height=24+shown.Length*40;
            LayoutModGrid();
            modsResults.Visible=shown.Length>0;modsEmpty.Visible=shown.Length==0;
        }finally{
            modRowsBinding=false;
            for(int i=0;i<layouts.Count;i++)layouts[i].ResumeLayout(false);
            modsCategoryContent.PerformLayout();
            modsResults.Invalidate();
        }
    }
    private void ShowModDetail(int id){
        var v=InstallationOf(id);
        modsDetail.Text=ViRuntime.ModCode(id)+"  "+ViRuntime.ModNames[id-1]+"  |  "+ViModBrowserCatalog.BrowserCategory(id)
            +"  |  "+v.State+" / "+v.Route+"\n"+ViModBrowserCatalog.Note(id)+"  "+v.Detail;
        SetModTooltip(modsDetail,modsDetail.Text);
    }
    private bool MatchesMod(int id,string filter,string query,string[] words,int requestedId){
        var v=InstallationOf(id);
        switch(filter){
            case "enabled":if(!ModSelected(id))return false;break;
            case "ready":if(!v.CanEnable)return false;break;
            case "missing":if(v.CanEnable||v.State=="Checking")return false;break;
            case "download":if(v.Route!="Download"&&v.Route!="Author download only")return false;break;
            case "offline":if(v.Route!="Offline pack")return false;break;
            case "licensed":if(v.Route!="Licensed local")return false;break;
            case "native":if(v.Route!="Native feature")return false;break;
            case "unsupported":if(v.State!="Unsupported")return false;break;
            case "attention":if(!ModSelected(id)||v.CanEnable||v.State=="Checking")return false;break;
        }
        if(query.Length==0)return true;
        if(requestedId>=0)return requestedId==id;
        string haystack=ViRuntime.ModCode(id)+" "+ViRuntime.ModNames[id-1]+" "+ViModBrowserCatalog.BrowserCategory(id)+" "+ViModBrowserCatalog.Action(id)
            +" "+ViModBrowserCatalog.Note(id)+" "+v.State+" "+v.Route+" "+PadTitle(ModBinding(id));
        return words.All(word=>haystack.IndexOf(word,StringComparison.OrdinalIgnoreCase)>=0);
    }
    private void ChangeModFilter(){
        if(modsLoading||!modsInitialized)return;
        modsPageIndex=0;RenderMods();
    }
    private void RenderMods(){
        if(!modsInitialized||modsLoading)return;
        modsDirty=false;
        modsCategoryContent.SuspendLayout();
        try{
        // Read the native search/filter controls only once. With an empty
        // query there is no need to build hundreds of search strings.
        string filter=Value(modsFilter),query=modsSearch.Text.Trim();
        int requestedId;if(!Int32.TryParse(query.TrimStart('#'),out requestedId))requestedId=-1;
        var words=query.Split(new[]{' ','\t'},StringSplitOptions.RemoveEmptyEntries);
        modsMatches=ModsInCategory(modsActiveCategory).Where(i=>MatchesMod(i,filter,query,words,requestedId)).ToArray();
        int pageLimit=ModPageLimit;
        int pages=Math.Max(1,(modsMatches.Length+pageLimit-1)/pageLimit);
        modsPageIndex=Math.Max(0,Math.Min(pages-1,modsPageIndex));
        var shown=modsMatches.Skip(modsPageIndex*pageLimit).Take(pageLimit).ToArray();
        if(!modsGridBuilt||!shown.SequenceEqual(modsRendered)){
            BindModRows(shown);modsRendered=shown;modsGridBuilt=true;
        }else{
            foreach(int id in shown)UpdateModRow(id);
        }
        var categoryIds=ModsInCategory(modsActiveCategory);
        int count=categoryIds.Count(ModSelected);
        int total=ModsInCategory("all").Count(ModSelected);
        int ready=categoryIds.Count(i=>InstallationOf(i).CanEnable);
        int attention=categoryIds.Count(i=>ModSelected(i)&&!InstallationOf(i).CanEnable&&InstallationOf(i).State!="Checking");
        modsCategoryTitle.Text=modsActiveCategory=="all"?"All mods":modsActiveCategory;
        modsSearchCaption.Text=modsActiveCategory=="all"?"Search all mods":"Search this category";
        modsSummary.Text=count+" enabled in this tab  |  "+total+" enabled total  |  "+(modsScanning||modInstall.Count==0?"checking installation...":ready+" files present")+
            (attention>0?"  |  "+attention+" selected need preparation":"");
        modsPageNumber.Text=modsMatches.Length+" / "+categoryIds.Length+" mods"+(pages>1?"  |  Page "+(modsPageIndex+1)+" / "+pages:"");
        modsPrevious.Visible=modsNext.Visible=pages>1;
        modsPrevious.Enabled=modsPageIndex>0;modsNext.Enabled=modsPageIndex+1<pages;
        modsManageMatches.Enabled=modsMatches.Any(id=>id!=211)&&modsManager==null&&!modsImporting;
        if(modsImportLicensed!=null)modsImportLicensed.Enabled=modsManager==null&&!modsImporting;
        if(modsMatches.Length>0)ShowModDetail(modsMatches[modsPageIndex*pageLimit]);
        else modsDetail.Text="No matching mods.";
        }finally{modsCategoryContent.ResumeLayout(true);}
    }
    private void SetModWarning(string message){
        string previous=modsWarning.Text;modsWarning.Text=message;modsWarning.Visible=message.Length!=0;
        help.SetToolTip(modsWarning,message);
        if(message.Length!=0)status.Text=message;else if(!String.IsNullOrEmpty(previous)&&status.Text==previous)status.Text="Mod draft updated. Save or Play to apply.";
    }
    private void CheckDraftMods(string changed,Action undo){
        if(modsLoading)return;
        try{
            ViRuntime.ValidateMods(ReadSettings());
            SetModWarning("");
        }catch(Exception ex){
            undo();SetModWarning(changed+": "+ex.Message);
        }
        RenderMods();
    }
    private void EnsureModLibrary(){
        if(modsScanning||(modInstall.Count>0&&String.Equals(modScannedPath,game.Text.Trim(),StringComparison.OrdinalIgnoreCase)
            &&DateTime.UtcNow-modScanCompletedUtc<TimeSpan.FromMinutes(1))){
            if(!modsGridBuilt||modsDirty)RenderMods();
            return;
        }
        RefreshModLibrary();
    }
    private void RefreshModLibrary(){
        if(IsDisposed||Disposing||!IsHandleCreated||!modsInitialized)return;
        if(modsScanning){modsRefreshPending=true;return;}
        modsScanning=true;modsRefresh.Enabled=false;RenderMods();
        int generation=++modsScanGeneration;
        string root=AppDomain.CurrentDomain.BaseDirectory,path=game.Text.Trim();
        // Never run a WinForms continuation on the thread pool if the form
        // closes or its synchronization context disappears during scanning.
        System.Threading.Tasks.Task.Run(()=>ViModBrowserCatalog.Inspect(root,path)).ContinueWith(task=>{
            var error=task.Exception; // observe failures even after window close
            try{
                if(IsDisposed||Disposing||!IsHandleCreated)return;
                BeginInvoke(new Action(()=>{
                    if(IsDisposed||Disposing||generation!=modsScanGeneration)return;
                    try{
                        if(error!=null){SetModWarning("Mod library scan failed: "+error.GetBaseException().Message);}
                        else if(!task.IsCanceled){
                            if(!String.Equals(path,game.Text.Trim(),StringComparison.OrdinalIgnoreCase))modsRefreshPending=true;
                            else{modInstall=task.Result;modScannedPath=path;modScanCompletedUtc=DateTime.UtcNow;}
                        }
                    }finally{
                        modsScanning=false;modsRefresh.Enabled=true;RenderMods();
                        if(modsRefreshPending){modsRefreshPending=false;RefreshModLibrary();}
                    }
                }));
            }catch(InvalidOperationException){/* window handle closed before dispatch */}
        },System.Threading.Tasks.TaskScheduler.Default);
    }
    private void ManageMods(string ids){
        if(busy||modsManager!=null||modsImporting)return;
        try {
            var manager=ViRuntime.OpenModManager(ids,game.Text.Trim());
            if(manager==null)return;
            modsManager=manager;modsManageMatches.Enabled=false;
            manager.Exited+=(o,e)=>{
                try{BeginInvoke(new Action(()=>{
                    if(IsDisposed)return;
                    modsManager=null;RefreshTrainer();RefreshModLibrary();
                    status.Text="Mod manager closed. Refreshing local mod files; no selection was changed.";
                }));}catch(InvalidOperationException){}finally{manager.Dispose();}
            };
            manager.EnableRaisingEvents=true;
        }catch(Exception ex){modsManager=null;ShowError(ex);}
    }
    private async void ImportLicensedPersian(){
        if(busy||modsManager!=null||modsImporting)return;
        string selected;
        using(var dialog=new OpenFileDialog()){
            dialog.Title="Select your officially activated PersianLingo fa_persian.asi";
            dialog.Filter="PersianLingo ASI (fa_persian.asi)|fa_persian.asi";
            dialog.CheckFileExists=true;
            if(dialog.ShowDialog(this)!=DialogResult.OK)return;
            selected=dialog.FileName;
        }
        modsImporting=true;
        SetBusy(true);
        if(modsImportLicensed!=null)modsImportLicensed.Enabled=false;
        if(modsManageMatches!=null)modsManageMatches.Enabled=false;
        status.Text="Verifying and importing licensed PersianLingo...";
        try{
            string root=AppDomain.CurrentDomain.BaseDirectory;
            string script=ViRuntime.LocalPath(Path.Combine(root,"VI-Install-Mods.py"));
            string args=ViRuntime.Quote(script)+" --target "+ViRuntime.Quote(root)+" --import-licensed-persian "+ViRuntime.Quote(selected);
            await System.Threading.Tasks.Task.Run(()=>{
                var start=new ProcessStartInfo("py.exe","-3 "+args){UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true,WorkingDirectory=root};
                Process process;
                try{process=Process.Start(start);}catch(System.ComponentModel.Win32Exception){start.FileName="python.exe";start.Arguments=args;process=Process.Start(start);}
                using(process){
                    var output=process.StandardOutput.ReadToEndAsync();
                    var error=process.StandardError.ReadToEndAsync();
                    process.WaitForExit();
                    System.Threading.Tasks.Task.WaitAll(output,error);
                    if(process.ExitCode!=0)throw new IOException(error.Result.Trim().Length==0?output.Result.Trim():error.Result.Trim());
                }
            });
            if(!IsDisposed){RefreshModLibrary();status.Text="Licensed PersianLingo local import complete. Select mod 211 on next launch.";}
        }catch(Exception ex){if(!IsDisposed&&!Disposing)ShowError(ex);}
        finally{
            modsImporting=false;
            if(!IsDisposed&&!Disposing){SetBusy(false);RenderMods();if(closeWhenFinished)Close();}
        }
    }
    private void BuildModsPage(ViSettings settings){
        modsLoading=true;
        // Main Mods tab stays in the navigation; this strip is pinned above a
        // separately scrolling category body, just like Graphics sub-tabs.
        modsPage.AutoScroll=false;
        var tabs=ButtonRow();
        tabs.Name="ModsCategoryTabs";tabs.AccessibleName="Mod category tabs";
        tabs.Padding=new Padding(18,3,18,0);tabs.WrapContents=true;
        for(int i=0;i<ViModBrowserCatalog.BrowserCategories.Length;i++){
            string group=ViModBrowserCatalog.BrowserCategories[i];
            int count=ModsInCategory(group).Length;if(count==0)continue;
            var button=MenuTab(ViModBrowserCatalog.BrowserTabLabels[i]+" ("+count+")");
            button.Name="ModsCategory"+i;button.AccessibleName=group+" ("+count+" mods)";
            button.Click+=(o,e)=>SelectModCategory(group);tabs.Controls.Add(button);modsCategoryTabs.Add(group,button);
            SelectTab(button,group==modsActiveCategory);
        }
        var all=MenuTab("All mods ("+ModsInCategory("all").Length+")");
        all.Name="ModsCategoryAll";all.AccessibleName="All mods / global search";
        all.Click+=(o,e)=>SelectModCategory("all");tabs.Controls.Add(all);modsCategoryTabs.Add("all",all);SelectTab(all,false);
        modsCategoryContent.Visible=true;modsPage.Controls.Add(modsCategoryContent);modsPage.Controls.Add(tabs);
        var outer=PageList(modsCategoryContent);
        var body=Section(modsActiveCategory);modsCategoryTitle=(Label)body.Controls[0];modsCategoryTitle.Name="ModsCategoryTitle";
        body.Controls.Add(Caption("Choose a category above. Select Save / Play to apply changes for the next launch."),0,1);
        body.Controls.Add(modsSummary,0,2);
        var filters=Grid(2);
        foreach(float w in new[]{64f,36f})filters.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,w));
        StylePath(modsSearch,"Search mods");
        modsFilter.Name="ModsFilter";modsFilter.AccessibleName="Filter mods";
        modsFilter.Items.AddRange(new[]{new Option("All mods","all"),new Option("Enabled (next launch)","enabled"),
            new Option("Files present","ready"),new Option("Needs preparation","missing"),new Option("Download routes","download"),
            new Option("Private offline routes","offline"),new Option("Native features","native"),new Option("Unsupported on VI","unsupported"),new Option("Selected, needs preparation","attention"),new Option("Licensed local","licensed")});
        modsFilter.SelectedIndex=0;
        modsSearchCaption=Caption("Search this category");
        filters.Controls.Add(modsSearchCaption,0,0);filters.Controls.Add(Caption("Status / route filter"),1,0);
        filters.Controls.Add(modsSearch,0,1);filters.Controls.Add(modsFilter,1,1);
        body.Controls.Add(filters,0,3);
        modsSearch.TextChanged+=(o,e)=>ChangeModFilter();
        modsFilter.SelectedIndexChanged+=(o,e)=>ChangeModFilter();
        var manage=ButtonRow();manage.WrapContents=true;
        AddAction(manage,"Download / Offline Mods...",()=>ManageMods("all"));
        modsImportLicensed=AddAction(manage,"Import licensed Persian...",ImportLicensedPersian);
        modsManageMatches=AddAction(manage,"Manage matches...",()=>ManageMods(String.Join(",",modsMatches.Where(i=>i!=211).OrderBy(i=>i).Select(ViRuntime.ModCode))));
        modsManageMatches.Name="ModsManageMatches";help.SetToolTip(modsManageMatches,"Open the official installer with every matching route ID prefilled (not enabled automatically).");
        modsRefresh=AddAction(manage,"Refresh library",RefreshModLibrary);modsRefresh.Name="ModsRefresh";
        AddAction(manage,"Clear filters",()=>{modsLoading=true;modsSearch.Clear();modsFilter.SelectedIndex=0;modsLoading=false;ChangeModFilter();});
        body.Controls.Add(manage,0,4);
        var paging=ButtonRow();paging.WrapContents=true;
        modsPrevious=AddAction(paging,"Previous",()=>{modsPageIndex--;RenderMods();});
        modsNext=AddAction(paging,"Next",()=>{modsPageIndex++;RenderMods();});
        modsPrevious.Name="ModsPrevious";modsNext.Name="ModsNext";modsPageNumber.Name="ModsPageNumber";
        modsPageNumber.Margin=new Padding(4,11,0,0);paging.Controls.Add(modsPageNumber);
        body.Controls.Add(paging,0,5);
        var resultsBody=Grid(1);resultsBody.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        resultsBody.Controls.Add(modsResults,0,0);resultsBody.Controls.Add(modsEmpty,0,1);
        modsEmpty.Visible=false;body.Controls.Add(resultsBody,0,8);
        modsDetail.Name="ModsDetail";modsWarning.Name="ModsWarning";modsWarning.Visible=false;
        body.Controls.Add(modsDetail,0,6);body.Controls.Add(modsWarning,0,7);
        body.Controls.Add(Caption("Library status checks file presence. Full integrity is verified during install/staging; no mods are downloaded or enabled automatically."),0,9);
        var tools=ButtonRow();tools.WrapContents=true;
        AddAction(tools,"All mods off (global)",()=>{
            modsLoading=true;
            foreach(var key in modDraftSelections.Keys.ToArray())modDraftSelections[key]=false;
            trainerEnabled.Checked=false;modsLoading=false;SetModWarning("");RenderMods();
        });
        AddAction(tools,"Reset all shortcuts",()=>{
            modsLoading=true;
            for(int i=1;i<=ViRuntime.ModNames.Length;i++){
                modDraftChords[ViRuntime.ModCode(i)]=ViRuntime.ModDefaults[i-1];
            }
            modsLoading=false;SetModWarning("");RenderMods();
        });
        AddAction(tools,"Validate selection",()=>{
            try{ViRuntime.ValidateMods(ReadSettings());SetModWarning("No conflicting selections or shortcuts.");}
            catch(Exception ex){SetModWarning(ex.Message);}
            help.SetToolTip(modsWarning,modsWarning.Text);
        });
        AddAction(tools,"Radio folder",()=>{
            try{
                var dir=ViRuntime.LocalPath(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","VI-Mods",
                    Enumerable.Range(49,Math.Max(0,ViRuntime.ModNames.Length-48)).Any(ModSelected)?"play122":"play","plugins","stations"));
                Directory.CreateDirectory(dir);Process.Start(new ProcessStartInfo(dir){UseShellExecute=true});
            }catch(Exception ex){ShowError(ex);}
        });
        body.Controls.Add(tools,0,10);
        body.Controls.Add(Caption("Next launch shortcuts toggle the route for the next run. Menu shortcuts require the mod to be active. Create = Xbox View."),0,11);
        outer.Controls.Add(body,0,0);
        trainerEnabled.CheckedChanged+=(o,e)=>{
            modDraftSelections["04"]=trainerEnabled.Checked;modsDirty=true;
            if(!modsLoading&&modsInitialized&&modsPage.Visible&&!modRowsBinding)RenderMods();
        };
        modsPage.VisibleChanged+=(o,e)=>{
            if(modsPage.Visible&&modsInitialized)EnsureModLibrary();
        };
        modsLoading=false;modsInitialized=true;LoadMods(settings);
    }
}
