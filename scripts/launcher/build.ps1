param(
    [string]$Output,
    [switch]$Prepare,
    [string]$GameExe,
    [string]$Icon,
    [string]$DirectOutput,
    [switch]$OmitDlss
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (!$Output) {
    $folder = if ($Prepare) { 'target\ready-to-play' } else { 'target\release' }
    $Output = Join-Path (Join-Path $repo $folder) 'VI-Settings.exe'
}
$Output = [IO.Path]::GetFullPath($Output)
$package = Split-Path -Parent $Output
$runtime = $package
if ($Prepare -and !$DirectOutput) { $DirectOutput = Join-Path $package 'VI.exe' }
if ($DirectOutput) {
    $DirectOutput = [IO.Path]::GetFullPath($DirectOutput)
    if ((Split-Path -Parent $DirectOutput) -ine $package -or $DirectOutput -ieq $Output) {
        throw 'The direct play executable needs a distinct filename next to the launcher.'
    }
    $runtime = Join-Path $package 'VI-Runtime'
}
if ($Icon) { $Icon = (Resolve-Path -LiteralPath $Icon).Path }
New-Item -ItemType Directory -Force -Path $runtime | Out-Null

if ($Prepare) {
    $engine = Join-Path $repo 'target\release\vi-runtime.exe'
    if (!(Test-Path -LiteralPath $engine -PathType Leaf)) { throw 'Build the release runtime before preparing the launcher.' }
    $bundledEngine = Join-Path $runtime 'vi-runtime.exe'
    if ($engine -ine $bundledEngine) { Copy-Item -LiteralPath $engine -Destination $bundledEngine -Force }

    $runtimeHome = if ($env:VI_HOME) { $env:VI_HOME } else { Join-Path $env:LOCALAPPDATA 'VI' }
    $dlssSource = Join-Path $runtimeHome 'nvidia-sdk\Streamline'
    $fsrSource = Join-Path $runtimeHome 'amd-fidelityfx'
    $dlssRoot = Join-Path $runtime 'nvidia-sdk'
    $dlssTarget = Join-Path $dlssRoot 'Streamline'
    $fsrTarget = Join-Path $runtime 'fidelityfx'
    $dlssDlls = 'sl.interposer.dll', 'sl.common.dll', 'sl.dlss.dll', 'sl.dlss_g.dll', 'sl.reflex.dll', 'sl.pcl.dll', 'nvngx_dlss.dll', 'nvngx_dlssg.dll'
    $dlssFiles = @($dlssDlls | ForEach-Object { Join-Path 'bin\x64' $_ }) + @('license.txt', 'bin\x64\nvngx_dlss.license.txt', 'bin\x64\reflex.license.txt')
    $fsrDlls = 'amd_fidelityfx_loader_dx12.dll', 'amd_fidelityfx_framegeneration_dx12.dll'

    function Copy-RuntimeFiles([string]$Source, [string]$Target, [string[]]$Names) {
        foreach ($name in $Names) {
            $file = Join-Path $Source $name
            $out = Join-Path $Target $name
            if (Test-Path -LiteralPath $file -PathType Leaf) {
                New-Item -ItemType Directory -Force -Path (Split-Path -Parent $out) | Out-Null
                Copy-Item -LiteralPath $file -Destination $out -Force
            }
        }
    }

    $signed = @()
    if (!$OmitDlss) {
        Copy-RuntimeFiles $dlssSource $dlssTarget $dlssFiles
        & (Join-Path $repo 'scripts\get-nvidia-sdks.ps1') -To $dlssRoot
        $signed += @($dlssDlls | ForEach-Object { Join-Path (Join-Path $dlssTarget 'bin\x64') $_ })
    } elseif (Test-Path -LiteralPath $dlssTarget) {
        throw 'Choose a clean package folder when omitting NVIDIA runtime files.'
    }
    Copy-RuntimeFiles $fsrSource $fsrTarget ($fsrDlls + 'amd-fidelityfx-license.md')
    & (Join-Path $repo 'scripts\get-amd-fsr.ps1') -To $fsrTarget
    $signed += @($fsrDlls | ForEach-Object { Join-Path $fsrTarget $_ })
    foreach ($file in $signed) {
        $signature = Get-AuthenticodeSignature -LiteralPath $file
        if ($signature.Status -ne 'Valid') { throw "Invalid runtime signature: $file ($($signature.Status))" }
    }
}

if ($GameExe) {
    $GameExe = (Resolve-Path -LiteralPath $GameExe).Path
    if (!(Test-Path -LiteralPath $GameExe -PathType Leaf)) { throw 'Select the game executable.' }
    Set-Content -LiteralPath (Join-Path $package 'game-path.txt') -Value $GameExe -Encoding UTF8
}

$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$source = Join-Path $PSScriptRoot 'Launcher.cs'
$compilerArgs = @('/nologo', '/target:winexe', '/optimize+', '/reference:System.Windows.Forms.dll',
    '/reference:System.Drawing.dll')
if ($Icon) { $compilerArgs += "/win32icon:$Icon" }
& $compiler @compilerArgs "/out:$Output" $source
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Output $Output
if ($DirectOutput) {
    & $compiler @compilerArgs '/define:DIRECT_PLAY' "/out:$DirectOutput" $source
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Output $DirectOutput
}
