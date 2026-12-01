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
    private static readonly Color Background = Color.FromArgb(15, 19, 26);
    private static readonly Color Surface = Color.FromArgb(25, 32, 43);
    private static readonly Color Field = Color.FromArgb(36, 47, 61);
    private static readonly Color Hover = Color.FromArgb(48, 65, 81);
    private static readonly Color Border = Color.FromArgb(110, 132, 154);
    private static readonly Color Foreground = Color.FromArgb(247, 250, 253);
    private static readonly Color Muted = Color.FromArgb(200, 213, 227);
    private static readonly Color Accent = Color.FromArgb(139, 232, 198);
    private static readonly Color AccentInk = Color.FromArgb(13, 41, 34);
    private static readonly Color Selection = Color.FromArgb(35, 92, 83);

    private readonly TextBox game = new TextBox();
    private readonly string cacheDirectory;
    private readonly bool nightFill;
    private readonly ComboBox profile = Choice(new Option("Series S", "series-s"), new Option("Series X", "series-x"));
    private readonly ComboBox resolution = Choice();
    private readonly ComboBox dlss = Choice(
        new Option("FSR (game)", "off"), new Option("DLSS DLAA", "dlaa"), new Option("DLSS Quality", "quality"),
        new Option("DLSS Balanced", "balanced"), new Option("DLSS Performance", "performance"));
    private readonly ComboBox framegenType = Choice(
        new Option("Auto", "auto"), new Option("DLSS", "dlss"), new Option("FSR 3", "fsr"));
    private readonly ComboBox framegen = Choice(new Option("Off", "0"), new Option("2×", "2"));
    private readonly ComboBox fps = Choice(
        new Option("Uncapped", "1000"), new Option("30 FPS", "30"), new Option("60 FPS", "60"),
        new Option("120 FPS", "120"), new Option("144 FPS", "144"));
    private readonly CheckBox closeOnLaunch = Toggle("Close launcher when the game starts");
    private readonly CheckBox focusPlay = Toggle("Select Play on startup");
    private readonly CheckBox revalidateGame = Toggle("Check game path on startup");
    private readonly CheckBox framegenReady = Toggle("Prepare frame generation for F1");
    private readonly CheckBox mouseKeyboard = Toggle("Mouse and keyboard");
    private readonly Button play = ActionButton("Play", true);
    private readonly Label status = new Label {
        ForeColor = Foreground, Dock = DockStyle.Top, AutoEllipsis = true,
        TextAlign = ContentAlignment.MiddleLeft, UseMnemonic = false, Margin = Padding.Empty
    };
    private readonly ProgressBar progress = new ProgressBar {
        Dock = DockStyle.Top, Height = 10, Visible = false, Margin = new Padding(0, 4, 0, 0)
    };
    private readonly ToolTip help = new ToolTip();
    private readonly System.Windows.Forms.Timer progressTimer = new System.Windows.Forms.Timer { Interval = 130 };

    private TableLayoutPanel paths;
    private TableLayoutPanel graphics;
    private TableLayoutPanel startup;
    private TableLayoutPanel maintenance;
    private FlowLayoutPanel actions;
    private string progressNotice;
    private bool busy;
    private bool closeWhenFinished;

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
        Font = new Font("Segoe UI", 12);
        BackColor = Background;
        ForeColor = Foreground;
        StartPosition = FormStartPosition.CenterScreen;
        AutoScaleMode = AutoScaleMode.Font;
        ClientSize = new Size(940, 610);
        MinimumSize = SizeFromClientSize(new Size(900, 610));

        var content = new Panel { Dock = DockStyle.Fill, TabIndex = 0 };
        var outer = Grid(1);
        outer.Padding = new Padding(22, 18, 22, 6);
        outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        content.Controls.Add(outer);
        Controls.Add(content);

        SuspendLayout();
        BuildPaths(outer);
        var settingsGrid = Grid(2);
        settingsGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 53));
        settingsGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 47));
        BuildGraphics(settingsGrid);

        var sidebar = Grid(1);
        sidebar.Margin = new Padding(12, 0, 0, 0);
        sidebar.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        BuildStartup(sidebar);
        BuildMaintenance(sidebar);
        settingsGrid.Controls.Add(sidebar, 1, 0);
        outer.Controls.Add(settingsGrid, 0, 1);
        BuildFooter();
        ResumeLayout(true);

        progressTimer.Tick += (sender, args) => ShowProgress();

        var settings = ViRuntime.Load();
        game.Text = settings.GamePath ?? "";
        cacheDirectory = settings.CacheDirectory;
        nightFill = settings.NightFill;
        SelectValue(profile, settings.Profile);
        SetResolutions(settings.Resolution);
        SelectValue(dlss, settings.Dlss);
        SelectValue(framegenType, settings.FramegenType);
        SelectNumber(framegen, settings.Framegen, 3, 6, "× (saved)");
        SelectNumber(fps, settings.Fps, 1, 999, " FPS");
        closeOnLaunch.Checked = settings.CloseOnLaunch;
        focusPlay.Checked = settings.FocusPlayOnStart;
        revalidateGame.Checked = settings.RevalidateGameDirectory;
        framegenReady.Checked = settings.FramegenReady;
        mouseKeyboard.Checked = settings.MouseKeyboard;
        profile.SelectedIndexChanged += (sender, args) => SetResolutions(Value(resolution));
        framegenType.SelectedIndexChanged += (sender, args) => KeepFsrAtTwoFrames();
        framegen.SelectedIndexChanged += (sender, args) => KeepFsrAtTwoFrames();
        resolution.SelectedIndexChanged += (sender, args) => SetFramegenAvailability();
        SetFramegenAvailability();
        KeepFsrAtTwoFrames();
        if (settings.RevalidateGameDirectory) CheckStartupStatus(settings);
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
        paths = Section("Installation");
        var rows = Grid(3);
        rows.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        rows.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        rows.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));

        StylePath(game, "Game executable");
        rows.Controls.Add(Caption("Game executable"), 0, 0);
        rows.Controls.Add(game, 1, 0);
        var browseGame = ActionButton("Browse…");
        browseGame.Click += (sender, args) => BrowseGame();
        rows.Controls.Add(browseGame, 2, 0);

        paths.Controls.Add(rows, 0, 1);
        outer.Controls.Add(paths, 0, 0);
    }

    private void BuildGraphics(TableLayoutPanel outer)
    {
        graphics = Section("Graphics");
        var options = Grid(2);
        options.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        options.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        // the owner-drawn combo height includes its item, border, and row spacing.
        float choiceRowHeight = Font.Height + 30;
        options.RowCount = 6;
        for (int row = 0; row < options.RowCount; row++)
            options.RowStyles.Add(row % 2 == 0 ? new RowStyle(SizeType.AutoSize) : new RowStyle(SizeType.Absolute, choiceRowHeight));

        AddChoice(options, 0, 0, "Console profile", profile);
        AddChoice(options, 1, 0, "Resolution", resolution);
        AddChoice(options, 0, 2, "Upscaling", dlss);
        AddChoice(options, 1, 2, "Frame generation", framegen);
        AddChoice(options, 0, 4, "FG backend", framegenType);
        AddChoice(options, 1, 4, "Frame rate cap", fps);

        graphics.Controls.Add(options, 0, 1);
        graphics.Controls.Add(mouseKeyboard, 0, 2);
        help.SetToolTip(profile, "Series S uses a smaller internal render resolution.");
        help.SetToolTip(framegenType, "Auto selects DLSS or FSR on the current GPU. FSR supports up to 2×.");
        help.SetToolTip(framegen, "Frame generation adds display frames. The game's render rate is measured separately.");

        outer.Controls.Add(graphics, 0, 0);
    }

    private void BuildStartup(TableLayoutPanel outer)
    {
        startup = Section("Startup");
        var toggles = Grid(1);
        toggles.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        toggles.Controls.Add(closeOnLaunch, 0, 0);
        toggles.Controls.Add(focusPlay, 0, 1);
        toggles.Controls.Add(revalidateGame, 0, 2);
        toggles.Controls.Add(framegenReady, 0, 3);
        help.SetToolTip(framegenReady, "With DLSS upscaling, keeps the selected backend ready so F1 can turn it on during play.");
        startup.Controls.Add(toggles, 0, 1);
        outer.Controls.Add(startup, 0, 0);
    }

    private void BuildMaintenance(TableLayoutPanel outer)
    {
        maintenance = Section("Shader cache");
        maintenance.Margin = Padding.Empty;
        var tools = Grid(2);
        tools.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        tools.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        AddAction(tools, "Compile shaders", async () => await Run(
            "Compiling shaders…", "Shader compilation finished.", ViRuntime.CompileShaders));
        AddAction(tools, "Deep warm-up", async () => await Run(
            "Preparing shaders…", "Shader preparation finished.", (settings, report) => ViRuntime.Prepare(settings, report, false)));
        var refresh = AddAction(tools, "Refresh preparation", async () => await Run(
            "Refreshing shader preparation…", "Shader preparation refreshed.", (settings, report) => ViRuntime.Prepare(settings, report, true)));
        help.SetToolTip(refresh, "Run preparation again using the existing shader cache.");
        AddAction(tools, "Open logs", OpenLogs);
        foreach (Button button in tools.Controls) button.Dock = DockStyle.Fill;
        maintenance.Controls.Add(tools, 0, 1);
        outer.Controls.Add(maintenance, 0, 1);
    }

    private void BuildFooter()
    {
        var footer = Grid(1);
        footer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        footer.RowCount = 3;
        footer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        footer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        // keep space for the progress bar so preparation does not move the settings.
        footer.RowStyles.Add(new RowStyle(SizeType.Absolute, progress.Height + progress.Margin.Vertical));
        footer.Dock = DockStyle.Bottom;
        footer.BackColor = Surface;
        footer.Padding = new Padding(22, 13, 22, 13);
        footer.TabIndex = 1;

        actions = ButtonRow();
        play.Click += async (sender, args) => await Run(
            "Starting the game…", "Game started.", ViRuntime.Play, true);
        actions.Controls.Add(play);
        var diagnostics = AddAction(actions, "Render diagnostics", async () => await Run(
            "Starting render diagnostics…", "Press F12 to save render diagnostics in Documents > VI Captures.",
            ViRuntime.PlayDiagnostics, true));
        diagnostics.ForeColor = Accent;
        help.SetToolTip(diagnostics, "Use F12 to save a single image and render notes while playing.");
        var capture = AddAction(actions, "RenderDoc capture", async () => await Run(
            "Starting with RenderDoc…", "Game started. Press F12 to capture a frame.", ViRuntime.PlayCapture, true));
        help.SetToolTip(capture, "Use F12 to save a full RenderDoc capture. This can require several gigabytes of free memory.");
        AddAction(actions, "Save settings", SaveSettings);
        footer.Controls.Add(actions, 0, 0);

        status.AccessibleName = "Status";
        status.Height = Font.Height * 2 + 4;
        footer.Controls.Add(status, 0, 1);
        progress.AccessibleName = "Shader preparation progress";
        footer.Controls.Add(progress, 0, 2);
        Controls.Add(footer);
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
            resolution.Items.Add(new Option("720p", "s-720"));
            resolution.Items.Add(new Option("1440p", "s-1440"));
        } else {
            resolution.Items.Add(new Option("1440p", "1440"));
            resolution.Items.Add(new Option("1080p to 1440p", "1080to1440"));
            resolution.Items.Add(new Option("4K", "4k"));
        }
        SelectValue(resolution, selected);
    }

    private void SetFramegenAvailability()
    {
        bool available = Value(resolution) != "s-720";
        framegen.Enabled = framegenType.Enabled = framegenReady.Enabled = available;
        help.SetToolTip(resolution, available ? null : "720p uses the Series S picture and output scaling. Frame generation is unavailable in this mode.");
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
            CacheDirectory = cacheDirectory,
            NightFill = nightFill,
            CloseOnLaunch = closeOnLaunch.Checked,
            FocusPlayOnStart = focusPlay.Checked,
            FramegenReady = framegenReady.Checked,
            MouseKeyboard = mouseKeyboard.Checked,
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
        paths.Enabled = graphics.Enabled = startup.Enabled = maintenance.Enabled = actions.Enabled = !active;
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
        Match match = ViRuntime.PreparationProgress.Match(line);
        int done, total;
        if (match.Success && int.TryParse(match.Groups[1].Value, out done)
            && int.TryParse(match.Groups[2].Value, out total) && total > 0) {
            progress.Style = ProgressBarStyle.Continuous;
            progress.Value = Math.Min(100, (int)(100L * done / total));
        } else if (line.IndexOf("shader", StringComparison.OrdinalIgnoreCase) >= 0
            || line.Contains(" pipelines known, ")
            || line.StartsWith("into the pipeline library", StringComparison.OrdinalIgnoreCase)) {
            progress.Style = ProgressBarStyle.Marquee;
        }
    }

    private void ShowError(Exception error)
    {
        status.Text = error.Message;
        MessageBox.Show(this, error.Message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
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
        section.Padding = new Padding(16, 11, 16, 12);
        section.Margin = new Padding(0, 0, 0, 12);
        section.Controls.Add(new Label {
            Text = heading, AutoSize = true, Font = new Font("Segoe UI Semibold", 14),
            ForeColor = Foreground, Margin = new Padding(0, 0, 0, 8)
        }, 0, 0);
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
            Margin = Padding.Empty, WrapContents = false
        };
    }

    private static Label Caption(string title)
    {
        return new Label {
            Text = title, AutoSize = true, Anchor = AnchorStyles.Left, ForeColor = Muted,
            Margin = new Padding(0, 0, 14, 3)
        };
    }

    private static CheckBox Toggle(string title)
    {
        var result = new CheckBox {
            Text = title, AutoSize = true, FlatStyle = FlatStyle.Flat,
            ForeColor = Foreground, Margin = new Padding(0, 1, 10, 3)
        };
        result.FlatAppearance.BorderColor = Border;
        result.FlatAppearance.CheckedBackColor = Selection;
        return result;
    }

    private static Button ActionButton(string title, bool primary = false)
    {
        var result = new Button {
            Text = title, AutoSize = true, FlatStyle = FlatStyle.Flat,
            BackColor = primary ? Accent : Field, ForeColor = primary ? AccentInk : Foreground,
            Font = new Font("Segoe UI Semibold", 12), MinimumSize = new Size(primary ? 115 : 0, 39),
            Padding = new Padding(primary ? 18 : 10, 0, primary ? 18 : 10, 0),
            Margin = new Padding(0, 0, 9, 4)
        };
        result.FlatAppearance.BorderSize = primary ? 0 : 1;
        result.FlatAppearance.BorderColor = Border;
        result.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(169, 242, 217) : Hover;
        result.FlatAppearance.MouseDownBackColor = primary ? Color.FromArgb(106, 205, 170) : Selection;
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
        box.Anchor = AnchorStyles.Left | AnchorStyles.Right;
        box.BackColor = Field;
        box.ForeColor = Foreground;
        box.BorderStyle = BorderStyle.FixedSingle;
        box.Margin = new Padding(0, 3, 9, 5);
    }

    private static ComboBox Choice(params Option[] items)
    {
        var result = new DarkChoice {
            DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill, FlatStyle = FlatStyle.Flat,
            DrawMode = DrawMode.OwnerDrawFixed, BackColor = Field, ForeColor = Foreground,
            Margin = new Padding(0, 0, 12, 10)
        };
        result.DrawItem += (sender, args) => {
            bool edit = (args.State & DrawItemState.ComboBoxEdit) != 0;
            bool selected = !edit && (args.State & DrawItemState.Selected) != 0;
            using (var fill = new SolidBrush(selected ? Selection : Field))
                args.Graphics.FillRectangle(fill, args.Bounds);
            if (args.Index < 0) return;
            TextRenderer.DrawText(args.Graphics, result.GetItemText(result.Items[args.Index]), args.Font,
                Rectangle.Inflate(args.Bounds, -8, 0), result.Enabled ? Foreground : Muted,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
            if (!edit) args.DrawFocusRectangle();
        };
        result.Items.AddRange(items);
        if (items.Length != 0) result.SelectedIndex = 0;
        return result;
    }

    private static void AddChoice(TableLayoutPanel grid, int column, int row, string label, ComboBox box)
    {
        box.AccessibleName = label;
        grid.Controls.Add(Caption(label), column, row);
        grid.Controls.Add(box, column, row + 1);
        if (column == grid.ColumnCount - 1) box.Margin = new Padding(0, 0, 0, 10);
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
        protected override void OnFontChanged(EventArgs e)
        {
            base.OnFontChanged(e);
            ItemHeight = Font.Height + 12;
        }

        protected override void WndProc(ref Message message)
        {
            base.WndProc(ref message);
            bool print = message.Msg == 0x0317 || message.Msg == 0x0318;
            if ((message.Msg != 0x000f && !print) || !IsHandleCreated || Width < 4 || Height < 4) return;

            using (var graphics = print && message.WParam != IntPtr.Zero
                ? Graphics.FromHdc(message.WParam) : Graphics.FromHwnd(Handle)) {
                int width = SystemInformation.VerticalScrollBarWidth + 4;
                int x = Width - width / 2 - 1;
                int y = Height / 2;
                var ink = Enabled ? Foreground : Muted;
                using (var fill = new SolidBrush(Field))
                    graphics.FillRectangle(fill, ClientRectangle);
                if (SelectedIndex >= 0)
                    TextRenderer.DrawText(graphics, GetItemText(SelectedItem), Font,
                        new Rectangle(8, 0, Math.Max(0, Width - width - 12), Height), ink,
                        TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
                using (var border = new Pen(Focused ? Accent : Border)) {
                    graphics.DrawRectangle(border, 0, 0, Width - 1, Height - 1);
                    graphics.DrawRectangle(border, 1, 1, Width - 3, Height - 3);
                }
                using (var arrow = new Pen(ink, 1.5f))
                    graphics.DrawLines(arrow, new[] {
                        new Point(x - 4, y - 2), new Point(x, y + 2), new Point(x + 4, y - 2)
                    });
            }
        }
    }
}
