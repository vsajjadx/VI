using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Globalization;

// Launch-time read-only catalog for the native F1 Mods page. Files present is a hint;
// ConfigureMods still performs the full verified staging, conflict and compatibility checks.
internal static partial class ViRuntime {
    private static string ModMenuField(string value, string fallback) {
        string clean = new string((value ?? "").Select(c => Char.IsControl(c) ? ' ' : c).ToArray()).Trim();
        return clean.Length == 0 ? fallback : clean;
    }

    internal static string BuildInGameMods(ViSettings s, Func<int,bool> installed, Func<int,bool> offline) {
        var ids = Enumerable.Range(1, ModNames.Length).Where(id=>!ModRetired(id)).ToArray();
        var rows = new List<string>(ids.Length);
        foreach(int id in ids) {
            var conflicts = new SortedSet<int>();
            foreach(var pair in ModConflictPairs) {
                if(pair[0] == id && ids.Contains(pair[1])) conflicts.Add(pair[1]);
                if(pair[1] == id && ids.Contains(pair[0])) conflicts.Add(pair[0]);
            }
            // These two isolated session types cannot mix with any mod except VI Trainer.
            if(id != 4) {
                if(id == 13 || id == 17) {
                    foreach(int other in ids) if(other != id && other != 4) conflicts.Add(other);
                } else {
                    if(ids.Contains(13)) conflicts.Add(13);
                    if(ids.Contains(17)) conflicts.Add(17);
                }
            }
            rows.Add(String.Join("\t",new[]{
                id.ToString("00", CultureInfo.InvariantCulture),
                ModMenuField(ModNames[id-1],"Unknown mod"),
                ModMenuField(ViModBrowserCatalog.Category(id),"Other / new"),
                installed(id) && !ModBlocked(id) ? "1" : "0",
                ModOn(s,id) ? "1" : "0",
                offline(id) ? "1" : "0",
                ModMenuField(ModPad(s,id),"off"),
                ModMenuField(ViModBrowserCatalog.Action(id),"Next launch"),
                String.Join(",", conflicts.Select(i => i.ToString(CultureInfo.InvariantCulture))),
                id==76 && s.Framegen>0 ? "1" : "0",
                ModMenuField(ViModBrowserCatalog.Note(id),"See MODS.md for details."),
                String.Join(",", ModDependencyPairs.Where(pair=>pair[0]==id && ids.Contains(pair[1])).Select(pair=>pair[1]).Distinct().OrderBy(n=>n).Select(n=>n.ToString(CultureInfo.InvariantCulture)))
            }));
        }
        return String.Join("\n",rows);
    }

    internal static bool PublishInGameSelections(ViSettings s) {
        try {
            string path=LocalPath(Path.Combine(ModHome,"selection-v1.txt"));
            string bits=String.Concat(Enumerable.Range(1,ModNames.Length).Select(id=>ModOn(s,id)?"1":"0"));
            WriteAtomic(path,"VI-MOD-SELECTION-1\n"+(s.Framegen>0?"1":"0")+"\n"+bits+"\n");
            return true;
        } catch(IOException error) { Trace.WriteLine("Could not publish VI mod browser selection: "+error.Message); }
          catch(UnauthorizedAccessException error) { Trace.WriteLine("Could not publish VI mod browser selection: "+error.Message); }
        return false;
    }

    internal static void ExportInGameMods(ViSettings s, ProcessStartInfo start) {
        var root = AppDomain.CurrentDomain.BaseDirectory;
        bool published=PublishInGameSelections(s);
        start.EnvironmentVariables["VI_MOD_SELECTION"]=published ? Path.Combine(ModHome,"selection-v1.txt") : "";
        // Never fail playback merely because the browser's read-only availability scan failed.
        Dictionary<int,ViModBrowserCatalog.Installation> installation = null;
        try { installation = ViModBrowserCatalog.Inspect(root,s.GamePath); }
        catch(IOException) {}
        catch(UnauthorizedAccessException) {}
        catch(ArgumentException) {}
        catch(InvalidOperationException) {}
        Func<int,ViModBrowserCatalog.Installation> of = id => {
            ViModBrowserCatalog.Installation info;
            return installation!=null && installation.TryGetValue(id,out info) ? info : null;
        };
        string text = BuildInGameMods(s,
            id => { var info = of(id); return info!=null && info.CanEnable; },
            id => { var info = of(id); return info!=null && info.Route=="Offline pack"; });
        try { start.EnvironmentVariables["VI_MOD_PENDING"] = LocalPath(Path.Combine(root,"bin","VI-Mods","pending")); }
        catch(IOException) { start.EnvironmentVariables["VI_MOD_PENDING"] = ""; }
        catch(UnauthorizedAccessException) { start.EnvironmentVariables["VI_MOD_PENDING"] = ""; }
        // Windows limits a single env variable to 32767 characters. Current catalog fits in one;
        // chunk future larger catalogs on line boundaries without imposing a fixed mod count.
        const int limit = 24000;
        var chunks = new List<string>();
        var chunk = new System.Text.StringBuilder();
        foreach(string row in text.Split('\n')) {
            if(chunk.Length>0 && chunk.Length+1+row.Length>limit) {
                chunks.Add(chunk.ToString()); chunk.Length=0;
            }
            if(chunk.Length>0) chunk.Append('\n');
            chunk.Append(row);
        }
        if(chunk.Length>0) chunks.Add(chunk.ToString());
        start.EnvironmentVariables["VI_MOD_MENU_V1"] = chunks.Count>0 ? chunks[0] : "";
        start.EnvironmentVariables["VI_MOD_MENU_CHUNKS"] = chunks.Count.ToString(CultureInfo.InvariantCulture);
        for(int i=1;i<chunks.Count;i++)
            start.EnvironmentVariables["VI_MOD_MENU_V1_"+i.ToString(CultureInfo.InvariantCulture)] = chunks[i];
    }
}
