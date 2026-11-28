using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Forms;

internal sealed class Launcher : Form
{
    private static readonly Color Background = Color.FromArgb(16, 19, 25);
    private static readonly Color Surface = Color.FromArgb(25, 30, 39);
    private static readonly Color Field = Color.FromArgb(34, 41, 53);
    private static readonly Color Border = Color.FromArgb(68, 81, 101);
    private static readonly Color Foreground = Color.FromArgb(235, 241, 250);
    private static readonly Color Muted = Color.FromArgb(167, 182, 203);
    private static readonly Color Accent = Color.FromArgb(109, 224, 197);
    private static readonly Color AccentInk = Color.FromArgb(11, 39, 35);
    private readonly string home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "VI-Settings");
    private readonly string runtimeHome = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "VI");
    private static readonly string LauncherFolder = AppDomain.CurrentDomain.BaseDirectory;
    private static readonly string InstalledRuntime = Path.Combine(LauncherFolder, "VI-Runtime");
    private static readonly string Package = File.Exists(Path.Combine(InstalledRuntime, "vi-runtime.exe"))
        ? InstalledRuntime : LauncherFolder;
    private static readonly string BundledFsr = Path.Combine(Package, "fidelityfx");
    private static readonly string BundledDlss = Path.Combine(Package, "nvidia-sdk", "Streamline", "bin", "x64");
    private const string DlssFgOption = "DLSS Frame Generation 2×";
    private const string PreloadProgressPrefix = "VI_PRELOAD_PROGRESS|";
    private const int FirstMulti = 3;
    private const int LastMulti = 7;
    private readonly TextBox engine = new TextBox();
    private readonly TextBox game = new TextBox();
    private readonly TextBox cacheFolder = new TextBox();
    private readonly ComboBox console = Choices("Series X", "Series S");
    private readonly ComboBox resolution = Choices("1440p", "1080p to 1440p", "4K", "5120 × 1440", "3440 × 1440", "1080p (1920 × 1080)");
    private readonly ComboBox quality = Choices("Quality", "Balanced", "Performance", "DLAA", "Off");
    private readonly ComboBox fg = Choices("Off", "Ready, off", "FSR 2×", "Multi FG 2×", "Multi FG 3×",
        "Multi FG 4×", "Multi FG 5×", "Multi FG 6×");
    private readonly ComboBox cap = Choices("Uncapped", "30 FPS", "60 FPS", "120 FPS", "144 FPS");
    private readonly ComboBox reflex = Choices("On + boost", "On", "Off");
    private readonly CheckBox fullscreen = Toggle("Borderless fullscreen", true);
    private readonly CheckBox hdr = Toggle("HDR10");
    private readonly CheckBox centerUi = Toggle("Center UI on ultrawide", true);
    private readonly CheckBox firstScene = Toggle("Prioritize first-scene graphics", true);
    private readonly CheckBox rayTracing = Toggle("Ray tracing (experimental)");
    private readonly CheckBox preload = Toggle("Shader preload");
    private readonly Button play = new Button { Text = "Play", AutoSize = true };
    private readonly TextBox activity = new TextBox {
        Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical, Dock = DockStyle.Fill,
        Font = new Font("Consolas", 9), BackColor = Background, ForeColor = Muted,
        BorderStyle = BorderStyle.None, Margin = Padding.Empty, AccessibleName = "Activity log"
    };
    private readonly Label status = new Label { AutoSize = true, ForeColor = Muted };
    private readonly TableLayoutPanel preloadProgress = new TableLayoutPanel { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, ColumnCount = 1, Dock = DockStyle.Top, Visible = false };
    private readonly Label preloadPhase = new Label { AutoSize = true, ForeColor = Foreground, Margin = new Padding(0, 0, 0, 7) };
    private readonly PreloadMeter preloadBar = new PreloadMeter { Dock = DockStyle.Top, Height = 8, Margin = Padding.Empty };
    private readonly bool direct;
    private Process child;
    private bool preferDlssFg;
    private int detection;

    [STAThread]
    private static void Main()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
#if DIRECT_PLAY
        using (var launcher = new Launcher(true)) {
            if (launcher.preload.Checked) Application.Run(launcher);
            else launcher.Launch();
        }
#else
        Application.Run(new Launcher());
#endif
    }

    private Launcher() : this(false) { }

    private Launcher(bool direct)
    {
        this.direct = direct;
        Text = direct ? "VI" : "VI Settings";
        Icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Segoe UI", 10);
        BackColor = Background;
        ForeColor = Foreground;
        StartPosition = FormStartPosition.CenterScreen;
        InitializeSettings();
        if (direct) {
            BuildPreloadWindow();
            return;
        }

        MinimumSize = new Size(760, 670);
        ClientSize = new Size(850, 710);
        var outer = new TableLayoutPanel { ColumnCount = 1, RowCount = 7, Dock = DockStyle.Fill, Padding = new Padding(24, 18, 24, 20), AutoScroll = true };
        outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        for (int i = 0; i < 6; i++) outer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        outer.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        Controls.Add(outer);
        outer.Controls.Add(new Label {
            Text = "VI", Font = new Font("Segoe UI Semibold", 26), AutoSize = true,
            ForeColor = Accent, Margin = new Padding(0, 0, 0, 12)
        }, 0, 0);

        var pathsSection = Section("Paths");
        var paths = Grid(3);
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 132));
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        AddPath(paths, 0, "Runtime", engine, "VI runtime|vi-runtime.exe;vi-runtime-win10.exe|All executables|*.exe");
        AddPath(paths, 1, "Game executable", game, "Xbox title|game_scarlett_master.exe|All executables|*.exe");
        AddCachePath(paths);
        pathsSection.Controls.Add(paths);
        outer.Controls.Add(pathsSection, 0, 1);

        var graphicsSection = Section("Graphics");
        var options = Grid(4);
        for (int i = 0; i < 2; i++) {
            options.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 132));
            options.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        }
        AddChoice(options, 0, 0, "Console profile", console);
        AddChoice(options, 2, 0, "Resolution", resolution);
        AddChoice(options, 0, 1, "DLSS upscaling", quality);
        AddChoice(options, 2, 1, "Frame generation", fg);
        AddChoice(options, 0, 2, "Frame rate cap", cap);
        AddChoice(options, 2, 2, "NVIDIA Reflex", reflex);
        graphicsSection.Controls.Add(options);

        var flags = Grid(3);
        flags.Padding = new Padding(0, 4, 0, 0);
        for (int i = 0; i < 3; i++) flags.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f / 3));
        flags.Controls.Add(fullscreen, 0, 0);
        flags.Controls.Add(centerUi, 1, 0);
        flags.Controls.Add(firstScene, 2, 0);
        flags.Controls.Add(hdr, 0, 1);
        flags.Controls.Add(preload, 1, 1);
        flags.Controls.Add(rayTracing, 2, 1);
        graphicsSection.Controls.Add(flags);
        outer.Controls.Add(graphicsSection, 0, 2);

        var buttons = new FlowLayoutPanel { AutoSize = true, Dock = DockStyle.Top, Margin = new Padding(0, 0, 0, 8) };
        StyleButton(play, true);
        play.Click += (s,e) => Launch();
        buttons.Controls.Add(play);
        ButtonAction(buttons, "Save settings", () => {
            SaveSettings();
            status.Text = "Settings saved.";
        });
        if (!HasFsr) ButtonAction(buttons, "Install FSR files", () => Run(new[] { "get-fsr" }));
        if (!HasDlss) ButtonAction(buttons, "Install DLSS files", () => Run(new[] { "get-dlss" }, true));
        ButtonAction(buttons, "Open logs", () => {
            string dir = Path.Combine(runtimeHome, "logs");
            Directory.CreateDirectory(dir);
            Process.Start("explorer.exe", Quote(dir));
        });
        outer.Controls.Add(buttons, 0, 3);
        status.Text = File.Exists(game.Text) ? string.Empty : "Select the game executable.";
        status.Margin = new Padding(0, 0, 0, 8);
        status.MaximumSize = new Size(690, 0);
        status.Visible = status.Text.Length > 0;
        status.TextChanged += (s,e) => status.Visible = status.Text.Length > 0;
        outer.Controls.Add(status, 0, 4);
        AddPreloadProgress(outer, 5);
        var logSection = Section("Activity", true);
        var logFrame = new Panel { BackColor = Background, Dock = DockStyle.Fill, Padding = new Padding(10), Margin = Padding.Empty };
        logFrame.Controls.Add(activity);
        logSection.Controls.Add(logFrame);
        outer.Controls.Add(logSection, 0, 6);
        activity.HandleCreated += (s,e) => SetWindowTheme(activity.Handle, "DarkMode_Explorer", null);
        game.TextChanged += (s,e) => {
            if (child == null && status.Text == "Select the game executable." && File.Exists(game.Text))
                status.Text = string.Empty;
        };
        Shown += (s,e) => DetectFrameGeneration();
        engine.Validated += (s,e) => DetectFrameGeneration();
        fg.SelectionChangeCommitted += (s,e) => preferDlssFg = false;
        ActiveControl = play;
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    [DllImport("uxtheme.dll", CharSet = CharSet.Unicode)]
    private static extern int SetWindowTheme(IntPtr window, string application, string identifiers);

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        const int immersiveDarkMode = 20;
        const int olderImmersiveDarkMode = 19;
        const int captionColor = 35;
        const int captionTextColor = 36;
        var dark = 1;
        if (DwmSetWindowAttribute(Handle, immersiveDarkMode, ref dark, sizeof(int)) != 0)
            DwmSetWindowAttribute(Handle, olderImmersiveDarkMode, ref dark, sizeof(int));
        var caption = ColorTranslator.ToWin32(Background);
        var captionText = ColorTranslator.ToWin32(Foreground);
        DwmSetWindowAttribute(Handle, captionColor, ref caption, sizeof(int));
        DwmSetWindowAttribute(Handle, captionTextColor, ref captionText, sizeof(int));
    }

    private void InitializeSettings()
    {
        engine.Text = Path.Combine(Package, "vi-runtime.exe");
        if (HasFsr && HasDlss) fg.SelectedIndex = 2;
        LoadSettings();
        string nearby = Path.Combine(LauncherFolder, "game_scarlett_master.exe");
        if (!File.Exists(game.Text) && File.Exists(nearby)) game.Text = nearby;
        if (!File.Exists(game.Text)) {
            var configured = Path.Combine(LauncherFolder, "game-path.txt");
            try {
                if (File.Exists(configured)) {
                    string path = File.ReadAllText(configured).Trim();
                    if (File.Exists(path)) game.Text = path;
                }
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
    }

    private void BuildPreloadWindow()
    {
        ClientSize = new Size(520, 112);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        var content = Section("Shader preload");
        content.Dock = DockStyle.Fill;
        content.Padding = new Padding(18);
        Controls.Add(content);
        AddPreloadProgress(content, 1);
        Shown += (s,e) => Launch();
        FormClosing += (s,e) => {
            if (child == null || e.CloseReason != CloseReason.UserClosing) return;
            // keep reading the runtime's pipes after its preload window is hidden.
            e.Cancel = true;
            Hide();
        };
    }

    private void AddPreloadProgress(TableLayoutPanel parent, int row)
    {
        preloadProgress.BackColor = Surface;
        preloadProgress.Padding = direct ? Padding.Empty : new Padding(14, 11, 14, 12);
        preloadProgress.Margin = direct ? Padding.Empty : new Padding(0, 0, 0, 10);
        preloadProgress.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        preloadProgress.Controls.Add(preloadPhase);
        preloadProgress.Controls.Add(preloadBar);
        parent.Controls.Add(preloadProgress, 0, row);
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
        ApplyFrameGenerationSupport(supported);
    }

    private void ApplyFrameGenerationSupport(bool supported)
    {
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
            start.EnvironmentVariables.Remove("VI_STREAMLINE_PRESENT");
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

    private static TableLayoutPanel Section(string heading, bool fill = false)
    {
        var section = Grid(1);
        section.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        section.BackColor = Surface;
        section.Padding = new Padding(14, 11, 14, 12);
        section.Margin = new Padding(0, 0, 0, fill ? 0 : 12);
        if (fill) {
            section.AutoSize = false;
            section.Dock = DockStyle.Fill;
            section.RowCount = 2;
            section.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            section.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        }
        section.Controls.Add(new Label {
            Text = heading, AutoSize = true, Font = new Font("Segoe UI Semibold", 11),
            ForeColor = Foreground, Margin = new Padding(0, 0, 0, 8)
        });
        return section;
    }

    private static TableLayoutPanel Grid(int columns)
    {
        return new TableLayoutPanel { ColumnCount = columns, AutoSize = true, Dock = DockStyle.Top, Margin = Padding.Empty };
    }

    private static Label Caption(string title)
    {
        return new Label { Text = title, Anchor = AnchorStyles.Left, AutoSize = true, ForeColor = Muted, Margin = Padding.Empty };
    }

    private static CheckBox Toggle(string title, bool selected = false)
    {
        var toggle = new CheckBox {
            Text = title, AutoSize = true, Checked = selected, FlatStyle = FlatStyle.Flat,
            ForeColor = Foreground, Margin = new Padding(0, 4, 16, 2)
        };
        toggle.FlatAppearance.BorderColor = Border;
        toggle.FlatAppearance.CheckedBackColor = Color.FromArgb(39, 88, 81);
        return toggle;
    }

    private static void StyleButton(Button button, bool primary = false)
    {
        button.FlatStyle = FlatStyle.Flat;
        button.BackColor = primary ? Accent : Field;
        button.ForeColor = primary ? AccentInk : Foreground;
        button.FlatAppearance.BorderSize = primary ? 0 : 1;
        button.FlatAppearance.BorderColor = Border;
        button.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(144, 234, 214) : Border;
        button.FlatAppearance.MouseDownBackColor = primary ? Color.FromArgb(82, 194, 169) : Border;
        button.Font = new Font("Segoe UI Semibold", 10);
        button.Padding = new Padding(primary ? 18 : 7, 0, primary ? 18 : 7, 0);
        button.MinimumSize = new Size(primary ? 100 : 0, 31);
        button.Margin = new Padding(0, 0, 7, 4);
    }

    private static ComboBox Choices(params string[] choices)
    {
        var result = new DarkChoice {
            DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill, FlatStyle = FlatStyle.Flat,
            DrawMode = DrawMode.OwnerDrawFixed, ItemHeight = 21, BackColor = Field, ForeColor = Foreground,
            Margin = new Padding(0, 3, 12, 3)
        };
        result.DrawItem += (s,e) => {
            bool selected = (e.State & DrawItemState.Selected) != 0;
            using (var background = new SolidBrush(selected ? Border : Field))
                e.Graphics.FillRectangle(background, e.Bounds);
            if (e.Index < 0) return;
            var text = Rectangle.Inflate(e.Bounds, -5, 0);
            TextRenderer.DrawText(e.Graphics, result.GetItemText(result.Items[e.Index]), e.Font, text, Foreground,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
            e.DrawFocusRectangle();
        };
        result.Items.AddRange(choices);
        result.SelectedIndex = 0;
        return result;
    }

    private static void AddChoice(TableLayoutPanel grid, int column, int row, string title, ComboBox choice)
    {
        choice.AccessibleName = title;
        grid.Controls.Add(Caption(title), column, row);
        grid.Controls.Add(choice, column + 1, row);
    }

    private void AddPath(TableLayoutPanel grid, int row, string title, TextBox box, string filter)
    {
        StylePath(box, title);
        grid.Controls.Add(Caption(title), 0, row);
        grid.Controls.Add(box, 1, row);
        var browse = new Button { Text = "Browse…", AutoSize = true };
        StyleButton(browse);
        browse.Click += (s,e) => {
            using (var dialog = new OpenFileDialog { Filter = filter, CheckFileExists = true })
                if (dialog.ShowDialog(this) == DialogResult.OK) box.Text = dialog.FileName;
        };
        grid.Controls.Add(browse, 2, row);
    }

    private static void StylePath(TextBox box, string title)
    {
        box.Dock = DockStyle.Fill;
        box.AccessibleName = title;
        box.BackColor = Field;
        box.ForeColor = Foreground;
        box.BorderStyle = BorderStyle.FixedSingle;
        box.Margin = new Padding(0, 4, 8, 4);
    }

    private void AddCachePath(TableLayoutPanel grid)
    {
        grid.Controls.Add(Caption("Cache folder"), 0, 2);
        StylePath(cacheFolder, "Cache folder");
        grid.Controls.Add(cacheFolder, 1, 2);
        var buttons = new FlowLayoutPanel { AutoSize = true, Margin = Padding.Empty, WrapContents = false };
        ButtonAction(buttons, "Browse…", () => {
            using (var dialog = new FolderBrowserDialog { Description = "Choose the folder for VI's shader and pipeline cache." }) {
                if (Directory.Exists(cacheFolder.Text)) dialog.SelectedPath = cacheFolder.Text;
                else if (File.Exists(game.Text)) dialog.SelectedPath = Path.GetDirectoryName(Path.GetFullPath(game.Text));
                if (dialog.ShowDialog(this) == DialogResult.OK) cacheFolder.Text = dialog.SelectedPath;
            }
        });
        ButtonAction(buttons, "Default", () => cacheFolder.Clear());
        grid.Controls.Add(buttons, 2, 2);
        var hint = new Label { Text = "Default: VI-Cache beside the game.", AutoSize = true, ForeColor = Muted, Margin = Padding.Empty };
        grid.Controls.Add(hint, 1, 3);
        grid.SetColumnSpan(hint, 2);
    }

    private string CustomCachePath()
    {
        string path = cacheFolder.Text.Trim();
        if (path.Length == 0) return path;
        string root = Path.GetPathRoot(path);
        if (string.IsNullOrEmpty(root) || root.Length < 3)
            throw new IOException("Choose a full path for the cache folder or use the default.");
        path = Path.GetFullPath(path);
        if (File.Exists(path)) throw new IOException("The cache location must be a folder.");
        return path;
    }

    private void ButtonAction(FlowLayoutPanel panel, string label, Action action)
    {
        var button = new Button { Text = label, AutoSize = true };
        StyleButton(button);
        button.Click += (s,e) => { try { action(); } catch (Exception ex) { status.Text = ex.Message; } };
        panel.Controls.Add(button);
    }

    private void Launch()
    {
        try {
            if (!File.Exists(game.Text)) throw new IOException("Select the installed game executable.");
            if (preferDlssFg) {
                if (!File.Exists(engine.Text)) throw new IOException("Select a built vi-runtime.exe first.");
                bool supported = CanRunDlssFrameGeneration(engine.Text);
                if (direct && !supported)
                    throw new InvalidOperationException("The saved DLSS Frame Generation setting is unavailable on this GPU. Select a supported mode in VI-Settings.exe and save the settings.");
                ApplyFrameGenerationSupport(supported);
            }
            if (fg.SelectedIndex >= 2 && quality.SelectedIndex == 4) throw new InvalidOperationException("Select a DLSS upscaling mode to supply frame generation inputs.");
            if (MultiSelected && hdr.Checked) throw new InvalidOperationException("Multi FG uses SDR. Turn off HDR10 or select another frame generation mode.");
            string launchCache = CustomCachePath();
            if (launchCache.Length == 0)
                launchCache = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(game.Text)), "VI-Cache");
            if (!direct) SaveSettings();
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
            Run(args, showPreload: preload.Checked, launchCache: launchCache);
        } catch (Exception ex) {
            status.Text = ex.Message;
            if (direct) {
                ShowLaunchError(ex.Message);
                Close();
            }
        }
    }

    private static void ShowLaunchError(string message)
    {
        MessageBox.Show(message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
    }

    private static void Set(List<string> args, string key, string value)
    {
        args.Add("--set");
        args.Add("VI_" + key + "=" + value);
    }

    private static string Quote(string value)
    {
        return "\"" + value + "\"";
    }

    private void SetRuntimePaths(ProcessStartInfo start)
    {
        if (HasFsr) start.EnvironmentVariables["VI_FIDELITYFX_DIR"] = BundledFsr;
        if (HasDlss) start.EnvironmentVariables["VI_STREAMLINE_DIR"] = BundledDlss;
        else {
            string installed = Path.Combine(runtimeHome, "nvidia-sdk", "Streamline", "bin", "x64");
            if (File.Exists(Path.Combine(installed, "sl.interposer.dll")))
                start.EnvironmentVariables["VI_STREAMLINE_DIR"] = installed;
        }
    }

    private void Run(IEnumerable<string> args, bool refreshGpu = false, bool showPreload = false, string launchCache = null)
    {
        if (child != null) { status.Text = "A runtime task is already active."; return; }
        if (!File.Exists(engine.Text)) throw new IOException("Select a built vi-runtime.exe first.");
        string exe = Path.GetFullPath(engine.Text);
        activity.Clear();
        bool detached = direct && !showPreload;
        var start = new ProcessStartInfo(exe, string.Join(" ", args.Select(Quote))) {
            WorkingDirectory = Path.GetDirectoryName(exe), UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardError = !detached, RedirectStandardOutput = !detached
        };
        SetRuntimePaths(start);
        if (launchCache != null) start.EnvironmentVariables["VI_CACHE_DIR"] = launchCache;
        if (detached) {
            using (Process.Start(start)) { }
            return;
        }
        if (showPreload) start.EnvironmentVariables["VI_PRELOAD_PROGRESS"] = "1";
        var current = new Process { StartInfo = start };
        current.OutputDataReceived += (s,e) => Report(current, e.Data);
        current.ErrorDataReceived += (s,e) => Report(current, e.Data);
        current.Exited += (s,e) => {
            current.WaitForExit();
            int code = current.ExitCode;
            if (IsHandleCreated && !IsDisposed) BeginInvoke((Action)(() => {
                if (child != current) return;
                preloadProgress.Visible = false;
                status.Text = code == 0 ? "Finished." : "VI exited with code " + code + ". See the log.";
                play.Enabled = true;
                child = null;
                current.Dispose();
                if (direct) {
                    if (code != 0) ShowLaunchError(status.Text);
                    Close();
                    return;
                }
                if (refreshGpu && code == 0) DetectFrameGeneration();
            }));
        };
        current.Start();
        child = current;
        play.Enabled = false;
        status.Text = showPreload ? string.Empty : "Starting…";
        if (showPreload) {
            preloadPhase.Text = "Preparing shaders…";
            preloadBar.SetProgress(null);
            preloadProgress.Visible = true;
        }
        current.BeginErrorReadLine();
        current.BeginOutputReadLine();
        current.EnableRaisingEvents = true;
    }

    private void UpdatePreloadProgress(string line)
    {
        if (!preloadProgress.Visible) return;
        string[] fields = line.Split('|');
        long done, total;
        if (fields.Length != 4 ||
            !long.TryParse(fields[2], NumberStyles.None, CultureInfo.InvariantCulture, out done) ||
            !long.TryParse(fields[3], NumberStyles.None, CultureInfo.InvariantCulture, out total)) return;

        string phase;
        switch (fields[1]) {
            case "scan": phase = "Scanning game files"; break;
            case "translate": phase = "Translating shader files"; break;
            case "pipelines": phase = "Building recorded pipelines"; break;
            case "library": phase = "Building startup pipeline library"; break;
            case "complete": FinishPreload(true); return;
            case "cached": FinishPreload(true, "Using saved shader preload. Starting the game…"); return;
            case "failed": FinishPreload(false); return;
            default: return;
        }

        if (total == 0) {
            preloadBar.SetProgress(null);
            preloadPhase.Text = done == 0 ? phase + "…" : string.Format("{0} · {1:N0} processed", phase, done);
            return;
        }

        done = Math.Min(done, total);
        int percentage = (int)(100m * done / total);
        preloadBar.SetProgress(percentage);
        preloadPhase.Text = string.Format("{0} · {1:N0} / {2:N0} ({3}%)", phase, done, total, percentage);
    }

    private void FinishPreload(bool success, string message = null)
    {
        preloadProgress.Visible = false;
        status.Text = message ?? (success ? "Shaders preloaded. Starting the game…" : "Shader preload stopped. Starting the game…");
        if (direct) Hide();
    }

    private void Report(Process source, string line)
    {
        if (string.IsNullOrWhiteSpace(line) || !IsHandleCreated || IsDisposed) return;
        try { BeginInvoke((Action)(() => {
            if (child != source) return;
            if (line.StartsWith(PreloadProgressPrefix, StringComparison.Ordinal)) {
                UpdatePreloadProgress(line);
                return;
            }
            if (!direct) {
                if (activity.TextLength > 20000) activity.Clear();
                activity.AppendText(line + Environment.NewLine);
            }
            if (preloadProgress.Visible) {
                if (line.StartsWith("Shaders preloaded in ", StringComparison.Ordinal)) FinishPreload(true);
                if (line.StartsWith("The preload stopped (", StringComparison.Ordinal) ||
                    line.StartsWith("The preload did not start (", StringComparison.Ordinal)) FinishPreload(false);
            } else if (line.StartsWith("Log: ", StringComparison.Ordinal)) status.Text = "Running.";
        })); } catch (InvalidOperationException) { }
    }

    private void LoadSettings()
    {
        try {
            var rows = new List<string>();
            // let a concurrent save replace the profile while this launch reads its snapshot.
            using (var file = File.Open(Path.Combine(home, "profile.txt"), FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete))
            using (var reader = new StreamReader(file)) {
                string line;
                while ((line = reader.ReadLine()) != null) rows.Add(line);
            }
            if (rows.Count < 13 || rows.Count > 15) return;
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
            if (rows.Count >= 14) rayTracing.Checked = rows[13] == "1";
            if (rows.Count == 15) cacheFolder.Text = rows[14];
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
    }

    private void SaveSettings()
    {
        string savedCache = CustomCachePath();
        Directory.CreateDirectory(home);
        var savedFg = MultiSelected ? "multi:" + (fg.SelectedIndex - FirstMulti + 2)
            : (preferDlssFg || Equals(fg.SelectedItem, DlssFgOption) ? "3" : fg.SelectedIndex.ToString());
        IEnumerable<string> rows = new[] { engine.Text, game.Text }
            .Concat(new[] { console.SelectedIndex.ToString(), resolution.SelectedIndex.ToString(), quality.SelectedIndex.ToString(),
                savedFg, cap.SelectedIndex.ToString(), reflex.SelectedIndex.ToString() })
            .Concat(new[] { fullscreen, hdr, centerUi, firstScene, preload, rayTracing }.Select(box => box.Checked ? "1" : "0"))
            .Concat(new[] { savedCache });
        string profile = Path.Combine(home, "profile.txt");
        string pending = Path.Combine(home, Path.GetRandomFileName());
        try {
            File.WriteAllLines(pending, rows);
            // a direct launch can read the last complete profile while settings are saved.
            if (!File.Exists(profile)) {
                try { File.Move(pending, profile); return; }
                catch (IOException) { if (!File.Exists(profile)) throw; }
            }
            File.Replace(pending, profile, null);
        } finally {
            if (File.Exists(pending)) File.Delete(pending);
        }
    }

    private sealed class PreloadMeter : Control
    {
        private readonly Timer animation = new Timer { Interval = 24 };
        private int? percent = 0;
        private int segment;

        public PreloadMeter()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            AccessibleRole = AccessibleRole.ProgressBar;
            AccessibleName = "Shader preload progress";
            TabStop = false;
            animation.Tick += (sender, args) => {
                segment += 5;
                if (segment >= Width) segment = -Math.Max(18, Width / 4);
                Invalidate();
            };
        }

        public void SetProgress(int? value)
        {
            if (percent.HasValue && !value.HasValue) segment = 0;
            percent = value;
            animation.Enabled = Visible && !percent.HasValue;
            Invalidate();
        }

        protected override void OnVisibleChanged(EventArgs e)
        {
            base.OnVisibleChanged(e);
            animation.Enabled = Visible && !percent.HasValue;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(Field);
            int width = percent.HasValue ? Width * percent.Value / 100 : Math.Max(18, Width / 4);
            using (var fill = new SolidBrush(Accent))
                e.Graphics.FillRectangle(fill, percent.HasValue ? 0 : segment, 0, width, Height);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) animation.Dispose();
            base.Dispose(disposing);
        }
    }

    private sealed class DarkChoice : ComboBox
    {
        protected override void WndProc(ref Message message)
        {
            base.WndProc(ref message);
            const int paint = 0x000f;
            const int print = 0x0317;
            const int printClient = 0x0318;
            bool printing = message.Msg == print || message.Msg == printClient;
            if (message.Msg != paint && !printing) return;
            if (!IsHandleCreated || Width < 4 || Height < 4) return;
            using (var graphics = printing && message.WParam != IntPtr.Zero
                ? Graphics.FromHdc(message.WParam) : Graphics.FromHwnd(Handle)) {
                var width = SystemInformation.VerticalScrollBarWidth;
                int centerX = Width - width / 2 - 1;
                int centerY = Height / 2;
                using (var background = new SolidBrush(Field))
                    graphics.FillRectangle(background, Width - width - 2, 1, width + 1, Height - 2);
                using (var border = new Pen(Focused ? Accent : Border)) {
                    graphics.DrawRectangle(border, 0, 0, Width - 1, Height - 1);
                    graphics.DrawRectangle(border, 1, 1, Width - 3, Height - 3);
                }
                using (var arrow = new Pen(Foreground))
                    graphics.DrawLines(arrow, new[] {
                        new Point(centerX - 4, centerY - 2), new Point(centerX, centerY + 2),
                        new Point(centerX + 4, centerY - 2)
                    });
            }
        }
    }
}
