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


internal sealed partial class ViLauncher : Form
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
    private readonly ComboBox runtime = Choice(new Option("VI", "vi"));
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
        new Option("XeSS Ultra Quality", "xess-ultra quality"),
        new Option("XeSS Quality", "xess-quality"),
        new Option("XeSS Balanced", "xess-balanced"),
        new Option("XeSS Performance", "xess-performance"),
        new Option("XeSS Ultra Performance", "xess-ultra performance"),
        new Option("DittoSR Native", "ditto-native"),
        new Option("DittoSR Ultra Quality", "ditto-ultra quality"),
        new Option("DittoSR Quality", "ditto-quality"),
        new Option("DittoSR Balanced", "ditto-balanced"),
        new Option("DittoSR Performance", "ditto-performance"),
        new Option("DittoSR Ultra Performance", "ditto-ultra performance")
    };
    private readonly ComboBox dlss = Choice(Upscalers);
    private readonly ComboBox framegenType = Choice(
        new Option("Auto (native DLSS / VI FG 2×)", "auto"), new Option("Native DLSS FG", "dlss"),
        new Option("VI FG 2×", "fsr"), new Option("Lemon FG", "lemon"), new Option("Intel XeSS FG", "xess"));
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
    private readonly Button graphicsTab = MenuTab("Graphics");
    private readonly Button displayTab = MenuTab("Display");
    private readonly Button advancedTab = MenuTab("Quality");
    private readonly Button framesTab = MenuTab("Frame generation");
    private readonly Button mouseTab = MenuTab("Controls");
    private readonly Button debugTab = MenuTab("System");
    private readonly Button soundTab = MenuTab("Audio");
    private readonly Button gameTab = MenuTab("Gameplay");
    private readonly Button monitorTab = MenuTab("Monitoring");
    private readonly Button upscaleTab = MenuTab("Upscaling");
    private readonly Button performanceTab = MenuTab("Performance");
    private readonly Button savesTab = MenuTab("Saves");
    private readonly Panel graphicsWorkspace = new Panel { Dock = DockStyle.Fill };
    private readonly Panel framesPage = new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false};
    private readonly Panel qualityPages = new Panel{Dock=DockStyle.Fill};
    private readonly Panel inputPage = new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false};
    private readonly Panel mappingPage = new Panel{Dock=DockStyle.Fill};
    private readonly Dictionary<string,Panel> qualityGroups = new Dictionary<string,Panel>();
    private readonly ComboBox quality = Choice(new Option("Optimized (VI)","optimized"),new Option("Low","low"),new Option("Medium","medium"),new Option("High","high"),new Option("Ultra (VI)","vi-ultra"),new Option("Ultra (experimental)","ultra"),new Option("Custom","custom"));
    private readonly Dictionary<Control,ChoiceRow> listRows = new Dictionary<Control,ChoiceRow>();
    private bool updatingQuality;
    private Label fgUnavailable;
    private Panel framegenHotkeyPanel;
    private sealed class ChoiceRow{internal TableLayoutPanel Grid;internal int Row;internal Label Title;internal bool Shown=true;}

    private readonly Panel advancedPage = new Panel { Dock = DockStyle.Fill, BackColor = Background, AutoScroll = true, Visible = false };
    private readonly Panel savesPage = new Panel { Dock = DockStyle.Fill, BackColor = Background, Visible = false };
    private readonly Panel graphicsPage = new Panel { Dock = DockStyle.Fill, BackColor = Background };
    private readonly Panel mousePage = new Panel { Dock = DockStyle.Fill, BackColor = Background, Visible = false };
    private readonly Panel debugPage = new Panel { Dock = DockStyle.Fill, BackColor = Background, Visible = false };
    private static Panel SettingsPage(){
        return new Panel { Dock=DockStyle.Fill, Visible=false, AutoScroll=true, BackColor=Color.Transparent };
    }
    private readonly Panel soundPage=SettingsPage(), gameplayPage=SettingsPage(), monitorPage=SettingsPage();
    private readonly Panel upscalePage=SettingsPage(), performancePage=SettingsPage();
    private readonly Panel controllerPage=SettingsPage(), shortcutsPage=SettingsPage();
    private readonly Dictionary<string,TableLayoutPanel> optionAreas=new Dictionary<string,TableLayoutPanel>();
    private readonly Dictionary<string, Control> engineOptionControls = new Dictionary<string, Control>(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, Dictionary<string, string>> engineOptionDrafts = new Dictionary<string, Dictionary<string, string>>(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, EngineSettingsSchema> engineOptionSchemas = new Dictionary<string, EngineSettingsSchema>(StringComparer.OrdinalIgnoreCase);
    private string engineOptionsActiveEngine;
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
    private readonly ToolTip help = new ToolTip { AutoPopDelay=10000, InitialDelay=450, ReshowDelay=150 };
    private readonly System.Windows.Forms.Timer progressTimer = new System.Windows.Forms.Timer { Interval = 130 };
    private readonly System.Windows.Forms.Timer controllerTimer = new System.Windows.Forms.Timer { Interval = 33 };
    private readonly ViControllerInput controllerInput = new ViControllerInput();
    private uint controllerState;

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
            Application.Run(new ViQuickPlay());
#else
            Application.Run(new ViLauncher());
#endif
        } catch (Exception error) {
            ViDialog.Show(error.Message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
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
        ClientSize = new Size(Math.Min(1080,Math.Max(900,area.Width-80)),Math.Min(715,Math.Max(620,area.Height-90)));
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
        tabs.Padding = new Padding(17, 0, 17, 2);
        var header=new Panel{Dock=DockStyle.Top,Height=51,Padding=new Padding(18,0,18,0),BackColor=Color.Transparent};
        var heading=new Label{Text="VI Settings",Dock=DockStyle.Left,AutoSize=false,Width=150,TextAlign=ContentAlignment.MiddleLeft,Font=new Font("Bahnschrift SemiBold Condensed",22),ForeColor=Foreground,BackColor=Color.Transparent};
        var graphicsInfo = new Label {
            Name = "graphicsAdapterInfo", AccessibleName = "GPU and VRAM",
            Text = ViRuntime.GraphicsAdapterLabel, Dock = DockStyle.Fill, AutoEllipsis = true,
            TextAlign = ContentAlignment.MiddleRight, Font = new Font("Bahnschrift", 12),
            Padding = new Padding(12, 0, 0, 0), ForeColor = Muted, BackColor = Color.Transparent
        };
        help.SetToolTip(graphicsInfo, graphicsInfo.Text);
        header.Controls.Add(graphicsInfo);
        header.Controls.Add(heading);
        tabs.TabIndex = 0;
        graphicsTab.Click += (sender, args) => SelectPage(LauncherPage.Graphics);
        mouseTab.Click += (sender, args) => SelectPage(LauncherPage.Mouse);
        debugTab.Click += (sender, args) => SelectPage(LauncherPage.System);
        soundTab.Click += (sender,args) => SelectPage(LauncherPage.Audio);
        gameTab.Click += (sender,args) => SelectPage(LauncherPage.Gameplay);
        monitorTab.Click += (sender,args) => SelectPage(LauncherPage.Monitoring);
        modsTab.Click += (sender,args) => SelectPage(LauncherPage.Mods);
        trainerTab.Click += (sender, args) => SelectPage(LauncherPage.Trainer);
        savesTab.Click += (sender, args) => SelectPage(LauncherPage.Saves);
        foreach(var tab in new[]{debugTab,graphicsTab,mouseTab,soundTab,gameTab,monitorTab,modsTab,trainerTab,savesTab})tabs.Controls.Add(tab);
        tabs.WrapContents=true;
        foreach(var page in new[]{debugPage,graphicsWorkspace,mousePage,soundPage,gameplayPage,monitorPage,modsPage,trainerPage,savesPage})pages.Controls.Add(page);
        content.Controls.Add(pages);
        content.Controls.Add(tabs);
        content.Controls.Add(header);
        Controls.Add(content);
        foreach(var page in new[]{graphicsWorkspace,graphicsPage,advancedPage,savesPage,debugPage,mousePage,framesPage,inputPage,mappingPage,qualityPages})page.BackColor=Color.Transparent;

        SuspendLayout();
        BuildGraphicsWorkspace();
        BuildMousePage();
        BuildControlPreferences();
        BuildTrainerPage();
        BuildModsPage(settings);
        BuildSavesPage();
        BuildDebugPage();
        BuildTopicSettings(settings);
        SelectPage(LauncherPage.System);
        BuildFooter();
        ResumeLayout(true);

        progressTimer.Tick += (sender, args) => ShowProgress();
        controllerTimer.Tick += (sender, args) => ReadControllerFeedback();

        game.Text = settings.GamePath ?? "";
        cacheDirectory = settings.CacheDirectory;
        SelectValue(runtime, ViRuntime.EngineSelectionValue(settings));
        SelectValue(profile, settings.Profile);
        if(Value(runtime)=="vi")SelectValue(profile,"series-x");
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
        trainerEnabled.Checked = settings.MenyooEnabled;
        profile.SelectedIndexChanged += (sender, args) => {
            SetProfileUpscalers(Value(dlss));
            SetResolutions(Value(resolution));
        };
        framegenType.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        framegen.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        resolution.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        dlss.SelectedIndexChanged += (sender, args) => UpdateFramegenChoices();
        fps.SelectedIndexChanged+=(o,e)=>UpdateAdvancedDependencies();
        ComboBox hdrChoice;
        if(advancedChoices.TryGetValue("VI_HDR",out hdrChoice))hdrChoice.SelectedIndexChanged+=(o,e)=>UpdateFramegenChoices();
        foreach(string key in new[]{"VI_PERF_SIZE","VI_DS_TRIGGERS","VI_DS_HAPTICS","VI_DS_SPEAKER"}){
            ComboBox b;if(advancedChoices.TryGetValue(key,out b))b.SelectedIndexChanged+=(o,e)=>UpdateAdvancedDependencies();
        }
        framegenReady.CheckedChanged += (sender,args) => UpdateAdvancedDependencies();
        mouseKeyboard.CheckedChanged += (sender,args) => UpdateAdvancedDependencies();

        advancedChoices["VI_MOUSE_CAPTURE"].SelectedIndexChanged += (sender,args) => UpdateAdvancedDependencies();
        UpdateFramegenChoices();
        UpdateQualityPreset();
        quality.SelectedIndexChanged+=(sender,args)=>ApplyQualitySelection();
        openedSettings=ViRuntime.CopySettings(ReadSettings());
        if (settings.RevalidateGameDirectory) CheckStartupStatus(settings);
        if(ViRuntime.ProfileRecoveryNotice!=null){status.Text=ViRuntime.ProfileRecoveryNotice;help.SetToolTip(status,ViRuntime.ProfileRecoveryNotice);}
        if(!directPlay){
            engineWarmTimer.Tick+=(o,e)=>WarmNextEngineArea();
            Shown+=(o,e)=>engineWarmTimer.Start();
        }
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
        var paths = Card(3);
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
        box.AccessibleName=label;box.AccessibleDescription=description;box.Margin=new Padding(4,3,0,3);
        var title=new Label{Text=label,AutoEllipsis=true,Height=30,Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,ForeColor=Foreground,Padding=new Padding(4,0,0,0),Margin=new Padding(0,1,0,1)};
        while(grid.RowStyles.Count<=row)grid.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        grid.Controls.Add(title,0,row);grid.Controls.Add(box,1,row);
        listRows[box]=new ChoiceRow{Grid=grid,Row=row,Title=title};
        AttachLazyTip(box,description);
        AttachLazyTip(title,label+"\n"+description);
        box.Enter+=(o,e)=>{title.BackColor=Selection;title.ForeColor=AccentInk;};
        box.Leave+=(o,e)=>{title.BackColor=Color.Transparent;title.ForeColor=Foreground;};
    }
    private void AttachLazyTip(Control control,string description){
        if(String.IsNullOrEmpty(description))return;
        control.AccessibleDescription=description;
        control.MouseHover+=(o,e)=>{
            if(control.IsDisposed||!control.Visible)return;
            if(help.GetToolTip(control)!=description)help.SetToolTip(control,description);
            help.Show(description,control,Math.Min(12,control.Width),control.Height+3,5000);
        };
        control.MouseLeave+=(o,e)=>help.Hide(control);
    }
    private bool ListExtra(TableLayoutPanel grid,int row,string key){
        if(ViRuntime.RetiredOption(key))return false;
        if(!ViRuntime.NativeV2&&ViOptionSpec.IsSpeakerOption(key))return false;
        if(ViRuntime.NativeMode&&!ViRuntime.NativeOptionSupported(key))return false;
        ViOptionSpec spec=Array.Find(ViOptionSpec.All,v=>v.Key==key);
        if(spec==null)throw new InvalidOperationException("Unknown option "+key);
        if(spec.Values.Length<2 || spec.Labels.Any(String.IsNullOrWhiteSpace))return false;
        var values=new Option[spec.Values.Length];
        for(int i=0;i<values.Length;i++)values[i]=new Option(spec.Labels[i],spec.Values[i]);
        var box=Choice(values);box.Name=key;SelectValue(box,startupOptions[key]);advancedChoices.Add(key,box);
        string help=spec.Help;
        if(ViRuntime.NativeMode&&key=="VI_NATIVE_rt_directional_shadows")help+=" Native VI uses the game default for Low to prevent blocky tiles.";
        if(ViRuntime.NativeMode&&!ViRuntime.NativeV2&&key=="VI_DS_LIGHTBAR")help="Native static colors; dynamic and amber use native default.";
        // The owner-drawn controller choices are taller than ComboBox.PreferredHeight.
        if(spec.Group=="Controller"){box.Font=Font;box.MinimumSize=new Size(0,box.Height);}
        ListRow(grid,row,spec.Label,box,help);
        if(Array.Exists(ViQuality.Rows,r=>r.Key==key))box.SelectedIndexChanged+=(o,e)=>UpdateQualityPreset();
        return true;
    }
    private static void FilterChoices(ComboBox box,Func<string,bool> allowed){
        for(int i=box.Items.Count-1;i>=0;i--)if(!allowed(((Option)box.Items[i]).Value))box.Items.RemoveAt(i);
        if(box.Items.Count>0)box.SelectedIndex=0;
    }
    private void ShowRow(Control control,bool shown){
        ChoiceRow row;
        if(!listRows.TryGetValue(control,out row)||row.Shown==shown)return;
        row.Shown=shown;row.Grid.SuspendLayout();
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
        var outer=Grid(1);outer.Padding=new Padding(18,6,18,8);outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));page.Controls.Add(outer);return outer;
    }
    private void AddGroup(TableLayoutPanel outer,int row,string title,params string[] keys){
        var card=Section(title);var grid=SettingsList();int i=0;
        foreach(string key in keys)if(ListExtra(grid,i,key))i++;
        if(i==0){grid.Dispose();card.Dispose();return;}
        card.Controls.Add(grid,0,1);outer.Controls.Add(card,0,row);
    }
    private void BuildGraphicsWorkspace(){
        var tabs=ButtonRow();
        tabs.Padding=new Padding(18,3,18,0);tabs.WrapContents=true;
        var buttons=new[]{displayTab,upscaleTab,advancedTab,framesTab,performanceTab};
        var panes=new[]{graphicsPage,upscalePage,advancedPage,framesPage,performancePage};
        var body=new Panel{Dock=DockStyle.Fill,BackColor=Color.Transparent};
        for(int i=0;i<panes.Length;i++){
            int current=i;
            tabs.Controls.Add(buttons[i]);body.Controls.Add(panes[i]);
            panes[i].Visible=i==0;
            SelectTab(buttons[i],i==0);
            buttons[i].Click+=(o,e)=>{
                for(int j=0;j<panes.Length;j++){
                    panes[j].Visible=j==current;
                    SelectTab(buttons[j],j==current);
                }
            };
        }
        graphicsWorkspace.Controls.Add(body);graphicsWorkspace.Controls.Add(tabs);
        graphicsPage.AutoScroll=true;
        BuildGraphics(PageList(graphicsPage));
        BuildAdvancedPage();
        BuildFramesPage();
    }
    private void BuildGraphics(TableLayoutPanel outer){
        var graphics=Section(ViRuntime.NativeMode&&!ViRuntime.NativeV2?"Display · 1080p":"Display");
        var options=SettingsList();
        if(!ViRuntime.NativeMode||ViRuntime.NativeV2)ListRow(options,0,"Output resolution",resolution,"Resolution applied at the next launch.");
        ListExtra(options,1,"VI_FULLSCREEN");
        ListRow(options,2,"Frame rate limit",fps,"Uncapped lets the game run as fast as it can. Display refresh / VSync follows the display setting.");
        ListExtra(options,3,"VI_NATIVE_sync_interval");
        ListExtra(options,4,"VI_NO_TEARING");
        ListExtra(options,5,"VI_STRETCH");
        if(ViRuntime.NativeV2)ListExtra(options,6,"VI_VSYNC");
        graphics.Controls.Add(options,0,1);
        outer.Controls.Add(graphics,0,0);

        AddGroup(outer,1,"Brightness & HDR","VI_NATIVE_gamma","VI_EXPOSURE","VI_HDR","VI_HDR_PAPER_WHITE","VI_HDR_MAX_NITS");
        optionAreas["Display"]=outer;
        var card=Section("Upscaling & anti-aliasing");
        var list=SettingsList();
        ListRow(list,0,"Upscaler",dlss,"Native and DLAA modes render at output resolution. Other modes use a lower render resolution.");
        if(ViRuntime.HasRtx&&ViRuntime.HasDlss)ListExtra(list,1,"VI_DLSS_PRESET");
        ListExtra(list,2,"VI_NATIVE_upscaler_sharpening");
        ListExtra(list,3,"VI_NATIVE_scaling_mode");
        ListExtra(list,4,"VI_NATIVE_taa");
        if(ViRuntime.HasRtx&&ViRuntime.HasRayReconstruction)ListExtra(list,5,"VI_DLSS_RR");
        card.Controls.Add(list,0,1);
        var scale=PageList(upscalePage);
        scale.Controls.Add(card,0,0);
        optionAreas["Upscaling"]=scale;
        var perf=PageList(performancePage);
        optionAreas["Performance"]=perf;
        AddGroup(perf,0,"Rendering","VI_NATIVE_vrs_enabled","VI_NATIVE_async_compute_enabled","VI_NATIVE_transfer_queues_enabled");
    }
    private void BuildFramesPage(){
        var outer=PageList(framesPage);
        var gen=Section("Frame generation");var grid=SettingsList();
        ListRow(grid,0,"Generator",framegenType,ViRuntime.FgAvailable("lemon")
            ?"Lemon FG supports 2×, 3×, 4×, 5× and 6× in SDR, with or without upscaling."
            :"VI FG 2× requires SDR. Supported NVIDIA GPUs can also use native DLSS frame generation.");
        ListRow(grid,1,"Multiplier",framegen,"Number of displayed frames per rendered frame.");
        if(ViRuntime.HasNvidia)ListExtra(grid,2,"VI_REFLEX");
        gen.Controls.Add(grid,0,1);
        framegenHotkeyPanel=new Panel{AutoSize=true,Dock=DockStyle.Top,BackColor=Color.Transparent};
        framegenReady.Text="Enable F2 frame generation hotkey";
        framegenHotkeyPanel.Controls.Add(framegenReady);gen.Controls.Add(framegenHotkeyPanel,0,2);
        fgUnavailable=Caption("");fgUnavailable.Visible=false;gen.Controls.Add(fgUnavailable,0,3);
        outer.Controls.Add(gen,0,0);
        optionAreas["Frame generation"]=outer;
    }
    private enum LauncherPage{System,Graphics,Mouse,Audio,Gameplay,Monitoring,Mods,Saves,Trainer}
    private void SelectPage(LauncherPage page){
        graphicsWorkspace.Visible=page==LauncherPage.Graphics;
        mousePage.Visible=page==LauncherPage.Mouse;
        debugPage.Visible=page==LauncherPage.System;
        savesPage.Visible=page==LauncherPage.Saves;
        trainerPage.Visible=page==LauncherPage.Trainer;
        soundPage.Visible=page==LauncherPage.Audio;
        gameplayPage.Visible=page==LauncherPage.Gameplay;
        monitorPage.Visible=page==LauncherPage.Monitoring;
        SelectTab(soundTab,page==LauncherPage.Audio);
        SelectTab(gameTab,page==LauncherPage.Gameplay);
        SelectTab(monitorTab,page==LauncherPage.Monitoring);
        modsPage.Visible=page==LauncherPage.Mods;
        SelectTab(modsTab,page==LauncherPage.Mods);
        SelectTab(trainerTab,page==LauncherPage.Trainer);
        if(page==LauncherPage.Trainer)RefreshTrainer();
        SelectTab(graphicsTab,page==LauncherPage.Graphics);
        SelectTab(mouseTab,page==LauncherPage.Mouse);
        SelectTab(debugTab,page==LauncherPage.System);
        SelectTab(savesTab,page==LauncherPage.Saves);
        UpdateControllerPolling(ActiveForm==this);
    }

    private static Button MenuTab(string title){return new SlantedTab{Text=title,AccessibleName=title,AccessibleRole=AccessibleRole.PageTab,UseMnemonic=false,AutoSize=true,MinimumSize=new Size(76,31),Padding=new Padding(9,0,9,0),Margin=new Padding(0,0,5,3),FlatStyle=FlatStyle.Flat,Font=new Font("Bahnschrift SemiBold Condensed",12),ForeColor=Foreground};}
    private static void SelectTab(Button tab, bool active)
    {
        var t=tab as SlantedTab;if(t!=null){if(t.Selected!=active){t.Selected=active;t.Invalidate();}}
        else{tab.BackColor=active?Selection:Field;tab.ForeColor=active?AccentInk:Foreground;}
    }

    protected override void OnActivated(EventArgs args)
    {
        base.OnActivated(args);
        UpdateControllerPolling(true);
        if (trainerPage.Visible && !busy) RefreshTrainer();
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
            Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 2,
            Padding = new Padding(22, 5, 22, 8)
        };
        layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        layout.RowStyles.Add(new RowStyle(SizeType.AutoSize));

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
        layout.Controls.Add(editor, 0, 0);

        var buttons = ButtonRow();
        buttons.WrapContents = true;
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
        layout.Controls.Add(buttons, 0, 1);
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
            if (ViDialog.Show(this, question, "Move binding", MessageBoxButtons.YesNo,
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
            Text = action, Icon = owner.Icon, Font = owner.Font, BackColor = Background, ForeColor = Foreground,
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
            dialog.HandleCreated += (sender, args) => ViDialog.ApplyCaptionTheme(dialog.Handle);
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
        using (var dialog = new Form { Text = "VI Game Booster", Icon = Icon, StartPosition = FormStartPosition.CenterParent,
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
            dialog.HandleCreated += (sender, args) => ViDialog.ApplyCaptionTheme(dialog.Handle);
            if(dialog.ShowDialog(this)==DialogResult.OK) {boosterBrowsers=browsers.Checked;boosterMedia=media.Checked;boosterLaunchers=launchers.Checked;}
        }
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
        var top=Grid(1);top.Padding=new Padding(18,6,18,0);top.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        var list=SettingsList();
        var category=Choice(ViQuality.Groups.Select(group=>new Option(group,group)).ToArray());
        ListRow(list,0,"Quality preset",quality,"Ultra (VI) uses High local shadows and half-resolution lens flares. Other Ultra settings stay unchanged.");
        ListRow(list,1,"Category",category,"Choose which part of the graphics preset to edit.");
        top.Controls.Add(list,0,0);
        foreach(string group in ViQuality.Groups){
            var page=new Panel{Dock=DockStyle.Fill,AutoScroll=true,Visible=false,BackColor=Color.Transparent};
            qualityGroups.Add(group,page);qualityPages.Controls.Add(page);
            var outer=PageList(page);var grid=SettingsList();int row=0;
            optionAreas[group]=outer;
            var extra=SettingsList();int detailRow=0;
            foreach(var q in ViQuality.Rows){
                if(q.Group!=group || q.Key=="VI_NATIVE_vrs_enabled")continue;
                if(ShowQualityField(q.Key)){
                    if(ListExtra(grid,row,q.Key))row++;
                }else if(ListExtra(extra,detailRow,q.Key))detailRow++;
            }
            if(group=="Geometry & detail")ListExtra(extra,detailRow++,"VI_NATIVE_damage_models_enabled");
            if(group=="Water & effects"){
                ListExtra(grid,row++,"VI_NATIVE_motion_blur");
                ListExtra(grid,row++,"VI_NATIVE_motion_blur_limit");
                ListExtra(grid,row++,"VI_NATIVE_motion_blur_scale");
            }
            if(group=="Textures & streaming")ListExtra(grid,row++,"VI_NATIVE_texture_level_bias");
            outer.Controls.Add(grid,0,0);
            if(group=="Geometry & detail" && ViRuntime.NativeV2)AddGroup(outer,2,"World detail","VI_NATIVE_draw_scale");
            if(extra.Controls.Count>0)AddDetailedSettings(outer,1,extra,"Advanced quality");
            else extra.Dispose();
        }
        advancedPage.Controls.Add(qualityPages);advancedPage.Controls.Add(top);
        category.SelectedIndexChanged+=(o,e)=>SelectQualityGroup(Value(category));
        SelectQualityGroup(ViQuality.Groups[0]);
        advancedChoices["VI_NATIVE_motion_blur"].SelectedIndexChanged+=(o,e)=>UpdateAdvancedDependencies();
    }
    private static bool ShowQualityField(string key){
        switch(key){
            case "VI_TEXTURE_DETAIL":
            case "VI_NATIVE_lighting_quality":
            case "VI_NATIVE_global_illumination_quality":
            case "VI_NATIVE_reflection_quality":
            case "VI_NATIVE_mirror_quality":
            case "VI_NATIVE_directional_shadow_quality":
            case "VI_NATIVE_local_shadow_quality":
            case "VI_NATIVE_rt_directional_shadows":
            case "VI_NATIVE_rt_local_shadows":
            case "VI_NATIVE_texture_streaming_quality":
            case "VI_NATIVE_texture_distance_all":
            case "VI_NATIVE_tessellation":
            case "VI_NATIVE_grass_lod":
            case "VI_NATIVE_object_detail_distance":
            case "VI_NATIVE_tree_quality":
            case "VI_NATIVE_vehicle_hd_count":
            case "VI_NATIVE_water_quality":
            case "VI_NATIVE_water_reflection_ssr":
            case "VI_NATIVE_water_simulation_quality":
            case "VI_NATIVE_particle_quality":
            case "VI_NATIVE_volumetrics_quality":
            case "VI_NATIVE_vrs_enabled":
                return true;
            default:
                return false;
        }
    }
    private void SelectQualityGroup(string group){
        foreach(var pair in qualityGroups)pair.Value.Visible=pair.Key==group;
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
        }finally{updatingQuality=false;}
    }

    private static CheckBox AddDetailedSettings(TableLayoutPanel outer,int row,Control settings,string title){
        var section=Grid(1);section.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        var toggle=Toggle(title);
        settings.Visible=false;
        toggle.CheckedChanged+=(o,e)=>settings.Visible=toggle.Checked;
        section.Controls.Add(toggle,0,0);section.Controls.Add(settings,0,1);
        outer.Controls.Add(section,0,row);
        return toggle;
    }
    private void BuildControlPreferences(){
        var top=Grid(1);
        top.Padding=new Padding(22,5,22,0);
        top.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        var activeLayout=SettingsList();
        ListExtra(activeLayout,0,"VI_CONTROL_LAYOUT");
        top.Controls.Add(activeLayout,0,0);
        var tabs=ButtonRow();tabs.WrapContents=true;
        var buttons=new[]{MenuTab("VI key map"),MenuTab("Mouse & keyboard"),MenuTab("Controller"),MenuTab("Shortcuts"),MenuTab("Native key map")};
        var panes=new[]{mappingPage,inputPage,controllerPage,shortcutsPage,nativeBindingsPage};
        Action<int> select=page=>{
            for(int i=0;i<panes.Length;i++){
                panes[i].Visible=i==page;
                SelectTab(buttons[i],i==page);
            }
        };
        for(int i=0;i<buttons.Length;i++){
            int current=i;
            buttons[i].Click+=(o,e)=>select(current);
            tabs.Controls.Add(buttons[i]);
            mousePage.Controls.Add(panes[i]);
        }
        top.Controls.Add(tabs,0,1);
        var outer=PageList(inputPage);
        var mouse=Section("MOUSE & KEYBOARD");
        mouse.Controls.Add(mouseKeyboard,0,1);
        var mouseSettings=SettingsList();
        ListExtra(mouseSettings,0,"VI_MOUSE_CAPTURE");
        ListExtra(mouseSettings,1,"VI_WHEEL_MODE");
        ListExtra(mouseSettings,2,"VI_MOUSE_CAMERA");
        ListExtra(mouseSettings,3,"VI_MOUSE_INVERT_Y");
        ListExtra(mouseSettings,4,"VI_WHEEL_SCROLL_INVERT");
        if(!ViRuntime.NativeV2)ListExtra(mouseSettings,5,"VI_MAP_MOUSE");
        ListExtra(mouseSettings,6,"VI_MOUSE_RESPONSE");
        mouse.Controls.Add(mouseSettings,0,2);
        lookSlider.Value=Math.Max(lookSlider.Minimum,Math.Min(lookSlider.Maximum,mouseSensitivity??100));
        aimSlider.Value=Math.Max(aimSlider.Minimum,Math.Min(aimSlider.Maximum,mouseAimSensitivity??70));
        lookSlider.ValueChanged+=(sender,args)=>mouseSensitivity=lookSlider.Value;
        aimSlider.ValueChanged+=(sender,args)=>mouseAimSensitivity=aimSlider.Value;
        mouse.Controls.Add(SensitivityControl("Look sensitivity",lookSlider),0,3);
        mouse.Controls.Add(SensitivityControl("Aim sensitivity",aimSlider),0,4);
        outer.Controls.Add(mouse,0,0);
        var presets=Section("PC PRECISION CONTROLS");
        var actions=ButtonRow();actions.WrapContents=true;
        AddAction(actions,"Apply recommended PC controls",()=>ApplyPrecisionPc(true));
        AddAction(actions,"Precision mouse only",()=>ApplyPrecisionPc(false));
        presets.Controls.Add(actions,0,1);
        presets.Controls.Add(Caption("WASD movement | Shift sprint | Space jump | F vehicle | E interact\nTab wheel | Mouse aim/fire | 55% look / 70% aim\nVehicle throttle/brake: mouse buttons. Raw mode disables smoothing.\nSave or Play to apply. Existing custom controls: choose Precision mouse only."),0,2);
        outer.Controls.Add(presets,0,1);
        optionAreas["Mouse & keyboard"]=outer;
        var pad=PageList(controllerPage);
        optionAreas["Controller"]=pad;
        optionAreas["Shortcuts"]=PageList(shortcutsPage);
        AddGroup(pad,0,"Controller","VI_PROMPTS","VI_DS_TRIGGERS","VI_DS_TRIGGER_STRENGTH","VI_DS_LIGHTBAR",
            "VI_DS_HAPTICS","VI_HAPTICS_GAIN_DB","VI_DS_TOUCHPAD");
        nativeBindingsPage.VisibleChanged+=(o,e)=>{if(nativeBindingsPage.Visible)EnsureNativeBindingsPage();};
        mousePage.Controls.Add(top);
        select(SelectedOption("VI_CONTROL_LAYOUT")=="native"?4:0);
    }
    private void ApplyPrecisionPc(bool replaceBindings){
        mouseKeyboard.Checked=true;
        foreach(var pair in new Dictionary<string,string>{{"VI_MOUSE_RESPONSE","balanced"},{"VI_MOUSE_CAPTURE","1"},{"VI_MOUSE_CAMERA","direct"},{"VI_PROMPTS","keyboard"}}){
            startupOptions[pair.Key]=pair.Value;ComboBox box;
            if(advancedChoices.TryGetValue(pair.Key,out box))SelectValue(box,pair.Value);
        }
        if(replaceBindings){
            startupOptions["VI_CONTROL_LAYOUT"]="vi";SelectValue(advancedChoices["VI_CONTROL_LAYOUT"],"vi");
            startupOptions["VI_WHEEL_MODE"]="weapon";SelectValue(advancedChoices["VI_WHEEL_MODE"],"weapon");
            mouseBindings=ViRuntime.RecommendedPcBindings();RefreshMouseBindings();
        }
        lookSlider.Value=55;aimSlider.Value=70;mouseSensitivity=55;mouseAimSensitivity=70;
        UpdateAdvancedDependencies();status.Text="PC precision controls ready. Save or Play to apply." ;
    }
    private bool nativeBindingsPageBuilt;
    private void EnsureNativeBindingsPage(){
        if(nativeBindingsPageBuilt)return;
        nativeBindingsPageBuilt=true;
        nativeBindingsPage.SuspendLayout();
        try{BuildNativeBindingsPage();}finally{nativeBindingsPage.ResumeLayout(true);}
    }
    private void BuildNativeBindingsPage(){
        var outer=PageList(nativeBindingsPage);
        var head=Section("PRESETS");
        var list=SettingsList();
        ListRow(list,0,"Native key preset",nativeProfile,"Selecting a preset replaces the native key bindings.");
        SelectValue(nativeProfile,ViNativeControls.Profile(nativeBindings));
        head.Controls.Add(list,0,1);
        var buttons=ButtonRow();
        AddAction(buttons,"Reset Modern PC",()=>ResetNativeBindings(false));
        AddAction(buttons,"Reset Standard FPS",()=>ResetNativeBindings(true));
        head.Controls.Add(buttons,0,2);
        outer.Controls.Add(head,0,0);
        nativeProfile.SelectedIndexChanged+=(o,e)=>{
            if(syncingSettings)return;
            string wanted=Value(nativeProfile);
            if(wanted==null||wanted==ViNativeControls.Profile(nativeBindings))return;
            if(wanted!="custom"&&ViDialog.Show(this,"Replace the native bindings with this preset?","VI / Native controls",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.Yes){
                RefreshNativeBindings();return;
            }
            ViNativeControls.ApplyProfile(nativeBindings,wanted);if(wanted!="custom")nativePresetChanged=true;RefreshNativeBindings();
        };
        string[] driving={"handbrake","horn","radio_wheel","headlights"};
        var groups=ViNativeControls.Rows.GroupBy(row=>row.Key.StartsWith("flight_",StringComparison.Ordinal)?"AIRCRAFT":driving.Contains(row.Key)?"DRIVING":"MOVEMENT & ACTIONS");
        int rowHeight=Math.Max(43,Font.Height+26);
        int groupRow=1;
        foreach(var group in groups){
            var card=Section(group.Key);
            var grid=Grid(3);
            grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,60));
            grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,40));
            grid.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
            int i=0;
            grid.SuspendLayout();
            foreach(var row in group){
                var label=new Label{Text=row.Label,AutoEllipsis=true,Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,ForeColor=Foreground,Margin=new Padding(0,0,8,0)};
                var bind=ActionButton(NativeBindingLabel(row));bind.Dock=DockStyle.Fill;bind.AccessibleName=row.Label;nativeBindingButtons[row.Key]=bind;
                bind.MouseEnter+=(o,e)=>{if(help.GetToolTip(bind)!=row.Help)help.SetToolTip(bind,row.Help);};
                bind.Click+=(o,e)=>{
                    int key=ReadBinding(this,row.Label);
                    if(key==0)return;
                    if(ViNativeControls.Reserved(key)){status.Text="This hotkey is reserved by VI.";return;}
                    ViNativeControls.Bind(nativeBindings,row,key);RefreshNativeBindings();
                };
                var clear=ActionButton("Clear");clear.Dock=DockStyle.Fill;clear.AccessibleName="Clear "+row.Label;
                clear.Click+=(o,e)=>{ViNativeControls.Bind(nativeBindings,row,null);RefreshNativeBindings();};
                grid.RowStyles.Add(new RowStyle(SizeType.Absolute,rowHeight));grid.Controls.Add(label,0,i);grid.Controls.Add(bind,1,i);grid.Controls.Add(clear,2,i);i++;
            }
            grid.ResumeLayout(true);card.Controls.Add(grid,0,1);outer.Controls.Add(card,0,groupRow++);
        }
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
        if(ViDialog.Show(this,"Restore this native control preset, including mouse sensitivity and camera defaults?","VI / Native controls",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)return;
        ViNativeControls.Reset(nativeBindings,standard);nativePresetChanged=true;
        lookSlider.Value=100;aimSlider.Value=100;mouseSensitivity=100;mouseAimSensitivity=100;
        mouseKeyboard.Checked=SelectedOption("VI_MOUSE_CAPTURE")!="0";
        SelectValue(advancedChoices["VI_MOUSE_INVERT_Y"],"0");
        SelectValue(advancedChoices["VI_WHEEL_SCROLL_INVERT"],"0");
        RefreshNativeBindings();
    }

    private void BuildSavesPage()
    {
        var outer = Grid(1);
        outer.Padding = new Padding(22,10,22,6);
        outer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        var card = Section("SAVE BACKUPS");
        var description = Caption("Backups use the engine selected in System.");
        var buttons = ButtonRow();
        buttons.WrapContents = true;
        AddAction(buttons,"Export ZIP",async () => await Run("Exporting save...", "Save exported to the Saves folder.", ViRuntime.ExportSave));
        AddAction(buttons,"Restore ZIP…",async () => {
            using (var pick = new OpenFileDialog { Filter = "VI save archives (*.zip)|*.zip", CheckFileExists = true })
            {
                if (pick.ShowDialog(this) != DialogResult.OK) return;
                string selected = ViRuntime.EffectiveEngineRuntime(ReadSettings());
                string engine = ViRuntime.EngineRuntimeName(selected);
                if (ViDialog.Show(this,"Import this ZIP into " + engine + "? Its current save will be backed up first.",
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
        card.Controls.Add(buttons,0,1);
        card.Controls.Add(description,0,2);
        outer.Controls.Add(card,0,0);
        savesPage.Controls.Add(outer);
    }

    private static string EngineIdFromSelection(string selection){
        return ViRuntime.NormalizeEngine(selection);
    }
    private static string EngineRuntimeFromSelection(string selection){
        return ViRuntime.CurrentRuntime;
    }
    private string SelectedLarpEngine(){
        string selected=Value(runtime);return selected=="vi"?selected:null;
    }
    internal static bool VisibleEngineOption(EngineSettingDefinition setting){
        switch(setting.key){
            case "nvapi_cvv": case "reflex": case "frame_warp": case "frame_warp_reach":
                return ViRuntime.HasNvidia;
            case "rr_preset": case "rr_mode": case "ray_reconstruction":
                return ViRuntime.HasRtx && ViRuntime.HasRayReconstruction;
            case "neural_rendering_route": case "neural_rendering_place":
            case "neural_rendering": case "neural_rendering_scale":
                bool external=Directory.Exists(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"bin","engines","vi","dlss-nr-compat"));
                if(setting.key=="neural_rendering_route")return external && ViRuntime.HasRtx;
                return ViRuntime.Hardware.Blackwell || (ViRuntime.HasRtx && external);
        }
        return true;
    }
    // The catalog's group describes where a key came from, not where a player looks for it.
    internal static string OptionArea(EngineSettingDefinition option){
        if(option.key=="vrs_enabled")return "Performance";
        string native="VI_NATIVE_"+option.key;
        var preset=Array.Find(ViQuality.Rows,q=>q.Key==native);
        if(preset!=null)return preset.Group;
        switch(option.key){
            case "audio_output": return "Audio";
            case "menu_scale": case "panel_position": case "panel_scale":
            case "panel_opacity": case "perf_alerts": return "Monitoring";
            case "vi_menu_pad_chord": case "vi_fg_pad_chord": case "vi_first_person_pad_chord":
            case "vi_fps_pad_chord": return "Shortcuts";
            case "ds_effects": case "ds_ps5_feel": return "Controller";
            case "mixed_input": case "native_actions": return "Mouse & keyboard";
            case "first_person": case "first_person_fov": case "weather_fix":
            case "rain_fix": case "aim_vignette": return "Gameplay";
            case "fg_camera": case "frame_generation": case "frame_generator":
            case "reflex": case "frame_warp": case "frame_warp_reach": return "Frame generation";
            case "rr_preset": case "rr_mode": case "scaling_mode":
            case "neural_rendering_route": case "neural_rendering_place": return "Upscaling";
            case "fps_mode": case "kept_textures_mb": case "inflate_cache_mb": case "nvapi_cvv":
            case "async_compute_enabled": case "transfer_queues_enabled":
            case "vi_card_budget_mb": case "vi_stream_budget_mb": return "Performance";
            case "frame_rate": case "ultrawide": case "hdr_with_windows": case "vi_picture_mode": return "Display";
            case "ray_tracing": case "host_ray_tracing": case "rt_ultra": case "rt_gi_ultra": return "Shadows & ray tracing";
            case "mirror_quality": case "reflection_quality": case "lighting_quality":
            case "global_illumination_quality": case "alpha_transmission": case "ssro_sample_count":
            case "subsurface_scatter_quality": return "Lighting & reflections";
            case "anisotropy": case "max_tex_upgrades_per_frame": case "decal_quality":
            case "manual_mip_bias": case "hair_gpu_memory_budget": return "Textures & streaming";
            case "damage_models_enabled": case "small_cull_threshold": case "decoration_resolution_shift":
            case "fur_display_quality": case "draw_scale": return "Geometry & detail";
            case "water_tessellation_quality": case "water_reflection_res_x": case "water_reflection_res_y":
            case "water_reflection_ssr": case "volumetrics_raymarch_resolution_unclamped":
            case "lens_flares_screen_res_div_exponent": case "timecycle_quality": case "map_msaa":
            case "deepsurface_quality": case "vignette": case "dark_edges": return "Water & effects";
        }
        switch(option.group){
            case "Controller & input": return "Controller";
            case "Display & HDR": return "Display";
            case "Upscaling & frame generation": return "Upscaling";
            case "Effects": return "Water & effects";
            case "Shadows & ray tracing": return "Shadows & ray tracing";
            case "Textures & geometry":
                return option.key.Contains("tex") ? "Textures & streaming" : "Geometry & detail";
            default: return "Performance";
        }
    }

    private Control MainEditor(string key){
        switch(key){
            case "resolution": return resolution;
            case "frame_rate": return fps;
            case "frame_generator": return framegenType;
            case "frame_generation": return framegen;
            case "upscaler": case "upscaler_mode": return dlss;
            case "display_mode": key="VI_FULLSCREEN";break;
            case "ray_reconstruction": key="VI_DLSS_RR";break;
            case "hdr": key="VI_HDR";break;
            case "reflex": key="VI_REFLEX";break;
            case "texture_detail": key="VI_TEXTURE_DETAIL";break;
            default: key="VI_NATIVE_"+key;break;
        }
        ComboBox main;
        return advancedChoices.TryGetValue(key,out main) ? main : null;
    }

    private void BuildTopicSettings(ViSettings settings){
        var audio=PageList(soundPage);
        var gameOptions=PageList(gameplayPage);
        var monitor=PageList(monitorPage);
        optionAreas["Audio"]=audio;
        optionAreas["Gameplay"]=gameOptions;
        optionAreas["Monitoring"]=monitor;
        AddGroup(gameOptions,0,"Camera","VI_NATIVE_first_person");
        if(ViRuntime.NativeV2)AddGroup(monitor,0,"FPS overlay","VI_PERF_SIZE");
        else AddGroup(monitor,0,"FPS overlay","VI_PERF_SIZE","VI_PANEL_CORNER","VI_PANEL_SCALE","VI_PANEL_OPACITY","VI_PANEL_COLOR","VI_PANEL_SMALL_DETAIL");

        const string engine="vi";
        var schema=ViRuntime.LoadEngineSettingsSchema(engine);
        engineOptionSchemas[engine]=schema;
        LoadEngineOptionDrafts(settings);
        // Attach reset handlers before any lazy controls are built, so a
        // base option or preset change always clears the linked override.
        foreach(var option in schema.settings.Where(VisibleEngineOption)){
            var main=MainEditor(option.key) as ComboBox;
            if(main==null)continue;
            string key=option.key;
            main.SelectionChangeCommitted+=(o,e)=>ResetEngineOverride(key);
            if(ViQuality.Rows.Any(q=>q.Key==main.Name))
                quality.SelectionChangeCommitted+=(o,e)=>{if(Value(quality)!="custom")ResetEngineOverride(key);};
        }
        if(ViRuntime.NativeV2)AddGroup(audio,0,"DualSense speaker","VI_DS_SPEAKER","VI_DS_SPEAKER_GAIN_DB","VI_DS_SPEAKER_RADIO");
        foreach(var area in schema.settings.Where(VisibleEngineOption).GroupBy(OptionArea)){
            string name=area.Key;
            var outer=optionAreas[name];
            outer.VisibleChanged+=(o,e)=>{if(outer.Visible)EnsureEngineArea(name);};
        }
    }
    private readonly HashSet<string> builtEngineAreas=new HashSet<string>(StringComparer.Ordinal);
    private readonly System.Windows.Forms.Timer engineWarmTimer=new System.Windows.Forms.Timer{Interval=120};
    private void WarmNextEngineArea(){
        if(busy||IsDisposed||Disposing||!engineOptionSchemas.ContainsKey("vi"))return;
        var known=engineOptionSchemas["vi"].settings.Where(VisibleEngineOption).Select(OptionArea).Distinct().ToArray();
        // First-visible tabs get priority; never prewarm a native key map
        // or force long hidden-page construction before the first paint.
        var order=new[]{"Display","Upscaling","Gameplay","Monitoring","Audio","Controller","Frame generation","Performance","Mouse & keyboard","Shortcuts"};
        var next=order.Concat(known).FirstOrDefault(x=>known.Contains(x)&&!builtEngineAreas.Contains(x));
        if(next==null){engineWarmTimer.Stop();return;}
        EnsureEngineArea(next);
    }
    private void ResetEngineOverride(string key){
        engineOptionDrafts["vi"][key]="default";
        Control editor;if(engineOptionControls.TryGetValue("vi:"+key,out editor))SelectValue((ComboBox)editor,"default");
    }
    private void EnsureAllEngineAreas(){
        foreach(string name in engineOptionSchemas["vi"].settings.Where(VisibleEngineOption).Select(OptionArea).Distinct())EnsureEngineArea(name);
    }
    private void EnsureEngineArea(string name){
        if(builtEngineAreas.Contains(name)||!engineOptionSchemas.ContainsKey("vi"))return;
        var area=engineOptionSchemas["vi"].settings.Where(VisibleEngineOption).GroupBy(OptionArea).FirstOrDefault(g=>g.Key==name);
        if(area==null)return;
        builtEngineAreas.Add(name);
        var outer=optionAreas[name];
        outer.SuspendLayout();
        try{
            int at=outer.Controls.Cast<Control>().Select(c=>outer.GetRow(c)+1).DefaultIfEmpty(0).Max();
            foreach(bool overrides in new[]{false,true}){
                var options=area.Where(o=>(MainEditor(o.key)!=null)==overrides).ToArray();
                if(options.Length==0)continue;
                var grid=SettingsList();
                grid.SuspendLayout();
                int row=0;
                foreach(var option in options){
                    string description=String.IsNullOrWhiteSpace(option.about)?option.label:option.about;
                    var choices=new List<Option>{new Option(overrides?"Use selection above":"Engine default","default")};
                    foreach(string value in option.choices)if(value!="default")choices.Add(new Option(value,value));
                    var box=Choice(choices.ToArray());
                    box.AccessibleName=option.label;
                    box.Tag=option.key;
                    box.Name="vi:"+option.key;
                    engineOptionControls[box.Name]=box;
                    ListRow(grid,row++,option.label,box,description);
                    string saved;engineOptionDrafts["vi"].TryGetValue(option.key,out saved);
                    SelectValue(box,String.IsNullOrEmpty(saved)?"default":saved);
                }
                grid.ResumeLayout(true);
                if(overrides){
                    var toggle=AddDetailedSettings(outer,at++,grid,"Advanced overrides");
                    var boxes=grid.Controls.OfType<ComboBox>().ToArray();
                    Action update=()=>{
                        int active=boxes.Count(b=>b.SelectedIndex>0);
                        toggle.Text=active==0?"Advanced overrides":"Advanced overrides ("+active+" active)";
                    };
                    foreach(var b in boxes)b.SelectedIndexChanged+=(o,e)=>update();
                    update();
                }else{
                    string title=area.Key;
                    switch(area.Key){
                        case "Gameplay": title="View & weather";break;
                        case "Monitoring": title="Menu & performance panel";break;
                        case "Display": title="Picture mode & HDR";break;
                        case "Performance": title="Performance & memory";break;
                        case "Frame generation": title="Camera & latency";break;
                        case "Upscaling": title="Reconstruction & sharpening";break;
                        case "Controller": title="DualSense & analog sticks";break;
                        case "Mouse & keyboard": title="Input modes";break;
                        case "Shortcuts": title="Controller shortcuts";break;
                        case "Shadows & ray tracing": title="Ray tracing";break;
                        case "Textures & streaming": title="Texture detail & filtering";break;
                    }
                    var card=Section(title);
                    card.Controls.Add(grid,0,1);
                    outer.Controls.Add(card,0,at++);
                }
            }
        }finally{outer.ResumeLayout(true);}
    }
    private void CaptureEngineOptionDrafts(string engine){
        if(String.IsNullOrEmpty(engine)||!engineOptionSchemas.ContainsKey(engine))return;
        // A temporarily unavailable hardware option must survive a save.
        var map=new Dictionary<string,string>(engineOptionDrafts[engine],StringComparer.OrdinalIgnoreCase);
        foreach(var option in engineOptionSchemas[engine].settings){
            Control editor;if(!engineOptionControls.TryGetValue(engine+":"+option.key,out editor))continue;
            var box=editor as ComboBox;var input=editor as TextBox;
            string value=box!=null?Value(box):input==null?"default":input.Text.Trim();
            if(String.IsNullOrEmpty(value))value="default";
            if(value.IndexOfAny(new char[]{(char)13,(char)10,(char)0,(char)61})>=0)value="default";
            map[option.key]=value;
        }
        engineOptionDrafts[engine]=map;
    }
    private void LoadEngineOptionDrafts(ViSettings settings){
        foreach(string engine in new[]{"vi"}){
            var map=ViRuntime.EngineSettingsFor(settings,engine);
            if(engineOptionSchemas.ContainsKey(engine))
                foreach(var option in engineOptionSchemas[engine].settings.Where(VisibleEngineOption))
                    if(!map.ContainsKey(option.key))map[option.key]="default";
            engineOptionDrafts[engine]=map;
        }
        LoadEngineOptionDrafts(SelectedLarpEngine());
    }
    private void LoadEngineOptionDrafts(string engine){
        engineOptionsActiveEngine=engine;
        if(String.IsNullOrEmpty(engine)||!engineOptionSchemas.ContainsKey(engine))return;
        var map=engineOptionDrafts[engine];
        foreach(var option in engineOptionSchemas[engine].settings){
            Control editor;if(!engineOptionControls.TryGetValue(engine+":"+option.key,out editor))continue;
            string value;map.TryGetValue(option.key,out value);if(String.IsNullOrEmpty(value))value="default";
            var box=editor as ComboBox;var input=editor as TextBox;
            if(box!=null)SelectValue(box,value);else if(input!=null)input.Text=value;
        }
    }
    private Dictionary<string,Dictionary<string,string>> ReadEngineSettingsDrafts(){
        CaptureEngineOptionDrafts("vi");
        var result=new Dictionary<string,Dictionary<string,string>>(StringComparer.OrdinalIgnoreCase);
        foreach(var pair in engineOptionDrafts)result[pair.Key]=new Dictionary<string,string>(pair.Value,StringComparer.OrdinalIgnoreCase);
        return result;
    }
    private void BuildDebugPage(){
        debugPage.AutoScroll=true;
        var outer=PageList(debugPage);
        for(int i=0;i<5;i++)outer.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        BuildPaths(outer);
        var platform=Section("Engine");var settings=SettingsList();
        // VI has one engine and a fixed console profile. Retain their
        // backing selections without presenting two disabled drop-downs.
        platform.Controls.Add(settings,0,1);outer.Controls.Add(platform,0,1);
        var resolved=Caption("");
        platform.Controls.Add(resolved,0,2);
        var cache=Section("Cache & logs");
        var tools=ButtonRow();
        AddAction(tools,"Verify cache",async()=>await Run("Verifying pipeline cache.","Pipeline cache verified.",ViRuntime.CompileShaders));
        var cacheLocation=AddAction(tools,"Cache location",ChooseCacheLocation);
        AddAction(tools,"Open logs",OpenLogs);
        var sync=AddAction(tools,"Load F1 settings",()=>{
            try{
                var latest=ViRuntime.Load();
                var merged=openedSettings==null?latest:ViRuntime.MergeLiveSettings(openedSettings,ReadSettings(),latest);
                if(nativePresetChanged)merged.NativeBindings=ViNativeControls.Copy(nativeBindings);
                var baseline=ViRuntime.CopySettings(latest);
                ApplySavedLiveSettings(merged);
                openedSettings=baseline;
                status.Text="F1 settings loaded.";
            }catch(Exception e){ShowError(e);}
        });
        cache.Controls.Add(tools,0,1);
        outer.Controls.Add(cache,0,2);
        var launch=Section("Launch");var opts=Grid(1);opts.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        opts.Controls.Add(closeOnLaunch,0,0);opts.Controls.Add(boosterEnabled,0,1);opts.Controls.Add(boosterOptions,0,2);
        boosterOptions.Click+=(o,e)=>EditBooster();launch.Controls.Add(opts,0,1);outer.Controls.Add(launch,0,3);

        var tuning=Grid(1);tuning.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        string[] memoryOptions=ViRuntime.NativeV2
            ?new[]{"VI_STREAM_BUDGET_MB","VI_CARD_BUDGET_MB",ViOptionSpec.KeptMips.Key}
            :new[]{"VI_STREAM_BUDGET_MB","VI_CARD_BUDGET_MB"};
        AddGroup(tuning,0,"Memory",memoryOptions);
        AddGroup(tuning,1,"Scheduling","VI_SUBRENDER_WORKERS");
        if(ViRuntime.NativeV2)AddGroup(tuning,2,"Language","VI_GAME_LANGUAGE");
        AddDetailedSettings(outer,4,tuning,"Advanced engine settings");
        var tuningSection=tuning.Parent;
        Action updateEngine=()=>{
            string selection=EngineIdFromSelection(Value(runtime));
            runtime.Enabled=false;
            resolved.Text="VI uses its own settings and pipeline cache. Series X is required for full preparation.";
            resolved.Visible=true;
            profile.Enabled=false;
            SelectValue(profile,"series-x");
            cacheLocation.Visible=sync.Visible=tuningSection.Visible=false;
            LoadEngineOptionDrafts(selection);
        };
        runtime.SelectedIndexChanged+=(o,e)=>{CaptureEngineOptionDrafts(engineOptionsActiveEngine);updateEngine();};
        updateEngine();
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
        footer.Padding = new Padding(18, 8, 18, 6);
        footer.TabIndex = 1;

        actions = ButtonRow();
        play.Click += async (sender, args) => await StartPlay();
        actions.Controls.Add(play);
        AddAction(actions, "Save", SaveSettings);
        footer.Controls.Add(actions, 0, 0);
        if (directPlay) actions.Hide();

        status.AccessibleName = "Status";
        status.Height = Font.Height * 2;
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
            foreach(var mode in ViRuntime.ConfigurableOutputModes)resolution.Items.Add(new Option(mode[2],mode[0]));
            SelectValue(resolution,ViRuntime.NativeMode&&!ViRuntime.NativeV2?"1080":ViRuntime.ResolutionKey(selected));
        }finally{resolution.EndUpdate();}
    }

    private void UpdateFramegenChoices(){
        if(updatingFramegen)return;
        updatingFramegen=true;
        try{
            string generator=Value(framegenType);
            string upscaler=Value(dlss);
            bool externalUpscaler=ViRuntime.SupportsFramegen(Value(resolution),upscaler);
            bool lemonAvailable=ViRuntime.FgAvailable("lemon");
            bool lemonHdr=lemonAvailable&&generator=="lemon"&&SelectedOption("VI_HDR")=="1";
            bool xess=generator=="xess";
            int[] multipliers=ViRuntime.FramegenMultipliers(generator).ToArray();
            bool supported=ViRuntime.SupportsFramegen(Value(resolution),upscaler,generator)&&multipliers.Length>1;
            var choices=multipliers.Select(n=>n.ToString(CultureInfo.InvariantCulture));
            if(!framegen.Items.Cast<Option>().Select(o=>o.Value).SequenceEqual(choices)){
                int wanted=framegen.SelectedItem==null?0:Number(framegen);
                framegen.Items.Clear();
                foreach(string value in choices)framegen.Items.Add(new Option(value=="0"?"Off":value+"×",value));
                int restored=multipliers.LastOrDefault(n=>n<=wanted);
                SelectValue(framegen,restored.ToString(CultureInfo.InvariantCulture));
            }
            framegenType.Enabled=supported||lemonAvailable;
            framegen.Enabled=supported&&!lemonHdr;
            framegenReady.Enabled=framegen.Enabled&&!xess;
            ShowRow(framegen,supported);ShowRow(framegenType,supported||lemonAvailable);
            if(framegenHotkeyPanel!=null)framegenHotkeyPanel.Visible=supported&&!xess;
            if(fgUnavailable!=null){
                fgUnavailable.Text=lemonHdr?"Turn off HDR10 in Display to use Lemon FG.":
                    externalUpscaler?"Frame generation is unavailable on this system.":
                    lemonAvailable?"Choose Lemon FG or enable an external upscaler.":"Select an external upscaler in Upscaling.";
                if(xess&&supported)fgUnavailable.Text="XeSS Frame Generation changes take effect at the next launch.";
                fgUnavailable.Visible=!supported||lemonHdr||xess;
            }
            ShowOption("VI_DLSS_PRESET",ViRuntime.IsDlss(Value(dlss)));
            ShowOption("VI_NATIVE_upscaler_sharpening",externalUpscaler);
            ShowOption("VI_NATIVE_scaling_mode",!externalUpscaler);
            ShowOption("VI_NATIVE_taa",!externalUpscaler);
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
        ShowOption("VI_NATIVE_vrs_enabled",!hw.Known||hw.Vrs);
        foreach(string k in new[]{"VI_NATIVE_rt_directional_shadows","VI_NATIVE_rt_local_shadows","VI_NATIVE_rt_lod_light_shadows","VI_NATIVE_rt_dynamic_shadows","VI_NATIVE_bvh_quality"})
            ShowOption(k,!hw.Known||hw.Dxr);
        bool wide=Value(resolution)=="uw-1440"||Value(resolution)=="sw-1440";
        ShowOption("VI_STRETCH",wide);
        ShowOption("VI_NATIVE_sync_interval",Value(fps)=="0");
        bool hdr=SelectedOption("VI_HDR")=="1";
        ShowOption("VI_HDR_PAPER_WHITE",hdr);
        ShowOption("VI_HDR_MAX_NITS",hdr);
        string perf=SelectedOption("VI_PERF_SIZE");
        foreach(string k in new[]{"VI_PANEL_CORNER","VI_PANEL_SCALE","VI_PANEL_OPACITY","VI_PANEL_COLOR"})ShowOption(k,perf!="0");
        ShowOption("VI_PANEL_SMALL_DETAIL",perf=="1");
        ShowOption("VI_DS_TRIGGER_STRENGTH",SelectedOption("VI_DS_TRIGGERS")!="0");
        ShowOption("VI_HAPTICS_GAIN_DB",SelectedOption("VI_DS_HAPTICS")!="0");
        // Keep the scanner choice accessible while muted so its audio can return to the main mix.
        ShowOption("VI_DS_SPEAKER_GAIN_DB",SelectedOption("VI_DS_SPEAKER")=="1");
    }

    private ViSettings ReadSettings()
    {
        return new ViSettings {
            GamePath = game.Text.Trim(),
            Engine = EngineIdFromSelection(Value(runtime)),
            EngineRuntime = EngineRuntimeFromSelection(Value(runtime)),
            EngineSettings = ReadEngineSettingsDrafts(),
            Profile = Value(profile),
            Resolution = Value(resolution),
            Dlss = Value(dlss),
            FramegenType = Value(framegenType),
            Framegen = ViRuntime.SupportsFramegen(Value(resolution),Value(dlss),Value(framegenType)) ? Number(framegen) : 0,
            Fps = Number(fps),
            PrestartVersion = 1,
            FpsHud = Value(advancedChoices["VI_PERF_SIZE"]) != "0",
            CacheDirectory = cacheDirectory,
            NightFill = false,
            AdvancedOptions = ReadAdvancedChoices(),
            CloseOnLaunch = closeOnLaunch.Checked,
            FocusPlayOnStart = focusPlay.Checked,
            FramegenReady = framegenReady.Checked && (ViRuntime.NativeV2 || ViRuntime.SupportsFramegen(Value(resolution),Value(dlss))),
            MenyooEnabled = trainerEnabled.Checked,
            Mods = new Dictionary<string,bool>(modDraftSelections),
            ModChords = new Dictionary<string,string>(modDraftChords),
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
        return Run("Preparing the selected engine pipelines before opening the game.", "Game started.", ViRuntime.Play, true);
    }

    private ViSettings SettingsForSave(){
        var draft=ReadSettings();
        var merged=openedSettings==null?draft:ViRuntime.MergeLiveSettings(openedSettings,draft,ViRuntime.Load());
        if(nativePresetChanged)merged.NativeBindings=ViNativeControls.Copy(draft.NativeBindings);
        ViRuntime.ValidateMods(merged);
        return merged;
    }
    private void ApplySavedLiveSettings(ViSettings s){
        syncingSettings=true;updatingQuality=true;
        try{
            SelectValue(runtime, ViRuntime.EngineSelectionValue(s));
            if(ViRuntime.NativeV2){SetResolutions(s.Resolution);SetProfileUpscalers(s.Dlss);}
            SelectNumber(fps,s.Fps,1,999," FPS");
            SelectValue(framegenType,s.FramegenType);
            SelectNumber(framegen,s.Framegen,3,6,"x (saved)");
            mouseKeyboard.Checked=s.MouseKeyboard;
            trainerEnabled.Checked=s.MenyooEnabled;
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
        LoadEngineOptionDrafts(s);
        LoadMods(s);
        UpdateFramegenChoices();UpdateQualityPreset();
        openedSettings=ViRuntime.CopySettings(ReadSettings());
        if (trainerPage.Visible) RefreshTrainer();
    }
    private async void SaveSettings()
    {
        if(busy||modsImporting||modsManager!=null)return;
        try {
            var settings=SettingsForSave();
            SetBusy(true);status.Text="Saving settings...";
            await Task.Run(()=>ViRuntime.Save(settings));
            nativePresetChanged=false;
            ApplySavedLiveSettings(settings);
            status.Text = "Settings saved. Engine: " + ViRuntime.EngineDisplayName(settings) + ".";
        } catch (Exception error) {
            if(!Visible)Show();closeWhenFinished=false;ShowError(error);
        } finally {
            if(!IsDisposed&&!Disposing){SetBusy(false);if(closeWhenFinished)Close();}
        }
    }

    private async Task Run(string starting, string finished, Action<ViSettings, Action<string>> operation, bool launch = false)
    {
        if (busy) return;
        if(modsImporting||modsManager!=null){status.Text="Close the mod manager or wait for the import before starting another operation.";return;}

        ViSettings settings;
        try {
            settings = SettingsForSave();
        } catch (Exception error) {
            ShowError(error);
            return;
        }

        bool started = false;
        try {
            SetBusy(true);
            if(!directPlay&&(launch||operation.Method.Name=="CompileShaders"||starting.Contains("pipeline cache")))OpenPreparationWindow();
            if(compileView!=null)compileView.Reset();
            status.Text = "Saving settings...";
            // Commit on a worker after the preparation form is visible.
            // All runtime locks, validation and the subsequent UI merge remain intact.
            await Task.Run(()=>ViRuntime.Save(settings));
            nativePresetChanged=false;ApplySavedLiveSettings(settings);
            status.Text = starting;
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
        // Disable the whole workspace, not just the original four tabs.
        foreach(var page in new[]{graphicsWorkspace,mousePage,soundPage,gameplayPage,monitorPage,modsPage,trainerPage,savesPage,debugPage})
            page.Enabled=!active;
        foreach(var tab in new[]{graphicsTab,mouseTab,soundTab,gameTab,monitorTab,modsTab,trainerTab,savesTab,debugTab})
            tab.Enabled=!active;
        actions.Enabled=!active;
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
            if(line.StartsWith("VI_",StringComparison.Ordinal)){
                if(compileView!=null)status.Text=compileView.Stage;
            }else status.Text=line.Length>240?line.Substring(0,240):line;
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
        ViDialog.Show(this, error.Message, "VI", MessageBoxButtons.OK, MessageBoxIcon.Error);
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
            engineWarmTimer.Dispose();
            help.Dispose();
        }
        base.Dispose(disposing);
        if (disposing) mappingFont.Dispose();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        ViCompileView.ApplyCaptionTheme(Handle);
    }

    private static TableLayoutPanel Card(int columns)
    {
        var card = Grid(columns);
        card.BackColor = Color.Transparent;
        card.Padding = new Padding(4, 6, 4, 7);
        card.Margin = new Padding(0, 0, 0, 5);
        return card;
    }

    private static TableLayoutPanel Section(string heading)
    {
        var section = Card(1);
        section.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        section.Controls.Add(new Label {
            Text = heading, UseMnemonic=false, AutoSize = true, Font = new Font("Bahnschrift SemiBold Condensed", 15),
            ForeColor = Foreground, Margin = new Padding(0, 0, 0, 3)
        }, 0, 0);
        section.Controls[0].Padding=new Padding(0,1,0,2);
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
                if(SelectedIndex>=0)
                    TextRenderer.DrawText(graphics,GetItemText(SelectedItem),Font,new Rectangle(8,0,Math.Max(0,Width-width-12),Height),ink,TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.NoPrefix);
                if(Items.Count>1&&Enabled)using(var arrow=new Pen(ink,1.8f)){
                    graphics.DrawLines(arrow,new[]{new Point(x-4,y-2),new Point(x,y+2),new Point(x+4,y-2)});
                }
            }
        }
    }
}

// Direct launch has no settings grid, graphics widgets or hidden mod controls.
// All preferences come from the same normalized runtime profile.
internal sealed class ViQuickPlay:Form {
    private readonly ViCompileView view=new ViCompileView{Dock=DockStyle.Fill};
    private readonly ConcurrentQueue<string> updates=new ConcurrentQueue<string>();
    private readonly System.Windows.Forms.Timer timer=new System.Windows.Forms.Timer{Interval=50};
    private bool running,finished;
    internal ViQuickPlay(){
        Text="";AccessibleName="VI pipeline preparation";
        Icon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        ClientSize=ViCompileView.CompactSize;FormBorderStyle=FormBorderStyle.FixedSingle;
        MaximizeBox=false;MinimizeBox=false;StartPosition=FormStartPosition.CenterScreen;
        BackColor=ViCompileView.WindowColor;TopMost=true;
        Controls.Add(view);
        HandleCreated+=(o,e)=>ViCompileView.ApplyCaptionTheme(Handle);
        timer.Tick+=(o,e)=>Drain();
        Shown+=async (o,e)=>await Launch();
    }
    internal static ViSettings ReadLaunchProfile(){
        // No interactive edits exist to merge. Load the most recent settings,
        // including in-game edits, then preserve every numeric route and chord.
        var settings=ViRuntime.Load();
        settings.PrestartVersion=1;
        var mods=new Dictionary<string,bool>();var chords=new Dictionary<string,string>();
        for(int i=1;i<=ViRuntime.ModNames.Length;i++){
            string id=ViRuntime.ModCode(i);mods[id]=ViRuntime.ModOn(settings,i);chords[id]=ViRuntime.ModPad(settings,i);
        }
        settings.Mods=mods;settings.ModChords=chords;
        ViRuntime.ValidateMods(settings);
        return settings;
    }
    private void Drain(){
        string line;int count=0;
        while(count++<512&&updates.TryDequeue(out line))view.Observe(line.Trim());
        view.Tick();
    }
    private async Task Launch(){
        if(running||finished)return;
        running=true;timer.Start();view.Reset();
        try{
            await Task.Run(()=>{
                var settings=ReadLaunchProfile();
                ViRuntime.Save(settings);
                ViRuntime.Play(settings,line=>{
                    if(line==ViLaunchHandoff.Marker){
                        ViLaunchHandoff.Dismiss(this,null,true);
                    }else if(!String.IsNullOrWhiteSpace(line))updates.Enqueue(line);
                });
            });
        }catch(Exception error){
            if(!Visible)Show();
            ViDialog.Show(this,error.Message,"VI",MessageBoxButtons.OK,MessageBoxIcon.Error);
        }finally{
            Drain();timer.Stop();running=false;finished=true;if(!IsDisposed)Close();
        }
    }
    protected override void OnFormClosing(FormClosingEventArgs e){
        if(running&&!finished&&e.CloseReason==CloseReason.UserClosing){Hide();e.Cancel=true;}
        base.OnFormClosing(e);
    }
    protected override void Dispose(bool disposing){if(disposing)timer.Dispose();base.Dispose(disposing);}
}
