using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Forms;

internal sealed class Launcher : Form
{
    private readonly string home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "VIctory-RT-Launcher");
    private readonly string victoryHome = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "victory");
    private static readonly string Package = AppDomain.CurrentDomain.BaseDirectory;
    private static readonly string BundledFsr = Path.Combine(Package, "fidelityfx");
    private static readonly string BundledDlss = Path.Combine(Package, "nvidia-sdk", "Streamline", "bin", "x64");
    private const string DlssFgOption = "DLSS Frame Generation 2×";
    private const int FirstMulti = 3;
    private const int LastMulti = 7;
    private readonly TextBox engine = new TextBox();
    private readonly TextBox game = new TextBox();
    private readonly ComboBox console = Choices("Series X", "Series S");
    private readonly ComboBox resolution = Choices("1440p", "1080p to 1440p", "4K", "5120 × 1440", "3440 × 1440", "1080p (1920 × 1080)");
    private readonly ComboBox quality = Choices("Quality", "Balanced", "Performance", "DLAA", "Off");
    private readonly ComboBox fg = Choices("Off", "Ready, off", "FSR 2×", "Multi FG 2×", "Multi FG 3×",
        "Multi FG 4×", "Multi FG 5×", "Multi FG 6×");
    private readonly ComboBox cap = Choices("Uncapped", "30 FPS", "60 FPS", "120 FPS", "144 FPS");
    private readonly ComboBox reflex = Choices("On + boost", "On", "Off");
    private readonly CheckBox fullscreen = new CheckBox { Text = "Borderless fullscreen", AutoSize = true, Checked = true };
    private readonly CheckBox hdr = new CheckBox { Text = "HDR10", AutoSize = true };
    private readonly CheckBox centerUi = new CheckBox { Text = "Center interface on ultrawide", AutoSize = true, Checked = true };
    private readonly CheckBox firstScene = new CheckBox { Text = "Prioritize first-scene graphics", AutoSize = true, Checked = true };
    private readonly CheckBox rayTracing = new CheckBox { Text = "Native ray tracing (experimental)", AutoSize = true };
    private readonly CheckBox preload = new CheckBox { Text = "Preload shaders before launch", AutoSize = true };
    private readonly Button play = new Button { Text = "Play", AutoSize = true };
    private readonly TextBox activity = new TextBox { Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical, Dock = DockStyle.Fill, Font = new Font("Consolas", 9) };
    private readonly Label status = new Label { AutoSize = true, Text = "Select the game executable to begin." };
    private Process child;
    private bool preferDlssFg;
    private int detection;

    [STAThread]
    private static void Main()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new Launcher());
    }

    private Launcher()
    {
        Text = "VIctory RT Launcher";
        Font = new Font("Segoe UI", 10);
        BackColor = Color.FromArgb(243, 246, 249);
        MinimumSize = new Size(660, 665);
        ClientSize = new Size(760, 710);
        StartPosition = FormStartPosition.CenterScreen;
        var outer = new TableLayoutPanel { ColumnCount = 1, RowCount = 7, Dock = DockStyle.Fill, Padding = new Padding(22), AutoScroll = true };
        for (int i = 0; i < 6; i++) outer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        outer.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        Controls.Add(outer);
        outer.Controls.Add(new Label { Text = "VIctory RT", Font = new Font("Segoe UI Semibold", 24), AutoSize = true, ForeColor = Color.FromArgb(19, 36, 53), Margin = new Padding(0, 0, 0, 12) });

        var paths = Grid(3);
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 140));
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        AddPath(paths, 0, "Runtime", engine, "VIctory engine|victory.exe;victory-win10.exe|All executables|*.exe");
        AddPath(paths, 1, "Game executable", game, "Xbox title|game_scarlett_master.exe|All executables|*.exe");
        outer.Controls.Add(paths);

        var options = Grid(4);
        for (int i = 0; i < 2; i++) {
            options.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 140));
            options.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        }
        AddChoice(options, 0, 0, "Console profile", console);
        AddChoice(options, 2, 0, "Resolution", resolution);
        AddChoice(options, 0, 1, "DLSS upscaling", quality);
        AddChoice(options, 2, 1, "Frame generation", fg);
        AddChoice(options, 0, 2, "Frame rate cap", cap);
        AddChoice(options, 2, 2, "NVIDIA Reflex", reflex);
        outer.Controls.Add(options);

        var flags = new FlowLayoutPanel { AutoSize = true, Dock = DockStyle.Top, Padding = new Padding(0, 8, 0, 8) };
        flags.Controls.AddRange(new Control[] { fullscreen, hdr, centerUi, firstScene, preload, rayTracing });
        outer.Controls.Add(flags);
        var buttons = new FlowLayoutPanel { AutoSize = true, Dock = DockStyle.Top };
        play.BackColor = Color.FromArgb(21, 84, 116);
        play.ForeColor = Color.White;
        play.FlatStyle = FlatStyle.Flat;
        play.Padding = new Padding(12, 2, 12, 2);
        play.Click += (s,e) => Launch();
        buttons.Controls.Add(play);
        if (!HasFsr) ButtonAction(buttons, "Install FSR files", () => Run(new[] { "get-fsr" }));
        if (!HasDlss) ButtonAction(buttons, "Install DLSS files", () => Run(new[] { "get-dlss" }, true));
        ButtonAction(buttons, "Open logs", () => {
            string dir = Path.Combine(victoryHome, "logs");
            Directory.CreateDirectory(dir);
            Process.Start("explorer.exe", Quote(dir));
        });
        outer.Controls.Add(buttons);
        if (HasFsr && HasDlss)
            status.Text = "FSR SDK 2.4.0 and DLSS files are ready.";
        status.Margin = new Padding(0, 6, 0, 6);
        outer.Controls.Add(status);
        outer.Controls.Add(activity);
        engine.Text = Path.Combine(Package, "victory.exe");
        string nearby = Path.Combine(Package, "game_scarlett_master.exe");
        if (File.Exists(nearby)) game.Text = nearby;
        if (HasFsr && HasDlss) fg.SelectedIndex = 2;
        LoadSettings();
        if (!File.Exists(game.Text)) {
            var configured = Path.Combine(Package, "game-path.txt");
            try {
                if (File.Exists(configured)) {
                    string path = File.ReadAllText(configured).Trim();
                    if (File.Exists(path)) game.Text = path;
                }
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
        if (File.Exists(game.Text) && !(HasFsr && HasDlss)) status.Text = "Ready to launch.";
        Shown += (s,e) => DetectFrameGeneration();
        engine.Validated += (s,e) => DetectFrameGeneration();
    }

    private static bool HasFsr
    {
        get { return FilesPresent(BundledFsr, "amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_framegeneration_dx12.dll"); }
    }

    private static bool HasDlss
    {
        get { return FilesPresent(BundledDlss, "sl.interposer.dll", "sl.common.dll", "sl.dlss.dll", "sl.dlss_g.dll", "sl.reflex.dll", "sl.pcl.dll", "nvngx_dlss.dll", "nvngx_dlssg.dll"); }
    }

    private static bool FilesPresent(string directory, params string[] files)
    {
        return files.All(file => File.Exists(Path.Combine(directory, file)));
    }

    private async void DetectFrameGeneration()
    {
        var exe = engine.Text;
        var request = ++detection;
        if (!File.Exists(exe)) {
            RemoveDlssFgOption();
            return;
        }
        bool supported = await Task.Run(() => CanRunDlssFrameGeneration(exe));
        if (IsDisposed || request != detection) return;
        if (supported) {
            if (!fg.Items.Contains(DlssFgOption)) fg.Items.Add(DlssFgOption);
            if (preferDlssFg) fg.SelectedItem = DlssFgOption;
        } else {
            RemoveDlssFgOption();
        }
        preferDlssFg = false;
    }

    private void RemoveDlssFgOption()
    {
        if (Equals(fg.SelectedItem, DlssFgOption)) fg.SelectedIndex = 2;
        fg.Items.Remove(DlssFgOption);
    }

    private bool MultiSelected
    {
        get { return fg.SelectedIndex >= FirstMulti && fg.SelectedIndex <= LastMulti; }
    }

    private bool CanRunDlssFrameGeneration(string enginePath)
    {
        try {
            var exe = Path.GetFullPath(enginePath);
            var start = new ProcessStartInfo(exe, "upscaler-check") {
                WorkingDirectory = Path.GetDirectoryName(exe), UseShellExecute = false,
                CreateNoWindow = true, RedirectStandardOutput = true
            };
            SetRuntimePaths(start);
            start.EnvironmentVariables.Remove("VICTORY_STREAMLINE_PRESENT");
            using (var probe = Process.Start(start)) {
                if (probe == null) return false;
                var output = probe.StandardOutput.ReadToEndAsync();
                if (!probe.WaitForExit(10000)) {
                    probe.Kill();
                    return false;
                }
                return probe.ExitCode == 0 && output.Result.Contains("frame generation supported on this GPU");
            }
        } catch (IOException) { return false; }
        catch (System.ComponentModel.Win32Exception) { return false; }
        catch (InvalidOperationException) { return false; }
        catch (AggregateException) { return false; }
    }

    private static TableLayoutPanel Grid(int columns)
    {
        return new TableLayoutPanel { ColumnCount = columns, AutoSize = true, Dock = DockStyle.Top, Margin = new Padding(0, 3, 0, 5) };
    }

    private static Label Caption(string title)
    {
        return new Label { Text = title, Anchor = AnchorStyles.Left, AutoSize = true };
    }

    private static ComboBox Choices(params string[] choices)
    {
        var result = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill };
        result.Items.AddRange(choices);
        result.SelectedIndex = 0;
        return result;
    }

    private static void AddChoice(TableLayoutPanel grid, int column, int row, string title, ComboBox choice)
    {
        grid.Controls.Add(Caption(title), column, row);
        grid.Controls.Add(choice, column + 1, row);
    }

    private void AddPath(TableLayoutPanel grid, int row, string title, TextBox box, string filter)
    {
        box.Dock = DockStyle.Fill;
        grid.Controls.Add(Caption(title), 0, row);
        grid.Controls.Add(box, 1, row);
        var browse = new Button { Text = "Browse…", AutoSize = true };
        browse.Click += (s,e) => {
            using (var dialog = new OpenFileDialog { Filter = filter, CheckFileExists = true })
                if (dialog.ShowDialog(this) == DialogResult.OK) box.Text = dialog.FileName;
        };
        grid.Controls.Add(browse, 2, row);
    }

    private void ButtonAction(FlowLayoutPanel panel, string label, Action action)
    {
        var button = new Button { Text = label, AutoSize = true };
        button.Click += (s,e) => { try { action(); } catch (Exception ex) { status.Text = ex.Message; } };
        panel.Controls.Add(button);
    }

    private void Launch()
    {
        try {
            if (!File.Exists(game.Text)) throw new IOException("Select the installed game executable.");
            if (fg.SelectedIndex >= 2 && quality.SelectedIndex == 4) throw new InvalidOperationException("Select a DLSS upscaling mode to supply frame generation inputs.");
            if (MultiSelected && hdr.Checked) throw new InvalidOperationException("Multi FG uses SDR. Turn off HDR10 or select another frame generation mode.");
            SaveSettings();
            var args = new List<string> { "play", game.Text, "--launcher-options", "--res", new[] { "1440", "1080to1440", "4k", "wide", "ultrawide", "1080" }[resolution.SelectedIndex], "--dlss", new[] { "quality", "balanced", "performance", "dlaa", "off" }[quality.SelectedIndex], "--fps", new[] { "1000", "30", "60", "120", "144" }[cap.SelectedIndex] };
            if (console.SelectedIndex == 1) args.Add("--series-s");
            if (fg.SelectedIndex == 0) args.Add("--no-framegen-ready");
            string backend = MultiSelected ? "multi" : (Equals(fg.SelectedItem, DlssFgOption) ? "dlss" : "fsr");
            args.AddRange(new[] { "--fg-type", backend });
            if (fg.SelectedIndex >= 2)
                args.AddRange(new[] { "--framegen", MultiSelected ? (fg.SelectedIndex - FirstMulti + 2).ToString() : "2" });
            if (preload.Checked) args.Add("--preload");
            Set(args, "FULLSCREEN", fullscreen.Checked ? "1" : "0");
            Set(args, "HDR", hdr.Checked ? "1" : "0");
            Set(args, "UI_LETTERBOX", centerUi.Checked ? "1" : "0");
            Set(args, "REFLEX", new[] { "boost", "1", "0" }[reflex.SelectedIndex]);
            Set(args, "RT_NATIVE", rayTracing.Checked ? "1" : "0");
            Set(args, "PIPELINE_KEEP_FIRST", firstScene.Checked ? "1" : "0");
            Set(args, "STARTUP_TEXTURES", firstScene.Checked ? "1" : "0");
            if (firstScene.Checked) {
                Set(args, "PIPELINE_WAIT_ONCE", "1");
                Set(args, "PIPELINE_WAIT_BACKLOG", "64");
            }
            Set(args, "WARMUP_RESTART", "0");
            Run(args);
        } catch (Exception ex) { status.Text = ex.Message; }
    }

    private static void Set(List<string> args, string key, string value)
    {
        args.Add("--set");
        args.Add("VICTORY_" + key + "=" + value);
    }

    private static string Quote(string value)
    {
        return "\"" + value + "\"";
    }

    private void SetRuntimePaths(ProcessStartInfo start)
    {
        if (HasFsr) start.EnvironmentVariables["VICTORY_FIDELITYFX_DIR"] = BundledFsr;
        if (HasDlss) start.EnvironmentVariables["VICTORY_STREAMLINE_DIR"] = BundledDlss;
        else {
            string installed = Path.Combine(victoryHome, "nvidia-sdk", "Streamline", "bin", "x64");
            if (File.Exists(Path.Combine(installed, "sl.interposer.dll")))
                start.EnvironmentVariables["VICTORY_STREAMLINE_DIR"] = installed;
        }
    }

    private void Run(IEnumerable<string> args, bool refreshGpu = false)
    {
        if (child != null && !child.HasExited) { status.Text = "A runtime task is already active."; return; }
        if (!File.Exists(engine.Text)) throw new IOException("Select a built victory.exe first.");
        string exe = Path.GetFullPath(engine.Text);
        activity.Clear();
        var start = new ProcessStartInfo(exe, string.Join(" ", args.Select(Quote))) {
            WorkingDirectory = Path.GetDirectoryName(exe), UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardError = true, RedirectStandardOutput = true
        };
        SetRuntimePaths(start);
        var current = new Process { StartInfo = start, EnableRaisingEvents = true };
        current.OutputDataReceived += (s,e) => Report(e.Data);
        current.ErrorDataReceived += (s,e) => Report(e.Data);
        current.Exited += (s,e) => {
            int code = current.ExitCode;
            if (IsHandleCreated && !IsDisposed) BeginInvoke((Action)(() => {
                if (child != current) return;
                status.Text = code == 0 ? "Runtime task finished." : "Runtime exited with code " + code + ". See the log.";
                play.Enabled = true;
                child = null;
                current.Dispose();
                if (refreshGpu && code == 0) DetectFrameGeneration();
            }));
        };
        current.Start();
        child = current;
        play.Enabled = false;
        status.Text = "Runtime is starting…";
        current.BeginErrorReadLine();
        current.BeginOutputReadLine();
    }

    private void Report(string line)
    {
        if (string.IsNullOrWhiteSpace(line) || !IsHandleCreated || IsDisposed) return;
        try { BeginInvoke((Action)(() => {
            if (activity.TextLength > 20000) activity.Clear();
            activity.AppendText(line + Environment.NewLine);
            if (line.StartsWith("Log: ", StringComparison.Ordinal)) status.Text = "Running · " + line;
        })); } catch (InvalidOperationException) { }
    }

    private void LoadSettings()
    {
        try {
            string[] rows = File.ReadAllLines(Path.Combine(home, "profile.txt"));
            if (rows.Length != 13 && rows.Length != 14) return;
            if (!File.Exists(engine.Text) && File.Exists(rows[0])) engine.Text = rows[0];
            game.Text = rows[1];
            preferDlssFg = rows[5] == "3";
            ComboBox[] lists = { console, resolution, quality, fg, cap, reflex };
            for (int i = 0; i < lists.Length; i++) {
                if (lists[i] == fg) continue;
                int selected;
                if (int.TryParse(rows[i + 2], out selected) && selected >= 0 && selected < lists[i].Items.Count) lists[i].SelectedIndex = selected;
            }
            int factor;
            if (rows[5].StartsWith("multi:", StringComparison.Ordinal) &&
                int.TryParse(rows[5].Substring(6), out factor) && factor >= 2 && factor <= 6)
                fg.SelectedIndex = FirstMulti + factor - 2;
            else if (int.TryParse(rows[5], out factor) && factor >= 0 && factor <= 2)
                fg.SelectedIndex = factor;
            CheckBox[] flags = { fullscreen, hdr, centerUi, firstScene, preload };
            for (int i = 0; i < flags.Length; i++) flags[i].Checked = rows[i + 8] == "1";
            if (rows.Length == 14) rayTracing.Checked = rows[13] == "1";
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
    }

    private void SaveSettings()
    {
        Directory.CreateDirectory(home);
        var savedFg = MultiSelected ? "multi:" + (fg.SelectedIndex - FirstMulti + 2)
            : (Equals(fg.SelectedItem, DlssFgOption) ? "3" : fg.SelectedIndex.ToString());
        IEnumerable<string> rows = new[] { engine.Text, game.Text }
            .Concat(new[] { console.SelectedIndex.ToString(), resolution.SelectedIndex.ToString(), quality.SelectedIndex.ToString(),
                savedFg, cap.SelectedIndex.ToString(), reflex.SelectedIndex.ToString() })
            .Concat(new[] { fullscreen, hdr, centerUi, firstScene, preload, rayTracing }.Select(box => box.Checked ? "1" : "0"));
        File.WriteAllLines(Path.Combine(home, "profile.txt"), rows);
    }
}
