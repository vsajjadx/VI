using System.Linq;
using System;
using System.Collections.Generic;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

#if DIRECT_PLAY
[assembly: AssemblyTitle("VI")]
#else
[assembly: AssemblyTitle("VI Settings")]
#endif


internal sealed class ViLauncher : Form
{
    private static readonly Color Background = Color.FromArgb(69, 36, 86);
    private static readonly Color Surface = Color.FromArgb(90, 46, 99);
    private static readonly Color Field = Color.FromArgb(105, 60, 117);
    private static readonly Color Hover = Color.FromArgb(143, 102, 151);
    private static readonly Color Border = Color.FromArgb(163, 119, 171);
    private static readonly Color Foreground = Color.FromArgb(255, 255, 255);
    private static readonly Color Muted = Color.FromArgb(220, 192, 226);
    private static readonly Color Accent = Color.FromArgb(253, 116, 175);
    private static readonly Color AccentInk = Color.FromArgb(36, 0, 56);
    private static readonly Color Selection = Color.FromArgb(251, 243, 237);
    private static readonly Color ControllerHeld = Color.FromArgb(213, 162, 212);

    private static readonly Option[] BindingActions = {
        new Option("A", "A"), new Option("B", "B"), new Option("X", "X"), new Option("Y", "Y"),
        new Option("Left bumper", "LB"), new Option("Right bumper", "RB"),
        new Option("Left trigger", "LT"), new Option("Right trigger", "RT"),
        new Option("Left stick click", "L3"), new Option("Right stick click", "R3"),
        new Option("Menu", "Menu"), new Option("View", "View"),
        new Option("D-pad up", "Up"), new Option("D-pad down", "Down"),
        new Option("D-pad left", "Left"), new Option("D-pad right", "Right"),
        new Option("Left stick up", "LeftUp"), new Option("Left stick down", "LeftDown"),
        new Option("Left stick left", "LeftLeft"), new Option("Left stick right", "LeftRight"),
        new Option("Right stick up", "RightUp"), new Option("Right stick down", "RightDown"),
        new Option("Right stick left", "RightLeft"), new Option("Right stick right", "RightRight")
    };
    private const int BindingSlots = ViRuntime.MouseBindingSlots;
    private static readonly int[] NoBindings = new int[0];

    private readonly TextBox game = new TextBox();
    private string cacheDirectory;
    private readonly Dictionary<string, ComboBox> advancedChoices = new Dictionary<string, ComboBox>(StringComparer.Ordinal);
    private Dictionary<string, string> startupOptions;
    private readonly ComboBox runtime = Choice(new Option("Auto", ViRuntime.AutoRuntime),
        new Option("Current VI", ViRuntime.CurrentRuntime),
        new Option("GTX", ViRuntime.LegacyRuntime));
    private readonly ComboBox profile = Choice(new Option("Series S", "series-s"), new Option("Series X (experimental)", "series-x"));
    private readonly ComboBox resolution = Choice();
    private static readonly Option[] Upscalers = {
        new Option("Game upscaler", "off"),
        new Option("DLSS DLAA", "dlaa"),
        new Option("DLSS Ultra Quality", "ultra quality"),
        new Option("DLSS Quality", "quality"),
        new Option("DLSS Balanced", "balanced"),
        new Option("DLSS Performance", "performance"),
        new Option("DLSS Ultra Performance", "ultra performance"),
        new Option("FSR Native", "fsr-native"),
        new Option("FSR Ultra Quality", "fsr-ultra quality"),
        new Option("FSR Quality", "fsr-quality"),
        new Option("FSR Balanced", "fsr-balanced"),
        new Option("FSR Performance", "fsr-performance"),
        new Option("FSR Ultra Performance", "fsr-ultra performance"),
        new Option("DittoSR Native", "ditto-native"),
        new Option("DittoSR Ultra Quality", "ditto-ultra quality"),
        new Option("DittoSR Quality", "ditto-quality"),
        new Option("DittoSR Balanced", "ditto-balanced"),
        new Option("DittoSR Performance", "ditto-performance"),
        new Option("DittoSR Ultra Performance", "ditto-ultra performance")
    };
    private readonly ComboBox dlss = Choice(Upscalers);
    private readonly ComboBox framegenType = Choice(
        new Option("Auto (native DLSS / VI FG 2x)", "auto"), new Option("Native DLSS FG", "dlss"), new Option("VI FG 2x", "fsr"));
    private readonly ComboBox framegen = Choice(new Option("Off", "0"), new Option("2×", "2"));
    private readonly ComboBox fps = Choice(
        new Option("Uncapped", "1000"), new Option("Display refresh / VSync", "0"),
        new Option("30 FPS", "30"), new Option("40 FPS", "40"), new Option("60 FPS", "60"),
        new Option("75 FPS","75"), new Option("90 FPS","90"), new Option("120 FPS", "120"),
        new Option("144 FPS", "144"), new Option("165 FPS","165"), new Option("180 FPS","180"),
        new Option("240 FPS","240"), new Option("360 FPS","360"));
    private readonly CheckBox closeOnLaunch = Toggle("Close launcher when the game starts");
    private readonly CheckBox focusPlay = Toggle("Select Play on startup");
    private readonly CheckBox revalidateGame = Toggle("Check game path on startup");
    private readonly CheckBox framegenReady = Toggle("Enable F2 frame generation toggle");
    private readonly CheckBox boosterEnabled = Toggle("Game booster on Play");
    private readonly Button boosterOptions = ActionButton("Booster apps...");
    private bool boosterBrowsers, boosterMedia, boosterLaunchers;
    private readonly CheckBox mouseKeyboard = Toggle("Enable mouse and keyboard");
    private readonly Button graphicsTab = MenuTab("DISPLAY");
    private readonly Button advancedTab = MenuTab("GRAPHICS");
    private readonly Button framesTab = MenuTab("FRAME GENERATION");
    private readonly Button mouseTab = MenuTab("CONTROLS");
    private readonly Button debugTab = MenuTab("SYSTEM");
    private readonly Button savesTab = MenuTab("SAVES");
    private readonly Panel framesPage = new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false};
    private readonly Panel qualityPages = new Panel{Dock=DockStyle.Fill};
    private readonly Panel inputPage = new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false};
    private readonly Panel mappingPage = new Panel{Dock=DockStyle.Fill};
    private readonly Dictionary<string,Panel> qualityGroups = new Dictionary<string,Panel>();
    private readonly Dictionary<string,Button> qualityTabs = new Dictionary<string,Button>();
    private readonly ComboBox quality = Choice(new Option("Optimized (VI)","optimized"),new Option("Low","low"),new Option("Medium","medium"),new Option("High","high"),new Option("Ultra (experimental)","ultra"),new Option("Custom","custom"));
    private readonly Dictionary<Control,ChoiceRow> listRows = new Dictionary<Control,ChoiceRow>();
    private bool updatingQuality;
    private Label fgUnavailable;
    private Panel framegenHotkeyPanel;
    private sealed class ChoiceRow{internal TableLayoutPanel Grid;internal int Row;internal Label Title;}

    private readonly Panel detailPane = new PlumPanel { Dock=DockStyle.Right,Width=340,Padding=new Padding(24,16,24,16) };
    private readonly Label detailTitle = new Label { Dock=DockStyle.Top,Height=60,ForeColor=Foreground,Font=new Font("Bahnschrift SemiBold Condensed",21),AutoEllipsis=true };
    private readonly Label detailBody = new Label { Dock=DockStyle.Fill,ForeColor=Foreground,Font=new Font("Verdana",10),Padding=new Padding(0,20,0,0) };
    private readonly Panel advancedPage = new Panel { Dock = DockStyle.Fill, BackColor = Background, AutoScroll = true, Visible = false };
    private readonly Panel savesPage = new Panel { Dock = DockStyle.Fill, BackColor = Background, Visible = false };
    private readonly Panel graphicsPage = new Panel { Dock = DockStyle.Fill, BackColor = Background };
    private readonly Panel mousePage = new Panel { Dock = DockStyle.Fill, BackColor = Background, Visible = false };
    private readonly Panel debugPage = new Panel { Dock = DockStyle.Fill, BackColor = Background, Visible = false };
    private readonly TrackBar lookSlider = SensitivitySlider(25, 650, 100);
    private readonly TrackBar aimSlider = SensitivitySlider(10, 200, 70);
    private readonly ControllerDiagram controller = new ControllerDiagram();
    private readonly List<ControllerBindingSlot> mappingButtons = new List<ControllerBindingSlot>();
    private readonly Font mappingFont = new Font("Segoe UI", 10);
    private Option selectedBinding = BindingActions[0];
    private int selectedSlot;
    private readonly Button clearSlot = ActionButton("Clear slot");
    private readonly Button clearAction = ActionButton("Clear action");
    private readonly Dictionary<string, int[]> defaultMouseBindings;
    private Dictionary<string, int[]> mouseBindings;
    private Dictionary<string,string> nativeBindings;
    private readonly Dictionary<string,Button> nativeBindingButtons=new Dictionary<string,Button>();
    private readonly ComboBox nativeProfile=Choice(new Option("Modern PC","modern"),new Option("Classic PC","classic"),new Option("Custom","custom"));
    private readonly Panel nativeBindingsPage=new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false,BackColor=Color.Transparent};
    private ViSettings openedSettings;
    private bool syncingSettings;
    private bool nativePresetChanged;
    private int? mouseSensitivity;
    private int? mouseAimSensitivity;
    private readonly Button play = ActionButton("Play", true);
    private readonly Label status = new Label {
        ForeColor = Foreground, Dock = DockStyle.Top, AutoEllipsis = true,
        TextAlign = ContentAlignment.MiddleLeft, UseMnemonic = false, Margin = Padding.Empty
    };
    private readonly ProgressBar progress = new ProgressBar {
        Dock = DockStyle.Top, Height = 10, Visible = false, Margin = new Padding(0, 4, 0, 0)
    };
    private readonly ToolTip help = new ToolTip { Active=false };
    private readonly System.Windows.Forms.Timer progressTimer = new System.Windows.Forms.Timer { Interval = 130 };
    private readonly System.Windows.Forms.Timer controllerTimer = new System.Windows.Forms.Timer { Interval = 33 };
    private readonly ViControllerInput controllerInput = new ViControllerInput();
    private uint controllerState;

    private TableLayoutPanel paths;
    private TableLayoutPanel graphics;
    private FlowLayoutPanel actions;
    private readonly ConcurrentQueue<string> progressUpdates = new ConcurrentQueue<string>(); private ViCompileView compileView; private Form preparationWindow;
    private bool busy;
    private bool updatingFramegen;
    private bool closeWhenFinished;
    private readonly bool directPlay;

    [STAThread]
    private static void Main(string[] args)
    {
        foreach(string arg in args){
            if(arg=="--series-s")ViRuntime.ProfileOverride="series-s";
            else if(arg=="--series-x")ViRuntime.ProfileOverride="series-x";
            else if(arg=="--intro"||arg=="-Intro")ViRuntime.KeepIntro=true;
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        try {
#if DIRECT_PLAY
            ViRestart.WaitForPreviousRunner(AppDomain.CurrentDomain.BaseDirectory);
            Application.Run(new ViLauncher(true));
#else
            Application.Run(new ViLauncher());
#endif
        } catch (Exception error) {
            MessageBox.Show(error.Message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }

    private ViLauncher(bool directPlay = false)
    {
        this.directPlay = directPlay;
        Text = directPlay ? "VI" : "VI Settings";
        Icon = System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Verdana", 10);
        BackColor = Background;
        DoubleBuffered=true;
        ForeColor = Foreground;
        StartPosition = FormStartPosition.CenterScreen;
        AutoScaleMode = AutoScaleMode.Font;
        var area=Screen.PrimaryScreen.WorkingArea;
        ClientSize = new Size(Math.Min(1300,Math.Max(900,area.Width-80)),Math.Min(800,Math.Max(640,area.Height-90)));
        MinimumSize = SizeFromClientSize(new Size(900,620));

        var settings = ViRuntime.Load();
        startupOptions = settings.AdvancedOptions;
        FilterChoices(dlss,ViRuntime.UpscalerAvailable);
        FilterChoices(framegenType,ViRuntime.FgAvailable);
        defaultMouseBindings = ViRuntime.DefaultMouseBindings();
        mouseBindings = LimitBindingSlots(settings.MouseBindings);
        nativeBindings=ViNativeControls.Copy(settings.NativeBindings);
        mouseSensitivity = settings.MouseSensitivity;
        mouseAimSensitivity = settings.MouseAimSensitivity;
        var content = new PlumPanel { Dock = DockStyle.Fill, TabIndex = 0 };
        var pages = new PlumPanel { Dock = DockStyle.Fill, TabIndex = 1 };
        var tabs = ButtonRow();
        tabs.BackColor=Color.Transparent;
        tabs.Padding = new Padding(22, 0, 22, 5);
        var header=new PlumPanel{Dock=DockStyle.Top,Height=66,Padding=new Padding(24,9,24,0)};
        var heading=new Label{Text="VI / SETTINGS",Dock=DockStyle.Left,AutoSize=true,Font=new Font("Bahnschrift SemiBold Condensed",29),ForeColor=Foreground,BackColor=Color.Transparent};
        var graphicsInfo = new Label {
            Name = "graphicsAdapterInfo", AccessibleName = "GPU and VRAM",
            Text = ViRuntime.GraphicsAdapterLabel, Dock = DockStyle.Fill, AutoEllipsis = true,
            TextAlign = ContentAlignment.MiddleRight, Font = new Font("Bahnschrift", 12),
            Padding = new Padding(12, 0, 0, 0), ForeColor = Muted, BackColor = Color.Transparent
        };
        help.SetToolTip(graphicsInfo, graphicsInfo.Text);
        header.Controls.Add(graphicsInfo);
        header.Controls.Add(heading);
        var divider=new Panel{Dock=DockStyle.Top,Height=2,BackColor=Accent};
        detailPane.Controls.Add(detailBody);detailPane.Controls.Add(divider);detailPane.Controls.Add(detailTitle);
        tabs.TabIndex = 0;
        graphicsTab.AccessibleRole = mouseTab.AccessibleRole = advancedTab.AccessibleRole = savesTab.AccessibleRole = debugTab.AccessibleRole = framesTab.AccessibleRole = AccessibleRole.PageTab;
        graphicsTab.Click += (sender, args) => SelectPage(LauncherPage.Graphics);
        mouseTab.Click += (sender, args) => SelectPage(LauncherPage.Mouse);
        debugTab.Click += (sender, args) => SelectPage(LauncherPage.Debug);
        advancedTab.Click += (sender, args) => SelectPage(LauncherPage.Advanced);
        savesTab.Click += (sender, args) => SelectPage(LauncherPage.Saves);
        framesTab.Click+=(sender,args)=>SelectPage(LauncherPage.Frames);
        foreach(var tab in new[]{graphicsTab,advancedTab,framesTab,mouseTab,debugTab,savesTab})tabs.Controls.Add(tab);
        tabs.WrapContents=true;
        pages.Controls.Add(graphicsPage);
        pages.Controls.Add(mousePage);
        pages.Controls.Add(advancedPage);
        pages.Controls.Add(savesPage);
        pages.Controls.Add(debugPage);
        pages.Controls.Add(framesPage);
        content.Controls.Add(pages);
        content.Controls.Add(detailPane);
        content.Controls.Add(tabs);
        content.Controls.Add(header);
        Controls.Add(content);
        // Keep the full controller editor wide; other pages use list + help.
        detailTitle.Text="Start settings";
        detailBody.Text="Choose your game and rendering profile. Changes requiring resource rebuilds are applied only before the game starts. F1 contains live settings.";
        foreach(var page in new[]{graphicsPage,advancedPage,savesPage,debugPage,mousePage,framesPage,inputPage,mappingPage,qualityPages})page.BackColor=Color.Transparent;

        var outer = Grid(1);
        outer.Padding = new Padding(22, 10, 22, 6);
        outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        graphicsPage.AutoScroll = true;
        graphicsPage.Controls.Add(outer);

        SuspendLayout();
        BuildGraphics(outer);
        BuildAdvancedPage();
        BuildFramesPage();
        BuildMousePage();
        BuildControlPreferences();
        BuildSavesPage();
        BuildDebugPage();
        InstallContextHelp(pages);
        SelectPage(LauncherPage.Graphics);
        BuildFooter();
        ResumeLayout(true);

        progressTimer.Tick += (sender, args) => ShowProgress();
        controllerTimer.Tick += (sender, args) => ReadControllerFeedback();

        game.Text = settings.GamePath ?? "";
        cacheDirectory = settings.CacheDirectory;
        SelectValue(runtime, settings.EngineRuntime);
        SelectValue(profile, settings.Profile);
        SetResolutions(settings.Resolution);
        SetProfileUpscalers(settings.Dlss);
        SelectValue(framegenType,ViRuntime.FgAvailable(settings.FramegenType)?settings.FramegenType:"auto");
        SelectNumber(framegen, settings.Framegen, 3, 6, "× (saved)");
        SelectNumber(fps, settings.Fps, 1, 999, " FPS");
        closeOnLaunch.Checked = settings.CloseOnLaunch;
        focusPlay.Checked = settings.FocusPlayOnStart;
        revalidateGame.Checked = settings.RevalidateGameDirectory;
        framegenReady.Checked = settings.FramegenReady;
        boosterEnabled.Checked = settings.BoosterEnabled;
        boosterBrowsers = settings.BoosterBrowsers;
        boosterMedia = settings.BoosterMedia;
        boosterLaunchers = settings.BoosterLaunchers;
        boosterOptions.Visible = boosterEnabled.Checked;
        boosterEnabled.CheckedChanged += (sender,args) => boosterOptions.Visible = boosterEnabled.Checked;
        mouseKeyboard.Checked = settings.MouseKeyboard;
        profile.SelectedIndexChanged += (sender, args) => {
            SetProfileUpscalers(Value(dlss));
            SetResolutions(Value(resolution));
        };
        framegenType.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        framegen.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        resolution.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        dlss.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        fps.SelectedIndexChanged+=(o,e)=>UpdateAdvancedDependencies();
        foreach(string key in new[]{"VI_HDR","VI_PERF_SIZE","VI_DS_TRIGGERS","VI_NATIVE_water_reflection_ssr","VI_NATIVE_tree_tessellation_enabled"}){
            ComboBox b;if(advancedChoices.TryGetValue(key,out b))b.SelectedIndexChanged+=(o,e)=>UpdateAdvancedDependencies();
        }
        ComboBox mfg;if(advancedChoices.TryGetValue("VI_MFG_UNLOCKER",out mfg))mfg.SelectedIndexChanged+=(o,e)=>UpdateFramegenChoices();
        framegenReady.CheckedChanged += (sender,args) => UpdateAdvancedDependencies();
        mouseKeyboard.CheckedChanged += (sender,args) => UpdateAdvancedDependencies();

        advancedChoices["VI_MOUSE_CAPTURE"].SelectedIndexChanged += (sender,args) => UpdateAdvancedDependencies();
        UpdateFramegenChoices();
        UpdateQualityPreset();
        quality.SelectedIndexChanged+=(sender,args)=>ApplyQualitySelection();
        openedSettings=ViRuntime.CopySettings(ReadSettings());
        if (settings.RevalidateGameDirectory) CheckStartupStatus(settings);
        if (directPlay) {
            // use the same initialized controls, saved settings and worker as the play button.
            // only startup status is visible; no settings window or second executable is needed.
            content.Hide();
            MinimumSize = Size.Empty;
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            Text = "";
            AccessibleName = "VI pipeline preparation";
            ClientSize = ViCompileView.CompactSize;
            TopMost = true;
            status.Text = "Preparing VI pipelines before opening the game.";
            Shown += async (sender, args) => {
                try { await StartPlay(); }
                catch (Exception error) { ShowError(error); }
                finally { if (!IsDisposed) Close(); }
            };
        } else {
            ActiveControl = settings.FocusPlayOnStart ? (Control)play : game;
        }
    }

    private void CheckStartupStatus(ViSettings settings)
    {
        if (!File.Exists(game.Text) && !(Directory.Exists(game.Text)
            && File.Exists(Path.Combine(game.Text, "game_scarlett_master.exe")))) {
            status.Text = "Select the game executable.";
            return;
        }
        try {
            if (ViRuntime.IsPrepared(settings)) status.Text = "Existing VI cache found. The engine validates and warms pipelines at startup.";
        } catch (System.Security.SecurityException) {
            status.Text = "Shader preparation status is unavailable.";
        } catch (UnauthorizedAccessException) {
            status.Text = "Shader preparation status is unavailable.";
        }
    }

    private void BuildPaths(TableLayoutPanel outer)
    {
        paths = Card(3);
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        paths.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));

        StylePath(game, "Game executable");
        paths.Controls.Add(Caption("Game executable"), 0, 0);
        paths.Controls.Add(game, 1, 0);
        var browseGame = ActionButton("Browse…");
        browseGame.Margin = Padding.Empty;
        browseGame.Click += (sender, args) => BrowseGame();
        paths.Controls.Add(browseGame, 2, 0);
        outer.Controls.Add(paths, 0, 0);
    }

    private static TableLayoutPanel SettingsList(){
        var grid=Grid(2);
        grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,54));
        grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,46));
        return grid;
    }
    private void ListRow(TableLayoutPanel grid,int row,string label,ComboBox box,string description){
        box.AccessibleName=label;box.Margin=new Padding(4,4,0,4);
        var title=new Label{Text=label,AutoSize=false,Height=38,Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,ForeColor=Foreground,Font=new Font("Verdana",10),Padding=new Padding(10,0,0,0),Margin=new Padding(0,3,0,3)};
        while(grid.RowStyles.Count<=row)grid.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        grid.Controls.Add(title,0,row);grid.Controls.Add(box,1,row);
        listRows[box]=new ChoiceRow{Grid=grid,Row=row,Title=title};
        help.SetToolTip(box,description);
        box.Enter+=(o,e)=>{title.BackColor=Selection;title.ForeColor=AccentInk;ShowDetail(box);};
        box.Leave+=(o,e)=>{title.BackColor=Color.Transparent;title.ForeColor=Foreground;};
        box.SelectedIndexChanged+=(o,e)=>{if(box.Focused)ShowDetail(box);};
    }
    private void ListExtra(TableLayoutPanel grid,int row,string key){
        ViOptionSpec spec=Array.Find(ViOptionSpec.All,v=>v.Key==key);
        if(spec==null)throw new InvalidOperationException("Unknown option "+key);
        var values=new Option[spec.Values.Length];
        for(int i=0;i<values.Length;i++)values[i]=new Option(spec.Labels[i],spec.Values[i]);
        var box=Choice(values);box.Name=key;SelectValue(box,startupOptions[key]);advancedChoices.Add(key,box);
        if(ViRuntime.NativeV2&&key=="VI_PIPELINE_WAIT_MS"){
            FilterChoices(box,value=>ViRuntime.NativeV2PipelineWait(value)==value);
            SelectValue(box,ViRuntime.NativeV2PipelineWait(startupOptions[key]));
        }
        bool available=!ViRuntime.NativeMode||ViRuntime.NativeOptionSupported(key);
        if(!available)box.Enabled=false;
        string help=available?spec.Help:"Preference saved for a compatible engine.";
        if(ViRuntime.NativeV2&&key=="VI_PIPELINE_WAIT_MS")help="Current VI shares this wait budget across eligible late graphics work after pipeline preparation. Default: 8 ms per frame.";
        if(ViRuntime.NativeMode&&key=="VI_NATIVE_rt_directional_shadows")help+=" Native VI uses the game default for Low to prevent blocky tiles.";
        if(ViRuntime.NativeMode&&key=="VI_NO_TEARING")help="Native composed presentation option. Does not fix in-game shadow flicker.";
        if(ViRuntime.NativeMode&&key=="VI_KEPT_MIPS_MB")help="Native VI supports none or 1 GiB from this list. Smaller caps may cause texture flicker.";
        if(ViRuntime.NativeMode&&!ViRuntime.NativeV2&&key=="VI_DS_LIGHTBAR")help="Native static colors; dynamic and amber use native default.";
        ListRow(grid,row,spec.Label,box,help);
        if(Array.Exists(ViQuality.Rows,r=>r.Key==key))box.SelectedIndexChanged+=(o,e)=>UpdateQualityPreset();
    }
    private static void FilterChoices(ComboBox box,Func<string,bool> allowed){
        for(int i=box.Items.Count-1;i>=0;i--)if(!allowed(((Option)box.Items[i]).Value))box.Items.RemoveAt(i);
        if(box.Items.Count>0)box.SelectedIndex=0;
    }
    private void ShowRow(Control control,bool shown){
        ChoiceRow row;
        if(!listRows.TryGetValue(control,out row))return;
        row.Grid.SuspendLayout();
        try{
            control.Visible=shown;row.Title.Visible=shown;
            var style=row.Grid.RowStyles[row.Row];
            style.SizeType=shown?SizeType.AutoSize:SizeType.Absolute;
            if(!shown)style.Height=0;
        }finally{row.Grid.ResumeLayout(true);}
    }
    private void ShowOption(string key,bool shown){
        ComboBox box;if(advancedChoices.TryGetValue(key,out box))ShowRow(box,shown);
    }
    private string SelectedOption(string key){
        ComboBox box;return advancedChoices.TryGetValue(key,out box)?Value(box):startupOptions[key];
    }
    private static TableLayoutPanel PageList(Panel page){
        var outer=Grid(1);outer.Padding=new Padding(22,12,22,10);outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));page.Controls.Add(outer);return outer;
    }
    private void AddGroup(TableLayoutPanel outer,int row,string title,params string[] keys){
        var card=Section(title);var grid=SettingsList();int i=0;
        foreach(string key in keys)ListExtra(grid,i++,key);
        card.Controls.Add(grid,0,1);outer.Controls.Add(card,0,row);
    }
    private void BuildGraphics(TableLayoutPanel outer){
        graphics=Section("SCREEN");
        var options=SettingsList();
        ListRow(options,0,"Output resolution",resolution,"Native output resolution; applied before launch. The local Series X 1080p profile is gameplay-tested; other output sizes are experimental until tested.");
        ListExtra(options,1,"VI_FULLSCREEN");
        ListRow(options,2,"Frame rate limit",fps,"Uncapped keeps the engine limit at 1000 FPS.");
        ListExtra(options,3,"VI_NATIVE_language");
        ListExtra(options,4,"VI_NATIVE_gamma");
        ListExtra(options,5,"VI_EXPOSURE");
        ListExtra(options,6,"VI_NATIVE_sync_interval");
        ListExtra(options,7,"VI_STRETCH");
        // A monitor's HDR mode can be enabled in Windows after installation.
        // Keep the explicit switch, but only offer brightness when HDR is on.
        ListExtra(options,8,"VI_HDR");
        ListExtra(options,9,"VI_HDR_PAPER_WHITE");
        ListExtra(options,10,"VI_HDR_MAX_NITS");
        graphics.Controls.Add(options,0,1);
        outer.Controls.Add(graphics,0,0);
        AddGroup(outer,1,"ON-SCREEN DISPLAY","VI_PERF_SIZE","VI_PANEL_CORNER","VI_PANEL_SCALE","VI_PANEL_OPACITY","VI_PANEL_COLOR","VI_PANEL_SMALL_DETAIL","VI_NATIVE_hud_placement","VI_NATIVE_hud_scale");
        var hint=Caption("Display settings are independent of overall Graphics Quality.");hint.MaximumSize=new Size(650,0);outer.Controls.Add(hint,0,2);
    }
    private void BuildFramesPage(){
        var outer=PageList(framesPage);
        var card=Section("UPSCALING");
        var list=SettingsList();
        ListRow(list,0,"Upscaler / anti-aliasing",dlss,"DLAA renders at native scale. Other modes trade render resolution for speed.");
        if(ViRuntime.HasRtx&&ViRuntime.HasDlss)ListExtra(list,1,"VI_DLSS_PRESET");
        ListExtra(list,2,"VI_NATIVE_upscaler_sharpening");
        ListExtra(list,3,"VI_NATIVE_scaling_mode");
        ListExtra(list,4,"VI_NATIVE_taa");
        card.Controls.Add(list,0,1);outer.Controls.Add(card,0,0);
        var gen=Section("FRAME GENERATION");var grid=SettingsList();
        ListRow(grid,0,"Generator",framegenType,"VI FG 2x uses FSR 3.1.6 optical flow (SDR). Native DLSS FG is available on supported GPUs. All offered runtime files are bundled.");
        ListRow(grid,1,"Multiplier",framegen,"Generated frames improve presentation rate, not native render FPS.");
        if(ViRuntime.HasNvidia)ListExtra(grid,3,"VI_REFLEX");
        if(ViRuntime.HasRtx&&ViRuntime.HasRayReconstruction)ListExtra(grid,4,"VI_DLSS_RR");
        gen.Controls.Add(grid,0,1);
        framegenHotkeyPanel=new Panel{AutoSize=true,Dock=DockStyle.Top,BackColor=Color.Transparent};
        framegenReady.Text="Enable F2 frame generation hotkey";
        framegenHotkeyPanel.Controls.Add(framegenReady);gen.Controls.Add(framegenHotkeyPanel,0,2);
        fgUnavailable=Caption("Frame generation requires an external upscaler.");fgUnavailable.Visible=false;gen.Controls.Add(fgUnavailable,0,3);
        outer.Controls.Add(gen,0,1);
    }
    private enum LauncherPage{Graphics,Advanced,Frames,Mouse,Debug,Saves}
    private void SelectPage(LauncherPage page){
        graphicsPage.Visible=page==LauncherPage.Graphics;
        advancedPage.Visible=page==LauncherPage.Advanced;
        framesPage.Visible=page==LauncherPage.Frames;
        mousePage.Visible=page==LauncherPage.Mouse;
        debugPage.Visible=page==LauncherPage.Debug;
        savesPage.Visible=page==LauncherPage.Saves;
        SelectTab(graphicsTab,page==LauncherPage.Graphics);
        SelectTab(advancedTab,page==LauncherPage.Advanced);
        SelectTab(framesTab,page==LauncherPage.Frames);
        SelectTab(mouseTab,page==LauncherPage.Mouse);
        SelectTab(debugTab,page==LauncherPage.Debug);
        SelectTab(savesTab,page==LauncherPage.Saves);
        detailPane.Visible=page!=LauncherPage.Mouse;
        detailTitle.Text=page==LauncherPage.Advanced?"Graphics Quality":page==LauncherPage.Frames?"Upscaling & frames":page==LauncherPage.Saves?"Save management":page==LauncherPage.Debug?"System":"Display";
        detailBody.Text=page==LauncherPage.Advanced?"Quality changes 74 connected graphics settings together. Select Optimized, Low, Medium, High or Ultra. Individual adjustments automatically switch to Custom. Resolution, frame generation and FPS cap stay independent.":page==LauncherPage.Frames?"Configure render scale, anti-aliasing and generated frames separately from graphics quality.":page==LauncherPage.Debug?"Game location, console profile, local shader cache and engine performance.":page==LauncherPage.Saves?"Back up or restore saves explicitly. Graphics presets never change save files.":"Change display mode, resolution, brightness and on-screen indicators.";
        UpdateControllerPolling(ActiveForm==this);
    }

    private static Button MenuTab(string title){return new SlantedTab{Text=title,AccessibleName=title,UseMnemonic=false,AutoSize=true,MinimumSize=new Size(90,36),Padding=new Padding(12,0,12,0),Margin=new Padding(0,0,5,5),FlatStyle=FlatStyle.Flat,Font=new Font("Bahnschrift SemiBold Condensed",13),ForeColor=Foreground};}
    private static void SelectTab(Button tab, bool active)
    {
        var t=tab as SlantedTab;if(t!=null){t.Selected=active;t.Invalidate();}
        else{tab.BackColor=active?Selection:Field;tab.ForeColor=active?AccentInk:Foreground;}
    }
    private void ShowDetail(Control c){
        string label=String.IsNullOrWhiteSpace(c.AccessibleName)?c.Text:c.AccessibleName;
        string description=help.GetToolTip(c);
        if(String.IsNullOrWhiteSpace(label))return;
        detailTitle.Text=label;
        var combo=c as ComboBox;
        detailBody.Text=(String.IsNullOrWhiteSpace(description)?"Change this setting, then Save or Play.":description)+(combo==null?"":"\r\n\r\nSELECTED\r\n"+combo.Text+"   ("+(combo.SelectedIndex+1)+" / "+combo.Items.Count+")");
    }
    private void InstallContextHelp(Control root){
        foreach(Control c in root.Controls){
            if(c is ComboBox||c is CheckBox||c is Button||c is TextBox||c is TrackBar){
                c.Enter+=(o,e)=>ShowDetail(c);
                c.MouseEnter+=(o,e)=>{if(!String.IsNullOrWhiteSpace(help.GetToolTip(c)))ShowDetail(c);};
            }
            if(c.HasChildren)InstallContextHelp(c);
        }
    }

    protected override void OnActivated(EventArgs args)
    {
        base.OnActivated(args);
        UpdateControllerPolling(true);
    }

    protected override void OnDeactivate(EventArgs args)
    {
        UpdateControllerPolling(false);
        base.OnDeactivate(args);
    }

    protected override void OnVisibleChanged(EventArgs args)
    {
        base.OnVisibleChanged(args);
        UpdateControllerPolling(ActiveForm == this);
    }

    private void UpdateControllerPolling(bool active)
    {
        if (controllerTimer == null || Disposing || IsDisposed) return;
        bool enable = active && !busy && mousePage.Visible;
        if (controllerTimer.Enabled == enable) return;
        controllerTimer.Enabled = enable;
        if (enable) ReadControllerFeedback();
        else ShowControllerFeedback(0);
    }

    private void ReadControllerFeedback()
    {
        uint pressed;
        int interval = controllerInput.TryRead(out pressed) ? 33 : 500;
        if (controllerTimer.Interval != interval) controllerTimer.Interval = interval;
        ShowControllerFeedback(pressed);
    }

    private void ShowControllerFeedback(uint pressed)
    {
        if (controllerState == pressed) return;
        controllerState = pressed;
        foreach (var target in controller.Targets)
            target.SetPhysicalPress(ViControllerInput.IsPressed(pressed, target.Action.Value));
        foreach (var row in mappingButtons)
            row.SetPhysicalPress(ViControllerInput.IsPressed(pressed, row.Action.Value));
    }

    private void BuildMousePage()
    {
        var layout = new TableLayoutPanel {
            Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 3,
            Padding = new Padding(22, 10, 22, 8)
        };
        layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        layout.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        layout.RowStyles.Add(new RowStyle(SizeType.AutoSize));

        var input = Grid(2);
        input.BackColor = Surface;
        input.Padding = new Padding(14, 9, 14, 6);
        input.Margin = new Padding(0, 0, 0, 8);
        input.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        input.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        input.RowCount = 4;
        input.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        input.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        input.RowStyles.Add(new RowStyle(SizeType.Absolute, Font.Height + 26));
        input.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        input.Controls.Add(mouseKeyboard, 0, 0);
        input.SetColumnSpan(mouseKeyboard, 2);
        lookSlider.Value = Math.Max(lookSlider.Minimum, Math.Min(lookSlider.Maximum, mouseSensitivity ?? 100));
        aimSlider.Value = Math.Max(aimSlider.Minimum, Math.Min(aimSlider.Maximum, mouseAimSensitivity ?? 70));
        AddExtraChoice(input, 0, 1, "VI_MOUSE_CAPTURE");
        AddExtraChoice(input, 1, 1, "VI_WHEEL_MODE");
        input.Controls.Add(SensitivityControl("Look sensitivity", lookSlider), 0, 3);
        input.Controls.Add(SensitivityControl("Aim sensitivity", aimSlider), 1, 3);
        lookSlider.ValueChanged += (sender, args) => mouseSensitivity = lookSlider.Value;
        aimSlider.ValueChanged += (sender, args) => mouseAimSensitivity = aimSlider.Value;
        layout.Controls.Add(input, 0, 0);

        var editor = new TableLayoutPanel {
            Dock = DockStyle.Fill, ColumnCount = 3, RowCount = 1, BackColor = Surface,
            Margin = new Padding(0, 0, 0, 8), Padding = new Padding(6)
        };
        editor.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 82 + BindingSlots * 48));
        editor.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        editor.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 82 + BindingSlots * 48));
        editor.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        controller.Dock = DockStyle.Fill;
        controller.Margin = Padding.Empty;
        BuildControllerHotspots();
        editor.Controls.Add(BuildControllerMap(
            "LT", "LB", "Up", "Left", "Down", "Right",
            "LeftUp", "LeftLeft", "LeftDown", "LeftRight", "L3", "View"), 0, 0);
        editor.Controls.Add(controller, 1, 0);
        editor.Controls.Add(BuildControllerMap(
            "RT", "RB", "Y", "X", "A", "B",
            "RightUp", "RightLeft", "RightDown", "RightRight", "R3", "Menu"), 2, 0);
        layout.Controls.Add(editor, 0, 1);

        var buttons = ButtonRow();
        buttons.Controls.Add(clearSlot);
        buttons.Controls.Add(clearAction);
        clearSlot.Click += (sender, args) => SetBinding(selectedBinding, selectedSlot, 0);
        clearAction.Click += (sender, args) => SetBindings(selectedBinding, NoBindings);
        AddAction(buttons, "Clear all", () => {
            mouseBindings = new Dictionary<string, int[]>(StringComparer.OrdinalIgnoreCase);
            foreach (var action in BindingActions) mouseBindings[action.Value] = NoBindings;
            RefreshMouseBindings();
        });
        AddAction(buttons, "Restore defaults", () => {
            mouseBindings = ViRuntime.DefaultMouseBindings();
            lookSlider.Value = 100;
            aimSlider.Value = 70;
            mouseSensitivity = 100;
            mouseAimSensitivity = 70;
            RefreshMouseBindings();
        });
        layout.Controls.Add(buttons, 0, 2);
        mappingPage.Controls.Add(layout);
        RefreshMouseBindings();
    }

    private Control BuildControllerMap(params string[] ids)
    {
        var list = new TableLayoutPanel {
            Dock = DockStyle.Fill, ColumnCount = 1, RowCount = ids.Length, Margin = Padding.Empty
        };
        list.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        for (int i = 0; i < ids.Length; i++) {
            var action = Array.Find(BindingActions, entry => entry.Value == ids[i]);
            var row = new TableLayoutPanel {
                Dock = DockStyle.Fill, ColumnCount = BindingSlots + 1, RowCount = 1,
                Margin = new Padding(0, 0, 0, 2), TabIndex = i, BackColor = Field
            };
            row.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 80));
            row.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            string label = ControllerLabel(action);
            row.Controls.Add(new Label {
                Text = label, AutoEllipsis = true, Dock = DockStyle.Fill, Font = mappingFont,
                Padding = new Padding(5, 0, 0, 0), Margin = Padding.Empty, ForeColor = Muted,
                TextAlign = ContentAlignment.MiddleLeft
            }, 0, 0);
            for (int slot = 0; slot < BindingSlots; slot++) {
                row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f / BindingSlots));
                var button = new ControllerBindingSlot(action, slot) {
                    Dock = DockStyle.Fill, Margin = new Padding(2, 0, 0, 0), Font = mappingFont,
                    TabIndex = slot
                };
                button.Click += (sender, args) => EditControllerBinding(button.Action, button.Slot);
                mappingButtons.Add(button);
                row.Controls.Add(button, slot + 1, 0);
            }
            list.RowStyles.Add(new RowStyle(SizeType.Percent, 100f / ids.Length));
            list.Controls.Add(row, 0, i);
        }
        return list;
    }

    private static string ControllerLabel(Option action)
    {
        switch (action.Value) {
            case "LT": case "RT": case "LB": case "RB": return action.Value;
            case "Up": return "D-pad ↑";
            case "Down": return "D-pad ↓";
            case "Left": return "D-pad ←";
            case "Right": return "D-pad →";
        }
        string name = action.ToString();
        if (name.StartsWith("Left stick ", StringComparison.Ordinal)) return "LS " + name.Substring(11);
        if (name.StartsWith("Right stick ", StringComparison.Ordinal)) return "RS " + name.Substring(12);
        return name;
    }

    private void EditControllerBinding(Option action, int slot)
    {
        selectedBinding = action;
        selectedSlot = slot;
        RefreshBindingActions();
        CaptureBinding();
    }

    private void AddControllerHotspot(string id, int x, int y, int width, int height,
        string marker = "", bool rectangular = false)
    {
        var action = Array.Find(BindingActions, entry => entry.Value == id);
        var target = new ControllerHotspot(action, new PointF(x, y), new SizeF(width, height), marker, rectangular);
        target.Click += (sender, args) => {
            int empty = Array.IndexOf(ReadBindingSlots(action), 0);
            EditControllerBinding(action, Math.Max(0, empty));
        };
        controller.AddTarget(target);
    }

    private void BuildControllerHotspots()
    {
        // the coordinates are pixels in the original 1536 by 1024 controller art.
        AddControllerHotspot("A", 1141, 455, 108, 108);
        AddControllerHotspot("B", 1236, 356, 108, 108);
        AddControllerHotspot("X", 1047, 356, 108, 108);
        AddControllerHotspot("Y", 1141, 259, 108, 108);
        AddControllerHotspot("LT", 377, 51, 185, 68, rectangular: true);
        AddControllerHotspot("LB", 377, 123, 212, 69, rectangular: true);
        AddControllerHotspot("RT", 1159, 51, 185, 68, rectangular: true);
        AddControllerHotspot("RB", 1159, 123, 212, 69, rectangular: true);
        AddControllerHotspot("L3", 376, 341, 132, 132);
        AddControllerHotspot("R3", 945, 595, 132, 132);
        AddControllerHotspot("Menu", 895, 356, 90, 62);
        AddControllerHotspot("View", 641, 356, 90, 62);
        AddControllerHotspot("Up", 562, 512, 76, 82);
        AddControllerHotspot("Down", 562, 665, 76, 82);
        AddControllerHotspot("Left", 487, 590, 86, 74);
        AddControllerHotspot("Right", 638, 590, 86, 74);
        AddControllerHotspot("LeftUp", 376, 239, 68, 68, "↑");
        AddControllerHotspot("LeftDown", 376, 443, 68, 68, "↓");
        AddControllerHotspot("LeftLeft", 274, 341, 68, 68, "←");
        AddControllerHotspot("LeftRight", 478, 341, 68, 68, "→");
        AddControllerHotspot("RightUp", 945, 493, 68, 68, "↑");
        AddControllerHotspot("RightDown", 945, 697, 68, 68, "↓");
        AddControllerHotspot("RightLeft", 843, 595, 68, 68, "←");
        AddControllerHotspot("RightRight", 1047, 595, 68, 68, "→");
    }

    private static TrackBar SensitivitySlider(int minimum, int maximum, int value)
    {
        return new TrackBar {
            Minimum = minimum, Maximum = maximum, Value = value, TickStyle = TickStyle.None,
            SmallChange = 1, LargeChange = 10, BackColor = Surface, Dock = DockStyle.Fill,
            AutoSize = false, Height = 30, Margin = new Padding(0, 0, 3, 0)
        };
    }

    private static Control SensitivityControl(string title, TrackBar slider)
    {
        var row = Grid(3);
        row.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        row.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 72));
        var value = new Label {
            Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleRight,
            ForeColor = Foreground, Margin = new Padding(0, 0, 10, 0)
        };
        slider.AccessibleName = title;
        Action update = () => value.Text = slider.Value.ToString(CultureInfo.InvariantCulture) + "%";
        slider.ValueChanged += (sender, args) => update();
        update();
        row.Controls.Add(Caption(title), 0, 0);
        row.Controls.Add(slider, 1, 0);
        row.Controls.Add(value, 2, 0);
        return row;
    }

    private int[] GetBindings(Option action)
    {
        int[] values;
        return action != null && (mouseBindings ?? defaultMouseBindings).TryGetValue(action.Value, out values)
            ? values ?? NoBindings : NoBindings;
    }

    private static Dictionary<string, int[]> LimitBindingSlots(Dictionary<string, int[]> bindings)
    {
        if (bindings == null) return null;
        Dictionary<string, int[]> limited = null;
        foreach (var binding in bindings) {
            if (binding.Value == null || binding.Value.Length <= BindingSlots) continue;
            if (limited == null) limited = new Dictionary<string, int[]>(bindings, bindings.Comparer);
            var slots = new int[BindingSlots];
            Array.Copy(binding.Value, slots, slots.Length);
            limited[binding.Key] = slots;
        }
        return limited ?? bindings;
    }

    private int BindingAt(Option action, int slot)
    {
        var keys = GetBindings(action);
        return slot < keys.Length ? keys[slot] : 0;
    }

    private int[] ReadBindingSlots(Option action)
    {
        var keys = GetBindings(action);
        var slots = new int[BindingSlots];
        Array.Copy(keys, slots, Math.Min(keys.Length, slots.Length));
        return slots;
    }

    private void RefreshMouseBindings()
    {
        foreach (var target in controller.Targets) {
            var keys = Array.FindAll(GetBindings(target.Action), key => key != 0);
            string summary = keys.Length == 0 ? "Unbound" : string.Join(", ", Array.ConvertAll(keys, BindingName));
            help.SetToolTip(target, target.Action + " — " + summary);
            target.AccessibleDescription = summary;
        }
        foreach (var button in mappingButtons) {
            int key = BindingAt(button.Action, button.Slot);
            button.Text = key == 0 ? "+" : MapBindingName(key);
            string full = key == 0 ? "Unbound" : BindingName(key);
            help.SetToolTip(button, button.AccessibleName + " — " + full);
            button.AccessibleDescription = full;
            button.Invalidate();
        }
        RefreshBindingActions();
    }

    private void RefreshBindingActions()
    {
        foreach (var target in controller.Targets)
            target.SetSelected(target.Action == selectedBinding);
        foreach (var button in mappingButtons)
            button.SetSelected(button.Action == selectedBinding && button.Slot == selectedSlot);
        clearSlot.Enabled = BindingAt(selectedBinding, selectedSlot) != 0;
        clearAction.Enabled = Array.Exists(GetBindings(selectedBinding), key => key != 0);
    }

    private void SetBindings(Option action, int[] keys)
    {
        if (mouseBindings == null) mouseBindings = ViRuntime.DefaultMouseBindings();
        mouseBindings[action.Value] = keys;
        RefreshMouseBindings();
    }

    private void SetBinding(Option action, int slot, int key)
    {
        var slots = ReadBindingSlots(action);
        slots[slot] = key;
        SetBindings(action, slots);
    }

    private static string BindingSlotName(Option action, int slot)
    {
        return action + " binding " + (slot + 1).ToString(CultureInfo.InvariantCulture);
    }

    private void CaptureBinding()
    {
        var action = selectedBinding;
        int slot = selectedSlot;
        int key = ReadBinding(this, BindingSlotName(action, slot));
        if (key == 0 || BindingAt(action, slot) == key) return;
        if (key == (int)Keys.LMenu) {
            status.Text = "Left Alt is reserved for driving controls.";
            return;
        }
        if (key == (int)Keys.F1 || key == (int)Keys.F2 || key == (int)Keys.F3 || key == (int)Keys.F9 || key == (int)Keys.F10 || key == (int)Keys.F11 || key == (int)Keys.F12) {
            status.Text = BindingName(key) + " is reserved by VI.";
            return;
        }
        var existing = Array.Find(BindingActions, entry => Array.IndexOf(GetBindings(entry), key) >= 0);
        if (existing != null) {
            int source = Array.IndexOf(GetBindings(existing), key);
            string question = "Move " + BindingName(key) + " from " + BindingSlotName(existing, source)
                + " to " + BindingSlotName(action, slot) + "?";
            if (MessageBox.Show(this, question, "Move binding", MessageBoxButtons.YesNo,
                MessageBoxIcon.Question, MessageBoxDefaultButton.Button2) != DialogResult.Yes) return;
            if (mouseBindings == null) mouseBindings = ViRuntime.DefaultMouseBindings();
            var sourceSlots = ReadBindingSlots(existing);
            sourceSlots[source] = 0;
            mouseBindings[existing.Value] = sourceSlots;
        }
        SetBinding(action, slot, key);
        status.Text = "";
    }

    private static string BindingName(int value)
    {
        switch ((Keys)value) {
            case (Keys)0x0E: return "Wheel up";
            case (Keys)0x0F: return "Wheel down";
            case Keys.LButton: return "Left mouse";
            case Keys.RButton: return "Right mouse";
            case Keys.MButton: return "Middle mouse";
            case Keys.XButton1: return "Mouse 4";
            case Keys.XButton2: return "Mouse 5";
            case Keys.LShiftKey: return "Left Shift";
            case Keys.RShiftKey: return "Right Shift";
            case Keys.LControlKey: return "Left Ctrl";
            case Keys.RControlKey: return "Right Ctrl";
            case Keys.LMenu: return "Left Alt";
            case Keys.RMenu: return "Right Alt";
            case Keys.Back: return "Backspace";
            case Keys.Enter: return "Enter";
            case Keys.Capital: return "Caps Lock";
            case Keys.Oemcomma: return ",";
            case Keys.OemPeriod: return ".";
            case Keys.OemMinus: return "-";
            case Keys.Oemplus: return "=";
        }
        if (value >= (int)Keys.D0 && value <= (int)Keys.D9)
            return (value - (int)Keys.D0).ToString(CultureInfo.InvariantCulture);
        return ((Keys)value).ToString();
    }

    private static string MapBindingName(int value)
    {
        switch ((Keys)value) {
            case (Keys)0x0E: return "MW↑";
            case (Keys)0x0F: return "MW↓";
            case Keys.LButton: return "M1";
            case Keys.RButton: return "M2";
            case Keys.MButton: return "M3";
            case Keys.XButton1: return "M4";
            case Keys.XButton2: return "M5";
            case Keys.LShiftKey: return "L⇧";
            case Keys.RShiftKey: return "R⇧";
            case Keys.LControlKey: return "LCtrl";
            case Keys.RControlKey: return "RCtrl";
            case Keys.RMenu: return "RAlt";
            case Keys.Back: return "Bksp";
            case Keys.Capital: return "Caps";
            case Keys.Escape: return "Esc";
        }
        return BindingName(value);
    }

    private static int ReadBinding(Form owner, string action)
    {
        using (var dialog = new Form {
            Text = action, Font = owner.Font, BackColor = Background, ForeColor = Foreground,
            ClientSize = new Size(420, 132), AutoScaleMode = AutoScaleMode.Font, ShowInTaskbar = false,
            FormBorderStyle = FormBorderStyle.FixedDialog, StartPosition = FormStartPosition.CenterParent,
            MinimizeBox = false, MaximizeBox = false, Padding = new Padding(14)
        }) {
            var input = new BindingCapture {
                Dock = DockStyle.Fill, BackColor = Field, ForeColor = Foreground,
                AccessibleName = "Press a key, click a mouse button, or scroll here"
            };
            var footer = ButtonRow();
            footer.Dock = DockStyle.Bottom;
            footer.Padding = new Padding(0, 7, 0, 0);
            var cancel = ActionButton("Cancel");
            cancel.DialogResult = DialogResult.Cancel;
            footer.Controls.Add(cancel);
            dialog.Controls.Add(input);
            dialog.Controls.Add(footer);
            dialog.CancelButton = cancel;
            dialog.ActiveControl = input;
            input.Captured += () => dialog.DialogResult = DialogResult.OK;
            return dialog.ShowDialog(owner) == DialogResult.OK ? input.Key : 0;
        }
    }

    private sealed class ControllerDiagram : Panel
    {
        private const int ArtWidth = 1536;
        private const int ArtHeight = 1024;
        private readonly Image artwork;
        private RectangleF artBounds;
        public readonly List<ControllerHotspot> Targets = new List<ControllerHotspot>();

        public ControllerDiagram()
        {
            AccessibleName = "Xbox controller";
            DoubleBuffered = true;
            ResizeRedraw = true;
            BackColor = Surface;
            using (var stream = typeof(ViLauncher).Assembly.GetManifestResourceStream("Vi.Controller.png")) {
                if (stream == null) throw new InvalidOperationException("The controller artwork is missing from this launcher.");
                using (var image = Image.FromStream(stream))
                    artwork = new Bitmap(image);
            }
        }

        public void AddTarget(ControllerHotspot target)
        {
            Targets.Add(target);
            Controls.Add(target);
        }

        protected override void OnLayout(LayoutEventArgs args)
        {
            base.OnLayout(args);
            if (Targets == null) return;
            var view = new RectangleF(4, 4, Math.Max(1, Width - 8), Math.Max(1, Height - 8));
            float scale = Math.Min(view.Width / ArtWidth, view.Height / ArtHeight);
            float width = ArtWidth * scale, height = ArtHeight * scale;
            artBounds = new RectangleF(view.X + (view.Width - width) / 2,
                view.Y + (view.Height - height) / 2, width, height);
            foreach (var target in Targets) {
                var size = target.DiagramSize;
                var center = target.DiagramCenter;
                int x = (int)Math.Round(artBounds.X + scale * (center.X - size.Width / 2));
                int y = (int)Math.Round(artBounds.Y + scale * (center.Y - size.Height / 2));
                target.SetBounds(x, y, Math.Max(1, (int)Math.Round(size.Width * scale)),
                    Math.Max(1, (int)Math.Round(size.Height * scale)));
            }
        }

        protected override void OnPaintBackground(PaintEventArgs args)
        {
            base.OnPaintBackground(args);
            if (artwork == null || artBounds.Width < 1 || artBounds.Height < 1) return;
            var interpolation = args.Graphics.InterpolationMode;
            args.Graphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
            args.Graphics.DrawImage(artwork, artBounds);
            args.Graphics.InterpolationMode = interpolation;
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && artwork != null) artwork.Dispose();
            base.Dispose(disposing);
        }

    }

    private abstract class ControllerButton : Button
    {
        public readonly Option Action;
        protected bool Selected { get; private set; }
        protected bool Hovered { get; private set; }
        protected bool Pressed { get; private set; }
        protected bool PhysicalPress { get; private set; }

        protected ControllerButton(Option action)
        {
            Action = action;
            AccessibleName = action.ToString();
            AccessibleRole = AccessibleRole.PushButton;
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.UserPaint, true);
            SetStyle(ControlStyles.Opaque, false);
            FlatStyle = FlatStyle.Flat;
            FlatAppearance.BorderSize = 0;
            Cursor = Cursors.Hand;
            MouseEnter += (sender, args) => { Hovered = true; Invalidate(); };
            MouseLeave += (sender, args) => { Hovered = false; Invalidate(); };
            MouseDown += (sender, args) => { if (args.Button == MouseButtons.Left) { Pressed = true; Invalidate(); } };
            MouseCaptureChanged += (sender, args) => { Pressed = false; Invalidate(); };
            MouseUp += (sender, args) => { Pressed = false; Invalidate(); };
            GotFocus += (sender, args) => Invalidate();
            LostFocus += (sender, args) => Invalidate();
        }

        public void SetSelected(bool value)
        {
            if (Selected == value) return;
            Selected = value;
            Invalidate();
        }

        public void SetPhysicalPress(bool value)
        {
            if (PhysicalPress == value) return;
            PhysicalPress = value;
            Invalidate();
        }
    }

    private sealed class ControllerHotspot : ControllerButton
    {
        private readonly string marker;
        private readonly bool rectangular;
        public readonly PointF DiagramCenter;
        public readonly SizeF DiagramSize;

        public ControllerHotspot(Option action, PointF center, SizeF size, string glyph, bool rectangular) : base(action)
        {
            DiagramCenter = center;
            DiagramSize = size;
            marker = glyph;
            this.rectangular = rectangular;
            BackColor = Color.Transparent;
            TabStop = false;
        }

        protected override void OnPaint(PaintEventArgs args)
        {
            if (Width < 6 || Height < 6) return;
            var rect = new Rectangle(2, 2, Width - 5, Height - 5);
            bool emphasized = Enabled && (Selected || Focused || Hovered || Pressed || PhysicalPress);
            if (marker.Length == 0 && !emphasized) return;
            args.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            Color fillColor = Color.FromArgb(85, Accent);
            if (Pressed) fillColor = marker.Length == 0 ? Color.FromArgb(125, Accent) : Accent;
            else if (PhysicalPress) fillColor = marker.Length == 0 ? Color.FromArgb(125, ControllerHeld) : ControllerHeld;
            else if (marker.Length > 0) fillColor = Selected ? Selection : Hovered ? Hover : Field;
            var outline = PhysicalPress ? ControllerHeld : emphasized ? Accent : Border;
            using (var fill = new SolidBrush(fillColor))
            using (var shadow = new Pen(Background, 4))
            using (var pen = new Pen(outline, emphasized ? 1.6f : 1)) {
                if (rectangular) {
                    args.Graphics.FillRectangle(fill, rect);
                    args.Graphics.DrawRectangle(shadow, rect);
                    args.Graphics.DrawRectangle(pen, rect);
                } else {
                    args.Graphics.FillEllipse(fill, rect);
                    args.Graphics.DrawEllipse(shadow, rect);
                    args.Graphics.DrawEllipse(pen, rect);
                }
            }
            if (marker.Length != 0)
                TextRenderer.DrawText(args.Graphics, marker, Font, ClientRectangle,
                    Pressed || PhysicalPress || Selected ? AccentInk : Enabled ? Foreground : Muted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
        }
    }

    private sealed class ControllerBindingSlot : ControllerButton
    {
        public readonly int Slot;

        public ControllerBindingSlot(Option action, int slot) : base(action)
        {
            Slot = slot;
            AccessibleName = BindingSlotName(action, slot);
            BackColor = Surface;
        }

        protected override void OnPaint(PaintEventArgs args)
        {
            if (Width < 4 || Height < 4) return;
            Color background = Surface;
            if (Enabled && Pressed) background = Accent;
            else if (Enabled && PhysicalPress) background = ControllerHeld;
            else if (Enabled && Selected) background = Selection;
            else if (Enabled && Hovered) background = Hover;
            bool light = Enabled && (Pressed || PhysicalPress || Selected);
            Color ink = light ? AccentInk : Enabled && Text != "+" ? Foreground : Muted;
            using (var fill = new SolidBrush(background))
                args.Graphics.FillRectangle(fill, ClientRectangle);
            Color outline = Enabled && (Selected || Focused) ? Accent : Hovered ? Border : Hover;
            using (var border = new Pen(outline))
                args.Graphics.DrawRectangle(border, 0, 0, Width - 1, Height - 1);
            TextRenderer.DrawText(args.Graphics, Text, Font, ClientRectangle, ink,
                TextFormatFlags.VerticalCenter | TextFormatFlags.HorizontalCenter | TextFormatFlags.SingleLine
                | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding);
        }
    }

    private sealed class BindingCapture : Control
    {
        public event Action Captured;
        public int Key { get; private set; }

        public BindingCapture()
        {
            SetStyle(ControlStyles.Selectable | ControlStyles.UserPaint, true);
            TabStop = true;
        }

        [DllImport("user32.dll", EntryPoint = "MapVirtualKeyW")]
        private static extern uint MapVirtualKey(uint key, uint mapType);

        public override bool PreProcessMessage(ref Message message)
        {
            if (message.Msg != 0x0100 && message.Msg != 0x0104) // WM_KEYDOWN and WM_SYSKEYDOWN
                return base.PreProcessMessage(ref message);

            int key = message.WParam.ToInt32();
            uint scan = (uint)((message.LParam.ToInt64() >> 16) & 0x1ff);
            if (key == (int)Keys.ShiftKey || key == (int)Keys.ControlKey || key == (int)Keys.Menu) {
                // In the message, bit 8 marks an E0-prefixed right-side modifier.
                uint code = (scan & 0xffu) | ((scan & 0x100u) == 0 ? 0u : 0xe000u);
                int mapped = (int)MapVirtualKey(code, 3); // MAPVK_VSC_TO_VK_EX
                if (mapped != 0) key = mapped;
            }
            if (key > 0 && key < 255) Complete(key);
            return true;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            TextRenderer.DrawText(e.Graphics, "Press a key, click, or scroll here", Font, ClientRectangle,
                ForeColor, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            switch (e.Button) {
                case MouseButtons.Left: Complete((int)Keys.LButton); break;
                case MouseButtons.Right: Complete((int)Keys.RButton); break;
                case MouseButtons.Middle: Complete((int)Keys.MButton); break;
                case MouseButtons.XButton1: Complete((int)Keys.XButton1); break;
                case MouseButtons.XButton2: Complete((int)Keys.XButton2); break;
            }
        }

        protected override void OnMouseWheel(MouseEventArgs e)
        {
            base.OnMouseWheel(e);
            // Match the native mapper's unassigned wheel virtual keys.
            if (e.Delta != 0) Complete(e.Delta > 0 ? 0x0E : 0x0F);
        }

        private void Complete(int key)
        {
            Key = key;
            if (Captured != null) Captured();
        }
    }

    private void ChooseCacheLocation()
    {
        if(busy)return;
        using(var dialog=new FolderBrowserDialog()){
            dialog.Description="Choose local storage for the VI cache. Compatible entries are reused.";
            if(Directory.Exists(cacheDirectory))dialog.SelectedPath=cacheDirectory;
            if(dialog.ShowDialog(this)==DialogResult.OK){
                cacheDirectory=ViRuntime.SelectCacheLocation(dialog.SelectedPath);
                status.Text="Cache location: "+cacheDirectory;
            }
        }
    }

    private void EditBooster()
    {
        using (var dialog = new Form { Text = "VI Game Booster", StartPosition = FormStartPosition.CenterParent,
            FormBorderStyle = FormBorderStyle.FixedDialog, MaximizeBox = false, MinimizeBox = false,
            ClientSize = new Size(480, 290), Font = Font, BackColor = Background, ForeColor = Foreground })
        {
            var panel = Grid(1); panel.Dock = DockStyle.Fill; panel.Padding = new Padding(18);
            panel.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            var note = Caption("VI checks RAM and CPU before Play. Selected apps are asked to close normally. Unsaved-work prompts and apps that refuse to close are left alone.");
            note.MaximumSize = new Size(430,0); panel.Controls.Add(note,0,0);
            var browsers = Toggle("Web browsers (Chrome, Edge, Firefox, Brave, Opera)"); browsers.Checked=boosterBrowsers;
            var media = Toggle("Media players (VLC, Spotify, foobar2000)"); media.Checked=boosterMedia;
            var launchers = Toggle("Game storefronts (Steam, Epic, EA, Ubisoft, GOG)"); launchers.Checked=boosterLaunchers;
            panel.Controls.Add(browsers,0,1); panel.Controls.Add(media,0,2); panel.Controls.Add(launchers,0,3);
            var buttons=ButtonRow();
            var save=ActionButton("Apply",true); save.DialogResult=DialogResult.OK; buttons.Controls.Add(save);
            var cancel=ActionButton("Cancel"); cancel.DialogResult=DialogResult.Cancel; buttons.Controls.Add(cancel);
            panel.Controls.Add(buttons,0,4); dialog.Controls.Add(panel); dialog.AcceptButton=save;dialog.CancelButton=cancel;
            if(dialog.ShowDialog(this)==DialogResult.OK) {boosterBrowsers=browsers.Checked;boosterMedia=media.Checked;boosterLaunchers=launchers.Checked;}
        }
    }

    private void AddExtraChoice(TableLayoutPanel grid, int column, int row, string key)
    {
        ViOptionSpec spec = Array.Find(ViOptionSpec.All, s => s.Key == key);
        if (spec == null) throw new InvalidOperationException("Unknown startup option: " + key);
        var choices = new Option[spec.Values.Length];
        for (int i = 0; i < choices.Length; ++i) choices[i] = new Option(spec.Labels[i], spec.Values[i]);
        var box = Choice(choices);
        box.Name = key;
        SelectValue(box, startupOptions[key]);
        advancedChoices.Add(key, box);
        AddChoice(grid, column, row, spec.Label, box);
        help.SetToolTip(box, spec.Help);
    }

    private Dictionary<string, string> ReadAdvancedChoices()
    {
        var values = new Dictionary<string, string>(startupOptions,StringComparer.Ordinal);
        foreach (var pair in advancedChoices) values[pair.Key] = Value(pair.Value);
        return ViRuntime.NormalizeAdvanced(values);
    }

    // The global selector is independent of the selected category. Each
    // individual row reads the same preset dictionary, including hidden
    // dependent material/LOD values.
    private void BuildAdvancedPage(){
        advancedPage.AutoScroll=false;
        var top=Grid(1);top.Padding=new Padding(22,12,22,0);top.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        var master=Section("GRAPHICS QUALITY");var list=SettingsList();
        ListRow(list,0,"Quality",quality,"One preset sets all graphics quality fields together. Optimized restores VI's selected profile. Custom means individual settings differ. Upscaler, output resolution, FG, FPS and controls are unchanged. Ultra is unverified and can cause high VRAM pressure or visual artifacts.");
        master.Controls.Add(list,0,1);top.Controls.Add(master,0,0);
        var strip=ButtonRow();strip.WrapContents=true;
        string[] names={"Lighting","Shadows / RT","Textures","Geometry","Water / FX"};
        for(int i=0;i<ViQuality.Groups.Length;i++){
            string group=ViQuality.Groups[i];
            var tab=MenuTab(names[i]);qualityTabs.Add(group,tab);strip.Controls.Add(tab);
            tab.Click+=(o,e)=>SelectQualityGroup(group);
            var page=new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false,BackColor=Color.Transparent};
            qualityGroups.Add(group,page);qualityPages.Controls.Add(page);
            var outer=PageList(page);var card=Section(group.ToUpperInvariant());var grid=SettingsList();int row=0;
            foreach(var q in ViQuality.Rows){
                if(q.Group!=group||!ShowQualityField(q.Key))continue;
                ListExtra(grid,row++,q.Key);
            }
            if(group=="Geometry & detail")ListExtra(grid,row++,"VI_NATIVE_damage_models_enabled");
            if(group=="Water & effects"){
                ListExtra(grid,row++,"VI_NATIVE_motion_blur");
                ListExtra(grid,row++,"VI_NATIVE_motion_blur_limit");
                ListExtra(grid,row++,"VI_NATIVE_motion_blur_scale");
            }
            if(group=="Textures & streaming")ListExtra(grid,row++,"VI_NATIVE_texture_level_bias");
            card.Controls.Add(grid,0,1);outer.Controls.Add(card,0,0);
            if(group=="Textures & streaming"||group=="Geometry & detail"||group=="Water & effects"){
                var detail=Section("DETAILED QUALITY");
                var extra=SettingsList();int j=0;
                foreach(var q in ViQuality.Rows)if(q.Group==group&&!ShowQualityField(q.Key))ListExtra(extra,j++,q.Key);
                if(j>0){
                    var button=ActionButton("Show detailed settings");button.Dock=DockStyle.Top;
                    extra.Visible=false;
                    button.Click+=(o,e)=>{extra.Visible=!extra.Visible;button.Text=extra.Visible?"Hide detailed settings":"Show detailed settings";};
                    detail.Controls.Add(button,0,1);detail.Controls.Add(extra,0,2);outer.Controls.Add(detail,0,1);
                }
            }
        }
        top.Controls.Add(strip,0,1);
        advancedPage.Controls.Add(qualityPages);advancedPage.Controls.Add(top);
        SelectQualityGroup(ViQuality.Groups[0]);
        advancedChoices["VI_NATIVE_motion_blur"].SelectedIndexChanged+=(o,e)=>UpdateAdvancedDependencies();
    }
    private static bool ShowQualityField(string key){
        // Keep useful player controls; granular per-material/SLod shifts
        // are preset-managed, not dozens of near-identical menu entries.
        if(key.StartsWith("VI_NATIVE_texture_distance_")&&key!="VI_NATIVE_texture_distance_all")return false;
        if(key=="VI_NATIVE_texture_upgrades_a_frame"||key=="VI_NATIVE_lens_flares_screen_res_div_exponent"||key=="VI_NATIVE_hair_gpu_memory_budget")return false;
        return true;
    }
    private void SelectQualityGroup(string group){
        foreach(var pair in qualityGroups)pair.Value.Visible=pair.Key==group;
        foreach(var pair in qualityTabs)SelectTab(pair.Value,pair.Key==group);
    }
    private void UpdateQualityPreset(){
        if(updatingQuality)return;
        updatingQuality=true;
        try{SelectValue(quality,ViQuality.Detect(ReadAdvancedChoices()));}finally{updatingQuality=false;}
    }
    private void ApplyQualitySelection(){
        if(updatingQuality||syncingSettings)return;string preset=Value(quality);
        if(preset==null)return;
        if(preset=="custom"){UpdateQualityPreset();return;}
        updatingQuality=true;
        try{
            ViQuality.Apply(startupOptions,preset);
            foreach(var q in ViQuality.Rows){ComboBox box;if(advancedChoices.TryGetValue(q.Key,out box))SelectValue(box,startupOptions[q.Key]);}
            status.Text="Quality: "+quality.Text+". "+ViQuality.Rows.Length+" settings selected. Save or Play to apply.";
        }finally{updatingQuality=false;}
        ShowDetail(quality);
    }
    private void BuildControlPreferences(){
        var tabs=ButtonRow();tabs.Padding=new Padding(22,8,22,0);tabs.WrapContents=true;
        var mapping=MenuTab("KEY MAPPING");var input=MenuTab("INPUT / CAMERA");var native=MenuTab("NATIVE BINDINGS");
        tabs.Controls.Add(mapping);tabs.Controls.Add(input);tabs.Controls.Add(native);
        Action<int> select=page=>{
            mappingPage.Visible=page==0;inputPage.Visible=page==1;nativeBindingsPage.Visible=page==2;
            SelectTab(mapping,page==0);SelectTab(input,page==1);SelectTab(native,page==2);
        };
        mapping.Click+=(o,e)=>select(0);input.Click+=(o,e)=>select(1);native.Click+=(o,e)=>select(2);
        var outer=PageList(inputPage);
        AddGroup(outer,0,"MOUSE & CAMERA","VI_MOUSE_CAMERA","VI_MAP_MOUSE","VI_MOUSE_INVERT_Y","VI_WHEEL_SCROLL_INVERT","VI_NATIVE_first_person","VI_NATIVE_CONTROL_vehicle_auto_center","VI_NATIVE_CONTROL_keyboard_driving");
        AddGroup(outer,1,"CONTROLLER","VI_CONTROL_LAYOUT","VI_PROMPTS","VI_DS_TRIGGERS","VI_DS_TRIGGER_STRENGTH","VI_DS_LIGHTBAR","VI_DS_HAPTICS","VI_HAPTICS_GAIN_DB","VI_DS_TOUCHPAD");
        BuildNativeBindingsPage();
        mousePage.Controls.Add(inputPage);mousePage.Controls.Add(mappingPage);mousePage.Controls.Add(nativeBindingsPage);mousePage.Controls.Add(tabs);select(0);
    }
    private void BuildNativeBindingsPage(){
        var outer=PageList(nativeBindingsPage);
        var head=Section("NATIVE CONTROL LAYOUT");
        var list=SettingsList();
        ListRow(list,0,"Native controls profile",nativeProfile,"The same Modern, Classic and Custom layouts available in F1. Selecting a preset replaces the Native layout bindings.");
        SelectValue(nativeProfile,ViNativeControls.Profile(nativeBindings));
        head.Controls.Add(list,0,1);
        var buttons=ButtonRow();buttons.WrapContents=true;
        AddAction(buttons,"Use native layout",()=>{
            SelectValue(advancedChoices["VI_CONTROL_LAYOUT"],"native");
            status.Text="Native controls selected for next launch.";
        });
        AddAction(buttons,"Reset Modern PC",()=>ResetNativeBindings(false));
        AddAction(buttons,"Reset Standard FPS",()=>ResetNativeBindings(true));
        head.Controls.Add(buttons,0,2);
        var note=Caption("Native bindings are independent of VI's controller diagram. The selected key-binding layout determines which editor F1 shows in-game.");
        note.MaximumSize=new Size(850,0);head.Controls.Add(note,0,3);outer.Controls.Add(head,0,0);
        nativeProfile.SelectedIndexChanged+=(o,e)=>{
            if(syncingSettings)return;
            string wanted=Value(nativeProfile);
            if(wanted==null||wanted==ViNativeControls.Profile(nativeBindings))return;
            if(wanted!="custom"&&MessageBox.Show(this,"Replace the native bindings with this preset?","VI / Native controls",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.Yes){
                RefreshNativeBindings();return;
            }
            ViNativeControls.ApplyProfile(nativeBindings,wanted);if(wanted!="custom")nativePresetChanged=true;RefreshNativeBindings();
        };
        var card=Section("ACTION BINDINGS");
        var grid=Grid(3);grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,54));grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,34));grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,12));
        int i=0;
        foreach(var row in ViNativeControls.Rows){
            var label=new Label{Text=row.Label,AutoSize=false,Height=38,Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,ForeColor=Foreground,Font=new Font("Verdana",10),Padding=new Padding(10,0,0,0),Margin=new Padding(0,3,0,3)};
            var bind=ActionButton(NativeBindingLabel(row));bind.Dock=DockStyle.Top;bind.AccessibleName=row.Label;nativeBindingButtons[row.Key]=bind;
            help.SetToolTip(bind,row.Help+" Click to bind a key or mouse button.");
            bind.Click+=(o,e)=>{
                int key=ReadBinding(this,row.Label);
                if(key==0)return;
                if(ViNativeControls.Reserved(key)){status.Text="This hotkey is reserved by VI.";return;}
                ViNativeControls.Bind(nativeBindings,row,key);RefreshNativeBindings();
            };
            var clear=ActionButton("Clear");clear.Dock=DockStyle.Top;clear.AccessibleName="Clear "+row.Label;
            clear.Click+=(o,e)=>{ViNativeControls.Bind(nativeBindings,row,null);RefreshNativeBindings();};
            grid.RowStyles.Add(new RowStyle(SizeType.AutoSize));grid.Controls.Add(label,0,i);grid.Controls.Add(bind,1,i);grid.Controls.Add(clear,2,i);i++;
        }
        card.Controls.Add(grid,0,1);outer.Controls.Add(card,0,1);
    }
    private string NativeBindingLabel(ViNativeControls.Row row){
        string raw=ViNativeControls.Value(row,nativeBindings);
        if(String.Equals(raw,"none",StringComparison.OrdinalIgnoreCase)||String.Equals(raw,"unbound",StringComparison.OrdinalIgnoreCase))return "Unbound";
        return String.Join(", ",raw.Split(',').Select(v=>{
            int key;string t=v.Trim();
            return t.StartsWith("0x",StringComparison.OrdinalIgnoreCase)&&Int32.TryParse(t.Substring(2),NumberStyles.HexNumber,CultureInfo.InvariantCulture,out key)?BindingName(key):t;
        }));
    }
    private void RefreshNativeBindings(){
        bool was=syncingSettings;syncingSettings=true;
        try{
            SelectValue(nativeProfile,ViNativeControls.Profile(nativeBindings));
            foreach(var row in ViNativeControls.Rows){Button b;if(nativeBindingButtons.TryGetValue(row.Key,out b))b.Text=NativeBindingLabel(row);}
        }finally{syncingSettings=was;}
    }
    private void ResetNativeBindings(bool standard){
        if(MessageBox.Show(this,"Restore this native control preset, including mouse sensitivity and camera defaults?","VI / Native controls",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)return;
        ViNativeControls.Reset(nativeBindings,standard);nativePresetChanged=true;
        lookSlider.Value=100;aimSlider.Value=100;mouseSensitivity=100;mouseAimSensitivity=100;
        mouseKeyboard.Checked=SelectedOption("VI_MOUSE_CAPTURE")!="0";
        SelectValue(advancedChoices["VI_MOUSE_INVERT_Y"],"0");
        SelectValue(advancedChoices["VI_WHEEL_SCROLL_INVERT"],"0");
        SelectValue(advancedChoices["VI_NATIVE_CONTROL_vehicle_auto_center"],"1");
        RefreshNativeBindings();
    }

    private void BuildSavesPage()
    {
        var outer = Grid(1);
        outer.Padding = new Padding(22,10,22,6);
        outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        var card = Section("Save management");
        var description = Caption("Export and import use the engine selected in System. Export creates a ZIP in that engine's Saves folder. Import backs up that engine's save before replacing it.");
        description.MaximumSize = new Size(820,0);
        card.Controls.Add(description,0,1);
        var buttons = ButtonRow();
        AddAction(buttons,"Export save",async () => await Run("Exporting save...", "Save exported to the Saves folder.", ViRuntime.ExportSave));
        AddAction(buttons,"Import ZIP...",async () => {
            using (var pick = new OpenFileDialog { Filter = "VI save archives (*.zip)|*.zip", CheckFileExists = true })
            {
                if (pick.ShowDialog(this) != DialogResult.OK) return;
                string selected = ViRuntime.EffectiveEngineRuntime(ReadSettings());
                string engine = ViRuntime.EngineRuntimeName(selected);
                if (MessageBox.Show(this,"Import this ZIP into " + engine + "? Its current save will be backed up first.",
                    "Import save",MessageBoxButtons.OKCancel,MessageBoxIcon.Warning) != DialogResult.OK) return;
                string archive = pick.FileName;
                await Run("Validating save...", "Save restored. Previous copy preserved.",
                    (settings,report) => ViRuntime.ImportSave(settings,archive,report));
            }
        });
        AddAction(buttons,"Open Saves folder",() => {
            try {
                string folder = ViRuntime.SavesFolder(ReadSettings());
                Directory.CreateDirectory(folder);
                Process.Start("explorer.exe", "\""+folder+"\"");
            } catch (Exception error) { ShowError(error); }
        });
        card.Controls.Add(buttons,0,2);
        outer.Controls.Add(card,0,0);
        savesPage.Controls.Add(outer);
    }

    private void BuildDebugPage(){
        debugPage.AutoScroll=true;
        var outer=PageList(debugPage);
        BuildPaths(outer);
        var platform=Section("GAME PROFILE");var settings=SettingsList();
        ListRow(settings,0,"Engine runtime",runtime,"Auto selects GTX when a single NVIDIA adapter lacks DXR 1.1 and Current VI requires it. GTX runs VI 1.2.3.1 Full NVIDIA (Strict) with separate settings, saves and shader cache. Play and Prepare use the same selection.");
        ListRow(settings,1,"Console profile",profile,"Choose the console profile for the current engine. Its non-1080p local Series X modes are experimental.");
        platform.Controls.Add(settings,0,1);outer.Controls.Add(platform,0,1);
        var cache=Section("LOCAL PIPELINE CACHE");
        var tools=ButtonRow();tools.WrapContents=true;
        AddAction(tools,"Prepare / verify cache",async()=>await Run("Verifying all local startup pipelines.","Pipeline cache verified.",ViRuntime.CompileShaders));
        AddAction(tools,"Cache location",ChooseCacheLocation);
        AddAction(tools,"Open logs",OpenLogs);
        AddAction(tools,"Sync from game",()=>{
            try{
                var latest=ViRuntime.Load();
                var merged=openedSettings==null?latest:ViRuntime.MergeLiveSettings(openedSettings,ReadSettings(),latest);
                if(nativePresetChanged)merged.NativeBindings=ViNativeControls.Copy(nativeBindings);
                var baseline=ViRuntime.CopySettings(latest);
                ApplySavedLiveSettings(merged);
                openedSettings=baseline;
                status.Text="F1 settings loaded. Unsaved launcher edits retained.";
            }catch(Exception e){ShowError(e);}
        });
        cache.Controls.Add(tools,0,1);outer.Controls.Add(cache,0,2);
        AddGroup(outer,3,"MEMORY & FRAME PACING","VI_NO_TEARING","VI_STREAM_BUDGET_MB","VI_CARD_BUDGET_MB","VI_PIPELINE_WAIT_MS","VI_PRELOAD_THREADS","VI_NATIVE_async_compute_enabled","VI_NATIVE_transfer_queues_enabled");
        var perf=Section("ENGINE OPTIMIZATIONS");var grid=SettingsList();int row=0;
        foreach(string key in new[]{"VI_HEAP_AHEAD","VI_COPY_SLABS","VI_ONE_MAKER","VI_BUFFER_AHEAD","VI_TEXTURE_AT_CACHE","VI_COPY_MEMO","VI_DYNAMIC_DEPTH_BIAS","VI_SETTLE_AT_PRESENT","VI_CULL_FIRST","VI_KEEP_DRAWN_PIPELINES","VI_KEEP_WORLD_LOAD","VI_QUAD_PREWARM","VI_KEPT_MIPS_MB","VI_SUBRENDER_WORKERS","VI_COMPUTE_QUEUE","VI_COMPUTE_WAITS","VI_CARD_TIMES"})ListExtra(grid,row++,key);
        if(ViRuntime.HasNvidia)ListExtra(grid,row++,"VI_DRIVER_CACHE_TRIM");
        if(!ViRuntime.Hardware.Known||ViRuntime.Hardware.Wave32)ListExtra(grid,row++,"VI_TILE_ALLOC_PATCH");
        if(ViRuntime.HasNvidia&&(!ViRuntime.Hardware.Known||!ViRuntime.Hardware.Upload))ListExtra(grid,row++,"VI_NATIVE_nvapi_cvv");
        perf.Controls.Add(grid,0,1);outer.Controls.Add(perf,0,4);
        var launch=Section("LAUNCH");var opts=Grid(1);opts.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        opts.Controls.Add(closeOnLaunch,0,0);opts.Controls.Add(boosterEnabled,0,1);opts.Controls.Add(boosterOptions,0,2);
        boosterOptions.Click+=(o,e)=>EditBooster();launch.Controls.Add(opts,0,1);outer.Controls.Add(launch,0,5);
    }

    private void OpenPreparationWindow()
    {
        if(directPlay||preparationWindow!=null)return;
        var window=new Form { AccessibleName="VI pipeline preparation", Icon=Icon, ClientSize=ViCompileView.CompactSize,
            FormBorderStyle=FormBorderStyle.FixedSingle, MaximizeBox=false, MinimizeBox=false,
            StartPosition=FormStartPosition.CenterParent, BackColor=ViCompileView.WindowColor, ShowInTaskbar=false };
        preparationWindow=window;
        compileView=new ViCompileView{Dock=DockStyle.Fill};
        window.Controls.Add(compileView);
        window.HandleCreated+=(sender,args)=>ViCompileView.ApplyCaptionTheme(window.Handle);
        window.FormClosed+=(sender,args)=>{
            preparationWindow=null;
            compileView=null;
        };
        window.Show(this);
    }

    private void BuildFooter()
    {
        if(directPlay){actions=ButtonRow();compileView=new ViCompileView{Dock=DockStyle.Fill};Controls.Add(compileView);compileView.BringToFront();return;}
        var footer = Grid(2);
        footer.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        footer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        footer.RowCount = 2;
        footer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        // keep space for the progress bar so preparation does not move the settings.
        footer.RowStyles.Add(new RowStyle(SizeType.Absolute, progress.Height + progress.Margin.Vertical));
        footer.Dock = directPlay ? DockStyle.Fill : DockStyle.Bottom;
        footer.BackColor = Surface;
        footer.Padding = new Padding(22, 13, 22, 13);
        footer.TabIndex = 1;

        actions = ButtonRow();
        play.Click += async (sender, args) => await StartPlay();
        actions.Controls.Add(play);
        AddAction(actions, "Save settings", SaveSettings);
        footer.Controls.Add(actions, 0, 0);
        if (directPlay) actions.Hide();

        status.AccessibleName = "Status";
        status.Height = Font.Height * 2 + 4;
        status.Dock = DockStyle.Fill;
        status.Margin = directPlay ? Padding.Empty : new Padding(12, 0, 0, 0);
        footer.Controls.Add(status, 1, 0);
        progress.AccessibleName = "Shader preparation progress";
        footer.Controls.Add(progress, 0, 1);
        footer.SetColumnSpan(progress, 2);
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

    private void SetProfileUpscalers(string selected)
    {
        if(!ViRuntime.NativeV2){
            SelectValue(dlss,ViRuntime.CompatibleUpscaler(selected));
            return;
        }
        string mode=Value(profile);
        string usable=ViRuntime.CompatibleUpscaler(selected);
        dlss.BeginUpdate();
        try{
            dlss.Items.Clear();
            foreach(var option in Upscalers)
                if(!option.Value.StartsWith("ditto-",StringComparison.Ordinal)
                    && ViRuntime.UpscalerAvailable(option.Value))
                    dlss.Items.Add(ViRuntime.NativeV2Upscaler(option.Value,mode)==option.Value?option:
                        new Option(option.ToString()+" (uses Quality on Series S)",option.Value));
            SelectValue(dlss,usable);
        }finally{dlss.EndUpdate();}
    }

    private void SetResolutions(string selected){
        resolution.BeginUpdate();
        try{
            resolution.Items.Clear();
            foreach(var mode in ViRuntime.OutputModes)resolution.Items.Add(new Option(mode[2],mode[0]));
            SelectValue(resolution,ViRuntime.ResolutionKey(selected));
        }finally{resolution.EndUpdate();}
    }

    private void UpdateFramegenChoices(){
        bool supported=ViRuntime.SupportsFramegen(Value(resolution),Value(dlss));
        if(updatingFramegen)return;
        updatingFramegen=true;
        try{
            int max=ViRuntime.MaxFg(Value(framegenType),false);
            supported=supported&&max>=2;
            int wanted=framegen.SelectedItem==null?0:Number(framegen);
            if(framegen.Items.Count!=max){
                framegen.Items.Clear();framegen.Items.Add(new Option("Off","0"));
                for(int n=2;n<=max;n++)framegen.Items.Add(new Option(n+"x",n.ToString(CultureInfo.InvariantCulture)));
                SelectValue(framegen,(max<2?0:Math.Min(wanted,max)).ToString(CultureInfo.InvariantCulture));
            }else if(wanted>max)SelectValue(framegen,max.ToString(CultureInfo.InvariantCulture));
            framegen.Enabled=framegenType.Enabled=framegenReady.Enabled=supported;
            ShowRow(framegen,supported);ShowRow(framegenType,supported);
            if(framegenHotkeyPanel!=null)framegenHotkeyPanel.Visible=supported;
            if(fgUnavailable!=null)fgUnavailable.Visible=!supported;
            bool dlssFg=supported&&(Value(framegenType)=="dlss"||Value(framegenType)=="auto"&&ViRuntime.NativeDlssFg);
            ShowOption("VI_FG_BACKEND",dlssFg);
            ShowOption("VI_MFG_UNLOCKER",dlssFg);
            ShowOption("VI_DLSS_PRESET",ViRuntime.IsDlss(Value(dlss)));
            ShowOption("VI_NATIVE_upscaler_sharpening",supported);
            ShowOption("VI_NATIVE_scaling_mode",!supported);
            ShowOption("VI_NATIVE_taa",!supported);
        }finally{updatingFramegen=false;}
        UpdateAdvancedDependencies();
    }
    private void UpdateAdvancedDependencies(){
        ComboBox capture;
        if(advancedChoices.TryGetValue("VI_MOUSE_CAPTURE",out capture)){
            bool mouseLook=mouseKeyboard.Checked&&Value(capture)!="0";
            lookSlider.Enabled=aimSlider.Enabled=mouseLook;
            if(lookSlider.Parent!=null)lookSlider.Parent.Visible=mouseLook;
            if(aimSlider.Parent!=null)aimSlider.Parent.Visible=mouseLook;
        }
        ComboBox blur;
        if(advancedChoices.TryGetValue("VI_NATIVE_motion_blur",out blur)){
            bool on=Value(blur)!="off";
            ShowOption("VI_NATIVE_motion_blur_limit",on);ShowOption("VI_NATIVE_motion_blur_scale",on);
        }
        var hw=ViRuntime.Hardware;
        ShowOption("VI_DLSS_RR",ViRuntime.IsDlss(Value(dlss))&&(!hw.Known||hw.Dxr));
        ShowOption("VI_DYNAMIC_DEPTH_BIAS",!hw.Known||hw.DepthBias);
        ShowOption("VI_NATIVE_vrs_enabled",!hw.Known||hw.Vrs);
        foreach(string k in new[]{"VI_NATIVE_rt_directional_shadows","VI_NATIVE_rt_local_shadows","VI_NATIVE_rt_lod_light_shadows","VI_NATIVE_rt_dynamic_shadows","VI_NATIVE_bvh_quality"})
            ShowOption(k,!hw.Known||hw.Dxr);
        bool wide=Value(resolution)=="uw-1440"||Value(resolution)=="sw-1440";
        ShowOption("VI_NATIVE_hud_placement",true);
        ShowOption("VI_NATIVE_hud_scale",true);
        ShowOption("VI_STRETCH",wide);
        ShowOption("VI_NATIVE_sync_interval",Value(fps)=="0");
        bool hdr=SelectedOption("VI_HDR")=="1";
        ShowOption("VI_HDR_PAPER_WHITE",hdr);
        ShowOption("VI_HDR_MAX_NITS",hdr);
        string perf=SelectedOption("VI_PERF_SIZE");
        foreach(string k in new[]{"VI_PANEL_CORNER","VI_PANEL_SCALE","VI_PANEL_OPACITY","VI_PANEL_COLOR"})ShowOption(k,perf!="0");
        ShowOption("VI_PANEL_SMALL_DETAIL",perf=="1");
        ShowOption("VI_DS_LIGHTBAR",SelectedOption("VI_DS_TRIGGERS")!="0");
        ShowOption("VI_DS_TRIGGER_STRENGTH",SelectedOption("VI_DS_TRIGGERS")!="0");
        ShowOption("VI_HAPTICS_GAIN_DB",SelectedOption("VI_DS_HAPTICS")!="0");
    }

    private ViSettings ReadSettings()
    {
        return new ViSettings {
            GamePath = game.Text.Trim(),
            EngineRuntime = Value(runtime),
            Profile = Value(profile),
            Resolution = Value(resolution),
            Dlss = Value(dlss),
            FramegenType = Value(framegenType),
            Framegen = ViRuntime.SupportsFramegen(Value(resolution),Value(dlss)) ? Number(framegen) : 0,
            Fps = Number(fps),
            PrestartVersion = 1,
            FpsHud = Value(advancedChoices["VI_PERF_SIZE"]) != "0",
            CacheDirectory = cacheDirectory,
            NightFill = false,
            AdvancedOptions = ReadAdvancedChoices(),
            CloseOnLaunch = closeOnLaunch.Checked,
            FocusPlayOnStart = focusPlay.Checked,
            FramegenReady = framegenReady.Checked && (ViRuntime.NativeV2 || ViRuntime.SupportsFramegen(Value(resolution),Value(dlss))),
            MouseKeyboard = mouseKeyboard.Checked,
            MouseBindings = mouseBindings,
            NativeBindings = nativeBindings,
            MouseSensitivity = mouseSensitivity,
            MouseAimSensitivity = mouseAimSensitivity,
            RevalidateGameDirectory = revalidateGame.Checked,
            BoosterEnabled = boosterEnabled.Checked,
            BoosterBrowsers = boosterBrowsers,
            BoosterMedia = boosterMedia,
            BoosterLaunchers = boosterLaunchers
        };
    }

    private Task StartPlay()
    {
        return Run("Preparing VI pipelines before opening the game.", "Game started.", ViRuntime.Play, true);
    }

    private ViSettings SettingsForSave(){
        var draft=ReadSettings();
        var merged=openedSettings==null?draft:ViRuntime.MergeLiveSettings(openedSettings,draft,ViRuntime.Load());
        if(nativePresetChanged)merged.NativeBindings=ViNativeControls.Copy(draft.NativeBindings);
        return merged;
    }
    private void ApplySavedLiveSettings(ViSettings s){
        syncingSettings=true;updatingQuality=true;
        try{
            SelectValue(runtime, s.EngineRuntime);
            if(ViRuntime.NativeV2)SetProfileUpscalers(s.Dlss);
            SelectNumber(fps,s.Fps,1,999," FPS");
            SelectValue(framegenType,s.FramegenType);
            SelectNumber(framegen,s.Framegen,3,6,"x (saved)");
            mouseKeyboard.Checked=s.MouseKeyboard;
            mouseSensitivity=s.MouseSensitivity;mouseAimSensitivity=s.MouseAimSensitivity;
            lookSlider.Value=Math.Max(lookSlider.Minimum,Math.Min(lookSlider.Maximum,s.MouseSensitivity??100));
            aimSlider.Value=Math.Max(aimSlider.Minimum,Math.Min(aimSlider.Maximum,s.MouseAimSensitivity??100));
            foreach(var pair in s.AdvancedOptions){
                startupOptions[pair.Key]=pair.Value;ComboBox box;
                if(advancedChoices.TryGetValue(pair.Key,out box))SelectValue(box,pair.Value);
            }
            mouseBindings=LimitBindingSlots(s.MouseBindings);RefreshMouseBindings();
            nativeBindings=ViNativeControls.Copy(s.NativeBindings);RefreshNativeBindings();
        }finally{updatingQuality=false;syncingSettings=false;}
        UpdateFramegenChoices();UpdateQualityPreset();
        openedSettings=ViRuntime.CopySettings(ReadSettings());
    }
    private void SaveSettings()
    {
        try {
            var settings=SettingsForSave();
            ViRuntime.Save(settings);
            nativePresetChanged=false;
            ApplySavedLiveSettings(settings);
            status.Text = "Settings saved. Engine: " + ViRuntime.EngineRuntimeName(ViRuntime.EffectiveEngineRuntime(settings)) + ".";
        } catch (Exception error) {
            ShowError(error);
        }
    }

    private async Task Run(string starting, string finished, Action<ViSettings, Action<string>> operation, bool launch = false)
    {
        if (busy) return;

        ViSettings settings = SettingsForSave();
        try {
            ViRuntime.Save(settings);
            nativePresetChanged=false;
            ApplySavedLiveSettings(settings);
        } catch (Exception error) {
            ShowError(error);
            return;
        }

        SetBusy(true);
        if(!directPlay&&(launch||operation.Method.Name=="CompileShaders"||starting.Contains("pipeline cache")))OpenPreparationWindow();
        if(compileView!=null)compileView.Reset();
        status.Text = starting;
        bool started = false;
        try {
            // the backend invokes progress on a worker; the form only reads it on its own thread.
            await Task.Run(() => operation(settings, line => {
                if(line==ViLaunchHandoff.Marker){
                    Action dismiss=()=>{
                        ViLaunchHandoff.Dismiss(this,preparationWindow,directPlay||settings.CloseOnLaunch);
                        if(preparationWindow!=null){
                            preparationWindow.Dispose();
                            preparationWindow=null;
                            compileView=null;
                        }
                    };
                    if(InvokeRequired)Invoke(dismiss);else dismiss();
                    return;
                }
                if (!string.IsNullOrWhiteSpace(line)) progressUpdates.Enqueue(line);
            }));
            status.Text = finished;
            started = launch;
        } catch (Exception error) {
            if (!Visible) Show();
            closeWhenFinished = false;
            ShowError(error);
        } finally {
            ShowProgress();
            SetBusy(false);
            if(preparationWindow!=null){preparationWindow.Dispose();preparationWindow=null;compileView=null;}
        }
        if (closeWhenFinished || (started && settings.CloseOnLaunch)) Close();
    }

    private void SetBusy(bool active)
    {
        busy = active;
        graphicsPage.Enabled = mousePage.Enabled = advancedPage.Enabled = framesPage.Enabled = savesPage.Enabled = debugPage.Enabled = actions.Enabled = !active;
        UpdateControllerPolling(ActiveForm == this);
        string discard;while(progressUpdates.TryDequeue(out discard)){}
        progress.Visible = active;
        progress.Style = ProgressBarStyle.Marquee;
        progressTimer.Enabled = active;
    }

    private void ShowProgress()
    {
        if(!busy)return;
        string line;
        while(progressUpdates.TryDequeue(out line)){
            line=line.Trim();
            if(compileView!=null)compileView.Observe(line);
            status.Text=line.Length>240?line.Substring(0,240):line;
            string measure=line.StartsWith("VI_STARTUP_PROGRESS ",StringComparison.Ordinal)?line.Substring("VI_STARTUP_PROGRESS ".Length):line;
            Match match=ViRuntime.PreparationProgress.Match(measure);
            long done,total;
            if(match.Success&&long.TryParse(match.Groups[1].Value,out done)&&long.TryParse(match.Groups[2].Value,out total)&&total>0){
                progress.Style=ProgressBarStyle.Continuous;progress.Value=(int)Math.Min(100,100.0*done/total);
            }
        }
        if(compileView!=null)compileView.Tick();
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
            controllerTimer.Dispose();
            help.Dispose();
        }
        base.Dispose(disposing);
        if (disposing) mappingFont.Dispose();
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int enabled, int size);

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        if(directPlay){ViCompileView.ApplyCaptionTheme(Handle);return;}
        int dark = 1;
        try {
            if (DwmSetWindowAttribute(Handle, 20, ref dark, sizeof(int)) != 0)
                DwmSetWindowAttribute(Handle, 19, ref dark, sizeof(int));
        } catch (DllNotFoundException) {
        } catch (EntryPointNotFoundException) {
        }
    }

    private static TableLayoutPanel Card(int columns)
    {
        var card = Grid(columns);
        card.BackColor = Color.Transparent;
        card.Padding = new Padding(10, 9, 10, 14);
        card.Margin = new Padding(0, 0, 0, 10);
        return card;
    }

    private static TableLayoutPanel Section(string heading)
    {
        var section = Card(1);
        section.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        section.Controls.Add(new Label {
            Text = heading, UseMnemonic=false, AutoSize = true, Font = new Font("Bahnschrift SemiBold Condensed", 18),
            ForeColor = Foreground, Margin = new Padding(0, 0, 0, 6)
        }, 0, 0);
        section.Controls[0].Padding=new Padding(0,2,0,5);
        return section;
    }

    private static TableLayoutPanel Grid(int columns)
    {
        return new TableLayoutPanel {
            ColumnCount = columns, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink,
            Dock = DockStyle.Top, Margin = Padding.Empty, BackColor=Color.Transparent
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
        var result = new DarkActionButton {
            Text = title, AutoSize = true, FlatStyle = FlatStyle.Flat,
            BackColor = primary ? Accent : Field, ForeColor = primary ? AccentInk : Foreground,
            Font = new Font("Bahnschrift SemiBold Condensed", 13), MinimumSize = new Size(primary ? 115 : 0, 39),
            Padding = new Padding(primary ? 18 : 10, 0, primary ? 18 : 10, 0),
            Margin = new Padding(0, 0, 9, 4)
        };
        result.FlatAppearance.BorderSize = 0;
        result.FlatAppearance.BorderColor = Border;
        result.FlatAppearance.MouseOverBackColor = primary ? Color.FromArgb(255, 164, 206) : Hover;
        result.FlatAppearance.MouseDownBackColor = primary ? Color.FromArgb(213, 162, 212) : Selection;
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
                Rectangle.Inflate(args.Bounds, -8, 0), result.Enabled ? (selected?AccentInk:Foreground) : Muted,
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
        box.Margin = new Padding(0, 0, column == grid.ColumnCount - 1 ? 0 : 14, row == 0 ? 6 : 0);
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

    private sealed class PlumPanel:Panel {
        public PlumPanel(){DoubleBuffered=true;SetStyle(ControlStyles.SupportsTransparentBackColor|ControlStyles.ResizeRedraw,true);BackColor=Color.Transparent;}
        protected override void OnPaintBackground(PaintEventArgs e){
            if(Width<=0||Height<=0)return;
            using(var g=new LinearGradientBrush(ClientRectangle,Color.FromArgb(69,36,86),Color.FromArgb(146,77,138),315f))e.Graphics.FillRectangle(g,ClientRectangle);
        }
    }
    private sealed class SlantedTab:Button {
        public bool Selected;
        public SlantedTab(){SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.SupportsTransparentBackColor,true);BackColor=Color.Transparent;FlatAppearance.BorderSize=0;}
        protected override void OnPaint(PaintEventArgs e){
            if(Width<4||Height<4)return;
            // Paint the entire native button surface before the slanted tab.
            e.Graphics.Clear(Color.FromArgb(110,61,119));
            e.Graphics.SmoothingMode=SmoothingMode.AntiAlias;
            using(var brush=new SolidBrush(Selected?Foreground:Hover))
                e.Graphics.FillPolygon(brush,new[]{new Point(8,0),new Point(Width-1,0),new Point(Width-9,Height-1),new Point(0,Height-1)});
            TextRenderer.DrawText(e.Graphics,Text,Font,ClientRectangle,Selected?AccentInk:Foreground,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter|TextFormatFlags.NoPrefix);
        }
    }
    private sealed class DarkActionButton : Button
    {
        protected override void OnPaint(PaintEventArgs args)
        {
            if (Enabled) {
                base.OnPaint(args);
                return;
            }

            if (Width < 2 || Height < 2) return;
            using (var fill = new SolidBrush(Surface))
                args.Graphics.FillRectangle(fill, ClientRectangle);
            using (var border = new Pen(Hover))
                args.Graphics.DrawRectangle(border, 0, 0, Width - 1, Height - 1);
            TextRenderer.DrawText(args.Graphics, Text, Font, ClientRectangle, Muted,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
        }
    }

    private sealed class DarkChoice : ComboBox
    {
        private bool chevronPressed;
        protected override bool IsInputKey(Keys keyData){
            Keys key=keyData&Keys.KeyCode;
            return key==Keys.Left||key==Keys.Right||base.IsInputKey(keyData);
        }
        protected override void OnKeyDown(KeyEventArgs e){
            if(Enabled&&Items.Count>1&&!DroppedDown&&(e.KeyCode==Keys.Left||e.KeyCode==Keys.Right)){
                SelectedIndex=(SelectedIndex+Items.Count+(e.KeyCode==Keys.Left?-1:1))%Items.Count;
                e.Handled=true;e.SuppressKeyPress=true;Invalidate();return;
            }
            base.OnKeyDown(e);
        }
        protected override void OnFontChanged(EventArgs e)
        {
            base.OnFontChanged(e);
            ItemHeight = Font.Height + 12;
        }

        protected override void WndProc(ref Message message)
        {
            if(message.Msg==0x0201&&Enabled&&Items.Count>1&&!DroppedDown){
                int mouseX=(short)(message.LParam.ToInt64()&0xffff);
                if(mouseX>=Width-38){Focus();SelectedIndex=(SelectedIndex+Items.Count+(mouseX<Width-20?-1:1))%Items.Count;chevronPressed=true;Invalidate();return;}
            }
            if(message.Msg==0x0202&&chevronPressed){chevronPressed=false;return;}
            base.WndProc(ref message);
            bool print = message.Msg == 0x0317 || message.Msg == 0x0318;
            if ((message.Msg != 0x000f && !print) || !IsHandleCreated || Width < 4 || Height < 4) return;

            using (var graphics = print && message.WParam != IntPtr.Zero
                ? Graphics.FromHdc(message.WParam) : Graphics.FromHwnd(Handle)) {
                int width = SystemInformation.VerticalScrollBarWidth + 4;
                int x = Width - width / 2 - 1;
                int y = Height / 2;
                var selected=Focused&&Enabled;
                var ink=selected?AccentInk:Enabled?Foreground:Muted;
                using(var fill=new LinearGradientBrush(ClientRectangle,selected?Selection:Field,selected?Color.FromArgb(213,162,212):Field,0f))
                    graphics.FillRectangle(fill,ClientRectangle);
                if(SelectedIndex>=0){
                    string count=Items.Count>1?(SelectedIndex+1)+" / "+Items.Count:"";
                    int countWidth=Items.Count>1?TextRenderer.MeasureText(count,Font).Width:0;
                    TextRenderer.DrawText(graphics,GetItemText(SelectedItem),Font,new Rectangle(8,0,Math.Max(0,Width-countWidth-52),Height),ink,TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.NoPrefix);
                    TextRenderer.DrawText(graphics,count,Font,new Rectangle(Math.Max(0,Width-countWidth-40),0,countWidth,Height),ink,TextFormatFlags.VerticalCenter|TextFormatFlags.Right);
                }
                if(Items.Count>1&&Enabled)using(var arrow=new Pen(ink,1.8f)){
                    graphics.DrawLines(arrow,new[]{new Point(Width-25,y-4),new Point(Width-29,y),new Point(Width-25,y+4)});
                    graphics.DrawLines(arrow,new[]{new Point(Width-15,y-4),new Point(Width-11,y),new Point(Width-15,y+4)});
                }
            }
        }
    }
}
