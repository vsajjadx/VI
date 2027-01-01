param([string]$Output = (Join-Path $env:TEMP ('vi-ingame-mod-tests-'+[Guid]::NewGuid().ToString('N'))))
$ErrorActionPreference='Stop'
$fixture=Join-Path $Output ([Guid]::NewGuid().ToString('N'))
New-Item -Path $fixture -ItemType Directory -Force|Out-Null
$src=Split-Path -Parent $PSScriptRoot
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$references=@('System.Windows.Forms.dll','System.Drawing.dll','System.Web.Extensions.dll','System.Management.dll','System.IO.Compression.dll','System.IO.Compression.FileSystem.dll')
$files=Get-ChildItem -LiteralPath $src -Filter '*.cs' -Exclude 'ViCpuCompatibility.cs','ViRunner.cs' | Select-Object -ExpandProperty FullName
$exe=Join-Path $fixture 'InGameModsHarness.exe'
$controller=Join-Path $src 'Controller.png'
& $csc /nologo /target:exe /optimize+ /warnaserror+ /main:InGameModsHarness "/out:$exe" "/resource:$controller,Vi.Controller.png" ($references|ForEach-Object{"/reference:$_"}) $files (Join-Path $PSScriptRoot 'InGameModsHarness.cs')
if($LASTEXITCODE){throw 'In-game Mods harness build failed'}
& $exe
if($LASTEXITCODE){throw 'In-game Mods harness failed'}
