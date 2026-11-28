# Starts the title with the runtime defaults (README.md, "How to run it").
#   scripts\vi-play.ps1 -Exe <path of your own copy's executable>
# -Safe         without the newer, faster ways (the first thing to try when something is wrong)
# -RayTracing   the title's own ray-traced indirect light: lit interiors, about a third slower
# -Build        target\diag (the default, the build all measurements are of) or target\release
# -More         other settings: -More @{VI_PANEL='1'}
# Run it from a normal window, not as administrator: the driver then keeps its shader cache elsewhere.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Safe,
    [switch]$RayTracing,
    [ValidateSet('diag', 'release')][string]$Build = 'diag',
    [hashtable]$More = @{}
)
$settings = @{
    VI_TEXTURE_NO_WAIT = '1'; VI_RELAY = '2'; VI_WIDE_BACK = '1'; VI_CARD_REHASH_RUNS = '1'
    VI_JOIN_COPIES = '1'; VI_INDIRECT_WINDOW = '1'; VI_RELAY_COPY = '1'; VI_CARD_STEPS = '2'
    VI_INDIRECT_BATCH = '2'; VI_MAP_THREADS = '1'; VI_TITLE_PRIORITIES = '0'; VI_CARD_AWAKE = '1'
    VI_SHOW_AFTER = '1'; VI_AMBIENT = '0.8'; VI_D3D12_DRED = 'light'; VI_SKIP_PIPELINES = 'none'
}
if ($Safe) {
    $settings.VI_UNDER_WIDE = '0'; $settings.VI_LAND_ECHO = '0'
} else {
    $settings.VI_THIN = '1'; $settings.VI_JOIN_PARTS = '8'; $settings.VI_UPLOAD_AHEAD = '1'
}
if ($RayTracing) { $settings.VI_BVH_BUILDER = '1' }
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$runtime = Join-Path $PSScriptRoot "..\target\$Build\vi-runtime.exe"
if (-not (Test-Path $runtime)) { Write-Host "No $runtime. Build it first (README.md)."; return }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; return }
# (Other settings left over in this window go; where your files are stays.)
$paths = 'VI_CONFIG', 'VI_GAME_DIR', 'VI_CACHE_DIR', 'VI_DATA_DIR'
Get-ChildItem Env:VI_* | Where-Object { $_.Name -notin $paths } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
$Exe = (Resolve-Path $Exe).Path
Push-Location (Join-Path $PSScriptRoot '..')   # vi.toml is looked for here
try { & $runtime run $Exe --execute } finally { Pop-Location }
