[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Engine,
    [Parameter(Mandatory)][string]$EngineSource,
    [Parameter(Mandatory)][string]$Output,
    [string]$IconFile,
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+(?:\.[0-9]+)?$')][string]$Version,
    [ValidatePattern('^[0-9a-fA-F]{40}$')][string]$EngineSourceCommit,
    [string]$WaterCompiler,
    [string]$WaterCompilerSource,
    [switch]$AlderLakeDx12,
    [switch]$Native2404
)
$ErrorActionPreference = 'Stop'

function Assert-EngineSourceFiles([string[]]$Files, [bool]$IncludeWaterCompiler) {
    if (($Files -cnotcontains 'apps/vi-runtime/Cargo.toml' -and
         $Files -cnotcontains 'apps/victory/Cargo.toml') -or
        $Files -cnotcontains 'Cargo.lock' -or $Files -cnotcontains 'LICENSE') {
        throw 'Select the full source of the supplied engine.'
    }
    if ($IncludeWaterCompiler) {
        foreach ($file in 'tools/vi-water-compiler/Cargo.toml',
                          'tools/vi-water-compiler/src/main.rs',
                          'tools/vi-water-compiler/stage.py') {
            if ($Files -cnotcontains $file) { throw "Missing corresponding Water Compiler source: $file" }
        }
    }
    # match the source-only formats in the repository policy, including the
    # explicitly approved controller art and the old and new bcpack table paths.
    $extensions = '.rs', '.toml', '.md', '.txt', '.lock', '.yml', '.yaml', '.json',
                  '.hlsl', '.hlsli', '.ps1', '.cmd', '.sh', '.py', '.cs'
    $names = '.gitignore', '.gitattributes', '.editorconfig', '.vi-root', '.victory-root',
             'pre-commit', 'LICENSE', 'LICENSE-MIT', 'LICENSE-APACHE'
    $approvedAssets = 'scripts/launcher/Controller.png', 'crates/vi-formats/src/bcpack-tables.bin',
                      'crates/victory-formats/src/bcpack-tables.bin'
    foreach ($file in $Files) {
        if ($file -match '(^|/)(\.git|\.codex-attachments|\.vi-prepared|target|cache|caches|vi-cache|saves)(/|$)' -or
            ($approvedAssets -cnotcontains $file -and
             $names -cnotcontains [IO.Path]::GetFileName($file) -and
             $extensions -notcontains [IO.Path]::GetExtension($file))) {
            throw "Unexpected file in engine source: $file"
        }
    }
}

function Get-ExportedSourceFiles([string]$Directory) {
    if (!(Test-Path -LiteralPath $Directory -PathType Container) -or
        (Test-Path -LiteralPath (Join-Path $Directory '.git'))) {
        throw 'Supply -EngineSourceCommit for the engine checkout, or pass an exported source directory.'
    }
    $items = @(Get-Item -LiteralPath $Directory) + @(Get-ChildItem -LiteralPath $Directory -Force -Recurse)
    if ($items | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }) {
        throw 'Use an exported source directory with regular files and directories.'
    }
    $items | Where-Object { !$_.PSIsContainer } | ForEach-Object {
        $_.FullName.Substring($Directory.Length + 1).Replace('\', '/')
    }
}

$Engine = (Resolve-Path -LiteralPath $Engine).Path
if ($Native2404) {
    $measured = 'F8869080E6A5F80FE685E04C8D6AE3CF' + '6605CD22C731CC84C82DF021B9AD54EF'
    if (!$AlderLakeDx12 -or $Version -ne '0.2.16' -or
        (Get-FileHash -LiteralPath $Engine -Algorithm SHA256).Hash -ne $measured) {
        throw 'Select the measured 0.2.16 Alder Lake DX12 engine for this package.'
    }
}
$EngineSource = (Resolve-Path -LiteralPath $EngineSource).Path.TrimEnd('\', '/')
$Output = [IO.Path]::GetFullPath($Output)
if (Test-Path -LiteralPath $Output) { throw 'Choose a new output directory.' }
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
if ($WaterCompilerSource) {
    if (!$WaterCompiler) { throw '-WaterCompilerSource requires -WaterCompiler.' }
    $WaterCompilerSource = (Resolve-Path -LiteralPath $WaterCompilerSource).Path.TrimEnd('\', '/')
}
foreach ($sourceRoot in @($repo, $EngineSource, $WaterCompilerSource) | Where-Object { $_ }) {
    if ($Output.StartsWith($sourceRoot.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Keep binaries and source archives outside the source directories.'
    }
}
if ($WaterCompiler) {
    $WaterCompiler = (Resolve-Path -LiteralPath $WaterCompiler).Path
    if (!(Test-Path -LiteralPath $WaterCompiler -PathType Leaf) -or [IO.Path]::GetExtension($WaterCompiler) -ine '.exe') {
        throw 'Select the built Water Compiler executable.'
    }
}
if ($EngineSourceCommit) {
    $gitRoot = & git -C $EngineSource rev-parse --show-toplevel
    if ($LASTEXITCODE -ne 0 -or [IO.Path]::GetFullPath($gitRoot) -ine $EngineSource) {
        throw 'Select the root of the engine source checkout.'
    }
    $commit = & git -C $EngineSource rev-parse --verify "${EngineSourceCommit}^{commit}"
    if ($LASTEXITCODE -ne 0 -or $commit -ine $EngineSourceCommit) {
        throw 'Select the full commit hash of the supplied engine source.'
    }
    $tree = & git -C $EngineSource -c core.quotepath=false ls-tree -r --full-tree $commit
    if ($LASTEXITCODE -ne 0) { throw 'Could not list the engine source commit.' }
    $sourceFiles = @($tree | ForEach-Object {
        if ($_ -notmatch '^100(644|755) blob [0-9a-f]{40}\t(.+)$') {
            throw 'The source archive must contain regular tracked files.'
        }
        $Matches[2]
    })
} else {
    $sourceFiles = @(Get-ExportedSourceFiles $EngineSource)
}
$waterPrefix = 'tools/vi-water-compiler/'
$waterFiles = @()
if ($WaterCompilerSource) {
    if ($sourceFiles | Where-Object { $_ -like "$waterPrefix*" }) {
        throw 'The engine source already contains the Water Compiler. Omit -WaterCompilerSource.'
    }
    $waterFiles = @(Get-ExportedSourceFiles $WaterCompilerSource)
    $sourceFiles += @($waterFiles | ForEach-Object { $waterPrefix + $_ })
}
Assert-EngineSourceFiles $sourceFiles ([bool]$WaterCompiler)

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
if ($Native2404) {
    # keep the measured executable intact. the launcher verifies and installs it beside the old engine.
    Copy-Item -LiteralPath $Engine -Destination (Join-Path $runtime 'VI-Engine-v0.2.16.exe')
} else {
    $engineArgs = @{ Original = $Engine; Icon = $icon; Output = $brandedEngine }
    if ($Version) { $engineArgs.Version = $Version }
    & (Join-Path $PSScriptRoot 'Set-ViEngineIcon.ps1') @engineArgs
}
if ($WaterCompiler) {
    Copy-Item -LiteralPath $WaterCompiler -Destination (Join-Path $runtime 'VI-Water-Compiler.exe')
}

$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$controllerArt = Join-Path $PSScriptRoot 'Controller.png'
$compilerArgs = @('/nologo', '/target:winexe', '/optimize+', '/warnaserror+',
    '/reference:System.Windows.Forms.dll', '/reference:System.Drawing.dll',
    '/reference:System.Web.Extensions.dll', "/win32icon:$icon",
    "/resource:$controllerArt,VI.Controller.png")
if ($AlderLakeDx12) { $compilerArgs += '/define:ALDER_LAKE_DX12' }
if ($Native2404) { $compilerArgs += '/define:NATIVE_2404' }
$sources = @(
    (Join-Path $PSScriptRoot 'VisionLauncher.cs'), (Join-Path $PSScriptRoot 'VisionRuntime.cs'),
    (Join-Path $PSScriptRoot 'VisionControllerInput.cs'))
$versionSource = $null
try {
    if ($Version) {
        $parsed = [version]$Version
        $fileVersion = [version]::new($parsed.Major, $parsed.Minor, $parsed.Build, [Math]::Max(0, $parsed.Revision))
        $versionSource = Join-Path $Output ('.vi-launcher-version-' + [Guid]::NewGuid().ToString('N') + '.cs')
        @"
using System.Reflection;
[assembly: AssemblyVersion("$fileVersion")]
[assembly: AssemblyFileVersion("$fileVersion")]
[assembly: AssemblyInformationalVersion("$Version")]
"@ | Set-Content -LiteralPath $versionSource -Encoding Ascii
        $sources += $versionSource
    }
    & $compiler @compilerArgs "/out:$package\VI-Settings.exe" @sources
    if ($LASTEXITCODE -ne 0) { throw 'VI Settings compilation failed.' }
    & $compiler @compilerArgs '/define:DIRECT_PLAY' "/out:$package\GTA-VI.exe" @sources
    if ($LASTEXITCODE -ne 0) { throw 'VI direct play compilation failed.' }
} finally {
    if ($versionSource -and (Test-Path -LiteralPath $versionSource -PathType Leaf)) {
        Remove-Item -LiteralPath $versionSource
    }
}

Copy-Item -LiteralPath (Join-Path $repo 'docs\vi-windows.md') -Destination (Join-Path $package 'README.md')
Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination (Join-Path $package 'LICENSE')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$sourceArchive = Join-Path $Output 'VI-Engine-Source.zip'
$releaseArchive = Join-Path $Output 'VI-Windows-x64.zip'
if ($EngineSourceCommit) {
    & git -C $EngineSource archive --format=zip "--output=$sourceArchive" $commit
    if ($LASTEXITCODE -ne 0) { throw 'Could not archive the engine source commit.' }
} else {
    [IO.Compression.ZipFile]::CreateFromDirectory($EngineSource, $sourceArchive)
}
$sourceMode = if ($waterFiles.Count) { [IO.Compression.ZipArchiveMode]::Update } else { [IO.Compression.ZipArchiveMode]::Read }
$zip = [IO.Compression.ZipFile]::Open($sourceArchive, $sourceMode)
try {
    foreach ($file in $waterFiles) {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip, (Join-Path $WaterCompilerSource $file), ($waterPrefix + $file))
    }
    $archivedFiles = @($zip.Entries | Where-Object Name | ForEach-Object { $_.FullName.Replace('\', '/') })
    Assert-EngineSourceFiles $archivedFiles ([bool]$WaterCompiler)
    [IO.Compression.ZipFileExtensions]::ExtractToFile(
        $zip.GetEntry('LICENSE'), (Join-Path $runtime 'LICENSE-GPL-3.0.txt'))
} finally {
    $zip.Dispose()
}
[IO.Compression.ZipFile]::CreateFromDirectory($package, $releaseArchive)

foreach ($path in @($releaseArchive, $sourceArchive)) {
    $file = Get-FileHash -LiteralPath $path
    "$($file.Hash)  $([IO.Path]::GetFileName($path))"
}
