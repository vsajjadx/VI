using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;

internal static class InGameModsHarness {
    private static void Check(bool condition, string name) {
        if(!condition)throw new Exception(name);
        Console.WriteLine("PASS " + name);
    }

    private static Dictionary<int,string[]> Parse(string manifest) {
        return manifest.Split('\n').Select(row=>row.Split('\t')).ToDictionary(row=>Int32.Parse(row[0],CultureInfo.InvariantCulture));
    }

    private static bool Conflicts(Dictionary<int,string[]> rows, int a, int b) {
        return rows[a][8].Split(',').Contains(b.ToString(CultureInfo.InvariantCulture));
    }

    public static void Main() {
        var s=new ViSettings{
            ModChords=new Dictionary<string,string>{{"113","r1+dpad-up"}},
            Mods=new Dictionary<string,bool>{{"113",true}},
            MenyooEnabled=false,
            Framegen=2
        };
        var rows=Parse(ViRuntime.BuildInGameMods(s,id=>id!=111,id=>id==111));
        Check(rows.Count==ViRuntime.ModNames.Length-1 && !rows.ContainsKey(210) && rows.All(pair=>pair.Value.Length==12 && pair.Value[10]==ViModBrowserCatalog.Note(pair.Key)),"Every supported ID has a well-formed manifest row");
        Check(rows.All(pair=>pair.Value[1]==ViRuntime.ModNames[pair.Key-1] && pair.Value[2]==ViModBrowserCatalog.Category(pair.Key)),
            "Native browser and launcher share names and category taxonomy");
        Check(rows[113][4]=="1" && rows[113][6]=="r1+dpad-up" && rows[4][4]=="0","Active settings and controller shortcut passed through");
        Check(rows[111][3]=="0" && rows[111][5]=="1" && rows[76][9]=="1","Offline and unavailable status plus frame generation guard");
        Check(rows[208][3]=="0","Incompatible Quicksilver cannot be enabled even if its archive is present");
        foreach(var pair in ViRuntime.ModConflictPairs) {
            if(!rows.ContainsKey(pair[0])||!rows.ContainsKey(pair[1]))continue;
            Check(Conflicts(rows,pair[0],pair[1]) && Conflicts(rows,pair[1],pair[0]),"Bidirectional shared conflict "+pair[0]+"/"+pair[1]);
        }
        foreach(var pair in ViRuntime.ModDependencyPairs) {
            Check(rows[pair[0]][11].Split(',').Contains(pair[1].ToString(CultureInfo.InvariantCulture)),
                "Shared prerequisite "+pair[0]+" needs "+pair[1]);
        }
        foreach(int isolated in new[]{13,17}) {
            Check(rows.Keys.Where(id=>id!=isolated && id!=4).All(id=>Conflicts(rows,isolated,id) && Conflicts(rows,id,isolated)),
                "Isolated engine session "+isolated+" conflicts with all other ordinary mods");
            Check(!Conflicts(rows,isolated,4),"Trainer can coexist with isolated engine "+isolated);
        }

        // The actual launcher export works even if the fixture does not yet have mod files installed.
        s.Framegen=0;s.Mods.Clear();s.ModChords.Clear();
        var start=new ProcessStartInfo("fixture.exe"){UseShellExecute=false};
        ViRuntime.ExportInGameMods(s,start);
        string manifest=start.EnvironmentVariables["VI_MOD_MENU_V1"];
        int chunks=Int32.Parse(start.EnvironmentVariables["VI_MOD_MENU_CHUNKS"],CultureInfo.InvariantCulture);
        for(int i=1;i<chunks;i++)manifest+="\n"+start.EnvironmentVariables["VI_MOD_MENU_V1_"+i.ToString(CultureInfo.InvariantCulture)];
        rows=Parse(manifest);
        Check(rows.Count==ViRuntime.ModNames.Length-1 && !rows.ContainsKey(210) && rows.All(pair=>pair.Value[4]=="0" && pair.Value[9]=="0"),"No-mod sessions can browse complete catalog");
        string expected=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","VI-Mods","pending");
        Check(String.Equals(Path.GetFullPath(start.EnvironmentVariables["VI_MOD_PENDING"]),Path.GetFullPath(expected),StringComparison.OrdinalIgnoreCase),
            "Exported pending folder is this launcher's own local installation");
        string selection=Path.Combine(Path.GetDirectoryName(expected),"selection-v1.txt");
        Check(start.EnvironmentVariables["VI_MOD_SELECTION"]==selection && File.Exists(selection),"Launcher exports local selection sidecar");
        var saved=File.ReadAllLines(selection);
        Check(saved.Length==3 && saved[0]=="VI-MOD-SELECTION-1" && saved[1]=="0" && saved[2].Length==ViRuntime.ModNames.Length && saved[2].All(c=>c=='0'),
            "Sidecar version, frame generation and all-off IDs published atomically");
        s.Mods["113"]=true;s.Framegen=2;
        Check(ViRuntime.PublishInGameSelections(s),"A later launcher Save can publish new next-session choices");
        saved=File.ReadAllLines(selection);
        Check(saved[1]=="1" && saved[2][112]=='1' && saved[2].Count(c=>c=='1')==1 && rows[113][4]=="0",
            "Saved choice changes without mutating original running manifest");
        s.Mods.Clear();s.Framegen=0;

        Directory.CreateDirectory(expected);
        int future=ViRuntime.ModNames.Length;
        File.WriteAllText(Path.Combine(expected,future.ToString("00",CultureInfo.InvariantCulture)+".txt"),"1");
        File.WriteAllText(Path.Combine(expected,"04.txt"),"1");
        File.WriteAllText(Path.Combine(expected,"111.txt"),"invalid");
        var read=typeof(ViRuntime).GetMethod("ReadModChanges",BindingFlags.Static|BindingFlags.NonPublic);
        read.Invoke(null,new object[]{s});
        Check(ViRuntime.ModOn(s,future) && !ViRuntime.ModOn(s,4) && !ViRuntime.ModOn(s,111),
            "Launcher reads native queued changes, keeps trainer launcher-only, ignores invalid request");
        var complete=typeof(ViRuntime).GetMethod("CompleteModChanges",BindingFlags.Static|BindingFlags.NonPublic);
        complete.Invoke(null,new object[]{s});
        Check(!Directory.EnumerateFiles(expected,"*.txt").Any(),"Launcher clears consumed pending request files");
        string race=Path.Combine(expected,"08.txt");
        File.WriteAllText(race,"1");read.Invoke(null,new object[]{s});
        Check(ViRuntime.ModOn(s,8),"Read initial queued change");
        System.Threading.Thread.Sleep(20);File.WriteAllText(race,"0");
        complete.Invoke(null,new object[]{s});
        Check(File.Exists(race)&&File.ReadAllText(race)=="0","Save preserves a newer conflicting queued change");
        read.Invoke(null,new object[]{s});Check(!ViRuntime.ModOn(s,8),"Next load sees newer pending choice");
        complete.Invoke(null,new object[]{s});Check(!File.Exists(race),"Newer request consumed only after reading it");
        Console.WriteLine("INGAME_MODS_TESTS_OK");
    }
}
