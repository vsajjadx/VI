using System;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

internal sealed class VisionLauncher : Form
{
    private static readonly Color Background = Color.FromArgb(16, 19, 25);
    private static readonly Color Surface = Color.FromArgb(25, 30, 39);
    private static readonly Color Field = Color.FromArgb(34, 41, 53);
    private static readonly Color Border = Color.FromArgb(68, 81, 101);
    private static readonly Color Foreground = Color.FromArgb(235, 241, 250);
    private static readonly Color Muted = Color.FromArgb(167, 182, 203);
    private static readonly Color Accent = Color.FromArgb(109, 224, 197);
    private static readonly Color AccentInk = Color.FromArgb(11, 39, 35);

    private static readonly Regex ProgressCount = new Regex(
        @"^\s*(\d+)\s+of\s+(\d+)(?:\s+in the (?:pipeline )?library)?(?:\s*[, ]|$)",
        RegexOptions.CultureInvariant);

    private readonly TextBox game = new TextBox();
    private readonly TextBox cache = new TextBox();
    private readonly ComboBox profile = Choice(new Option("Series S", "series-s"), new Option("Series X", "series-x"));
    private readonly ComboBox resolution = Choice();
    private readonly ComboBox dlss = Choice(
        new Option("Off", "off"), new Option("DLAA", "dlaa"), new Option("Quality", "quality"),
        new Option("Balanced", "balanced"), new Option("Performance", "performance"));
    private readonly ComboBox framegenType = Choice(
        new Option("Auto", "auto"), new Option("DLSS", "dlss"), new Option("FSR 3", "fsr"));
    private readonly ComboBox framegen = Choice(new Option("Off", "0"), new Option("2×", "2"));
    private readonly ComboBox fps = Choice(
        new Option("Uncapped", "1000"), new Option("30 FPS", "30"), new Option("60 FPS", "60"),
        new Option("120 FPS", "120"), new Option("144 FPS", "144"));
    private readonly CheckBox warm = Toggle("Warm up shaders before Play");
    private readonly CheckBox closeOnLaunch = Toggle("Close launcher when the game starts");
    private readonly CheckBox focusPlay = Toggle("Select Play on startup");
    private readonly CheckBox revalidateGame = Toggle("Check game path on startup");
    private readonly ComboBox windowMode = Choice(
        new Option("Windowed", "windowed"), new Option("Maximized", "maximized"), new Option("Fullscreen", "fullscreen"));
    private readonly Label cacheLocation = new Label { ForeColor = Muted, Dock = DockStyle.Fill, AutoEllipsis = true, Height = 22 };
    private readonly Button play = ActionButton("Play", true);
    private readonly Label status = new Label { ForeColor = Muted, Dock = DockStyle.Top, AutoEllipsis = true, Height = 32 };
    private readonly ProgressBar progress = new ProgressBar { Dock = DockStyle.Top, Height = 8, Visible = false };
    private readonly ToolTip help = new ToolTip();
    private readonly System.Windows.Forms.Timer progressTimer = new System.Windows.Forms.Timer { Interval = 130 };

    private TableLayoutPanel paths;
    private TableLayoutPanel graphics;
    private TableLayoutPanel startup;
    private FlowLayoutPanel actions;
    private string progressNotice;
    private bool busy;
    private bool closeWhenFinished;
    private bool fullscreenWindow;

    [STAThread]
    private static void Main()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        try {
#if DIRECT_PLAY
            ViRuntime.Play(ViRuntime.Load(), null);
#else
            Application.Run(new VisionLauncher());
#endif
        } catch (Exception error) {
            MessageBox.Show(error.Message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }

    private VisionLauncher()
    {
        Text = "VI Settings";
        Icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Segoe UI", 10);
        BackColor = Background;
        ForeColor = Foreground;
        StartPosition = FormStartPosition.CenterScreen;
        AutoScaleMode = AutoScaleMode.Font;
        MinimumSize = new Size(740, 475);
        ClientSize = new Size(850, 560);

        var outer = Grid(1);
        outer.Padding = new Padding(24, 14, 24, 14);
        outer.Dock = DockStyle.Fill;
        outer.AutoScroll = true;
        outer.AutoSize = false;
        outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        Controls.Add(outer);
        BuildPaths(outer);
        BuildGraphics(outer);
        BuildStartup(outer);
        BuildActions(outer);

        status.AccessibleName = "Status";
        status.Margin = new Padding(0, 0, 0, 3);
        outer.Controls.Add(status, 0, 4);
        progress.AccessibleName = "Shader preparation progress";
        progress.Margin = new Padding(0, 2, 0, 4);
        outer.Controls.Add(progress, 0, 5);
        progressTimer.Tick += (sender, args) => ShowProgress();

        var settings = ViRuntime.Load();
        game.Text = settings.GamePath ?? "";
        cache.Text = settings.CacheDirectory ?? "";
        SelectValue(profile, settings.Profile);
        SetResolutions(settings.Resolution);
        SelectValue(dlss, settings.Dlss);
        SelectValue(framegenType, settings.FramegenType);
        SelectNumber(framegen, settings.Framegen, 3, 6, "× (saved)");
        SelectNumber(fps, settings.Fps, 1, 999, " FPS");
        warm.Checked = settings.WarmBeforePlay;
        closeOnLaunch.Checked = settings.CloseOnLaunch;
        focusPlay.Checked = settings.FocusPlayOnStart;
        revalidateGame.Checked = settings.RevalidateGameDirectory;
        SelectValue(windowMode, settings.WindowMode);
        ApplyStartupWindowMode(Value(windowMode));
        profile.SelectedIndexChanged += (sender, args) => SetResolutions(Value(resolution));
        framegenType.SelectedIndexChanged += (sender, args) => KeepFsrAtTwoFrames();
        framegen.SelectedIndexChanged += (sender, args) => KeepFsrAtTwoFrames();
        KeepFsrAtTwoFrames();
        if (settings.RevalidateGameDirectory) CheckStartupStatus(settings);
        game.Validated += (sender, args) => UpdateCacheLocation();
        cache.TextChanged += (sender, args) => UpdateCacheLocation();
        UpdateCacheLocation();
        ActiveControl = settings.FocusPlayOnStart ? (Control)play : game;
    }

    private void CheckStartupStatus(ViSettings settings)
    {
        if (!File.Exists(game.Text) && !(Directory.Exists(game.Text)
            && File.Exists(Path.Combine(game.Text, "game_scarlett_master.exe")))) {
            status.Text = "Select the game executable.";
            return;
        }
        try {
            if (ViRuntime.IsPrepared(settings)) status.Text = "Shader preparation is up to date.";
        } catch (System.Security.SecurityException) {
            status.Text = "Shader preparation status is unavailable.";
        } catch (UnauthorizedAccessException) {
            status.Text = "Shader preparation status is unavailable.";
        }
    }

    private void BuildPaths(TableLayoutPanel outer)
    {
        paths = Section("Paths");
        var rows = Grid(3);
        rows.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 132));
        rows.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        rows.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));

        var engine = new TextBox { Text = ViRuntime.EnginePath, ReadOnly = true };
        StylePath(engine, "Runtime");
        rows.Controls.Add(Caption("Runtime"), 0, 0);
        rows.Controls.Add(engine, 1, 0);
        rows.SetColumnSpan(engine, 2);
        help.SetToolTip(engine, "The VI runtime used by both launchers.");

        StylePath(game, "Game executable");
        rows.Controls.Add(Caption("Game executable"), 0, 1);
        rows.Controls.Add(game, 1, 1);
        var browseGame = ActionButton("Browse…");
        browseGame.Click += (sender, args) => BrowseGame();
        rows.Controls.Add(browseGame, 2, 1);

        StylePath(cache, "Shader cache");
        rows.Controls.Add(Caption("Shader cache"), 0, 2);
        rows.Controls.Add(cache, 1, 2);
        var cacheActions = ButtonRow();
        AddAction(cacheActions, "Browse…", BrowseCache);
        AddAction(cacheActions, "Default", () => cache.Clear());
        rows.Controls.Add(cacheActions, 2, 2);
        help.SetToolTip(cache, "Leave blank to reuse the default VI shader cache.");
        rows.Controls.Add(cacheLocation, 1, 3);
        rows.SetColumnSpan(cacheLocation, 2);

        paths.Controls.Add(rows);
        outer.Controls.Add(paths, 0, 0);
    }

    private void BuildGraphics(TableLayoutPanel outer)
    {
        graphics = Section("Graphics");
        var options = Grid(4);
        for (int i = 0; i < 2; i++) {
            options.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 132));
            options.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        }
        AddChoice(options, 0, 0, "Console profile", profile);
        AddChoice(options, 2, 0, "Resolution", resolution);
        AddChoice(options, 0, 1, "DLSS upscaling", dlss);
        AddChoice(options, 2, 1, "Frame generation", framegen);
        AddChoice(options, 0, 2, "Frame rate cap", fps);
        AddChoice(options, 2, 2, "FG backend", framegenType);
        graphics.Controls.Add(options);
        help.SetToolTip(profile, "Series S uses a smaller internal render resolution.");
        help.SetToolTip(framegenType, "Auto selects DLSS or FSR on the current GPU. FSR supports up to 2×.");
        help.SetToolTip(framegen, "Frame generation adds display frames. The game's render rate is measured separately.");

        outer.Controls.Add(graphics, 0, 1);
    }

    private void BuildStartup(TableLayoutPanel outer)
    {
        startup = Section("Startup");
        var mode = Grid(2);
        mode.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 132));
        mode.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 182));
        AddChoice(mode, 0, 0, "Launcher window", windowMode);
        help.SetToolTip(windowMode, "Applies next time you open VI Settings. In fullscreen, Esc restores the window.");
        startup.Controls.Add(mode);
        var toggles = ButtonRow();
        toggles.Controls.Add(warm);
        toggles.Controls.Add(closeOnLaunch);
        toggles.Controls.Add(focusPlay);
        toggles.Controls.Add(revalidateGame);
        startup.Controls.Add(toggles);
        outer.Controls.Add(startup, 0, 2);
    }

    private void BuildActions(TableLayoutPanel outer)
    {
        actions = ButtonRow();
        play.Click += async (sender, args) => await Run(
            "Starting the game…", "Game started.", ViRuntime.Play, true);
        actions.Controls.Add(play);
        AddAction(actions, "Save settings", SaveSettings);
        AddAction(actions, "Compile shaders", async () => await Run(
            "Compiling shaders…", "Shader compilation finished.", ViRuntime.CompileShaders));
        AddAction(actions, "Warm up shaders", async () => await Run(
            "Preparing shaders…", "Shader preparation finished.",
            (settings, report) => ViRuntime.Prepare(settings, report, false)));
        var refresh = AddAction(actions, "Refresh preparation", async () => await Run(
            "Refreshing shader preparation…", "Shader preparation refreshed.",
            (settings, report) => ViRuntime.Prepare(settings, report, true)));
        help.SetToolTip(refresh, "Run preparation again using the existing shader cache.");
        AddAction(actions, "Open logs", OpenLogs);
        outer.Controls.Add(actions, 0, 3);
    }

    private void BrowseGame()
    {
        using (var dialog = new OpenFileDialog {
            Filter = "Xbox title|game_scarlett_master.exe|All executables|*.exe",
            CheckFileExists = true
        }) {
            if (dialog.ShowDialog(this) == DialogResult.OK) game.Text = dialog.FileName;
        }
    }

    private void BrowseCache()
    {
        using (var dialog = new FolderBrowserDialog {
            Description = "Select the VI shader cache folder",
            SelectedPath = cache.Text
        }) {
            if (dialog.ShowDialog(this) == DialogResult.OK) cache.Text = dialog.SelectedPath;
        }
    }

    private void UpdateCacheLocation()
    {
        try {
            string location = ViRuntime.EffectiveCache(ReadSettings());
            cacheLocation.Text = location;
            help.SetToolTip(cacheLocation, location);
        } catch (ArgumentException) {
            cacheLocation.Text = "";
        } catch (InvalidOperationException) {
            cacheLocation.Text = "";
        }
    }

    private void OpenLogs()
    {
        try {
            string folder = ViRuntime.LogsDirectory;
            if (!Directory.Exists(folder)) {
                status.Text = "No launch logs yet.";
                return;
            }
            Process.Start(new ProcessStartInfo(folder) { UseShellExecute = true });
        } catch (Exception error) {
            ShowError(error);
        }
    }

    private void SetResolutions(string selected)
    {
        bool seriesS = Value(profile) == "series-s";
        resolution.Items.Clear();
        if (seriesS) {
            resolution.Items.Add(new Option("1080p", "1080"));
            resolution.Items.Add(new Option("1440p", "s-1440"));
        } else {
            resolution.Items.Add(new Option("1440p", "1440"));
            resolution.Items.Add(new Option("1080p to 1440p", "1080to1440"));
            resolution.Items.Add(new Option("4K", "4k"));
        }
        SelectValue(resolution, selected);
    }

    private void KeepFsrAtTwoFrames()
    {
        if (Value(framegenType) == "fsr" && Number(framegen) > 2) SelectValue(framegen, "2");
    }

    private ViSettings ReadSettings()
    {
        return new ViSettings {
            GamePath = game.Text.Trim(),
            Profile = Value(profile),
            Resolution = Value(resolution),
            Dlss = Value(dlss),
            FramegenType = Value(framegenType),
            Framegen = Number(framegen),
            Fps = Number(fps),
            CacheDirectory = cache.Text.Trim(),
            WarmBeforePlay = warm.Checked,
            CloseOnLaunch = closeOnLaunch.Checked,
            WindowMode = Value(windowMode),
            FocusPlayOnStart = focusPlay.Checked,
            RevalidateGameDirectory = revalidateGame.Checked
        };
    }

    private void SaveSettings()
    {
        try {
            ViRuntime.Save(ReadSettings());
            status.Text = "Settings saved.";
        } catch (Exception error) {
            ShowError(error);
        }
    }

    private async Task Run(string starting, string finished, Action<ViSettings, Action<string>> operation, bool launch = false)
    {
        if (busy) return;

        ViSettings settings = ReadSettings();
        try {
            ViRuntime.Save(settings);
        } catch (Exception error) {
            ShowError(error);
            return;
        }

        SetBusy(true);
        status.Text = starting;
        bool started = false;
        try {
            // the backend invokes progress on a worker; the form only reads it on its own thread.
            await Task.Run(() => operation(settings, line => {
                if (!string.IsNullOrWhiteSpace(line)) Interlocked.Exchange(ref progressNotice, line);
            }));
            status.Text = finished;
            started = launch;
        } catch (Exception error) {
            if (closeWhenFinished) Show();
            closeWhenFinished = false;
            ShowError(error);
        } finally {
            SetBusy(false);
        }
        if (closeWhenFinished || (started && settings.CloseOnLaunch)) Close();
    }

    private void SetBusy(bool active)
    {
        busy = active;
        paths.Enabled = graphics.Enabled = startup.Enabled = actions.Enabled = !active;
        Interlocked.Exchange(ref progressNotice, null);
        progress.Visible = active;
        progress.Style = ProgressBarStyle.Marquee;
        progressTimer.Enabled = active;
    }

    private void ShowProgress()
    {
        var line = Interlocked.Exchange(ref progressNotice, null);
        if (!busy || line == null) return;

        line = line.Trim();
        status.Text = line.Length > 240 ? line.Substring(0, 240) : line;
        Match match = ProgressCount.Match(line);
        int done, total;
        if (match.Success && int.TryParse(match.Groups[1].Value, out done)
            && int.TryParse(match.Groups[2].Value, out total) && total > 0) {
            progress.Style = ProgressBarStyle.Continuous;
            progress.Value = Math.Min(100, (int)(100L * done / total));
        } else if (line.IndexOf("shader", StringComparison.OrdinalIgnoreCase) >= 0
            || line.StartsWith("into the pipeline library", StringComparison.OrdinalIgnoreCase)) {
            progress.Style = ProgressBarStyle.Marquee;
        }
    }

    private void ShowError(Exception error)
    {
        status.Text = error.Message;
        MessageBox.Show(this, error.Message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
    }

    private void ApplyStartupWindowMode(string mode)
    {
        if (mode == "fullscreen") {
            fullscreenWindow = true;
            StartPosition = FormStartPosition.Manual;
            FormBorderStyle = FormBorderStyle.None;
            Bounds = Screen.FromPoint(Cursor.Position).Bounds;
        } else if (mode == "maximized") {
            WindowState = FormWindowState.Maximized;
        }
    }

    protected override bool ProcessCmdKey(ref Message message, Keys keyData)
    {
        if (fullscreenWindow && keyData == Keys.Escape) {
            fullscreenWindow = false;
            FormBorderStyle = FormBorderStyle.Sizable;
            ClientSize = new Size(850, 560);
            CenterToScreen();
            return true;
        }
        return base.ProcessCmdKey(ref message, keyData);
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (busy && e.CloseReason == CloseReason.UserClosing) {
            // keep ownership of a preparation already handed to the engine.
            closeWhenFinished = true;
            Hide();
            e.Cancel = true;
        }
        base.OnFormClosing(e);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing) {
            progressTimer.Dispose();
            help.Dispose();
        }
        base.Dispose(disposing);
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int enabled, int size);

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        int dark = 1;
        try {
            if (DwmSetWindowAttribute(Handle, 20, ref dark, sizeof(int)) != 0)
                DwmSetWindowAttribute(Handle, 19, ref dark, sizeof(int));
        } catch (DllNotFoundException) {
        } catch (EntryPointNotFoundException) {
        }
    }

    private static TableLayoutPanel Section(string heading)
    {
        var section = Grid(1);
        section.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        section.BackColor = Surface;
        section.Padding = new Padding(14, 11, 14, 12);
        section.Margin = new Padding(0, 0, 0, 12);
        section.Controls.Add(new Label {
            Text = heading, AutoSize = true, Font = new Font("Segoe UI Semibold", 11),
            ForeColor = Foreground, Margin = new Padding(0, 0, 0, 8)
        });
        return section;
    }

    private static TableLayoutPanel Grid(int columns)
    {
        return new TableLayoutPanel {
            ColumnCount = columns, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink,
            Dock = DockStyle.Top, Margin = Padding.Empty
        };
    }

    private static FlowLayoutPanel ButtonRow()
    {
        return new FlowLayoutPanel {
            AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Top,
            Margin = Padding.Empty, WrapContents = true
        };
    }

    private static Label Caption(string title)
    {
        return new Label { Text = title, AutoSize = true, Anchor = AnchorStyles.Left, ForeColor = Muted, Margin = Padding.Empty };
    }

    private static CheckBox Toggle(string title)
    {
        var result = new CheckBox {
            Text = title, AutoSize = true, FlatStyle = FlatStyle.Flat,
            ForeColor = Foreground, Margin = new Padding(0, 7, 16, 2)
        };
        result.FlatAppearance.BorderColor = Border;
        result.FlatAppearance.CheckedBackColor = Color.FromArgb(39, 88, 81);
        return result;
    }

    private static Button ActionButton(string title, bool primary = false)
    {
        var result = new Button {
            Text = title, AutoSize = true, FlatStyle = FlatStyle.Flat,
            BackColor = primary ? Accent : Field, ForeColor = primary ? AccentInk : Foreground,
            Font = new Font("Segoe UI Semibold", 10), MinimumSize = new Size(primary ? 100 : 0, 31),
            Padding = new Padding(primary ? 18 : 7, 0, primary ? 18 : 7, 0),
            Margin = new Padding(0, 0, 7, 4)
        };
        result.FlatAppearance.BorderSize = primary ? 0 : 1;
        result.FlatAppearance.BorderColor = Border;
        result.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(144, 234, 214) : Border;
        result.FlatAppearance.MouseDownBackColor = primary ? Color.FromArgb(82, 194, 169) : Border;
        return result;
    }

    private static Button AddAction(Control row, string label, Action click)
    {
        var button = ActionButton(label);
        button.Click += (sender, args) => click();
        row.Controls.Add(button);
        return button;
    }

    private static void StylePath(TextBox box, string label)
    {
        box.AccessibleName = label;
        box.Dock = DockStyle.Fill;
        box.BackColor = Field;
        box.ForeColor = Foreground;
        box.BorderStyle = BorderStyle.FixedSingle;
        box.Margin = new Padding(0, 3, 8, 3);
    }

    private static ComboBox Choice(params Option[] items)
    {
        var result = new DarkChoice {
            DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill, FlatStyle = FlatStyle.Flat,
            DrawMode = DrawMode.OwnerDrawFixed, ItemHeight = 21, BackColor = Field, ForeColor = Foreground,
            Margin = new Padding(0, 3, 12, 3)
        };
        result.DrawItem += (sender, args) => {
            bool selected = (args.State & DrawItemState.Selected) != 0;
            using (var fill = new SolidBrush(selected ? Border : Field))
                args.Graphics.FillRectangle(fill, args.Bounds);
            if (args.Index < 0) return;
            TextRenderer.DrawText(args.Graphics, result.GetItemText(result.Items[args.Index]), args.Font,
                Rectangle.Inflate(args.Bounds, -5, 0), Foreground,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
            args.DrawFocusRectangle();
        };
        result.Items.AddRange(items);
        if (items.Length != 0) result.SelectedIndex = 0;
        return result;
    }

    private static void AddChoice(TableLayoutPanel grid, int column, int row, string label, ComboBox box)
    {
        box.AccessibleName = label;
        grid.Controls.Add(Caption(label), column, row);
        grid.Controls.Add(box, column + 1, row);
    }

    private static string Value(ComboBox box)
    {
        var option = box.SelectedItem as Option;
        return option == null ? null : option.Value;
    }

    private static int Number(ComboBox box)
    {
        return int.Parse(Value(box), CultureInfo.InvariantCulture);
    }

    private static void SelectValue(ComboBox box, string value)
    {
        for (int i = 0; i < box.Items.Count; i++) {
            if (string.Equals(((Option)box.Items[i]).Value, value, StringComparison.OrdinalIgnoreCase)) {
                box.SelectedIndex = i;
                return;
            }
        }
        box.SelectedIndex = 0;
    }

    private static void SelectNumber(ComboBox box, int value, int firstExtra, int lastExtra, string suffix)
    {
        string number = value.ToString(CultureInfo.InvariantCulture);
        SelectValue(box, number);
        if (Value(box) != number && value >= firstExtra && value <= lastExtra)
            box.SelectedIndex = box.Items.Add(new Option(number + suffix, number));
    }

    private sealed class Option
    {
        private readonly string label;
        internal readonly string Value;

        internal Option(string label, string value)
        {
            this.label = label;
            Value = value;
        }

        public override string ToString() { return label; }
    }

    private sealed class DarkChoice : ComboBox
    {
        protected override void WndProc(ref Message message)
        {
            base.WndProc(ref message);
            bool print = message.Msg == 0x0317 || message.Msg == 0x0318;
            if ((message.Msg != 0x000f && !print) || !IsHandleCreated || Width < 4 || Height < 4) return;

            using (var graphics = print && message.WParam != IntPtr.Zero
                ? Graphics.FromHdc(message.WParam) : Graphics.FromHwnd(Handle)) {
                int width = SystemInformation.VerticalScrollBarWidth;
                int x = Width - width / 2 - 1;
                int y = Height / 2;
                using (var fill = new SolidBrush(Field))
                    graphics.FillRectangle(fill, Width - width - 2, 1, width + 1, Height - 2);
                using (var border = new Pen(Focused ? Accent : Border)) {
                    graphics.DrawRectangle(border, 0, 0, Width - 1, Height - 1);
                    graphics.DrawRectangle(border, 1, 1, Width - 3, Height - 3);
                }
                using (var arrow = new Pen(Foreground))
                    graphics.DrawLines(arrow, new[] {
                        new Point(x - 4, y - 2), new Point(x, y + 2), new Point(x + 4, y - 2)
                    });
            }
        }
    }
}
