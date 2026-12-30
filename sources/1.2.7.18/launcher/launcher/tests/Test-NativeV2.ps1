param(
    [string]$Output = (Join-Path $env:TEMP ('vi-native-v2-tests-' + [Guid]::NewGuid().ToString('N'))),
    [switch]$FrameRateOnly
)
$ErrorActionPreference = 'Stop'
$fixture = Join-Path $Output ([Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $fixture | Out-Null
$src = Split-Path -Parent $PSScriptRoot
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$references = @('System.Windows.Forms.dll', 'System.Drawing.dll', 'System.Web.Extensions.dll',
    'System.Management.dll', 'System.IO.Compression.dll', 'System.IO.Compression.FileSystem.dll')
$files = Get-ChildItem -LiteralPath $src -Filter '*.cs' -Exclude 'ViCpuCompatibility.cs','ViRunner.cs' | Select-Object -ExpandProperty FullName
$exe = Join-Path $fixture 'NativeV2Harness.exe'
$controller = Join-Path $src 'Controller.png'
& $csc /nologo /target:exe /optimize+ /warnaserror+ /main:NativeV2Harness "/out:$exe" "/resource:$controller,Vi.Controller.png" ($references | ForEach-Object { "/reference:$_" }) $files (Join-Path $PSScriptRoot 'NativeV2Harness.cs')
if ($LASTEXITCODE -ne 0) { throw 'Native v2 harness build failed' }
Copy-Item -LiteralPath (Join-Path $src 'VI-Selected-Profile.ini') -Destination $fixture
$engine = Join-Path $fixture 'bin/engines/vi'
New-Item -ItemType Directory -Force $engine | Out-Null
$catalog = Join-Path (Split-Path -Parent (Split-Path -Parent $src)) 'catalog'
Copy-Item -LiteralPath (Join-Path $catalog 'settings-schema.json') -Destination $engine
Copy-Item -LiteralPath (Join-Path $catalog 'settings-keys.json') -Destination $engine
if ($FrameRateOnly) { & $exe '--frame-rate-only' }
else { & $exe }
if ($LASTEXITCODE -ne 0) { throw 'Native v2 launcher test failed' }
