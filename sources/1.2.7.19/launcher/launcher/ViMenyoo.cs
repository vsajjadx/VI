using System;
using System.Collections.Generic;
using System.Text;
using System.Text.RegularExpressions;
using System.Drawing;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Security.Cryptography;
using System.Threading.Tasks;
using System.Windows.Forms;

internal static partial class ViRuntime
{
    internal const string TrainerZip = "Menyoo-DX12-v4.3.2-Windows-x64.zip";
    private const string LegacyTrainerZip = "Menyoo-DX12-v4.1.0-Windows-x64.zip";
    private const string CurrentArchiveHash = "620E80F544AD0FCFAA282D35F8E83B953D7E61D698A405AD602A62ECBEBA3722";
    private const string ArchiveHash = "C9B9ACE451625317C0C6F562290246F4B72B9CB0573E951F7CEC2DA9895D0C1F";
    private const string TrainerHash = "FDE476720C90C421AC1342ECB3A1AB72DC751954452EBAD1DF3F71E6ED6E2086";
    internal static string TrainerBin { get { return Path.Combine(Root, "bin"); } }
    internal static string TrainerData { get { return Path.Combine(TrainerBin, "menyooStuff"); } }
    private static string TrainerPath(string bin) { return Path.Combine(bin, "mods", "MenyooDX12.dll"); }

    private static bool MixedMods(string mods)
    {
        if (!Directory.Exists(mods)) return false;
        return Directory.EnumerateFiles(mods).Any(f =>
            (String.Equals(Path.GetExtension(f), ".dll", StringComparison.OrdinalIgnoreCase) ||
             String.Equals(Path.GetExtension(f), ".asi", StringComparison.OrdinalIgnoreCase)) &&
            !String.Equals(Path.GetFileName(f), "MenyooDX12.dll", StringComparison.OrdinalIgnoreCase));
    }

    // An optional component. Never prevent stock Play if it is off or unavailable.
    internal static string TrainerProblem(string bin)
    {
        try {
            var mods=LocalPath(Path.Combine(bin, "mods"));
            var data=LocalPath(Path.Combine(bin, "menyooStuff"));
            var dll=LocalPath(TrainerPath(bin));
            if (MixedMods(mods)) return "Other plug-ins detected in bin\\mods. VI Trainer will stay off.";
            if (File.Exists(Path.Combine(data, "disabled.flag"))) return "VI Trainer is disabled by menyooStuff\\disabled.flag.";
            if (!File.Exists(dll)) return "Import the official Menyoo DX12 4.3.2 ZIP to enable VI Trainer.";
            var mode=LocalPath(Path.Combine(data, "install_mode.txt"));
            if (!File.Exists(mode) || File.ReadAllText(mode).Trim() != "trainer")
                return "This build requires the single-player Trainer edition.";
            if (!File.Exists(LocalPath(Path.Combine(data, "menyooConfig.ini"))) ||
                !File.Exists(LocalPath(Path.Combine(data, "languages", "en-US.json"))))
                return "VI Trainer settings or language files are missing.";
            string installedHash=Hash(dll);
            if (!String.Equals(installedHash,TrainerHash,StringComparison.OrdinalIgnoreCase) &&
                !String.Equals(installedHash,"CD62B47C3F780329649FC045089AF793B22B687EBE02BD535E86F60348B6CC45",StringComparison.OrdinalIgnoreCase))
                return "VI Trainer verification failed. Use the single-player 4.3.2 or 4.1.0 trainer.";
            return null;
        } catch (IOException) { return "Could not verify the local trainer files."; }
          catch (UnauthorizedAccessException) { return "Cannot read the local trainer files."; }
    }

    // The verified Trainer DLL stays stock. Apply a local colour preset once,
    // before Play or inside a fresh import. Keep the backup when restoring it
    // over menyooConfig.ini so the next launch respects that choice.
    private const string TrainerBackup = "vi-trainer-original-v1.ini.bak";
    private const bool TrainerModernUi = true;
    private const string TrainerEnglish = @"{
  ""code"": ""en-VI"",
  ""name"": ""English (VI Trainer)"",
  ""version"": 2,
  ""strings"": {
    ""Menyoo"": ""VI Trainer"",
    ""MENYOO"": ""VI TRAINER"",
    ""Menyoo DX12"": ""VI Trainer"",
    ""MENYOO DX12"": ""VI TRAINER"",
    ""Menyoo DX12 Trainer (Offline)"": ""VI Trainer"",
    ""Menyoo DX12 Overlay — Pure-Rust DirectX 12 Mod Menu"": ""VI Trainer"",
    ""Menyoo Version"": ""Trainer Version"",
    ""Menyoo Customs"": ""VI Customs"",
    ""Menyoo Arsenal"": ""VI Arsenal"",
    ""Main Menu"": ""VI Trainer"",
    ""MENYOO TRAINER"": ""VI Trainer"",
    ""Menyoo Trainer"": ""VI Trainer"",
    ""MENYOO TRAINER v4.1.0"": ""VI Trainer"",
    ""MENYOO TRAINER V4.1.0"": ""VI Trainer"",
    ""Menyoo Trainer v4.1.0"": ""VI Trainer"",
    ""Menyoo Trainer V4.1.0"": ""VI Trainer"",
    ""Menyoo DX12 v4.1.0"": ""VI Trainer"",
    ""MENYOO TRAINER v{}"": ""VI Trainer"",
    ""MENYOO TRAINER v{version}"": ""VI Trainer"",
    ""MENYOO TRAINER v"": ""VI Trainer"",
    ""Controller controls the game while Menyoo is open (keyboard navigates menu)!"": ""Controller controls the game while VI Trainer is open (keyboard navigates menu)!"",
    ""Controller navigates Menyoo normally while the menu is open."": ""Controller navigates VI Trainer normally while the menu is open."",
    ""ON: blocks game movement, camera, shooting & controller while Menyoo is open!"": ""ON: blocks game movement, camera, shooting & controller while VI Trainer is open!"",
    ""ON: blocks movement, camera, shooting & controller while Menyoo is open!"": ""ON: blocks movement, camera, shooting & controller while VI Trainer is open!"",
    ""Search every option across all Menyoo submenus instantly (or press Ctrl+F)!"": ""Search all VI Trainer menus with Ctrl+F."",
    ""Type a new query to search every option across all Menyoo submenus (Ctrl+F)!"": ""Type to search all VI Trainer menus (Ctrl+F)."",
    ""Instant search across all available Menyoo DX12 options!"": ""Search all VI Trainer options."",
    ""Instant search across every option in Menyoo — press Enter to jump straight to any feature!"": ""Search VI Trainer and press Enter to open a result.""
  }
}
";

    private static Dictionary<string, string> TrainerValues(params string[] values)
    {
        var result=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        for (int i=0;i<values.Length;i+=2) result.Add(values[i],values[i+1]);
        return result;
    }

    private static string TrainerIni(string input, bool useEnglish)
    {
        var sections=new Dictionary<string,Dictionary<string,string>>(StringComparer.OrdinalIgnoreCase);
        sections["settings"]=TrainerValues("open_key","114","Titlebox_Globe","false","centre_title","true","centre_options","false",
            "centre_breaks","true","category_banners","false","modern_ui",TrainerModernUi?"true":"false");
        var colours=sections["colours"]=TrainerValues("gradients","true","rainbow_mode","false","thin_line_over_footer","true");
        Action<string,int[]> paint=(key,values)=>{
            for(int i=0;i<values.Length;i++) colours[key+"_"+"RGBA"[i]]=values[i].ToString(System.Globalization.CultureInfo.InvariantCulture);
        };
        paint("titlebox",new[]{90,46,99,255});
        paint("BG",new[]{69,36,86,245});
        paint("titletext",new[]{255,255,255,255});
        paint("optiontext",new[]{255,255,255,255});
        paint("selectedtext",new[]{36,0,56,255});
        paint("optionbreaks",new[]{220,192,226,255});
        paint("optioncount",new[]{220,192,226,255});
        paint("selectionhi",new[]{251,243,237,255});
        paint("accent",new[]{253,116,175});
        sections["hud"]=TrainerValues("startup_toast","false");
        if (useEnglish) sections["ui"]=TrainerValues("language","en-VI");

        // Match only the owning section. Retain the original encoding marker,
        // newline on each existing line, comments, unknown and duplicate keys.
        var lines=Regex.Split(input,@"(\r\n|\n|\r)");
        string nl=lines.Length>1 ? lines[1] : "\r\n";
        var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var end=new Dictionary<string,int>(StringComparer.OrdinalIgnoreCase);
        string section="";
        for(int i=0;i<lines.Length;i+=2) {
            var head=Regex.Match(lines[i],@"^\s*\[([^\]]+)\]");
            if(head.Success) {
                end[section]=i;
                section=head.Groups[1].Value.Trim();
                continue;
            }
            Dictionary<string,string> values;
            if(!sections.TryGetValue(section,out values))continue;
            var pair=Regex.Match(lines[i],@"^(\s*([^;#=\s]+)\s*=\s*)([^;#]*?)(\s*(?:[;#].*)?)$");
            if(!pair.Success) continue;
            string key=pair.Groups[2].Value,value;
            if(!values.TryGetValue(key,out value))continue;
            seen.Add(section+"/"+key);
            if(key.Equals("language",StringComparison.OrdinalIgnoreCase) &&
               !Regex.IsMatch(pair.Groups[3].Value,@"^(en|en-US)?$",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant))continue;
            lines[i]=pair.Groups[1].Value+value+pair.Groups[4].Value;
        }
        end[section]=lines.Length;
        var tail=new StringBuilder();
        foreach(var group in sections) {
            var missing=new StringBuilder();
            foreach(var pair in group.Value)
                if(!seen.Contains(group.Key+"/"+pair.Key))missing.Append(pair.Key+" = "+pair.Value+nl);
            if(missing.Length==0)continue;
            int at;
            if(!end.TryGetValue(group.Key,out at))tail.Append("["+group.Key+"]"+nl);
            else if(at<lines.Length){lines[at]=missing.ToString()+lines[at];continue;}
            else {tail.Insert(0,missing.ToString());continue;}
            tail.Append(missing);
        }
        var text=String.Concat(lines);
        return tail.Length==0 ? text : text+(Regex.IsMatch(text,@"[\r\n]$")?"":nl)+tail;
    }

    private static void ApplyTrainerTheme(string bin)
    {
        string data=LocalPath(Path.Combine(bin,"menyooStuff"));
        string backup=LocalPath(Path.Combine(data,TrainerBackup));
        if(File.Exists(backup))return;
        string config=LocalPath(Path.Combine(data,"menyooConfig.ini"));
        string english=LocalPath(Path.Combine(data,"languages","en-VI.json"));
        var utf8=new UTF8Encoding(false,true);
        // Keep a UTF-8 BOM, if any, as a character. This preserves existing
        // files exactly instead of adding a BOM to ANSI-compatible UTF-8.
        var original=File.ReadAllBytes(config);
        string text=utf8.GetString(original);
        string bom=text.StartsWith("\uFEFF",StringComparison.Ordinal)?"\uFEFF":"";
        bool present=File.Exists(english);
        bool useEnglish=!present || File.ReadAllText(english).Replace("\r\n","\n").Trim()==TrainerEnglish.Replace("\r\n","\n").Trim();
        string next=bom+TrainerIni(text.Substring(bom.Length),useEnglish);
        string id=Guid.NewGuid().ToString("N");
        string iniTmp=config+"."+id+".tmp",langTmp=english+"."+id+".tmp";
        try {
            if(next!=text) File.WriteAllText(iniTmp,next,utf8);
            if(!present) {
                File.WriteAllText(langTmp,TrainerEnglish,utf8);
                File.Move(langTmp,english); // no overwrite, even on a concurrent import
            }
            if(next!=text) {
                if(File.Exists(backup) || !original.SequenceEqual(File.ReadAllBytes(config)))
                    throw new IOException("Trainer settings changed during setup.");
                File.Replace(iniTmp,config,backup);
            }
        } finally {
            if(File.Exists(iniTmp))File.Delete(iniTmp);
            if(File.Exists(langTmp))File.Delete(langTmp);
        }
    }


    // Let VI's native pad reader handle the stock R1/RB + Down chord. The
    // trainer still handles F7 and all navigation. Its own toggle must not
    // fire a second time on devices also visible through XInput or WinMM.
    private sealed class TrainerChord
    {
        internal Group Toggle;
        internal bool Enabled, Supported, Stock;

        private static bool Number(string value, out uint number)
        {
            bool hex=value.StartsWith("0x",StringComparison.OrdinalIgnoreCase);
            return UInt32.TryParse(hex?value.Substring(2):value, hex?NumberStyles.AllowHexSpecifier:NumberStyles.None,
                CultureInfo.InvariantCulture,out number);
        }

        internal static TrainerChord Read(string text)
        {
            var keys=new[]{"settings/open_key","controls/controller_support","controls/pad_open_combo_enabled",
                "controls/pad_open_combo_mask","controls/pad_open_combo_trigger"};
            var fields=new Dictionary<string,Group>(StringComparer.OrdinalIgnoreCase);
            string section="";
            foreach(Match row in Regex.Matches(text,@"(?m)^[ \t\uFEFF]*(?:\[([^\]\r\n]+)\]|([^\s=;#]+)[ \t]*=[ \t]*([^#;\r\n]*?))[ \t]*(?:[;#][^\r\n]*)?\r?$")){
                if(row.Groups[1].Success){section=row.Groups[1].Value.Trim();continue;}
                string key=section+"/"+row.Groups[2].Value;
                if(!keys.Contains(key,StringComparer.OrdinalIgnoreCase))continue;
                if(fields.ContainsKey(key))return null;
                fields.Add(key,row.Groups[3]);
            }
            if(fields.Count!=keys.Length)return null;
            var chord=new TrainerChord{Toggle=fields[keys[2]]};
            uint vk,mask,trigger;
            if(!Number(fields[keys[0]].Value,out vk) || !Boolean.TryParse(fields[keys[1]].Value,out chord.Supported)
                || !Boolean.TryParse(chord.Toggle.Value,out chord.Enabled) || !Number(fields[keys[3]].Value,out mask)
                || !Number(fields[keys[4]].Value,out trigger))return null;
            chord.Stock=(vk==118 || vk==114) && mask==0x0880 && (trigger==0 || trigger==0x80);
            return chord;
        }
    }

    internal static bool DelegateTrainerChord(string bin)
    {
        string data=LocalPath(Path.Combine(bin,"menyooStuff"));
        string config=LocalPath(Path.Combine(data,"menyooConfig.ini"));
        string backup=LocalPath(Path.Combine(data,"vi-trainer-toggle-v1.ini.bak"));
        var utf8=new UTF8Encoding(false,true);
        var original=File.ReadAllBytes(config);
        string text=utf8.GetString(original);
        var chord=TrainerChord.Read(text);
        if(chord==null || !chord.Supported)return false;
        // The atomic backup doubles as ownership proof. A user-disabled
        // combo without that proof stays disabled.
        bool owned=File.Exists(backup);
        if(owned){
            var old=TrainerChord.Read(utf8.GetString(File.ReadAllBytes(backup)));
            if(old==null || !old.Supported || !old.Stock || !old.Enabled)return false;
        }else if(!chord.Stock || !chord.Enabled)return false;

        string id=Guid.NewGuid().ToString("N");
        bool nativeEnabled=!chord.Stock;
        if(chord.Enabled!=nativeEnabled){
            // Return the native switch on a rebind. Only the boolean itself
            // changes, including in files with comments, mixed EOL or BOM.
            string next=text.Remove(chord.Toggle.Index,chord.Toggle.Length)
                .Insert(chord.Toggle.Index,nativeEnabled?"true":"false");
            string tmp=config+"."+id+".tmp";
            try{
                File.WriteAllText(tmp,next,utf8);
                if(!original.SequenceEqual(File.ReadAllBytes(config)) || File.Exists(backup)!=owned)
                    throw new IOException("Trainer controls changed during setup.");
                File.Replace(tmp,config,owned?null:backup);
            }finally{if(File.Exists(tmp))File.Delete(tmp);}
        }
        if(!chord.Stock)File.Move(backup,backup+"."+id+".retired");
        return chord.Stock;
    }

    internal static void ConfigureMenyooForPlay(ProcessStartInfo start, string bin, bool enabled, Action<string> report)
    {
        var env=start.EnvironmentVariables;
        env["VI_NO_MODS"]="1";
        env.Remove("VI_TRAINER_TOGGLE");
        env.Remove("VI_MODS_DIR");
        env.Remove("LARP_MODS_DIR");
        env.Remove("LARP_NO_MODS");
        if (!enabled || !File.Exists(TrainerPath(bin))) return;
        string problem=TrainerProblem(bin);
        if (problem==null) {
            env["VI_NO_MODS"]="0";
            try { ApplyTrainerTheme(bin); }
            catch(IOException) { problem="VI Trainer enabled. Could not apply the theme."; }
            catch(UnauthorizedAccessException) { problem="VI Trainer enabled. Trainer settings are read-only."; }
            catch(DecoderFallbackException) { problem="VI Trainer enabled. Original settings encoding preserved."; }
            try { if(DelegateTrainerChord(bin))env["VI_TRAINER_TOGGLE"]="1"; }
            catch(IOException) { problem="VI Trainer enabled. Could not configure the controller shortcut."; }
            catch(UnauthorizedAccessException) { problem="VI Trainer enabled. Trainer controls are read-only."; }
            catch(DecoderFallbackException) { problem="VI Trainer enabled. Original settings encoding preserved."; }
        }
        if (report!=null) report(problem ?? "VI Trainer enabled for Play.");
    }

    internal static void ConfigureMenyooForLarpPlay(ProcessStartInfo start, string bin, bool enabled, Action<string> report)
    {
        var env=start.EnvironmentVariables;
        env["LARP_NO_MODS"]="1";
        env.Remove("LARP_TRAINER_TOGGLE");
        env.Remove("LARP_MODS_DIR");
        if (!enabled || !File.Exists(TrainerPath(bin))) return;
        string problem=TrainerProblem(bin);
        if (problem==null) {
            env["LARP_MODS_DIR"]=Path.Combine(bin,"mods");
            env["LARP_NO_MODS"]="0";
            try { ApplyTrainerTheme(bin); }
            catch(IOException) { problem="VI Trainer enabled. Could not apply the theme."; }
            catch(UnauthorizedAccessException) { problem="VI Trainer enabled. Trainer settings are read-only."; }
            catch(DecoderFallbackException) { problem="VI Trainer enabled. Original settings encoding preserved."; }
            try { if(DelegateTrainerChord(bin))env["LARP_TRAINER_TOGGLE"]="1"; }
            catch(IOException) { problem="VI Trainer enabled. Could not configure the controller shortcut."; }
            catch(UnauthorizedAccessException) { problem="VI Trainer enabled. Trainer controls are read-only."; }
            catch(DecoderFallbackException) { problem="VI Trainer enabled. Original trainer controls preserved."; }
        }
        if (report!=null) report(problem ?? "VI Trainer enabled for "+(env["LARP_TRAINER_TOGGLE"]=="1"?"F3 and configured shortcut":"F3")+" in this engine.");
    }

    internal static bool CanInstallTrainer()
    {
        return !File.Exists(TrainerPath(TrainerBin)) && !Directory.Exists(TrainerData);
    }

    // Import only the verified, original Trainer files from a user-selected local ZIP.
    // Never overwrite an existing Menyoo installation or its settings.
    internal static void InstallTrainer(string archive)
    {
        WithEngine(()=>InstallTrainerLocked(archive));
    }
    private static void InstallTrainerLocked(string archive)
    {
        if (AnyEngine()) throw new IOException("Close VI before installing VI Trainer.");
        string bin=LocalPath(TrainerBin), mods=LocalPath(Path.Combine(bin,"mods"));
        string data=LocalPath(TrainerData), dll=LocalPath(TrainerPath(bin));
        if (!CanInstallTrainer() || MixedMods(mods)) throw new IOException("The trainer folders are already in use.");
        string temp=Path.Combine(bin,"vi-trainer-"+Guid.NewGuid().ToString("N"));
        string sub=Path.Combine(temp,"menyooStuff");

        bool movedData=false, madeMods=false;
        Directory.CreateDirectory(sub);
        try {
            using (var f=File.OpenRead(LocalPath(archive))) {
                string hash;
                using (var sha=SHA256.Create()) hash=BitConverter.ToString(sha.ComputeHash(f)).Replace("-","");
                string verifiedZip;
                if(f.Length==92781884L && hash==CurrentArchiveHash)verifiedZip=TrainerZip;
                else if(f.Length==86097257L && hash==ArchiveHash)verifiedZip=LegacyTrainerZip;
                else throw new IOException("Select the original "+TrainerZip+" or "+LegacyTrainerZip+" release archive.");
                string prefix=Path.GetFileNameWithoutExtension(verifiedZip)+"/";
                string assets=prefix+"menyooStuff/";
                f.Position=0;
                using(var zip=new ZipArchive(f,ZipArchiveMode.Read)) {
                    Directory.CreateDirectory(Path.Combine(temp,"mods"));
                    zip.GetEntry(prefix+"bins/trainer/dxgi.dll").ExtractToFile(TrainerPath(temp));
                    zip.GetEntry(prefix+"LICENSE").ExtractToFile(Path.Combine(sub,"LICENSE-Menyoo.txt"));
                    foreach (var e in zip.Entries) {
                        if (!e.FullName.StartsWith(assets,StringComparison.Ordinal) || e.Name.Length==0) continue;
                        string name=e.FullName.Substring(assets.Length).Replace('/','\\');
                        string dest=LocalPath(Path.Combine(sub,name));
                        if(name.Contains(":") || !dest.StartsWith(sub+"\\",StringComparison.OrdinalIgnoreCase))
                            throw new IOException("Invalid asset path.");
                        Directory.CreateDirectory(Path.GetDirectoryName(dest));
                        e.ExtractToFile(dest);
                    }
                }
            }
            string cfg=Path.Combine(sub,"menyooConfig.ini");
            if(!File.Exists(cfg))File.Copy(Path.Combine(sub,"menyooConfig.example.ini"),cfg);
            File.WriteAllText(Path.Combine(sub,"install_mode.txt"),"trainer\r\n");
            string issue=TrainerProblem(temp);
            if (issue!=null) throw new IOException(issue);
            ApplyTrainerTheme(temp);
            if (AnyEngine() || !CanInstallTrainer() || MixedMods(mods)) throw new IOException("Close VI and check the trainer folder.");
            if (!Directory.Exists(mods)) { Directory.CreateDirectory(mods); madeMods=true; }
            Directory.Move(sub,data); movedData=true;
            File.Move(TrainerPath(temp),dll);
        } catch {
            if (movedData) Directory.Move(data,sub);
            if (madeMods && !Directory.EnumerateFileSystemEntries(mods).Any()) Directory.Delete(mods);
            throw;
        } finally {
            if (Directory.Exists(temp)) Directory.Delete(temp,true);
        }
    }
}

internal sealed partial class ViLauncher
{
    private readonly Button trainerTab=MenuTab("VI Trainer");
    private readonly Panel trainerPage=new Panel { Dock=DockStyle.Fill, AutoScroll=true, BackColor=Color.Transparent, Visible=false };
    private readonly CheckBox trainerEnabled=Toggle("Enable VI Trainer on Play");
    private readonly Label trainerState=Caption("");
    private Button trainerInstall, trainerFolder, trainerSource;
    private string trainerIssue;

    private void RefreshTrainer()
    {
        trainerIssue=ViRuntime.TrainerProblem(ViRuntime.TrainerBin);
        // VI Trainer is provided by both selected Larp engines. Do not gate
        // the page on the legacy Current VI native runtime marker.
        bool supported=SelectedLarpEngine()=="vi";
        trainerEnabled.Enabled=supported && trainerIssue==null;
        trainerInstall.Visible=supported && ViRuntime.CanInstallTrainer();
        trainerSource.Visible=trainerInstall.Visible;
        trainerFolder.Visible=supported && Directory.Exists(ViRuntime.TrainerData);
        if (!supported) trainerIssue="Select VI to use the trainer.";
        ShowTrainerState();
    }

    private void ShowTrainerState()
    {
        bool on=trainerEnabled.Checked && trainerIssue==null;
        trainerEnabled.Text=on ? "Trainer   ON" : "Trainer   OFF";
        trainerEnabled.BackColor=on ? Accent : Field;
        trainerEnabled.ForeColor=on ? AccentInk : Foreground;
        trainerEnabled.FlatAppearance.MouseOverBackColor=on ? Color.FromArgb(255,164,206) : Hover;
        trainerEnabled.FlatAppearance.MouseDownBackColor=on ? Selection : Surface;
        trainerState.Text=trainerIssue ?? (on ? "Ready for the next launch" : "VI will start without VI Trainer");
        trainerState.ForeColor=trainerIssue!=null ? Accent : trainerEnabled.Checked ? Color.FromArgb(160,246,213) : Muted;
        trainerState.AccessibleName=trainerState.Text;
    }

    private async void ImportTrainer()
    {
        if (busy) return;
        using(var pick=new OpenFileDialog { Title="Install VI Trainer from ZIP", Filter="Official Menyoo release (*.zip)|*.zip", CheckFileExists=true, FileName=ViRuntime.TrainerZip }) {
            if(pick.ShowDialog(this)!=DialogResult.OK) return;
            string archive=pick.FileName;
            SetBusy(true);
            try {
                status.Text="Checking the local trainer package...";
                await Task.Run(()=>ViRuntime.InstallTrainer(archive));
                trainerEnabled.Checked=true;
                status.Text="VI Trainer installed. Choose Save or Play to keep it enabled.";
            } catch(Exception e) { ShowError(e); }
            finally {
                if(!IsDisposed&&!Disposing){SetBusy(false);RefreshTrainer();if(closeWhenFinished)Close();}
            }
        }
    }

    private void BuildTrainerPage()
    {
        var outer=PageList(trainerPage);
        var box=Section("VI Trainer");
        var row=ButtonRow();
        row.WrapContents=true;
        row.BackColor=Color.Transparent;
        row.Padding=new Padding(0,5,0,5);
        trainerEnabled.Appearance=Appearance.Button;
        trainerEnabled.TextAlign=ContentAlignment.MiddleCenter;
        trainerEnabled.AutoSize=false;
        trainerEnabled.Size=new Size(128,36);
        trainerEnabled.Font=new Font("Bahnschrift SemiBold Condensed",13);
        trainerEnabled.FlatAppearance.CheckedBackColor=Accent;
        trainerEnabled.FlatAppearance.BorderSize=0;
        trainerEnabled.Name="MenyooEnabled";
        trainerEnabled.AccessibleName="Enable VI Trainer on Play";
        trainerEnabled.CheckedChanged+=(o,e)=>ShowTrainerState();
        help.SetToolTip(trainerEnabled,"Enable VI Trainer. Save or Play applies this choice.");
        trainerState.Name="MenyooStatus";
        trainerState.Margin=new Padding(8,1,4,3);
        trainerState.MaximumSize=new Size(655,0);
        row.Controls.Add(trainerEnabled);
        row.Controls.Add(trainerState);
        box.Controls.Add(row,0,1);
        var note=Caption("Single player only. F3 opens VI Trainer. Assign the controller shortcut under Mods and choose Save or Play.");
        note.Margin=new Padding(0,0,0,12);
        box.Controls.Add(note,0,2);
        var tools=ButtonRow();
        tools.WrapContents=true;
        tools.BackColor=Color.Transparent;
        trainerInstall=AddAction(tools,"Install from ZIP...",ImportTrainer);
        trainerInstall.Visible=false;
        trainerSource=AddAction(tools,"Official release",()=>{
            try { Process.Start(new ProcessStartInfo("https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.3.2"){UseShellExecute=true}); }
            catch (Exception e) { ShowError(e); }
        });
        trainerSource.Visible=false;
        AddAction(tools,"Verify trainer",()=>{
            RefreshTrainer();
            status.Text=trainerIssue ?? "VI Trainer and its settings passed verification.";
        });
        trainerFolder=AddAction(tools,"Open trainer folder",()=>{
            try { Process.Start(new ProcessStartInfo(ViRuntime.TrainerData){UseShellExecute=true}); }
            catch (Exception e) { ShowError(e); }
        });
        box.Controls.Add(tools,0,3);
        outer.Controls.Add(box,0,0);

        var bindings=Section("Default controls");
        var keys=Grid(4);
        foreach(float width in new float[]{24,22,29,25}) keys.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,width));
        var rows=new string[][] {
            new[]{"Action","Keyboard","PlayStation","Xbox"},
            new[]{"Open / close","F3","See Mods","See Mods"},
            new[]{"Navigate","Arrow keys","D-pad","D-pad"},
            new[]{"Select","Enter","Cross  \u00d7","A"},
            new[]{"Back","Backspace","Circle  \u25cb","B"}
        };
        for (int y=0;y<rows.Length;y++) {
            keys.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            for (int x=0;x<4;x++) {
                var cell=Caption(rows[y][x]);
                cell.Anchor=AnchorStyles.None;
                cell.Dock=DockStyle.Fill;
                cell.TextAlign=ContentAlignment.MiddleLeft;
                cell.UseMnemonic=false;
                cell.ForeColor=y==0?Muted:Foreground;
                cell.BackColor=y==0?Color.FromArgb(64,31,80):y%2==1?Field:Surface;
                cell.Padding=new Padding(11,6,4,6);
                cell.Margin=new Padding(0,0,1,1);
                keys.Controls.Add(cell,x,y);
            }
        }
        bindings.Controls.Add(keys,0,1);
        var hint=Caption("Adjust mouse controls and shortcuts in VI Trainer settings.");
        hint.Margin=new Padding(0,9,0,0);
        bindings.Controls.Add(hint,0,2);
        outer.Controls.Add(bindings,0,1);
    }
}
