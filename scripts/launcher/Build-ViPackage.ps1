[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Engine,
    [Parameter(Mandatory)][string]$EngineSource,
    [Parameter(Mandatory)][string]$Output,
    [string]$IconFile
)
$ErrorActionPreference = 'Stop'
$Engine = (Resolve-Path -LiteralPath $Engine).Path
$EngineSource = (Resolve-Path -LiteralPath $EngineSource).Path
$Output = [IO.Path]::GetFullPath($Output)
if (Test-Path -LiteralPath $Output) { throw 'Choose a new output directory.' }
if (!(Test-Path -LiteralPath (Join-Path $EngineSource 'apps\victory\Cargo.toml') -PathType Leaf)) {
    throw 'Select the full source of the supplied engine.'
}
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
if ($Output.StartsWith($repo.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Keep binaries and source archives outside the repository.'
}

$package = Join-Path $Output 'VI'
$runtime = Join-Path $package 'VI-Runtime'
$brandedEngine = Join-Path $runtime 'VI-Engine.exe'
$icon = Join-Path $Output 'VI.ico'
New-Item -ItemType Directory -Force -Path $runtime | Out-Null
if ($IconFile) {
    Copy-Item -LiteralPath (Resolve-Path -LiteralPath $IconFile).Path -Destination $icon
} else {
    & (Join-Path $PSScriptRoot 'New-ViIcon.ps1') -Output $icon
}
Copy-Item -LiteralPath $icon -Destination (Join-Path $runtime 'VI.ico')
& (Join-Path $PSScriptRoot 'Set-ViEngineIcon.ps1') -Original $Engine -Icon $icon -Output $brandedEngine

$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$controllerArt = Join-Path $PSScriptRoot 'Controller.png'
$compilerArgs = @('/nologo', '/target:winexe', '/optimize+', '/warnaserror+',
    '/reference:System.Windows.Forms.dll', '/reference:System.Drawing.dll',
    '/reference:System.Web.Extensions.dll', "/win32icon:$icon",
    "/resource:$controllerArt,VI.Controller.png")
$sources = @(
    (Join-Path $PSScriptRoot 'VisionLauncher.cs'), (Join-Path $PSScriptRoot 'VisionRuntime.cs'),
    (Join-Path $PSScriptRoot 'VisionControllerInput.cs'))
& $compiler @compilerArgs "/out:$package\VI-Settings.exe" @sources
if ($LASTEXITCODE -ne 0) { throw 'VI Settings compilation failed.' }
& $compiler @compilerArgs '/define:DIRECT_PLAY' "/out:$package\GTA-VI.exe" @sources
if ($LASTEXITCODE -ne 0) { throw 'VI direct play compilation failed.' }

Copy-Item -LiteralPath (Join-Path $EngineSource 'LICENSE') -Destination (Join-Path $runtime 'LICENSE-GPL-3.0.txt')
Copy-Item -LiteralPath (Join-Path $repo 'docs\vi-windows.md') -Destination (Join-Path $package 'README.md')
Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination (Join-Path $package 'LICENSE')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$sourceArchive = Join-Path $Output 'VI-Engine-Source.zip'
$releaseArchive = Join-Path $Output 'VI-Windows-x64.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($EngineSource, $sourceArchive)
[IO.Compression.ZipFile]::CreateFromDirectory($package, $releaseArchive)

foreach ($path in @($releaseArchive, $sourceArchive)) {
    $file = Get-FileHash -LiteralPath $path
    "$($file.Hash)  $([IO.Path]::GetFileName($path))"
}
