using System;
using System.Drawing;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Security.Cryptography;
using System.Threading.Tasks;
using System.Windows.Forms;

internal static partial class ViRuntime
{
    internal const string TrainerZip = "Menyoo-DX12-v4.1.0-Windows-x64.zip";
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
            if (MixedMods(mods)) return "Other plug-ins detected in bin\\mods. Menyoo will stay off.";
            if (File.Exists(Path.Combine(data, "disabled.flag"))) return "Disabled by disabled.flag in the Menyoo folder.";
            if (!File.Exists(dll)) return "Install the official Menyoo DX12 4.1.0 ZIP to enable the trainer.";
            var mode=LocalPath(Path.Combine(data, "install_mode.txt"));
            if (!File.Exists(mode) || File.ReadAllText(mode).Trim() != "trainer")
                return "This build requires the single-player Trainer edition.";
            if (!File.Exists(LocalPath(Path.Combine(data, "menyooConfig.ini"))) ||
                !File.Exists(LocalPath(Path.Combine(data, "languages", "en-US.json"))))
                return "Trainer settings or language files are missing.";
            if (!String.Equals(Hash(dll),TrainerHash,StringComparison.OrdinalIgnoreCase))
                return "Trainer verification failed. This build requires Menyoo DX12 4.1.0.";
            return null;
        } catch (IOException) { return "Could not verify the local trainer files."; }
          catch (UnauthorizedAccessException) { return "Cannot read the local trainer files."; }
    }

    private static void ConfigureMenyooForPlay(ProcessStartInfo start, string bin, bool enabled, Action<string> report)
    {
        var env=start.EnvironmentVariables;
        env["VI_NO_MODS"]="1";
        env.Remove("VI_MODS_DIR");
        env.Remove("LARP_MODS_DIR");
        env.Remove("LARP_NO_MODS");
        if (!enabled || !File.Exists(TrainerPath(bin))) return;
        string problem=TrainerProblem(bin);
        if (problem==null) env["VI_NO_MODS"]="0";
        if (report!=null) report(problem ?? "Menyoo DX12 4.1.0 enabled for Play.");
    }

    internal static bool CanInstallTrainer()
    {
        return !File.Exists(TrainerPath(TrainerBin)) && !Directory.Exists(TrainerData);
    }

    // Import only the verified, original Trainer files from a user-selected local ZIP.
    // Never overwrite an existing Menyoo installation or its settings.
    internal static void InstallTrainer(string archive)
    {
        if (AnyEngine()) throw new IOException("Close VI before installing Menyoo.");
        string bin=LocalPath(TrainerBin), mods=LocalPath(Path.Combine(bin,"mods"));
        string data=LocalPath(TrainerData), dll=LocalPath(TrainerPath(bin));
        if (!CanInstallTrainer() || MixedMods(mods)) throw new IOException("The trainer folders are already in use.");
        string temp=Path.Combine(bin,"vi-trainer-"+Guid.NewGuid().ToString("N"));
        string sub=Path.Combine(temp,"menyooStuff");
        string prefix=Path.GetFileNameWithoutExtension(TrainerZip)+"/";
        string assets=prefix+"menyooStuff/";
        bool movedData=false, madeMods=false;
        Directory.CreateDirectory(sub);
        try {
            using (var f=File.OpenRead(LocalPath(archive))) {
                using (var sha=SHA256.Create())
                    if (f.Length!=86097257L || BitConverter.ToString(sha.ComputeHash(f)).Replace("-","")!=ArchiveHash)
                        throw new IOException("Select the original "+TrainerZip+" release archive.");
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
            File.WriteAllText(Path.Combine(sub,"install_mode.txt"),"trainer\r\n");
            string issue=TrainerProblem(temp);
            if (issue!=null) throw new IOException(issue);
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
    private readonly Button trainerTab=MenuTab("Trainer");
    private readonly Panel trainerPage=new Panel { Dock=DockStyle.Fill, AutoScroll=true, BackColor=Color.Transparent, Visible=false };
    private readonly CheckBox trainerEnabled=Toggle("Enable Menyoo on Play");
    private readonly Label trainerState=Caption("");
    private Button trainerInstall, trainerFolder, trainerSource;
    private string trainerIssue;

    private void RefreshTrainer()
    {
        trainerIssue=ViRuntime.TrainerProblem(ViRuntime.TrainerBin);
        bool legacy=!ViRuntime.NativeV2 || ViRuntime.UsesLegacyRuntime(new ViSettings { EngineRuntime=Value(runtime) });
        trainerEnabled.Enabled=!legacy && trainerIssue==null;
        trainerInstall.Visible=!legacy && ViRuntime.CanInstallTrainer();
        trainerSource.Visible=trainerInstall.Visible;
        trainerFolder.Visible=Directory.Exists(ViRuntime.TrainerData);
        if (legacy) trainerIssue="Select Current VI in System to use Menyoo.";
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
        trainerState.Text=trainerIssue ?? (on ? "Ready for the next launch" : "VI will start without Menyoo");
        trainerState.ForeColor=trainerIssue!=null ? Accent : trainerEnabled.Checked ? Color.FromArgb(160,246,213) : Muted;
        trainerState.AccessibleName=trainerState.Text;
    }

    private async void ImportTrainer()
    {
        if (busy) return;
        using(var pick=new OpenFileDialog { Title="Install Menyoo DX12 4.1.0", Filter="Official Menyoo release (*.zip)|*.zip", CheckFileExists=true, FileName=ViRuntime.TrainerZip }) {
            if(pick.ShowDialog(this)!=DialogResult.OK) return;
            string archive=pick.FileName;
            SetBusy(true);
            try {
                status.Text="Checking the local Menyoo package...";
                await Task.Run(()=>ViRuntime.InstallTrainer(archive));
                trainerEnabled.Checked=true;
                status.Text="Menyoo installed. Choose Save or Play to keep it enabled.";
            } catch(Exception e) { ShowError(e); }
            finally { SetBusy(false); RefreshTrainer(); }
        }
    }

    private void BuildTrainerPage()
    {
        var outer=PageList(trainerPage);
        var box=Section("Menyoo DX12   \u00b7   4.1.0");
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
        trainerEnabled.AccessibleName="Enable Menyoo on Play";
        trainerEnabled.CheckedChanged+=(o,e)=>ShowTrainerState();
        help.SetToolTip(trainerEnabled,"Use the single-player trainer in Current VI. Save or Play applies this choice.");
        trainerState.Name="MenyooStatus";
        trainerState.Margin=new Padding(8,1,4,3);
        trainerState.MaximumSize=new Size(655,0);
        row.Controls.Add(trainerEnabled);
        row.Controls.Add(trainerState);
        box.Controls.Add(row,0,1);
        var note=Caption("Single player only. Choose Save or Play to apply this setting to both launchers.");
        note.Margin=new Padding(0,0,0,12);
        box.Controls.Add(note,0,2);
        var tools=ButtonRow();
        tools.WrapContents=true;
        tools.BackColor=Color.Transparent;
        trainerInstall=AddAction(tools,"Install from ZIP...",ImportTrainer);
        trainerInstall.Visible=false;
        trainerSource=AddAction(tools,"Official release",()=>{
            try { Process.Start(new ProcessStartInfo("https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0"){UseShellExecute=true}); }
            catch (Exception e) { ShowError(e); }
        });
        trainerSource.Visible=false;
        AddAction(tools,"Verify trainer",()=>{
            RefreshTrainer();
            status.Text=trainerIssue ?? "Verified Menyoo DX12 4.1.0 and its required settings.";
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
            new[]{"Open / close","F7","R1 + D-pad down","RB + D-pad down"},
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
        var hint=Caption("Mouse support and custom shortcuts are available in the in-game Menyoo settings.");
        hint.Margin=new Padding(0,9,0,0);
        bindings.Controls.Add(hint,0,2);
        outer.Controls.Add(bindings,0,1);
    }
}
