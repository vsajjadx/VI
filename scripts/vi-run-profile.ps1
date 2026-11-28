# Starts your own copy of the title on VI with the settings tested on an RTX 4070 SUPER (Series X profile,
# 2560x1440 output, DLSS Quality when NVIDIA Streamline is set up).
#
#   .\scripts\vi-run-profile.ps1 -Exe 'D:\MyDump\game_scarlett_master.exe'
#   .\scripts\vi-run-profile.ps1 -Exe ... -Dlss off            the title's own upscaling, no DLSS
#   .\scripts\vi-run-profile.ps1 -Exe ... -Dlss balanced -FrameGen
#   .\scripts\vi-run-profile.ps1 -Exe ... -SeriesS             Series S profile (1280x720 inside, faster, softer)
#   .\scripts\vi-run-profile.ps1 -Exe ... -Build diag          diagnostics build (slower; captures, timelines)
#   .\scripts\vi-run-profile.ps1 -Exe ... -Res wide            5120x1440 (32:9): the scene and the title's camera made for it, the interface kept 16:9 in the middle
#   .\scripts\vi-run-profile.ps1 -Exe ... -More @{VI_AMBIENT_SPECULAR='0'}   add or override switches
#
# In the game, F1 opens a settings menu (arrow keys pick and change, Enter does it). What it saves goes to
# vi-settings.txt in the repository's folder and is applied here at every start, over the options above;
# delete that file to go back to them.
#
# Build first (README). Run from a normal window, not as administrator. Each run writes a log to
# %LOCALAPPDATA%\VI\logs. Every VI_... switch is described in a comment where the code reads it.
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet('diag', 'release')][string]$Build = 'release',
    [switch]$SeriesS,
    # 1080: output 1920x1080; 1440: output 2560x1440 (Series X, the image is patched); 1080to1440: scene 1920x1080 upscaled by
    # the title; 4k: the stock Series X output (3840x2160); wide: output and scene 5120x1440 (VI_DISPLAY_WIDE;
    # Series X only, the image is patched, never run on the title before this was added); another wide size:
    # -Res 1440 -More @{VI_DISPLAY_WIDE='3440x1440'}
    [ValidateSet('1440', '1080to1440', '4k', 'wide', '1080')][string]$Res = '1440',
    # DLSS Super Resolution in place of the title's upscaling; needs NVIDIA Streamline (README).
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'quality',
    # AMD FSR frame generation (2x; needs DLSS upscaling with this renderer).
    [switch]$FrameGen,
    [ValidateRange(2, 2)][int]$FrameGenX = 2,
    [switch]$NoFrameGenReady,
    # Frames begin every 1/Fps s whatever the title asks (it asks 1/30). 1000, the default: no cap, a frame
    # begins as soon as the last is done. 30: the title's own rate.
    [ValidateRange(1, 1000)][int]$Fps = 1000,
    # The streaming and submitting-thread switches (each described where the code reads it), all on at once.
    # Newer than the settings above and not yet measured in the world one by one; -More turns any of them off.
    [switch]$Fast,
    # Every shader and the loading pipelines made first (`vi-runtime preload`), then the game; the F1 menu's
    # PRELOAD SHADERS starts this again with it.
    [switch]$Preload,
    [hashtable]$More = @{}
)
$repo = Split-Path $PSScriptRoot -Parent
# The F1 menu's "PRELOAD SHADERS" restarts this with -Preload (and VI_PRELOAD=1, read here before the
# switches below are cleared).
$preload = $Preload -or $env:VI_PRELOAD -eq '1'
# What the F1 menu saved: its own choices (VI_MENU_...) stand in for this script's options, and its
# switches go over the settings below. An empty value unsets a switch.
$menuFile = Join-Path $repo 'vi-settings.txt'
$menu = [ordered]@{}
if (Test-Path -LiteralPath $menuFile) {
    foreach ($line in Get-Content -LiteralPath $menuFile) {
        if ($line -match '^\s*(VI_[A-Z0-9_]+)\s*=(.*)$') { $menu[$Matches[1]] = $Matches[2].Trim() }
    }
}
$fpsWanted = $Fps
if ($menu.Contains('VI_MENU_CONSOLE')) { $SeriesS = $menu['VI_MENU_CONSOLE'] -eq 'series-s' }
if ($menu['VI_MENU_RES'] -in '1440', '1080to1440', '4k', 'wide', '1080') { $Res = $menu['VI_MENU_RES'] }
if ($menu['VI_MENU_DLSS'] -in 'off', 'dlaa', 'quality', 'balanced', 'performance') { $Dlss = $menu['VI_MENU_DLSS'] }
if ($menu.Contains('VI_MENU_FRAMEGEN')) {
    $FrameGen = $menu['VI_MENU_FRAMEGEN'] -match '^[1-6]$'
}
if ($menu['VI_MENU_FPS'] -match '^\d+$' -and [int]$menu['VI_MENU_FPS'] -ge 1 -and [int]$menu['VI_MENU_FPS'] -le 1000) { $fpsWanted = [int]$menu['VI_MENU_FPS'] }
$settings = @{
    # Submission and copy machinery
    VI_THIN = '1'; VI_JOIN_PARTS = '8'; VI_RELAY = '2'; VI_RELAY_COPY = '1'; VI_WIDE_BACK = '1'
    VI_CARD_REHASH_RUNS = '1'; VI_JOIN_COPIES = '1'; VI_CARD_STEPS = '2'; VI_CARD_AWAKE = '1'
    VI_CARD_BUFFERS_MIN_KB = '64'; VI_INDIRECT_WINDOW = '1'; VI_INDIRECT_BATCH = '2'
    VI_UPLOAD_AHEAD = '1'; VI_SHOW_AFTER = '1'; VI_MAP_THREADS = '1'
    # Immediate samplers as a sampler table, so those pipelines are kept in the pipeline library
    # instead of being made again by the driver every run (about half of all pipelines, ~1.4 s each)
    VI_PIPELINE_SAMPLER_TABLE = '1'
    # Shader writes into big write-combined copies stay on the card (-5 ms a frame)
    VI_WC_NO_BACK = '1'; VI_WC_NO_BACK_MIN_KB = '1024'
    # The title's page-mapping copies kept without Windows views (no cutscene freezes at scene cuts)
    VI_SOFT_VIEWS = 'copies'
    # Textures: pool with no blocks made ahead, 16 ms a pass, no catch-up, levels not on demand (sharp)
    VI_TEXTURE_POOL = '1'; VI_RIPE_BLOCKS = '0'; VI_TEXTURE_NO_WAIT = '1'; VI_TEXTURE_CATCHUP = '0'
    VI_TEXTURE_STAGE_MS = '16'; VI_LEVELS_ON_DEMAND = '0'
    VI_PRELUDE_UPLOADS = '1'; VI_SHOW_NEW_LATER = '1'; VI_POOL_SMALL = '0'; VI_TABLED_REREAD = '1'
    VI_QUEUE_HOST_TEXTURES = '0'
    # Descriptor heaps' records
    VI_HEAP_SYNC_FIRST = '1'; VI_SYNC_IN_PLACE = '1'; VI_SPANS_QUICK = '1'; VI_SYNC_FINE = '1'
    VI_HEAP_SYNC_AT_SUBMIT = '1'
    # Light without the title's ray tracing: an estimate of indirect light and of reflections
    VI_AMBIENT = '0.8'; VI_AMBIENT_AIR = '1.5'; VI_AMBIENT_SPECULAR = '1'
    # Pixel programs keep the console's early depth test
    VI_EARLY_DEPTH = '1'
    # Left out: the decal heap's defragmentation (5.6 ms of GPU a frame) and the heat-haze pass (smeared blocks)
    VI_LEAVE_OUT = '02384a60fda6f2d0,731a39171b568298'
    # Pipelines the title makes are written down, so `vi-runtime warm` can make them ahead
    VI_PIPELINE_BOOK = '1'
}
if ($Fast) {
    # Host pipelines: no wait that cannot end in the frame, none while a backlog is queued, extra threads for the
    # slow ones while nothing is asked
    $settings.VI_PIPELINE_WAIT_ONCE = '1'; $settings.VI_PIPELINE_WAIT_BACKLOG = '64'
    $settings.VI_PIPELINE_SLOW_WORKERS = '8'
    # Textures and staging
    $settings.VI_TEXTURE_LOOK_ONCE = '1'; $settings.VI_TEXTURE_READ_AHEAD = '1'; $settings.VI_STAGING_NO_ZERO = '1'
    $settings.VI_SEND_COPIED_FIND = '1'; $settings.VI_FILES_BUFFERED = '1'
    # Title memory by address (the ray-tracing path)
    $settings.VI_MEMORY_FRESH = '1'; $settings.VI_MEMORY_ARENAS_AHEAD = '1'; $settings.VI_MEMORY_QUIET = '1'
    $settings.VI_MEMORY_LAND_SENT = '1'; $settings.VI_MEMORY_ASK_RUNS = '1'; $settings.VI_MEMORY_LEAN = '1'
    $settings.VI_MEMORY_DIRTY = '1'; $settings.VI_MEMORY_BUFFER_FAULTS = '1'
    # The submitting thread
    $settings.VI_REFRESH_PROBE_US = '300'; $settings.VI_DECLARE_ACROSS_LISTS = '1'
    $settings.VI_REFRESH_PROBE_TEXTURES = '1'
    # Where its time goes (stats lines only)
    $settings.VI_REFRESH_SPLIT = '1'; $settings.VI_WAIT_SPLIT = '1'; $settings.VI_DSTORAGE_STATS = '1'
    # Graphics pipelines from the title's pieces; a stage that does not translate refuses its pipeline,
    # so the title falls back. Compute from pieces stays off until its layout is right (grey world).
    $settings.VI_PIPELINE_PIECES = '1'; $settings.VI_PIPELINE_PIECES_REFUSE_UNTRANSLATED = '1'
    $settings.VI_PIPELINE_PIECES_ONLY = 'graphics'
    # The submitting thread: refresh sets, refreshes kept across title writes, page parts, sending on its own thread
    $settings.VI_REFRESH_SET = '1'; $settings.VI_TITLE_WRITE_RANGE = '1'
    $settings.VI_UNDER_PARTS = '1'; $settings.VI_SEND_THREAD = '1'
}
if (-not $SeriesS) {
    if ($Res -eq '1440') { $settings.VI_NATIVE_1440P = '1' }
    elseif ($Res -eq '1080') { $settings.VI_NATIVE_1080P = '1' }
    elseif ($Res -eq '1080to1440') { $settings.VI_RENDER_1080P = '1' }
    # the runner then also asks for the interface to stay 16:9 in the middle (VI_UI_LETTERBOX)
    elseif ($Res -eq 'wide') { $settings.VI_NATIVE_1440P = '1'; $settings.VI_DISPLAY_WIDE = '5120x1440' }
}
if ($Dlss -ne 'off') {
    # NVIDIA's files: where VI_STREAMLINE_DIR says, else where VI-Install-DLSS.cmd puts them.
    $sl = if ($env:VI_STREAMLINE_DIR) { $env:VI_STREAMLINE_DIR } else { Join-Path $repo 'nvidia-sdk\Streamline\bin\x64' }
    if (Test-Path (Join-Path $sl 'sl.interposer.dll')) {
        $settings.VI_DLSS = '1'; $settings.VI_DLSS_MODE = $Dlss; $settings.VI_STREAMLINE_DIR = $sl
    } else {
        Write-Host "No NVIDIA files in ${sl}: running without DLSS and frame generation. VI-Install-DLSS.cmd in the"
        Write-Host "repository folder fetches them from NVIDIA once (about 70 MB); VI_STREAMLINE_DIR names another folder."
    }
}
# AMD FSR frame generation, enabled or ready for the F1 menu.
if (-not $NoFrameGenReady) {
    $fx = if ($env:VI_FIDELITYFX_DIR) { $env:VI_FIDELITYFX_DIR } else { Join-Path $repo 'amd-sdk\FidelityFX\bin' }
    # Asked whatever is here: the layer checks the files and the card, and the start's notice (on the picture for
    # its first 30 s, and in this window) says what runs and why not. On Series X without DLSS it stays off: the
    # title's own upscaling, which it needs, takes the Series S sizes only.
    $settings.VI_FSR_FRAMEGEN = '1'; $settings.VI_FIDELITYFX_DIR = $fx
    if (-not (Test-Path (Join-Path $fx 'amd_fidelityfx_framegeneration_dx12.dll'))) {
        Write-Host "No AMD FSR 3 files in ${fx}: VI-Install-FSR.cmd in the repository's folder fetches them from AMD (about"
        Write-Host '30 MB, once).'
    }
    if (-not $settings.VI_FRAMEGEN_X) { $settings.VI_FRAMEGEN_X = if ($FrameGen) { [string]$FrameGenX } else { '0' } }
    if (-not $settings.VI_TEXTURE_ROOM_PERCENT) { $settings.VI_TEXTURE_ROOM_PERCENT = if ($FrameGen) { '80' } else { '86' } }
}
if ($fpsWanted -gt 0) { $settings.VI_FRAME_INTERVAL_US = [string][int][math]::Round(1000000 / $fpsWanted) }
foreach ($k in $menu.Keys) {
    if ($k -like 'VI_MENU_*') { continue }
    if ($menu[$k]) { $settings[$k] = $menu[$k] } else { $settings.Remove($k) }
}
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }
foreach ($key in 'VI_FRAMEGEN', 'VI_MFG_UNLOCKER', 'VI_MFG_UNLOCKER_DLL', 'VI_MENU_FG_TYPE') { $settings.Remove($key) }
if ($NoFrameGenReady) { $settings.Remove('VI_FSR_FRAMEGEN') }
$settings.VI_FRAMEGEN_X = if ($FrameGen -and -not $NoFrameGenReady) { '2' } else { '0' }
$console = if ($SeriesS) { 'series-s' } else { 'series-x' }
# For the menu: what it shows as the current choices, where it saves, and how it starts the game again
# (-More is not carried over a restart from the menu).
$settings.VI_MENU_CONSOLE = $console
$settings.VI_MENU_RES = $Res
$settings.VI_MENU_DLSS = if ($settings.VI_DLSS -eq '1') { $Dlss } else { 'off' }
$settings.VI_MENU_FRAMEGEN = if ($settings.VI_FSR_FRAMEGEN -eq '1') { [string]$settings.VI_FRAMEGEN_X } else { '0' }
$settings.VI_MENU_FPS = [string]$fpsWanted
$settings.VI_MENU_FILE = $menuFile
$settings.VI_MENU_PLAY = $MyInvocation.MyCommand.Path
$settings.VI_MENU_ARGS = "-Exe '$($Exe -replace "'", "''")' -Build $Build$(if ($NoFrameGenReady) { ' -NoFrameGenReady' })$(if ($Fast) { ' -Fast' })"

$runtime = Join-Path $repo "target\$Build\vi-runtime.exe"
if (-not (Test-Path $runtime)) {
    # Not built yet: built here, once.
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Write-Host "No $runtime, and no cargo to build it with: install Rust (README), then start this again."; return }
    Write-Host 'Building the layer (a few minutes the first time) ...'
    Push-Location $repo
    try {
        if ($Build -eq 'diag') { cargo build --locked --profile diag -p vi-runtime --features diagnostics }
        else { cargo build --release --locked -p vi-runtime }
    } finally { Pop-Location }
    if (-not (Test-Path $runtime)) { Write-Host "The build did not make $runtime."; return }
}
if (-not (Test-Path -LiteralPath $Exe)) { Write-Host "No $Exe."; return }
# Switches left over in this window are cleared; path settings stay (vi.toml gives them otherwise).
$paths = 'VI_CONFIG', 'VI_HOME', 'VI_GAME_DIR', 'VI_CACHE_DIR', 'VI_DATA_DIR', 'VI_STREAMLINE_DIR', 'VI_FIDELITYFX_DIR'
Get-ChildItem Env:VI_* -ErrorAction SilentlyContinue | Where-Object { $_.Name -notin $paths } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }

$logs = Join-Path $env:LOCALAPPDATA 'VI\logs'; New-Item -ItemType Directory -Force $logs | Out-Null
$log = Join-Path $logs ('vi-nvidia-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date))
$writer = [IO.StreamWriter]::new($log, $false, [Text.UTF8Encoding]::new($false)); $writer.AutoFlush = $true
$writer.WriteLine("# console=$console build=$Build preload=$preload switches: " + (($settings.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' '))
Write-Host "Log: $log"
Push-Location $repo   # vi.toml is read from here
try {
    if ($preload) {
        # With this start's switches (the translations depend on them); its lines go to the log too.
        Write-Host 'Preloading shaders before the game starts. This takes a while (see the lines below).'
        $began = Get-Date
        # (Split-Path -LiteralPath with -Parent: no such parameter set in Windows PowerShell 5.1.)
        & $runtime preload ([IO.Path]::GetDirectoryName($Exe)) 2>&1 | ForEach-Object { $line = "$_"; $writer.WriteLine("# preload: $line"); $line }
        $how = if ($LASTEXITCODE -eq 0) { 'done' } else { "ended with code $LASTEXITCODE" }
        $said = 'Preload {0} after {1:N1} min. Starting the game.' -f $how, ((Get-Date) - $began).TotalMinutes
        $writer.WriteLine("# $said"); Write-Host $said
    }
}
finally { Pop-Location }
Push-Location $repo
try { & $runtime run $Exe --console $console --execute 2>&1 | ForEach-Object { $line = "$_"; $writer.WriteLine($line); $line } }
finally { Pop-Location; $writer.Dispose() }
