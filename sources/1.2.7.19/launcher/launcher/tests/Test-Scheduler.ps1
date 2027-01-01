param([string]$Output=(Join-Path $env:TEMP ('vi-scheduler-tests-'+[Guid]::NewGuid().ToString('N'))))
$ErrorActionPreference='Stop'
New-Item -ItemType Directory -Force $Output|Out-Null
$src=Split-Path -Parent $PSScriptRoot
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$common=@('/nologo','/optimize+','/warnaserror+','/reference:System.Windows.Forms.dll','/reference:System.Drawing.dll','/reference:System.Web.Extensions.dll','/reference:System.Management.dll','/reference:System.IO.Compression.dll','/reference:System.IO.Compression.FileSystem.dll')
$files=@('ViLauncher.cs','ViMods.cs','ViInGameMods.cs','ViRuntime.cs','ViMenyoo.cs','ViControllerInput.cs','ViCompatibility.cs','ViGameBooster.cs','ViPreparation.cs','ViDialog.cs','ViRestart.cs','Version.cs')|ForEach-Object {Join-Path $src $_}
$exe=Join-Path $Output 'SchedulerHarness.exe'
& $csc @common /target:exe /main:SchedulerHarness "/out:$exe" @files (Join-Path $PSScriptRoot 'SchedulerHarness.cs')
if($LASTEXITCODE -ne 0){throw 'Harness build failed'}
& $exe
if($LASTEXITCODE -ne 0){throw 'Scheduler test failed'}
