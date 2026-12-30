param(
    [string]$LegacyRoot,
    [string]$NativeBin,
    [string]$Output = (Join-Path $env:TEMP ('vi-gtx-tests-' + [Guid]::NewGuid().ToString('N'))),
    [switch]$FrameRateOnly
)
$ErrorActionPreference = 'Stop'
$fixture = Join-Path $Output ([Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $fixture | Out-Null
$src = Split-Path -Parent $PSScriptRoot
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$references = @('System.Windows.Forms.dll', 'System.Drawing.dll', 'System.Web.Extensions.dll',
    'System.Management.dll', 'System.IO.Compression.dll', 'System.IO.Compression.FileSystem.dll')
$files = Get-ChildItem -LiteralPath $src -Filter '*.cs' | Select-Object -ExpandProperty FullName
$exe = Join-Path $fixture 'GtxRuntimeHarness.exe'
& $csc /nologo /target:exe /optimize+ /warnaserror+ /main:GtxRuntimeHarness "/out:$exe" ($references | ForEach-Object { "/reference:$_" }) $files (Join-Path $PSScriptRoot 'GtxRuntimeHarness.cs')
if ($LASTEXITCODE -ne 0) { throw 'GTX harness build failed' }
if ($FrameRateOnly) { & $exe '--frame-rate-only' }
elseif ($LegacyRoot -and $NativeBin) { & $exe $LegacyRoot $NativeBin }
elseif ($LegacyRoot) { & $exe $LegacyRoot }
else { & $exe }
if ($LASTEXITCODE -ne 0) { throw 'GTX runtime test failed' }
