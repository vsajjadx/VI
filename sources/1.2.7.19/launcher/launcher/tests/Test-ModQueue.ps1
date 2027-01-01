param([string]$Output=(Join-Path $env:TEMP ('vi-mod-queue-'+[Guid]::NewGuid().ToString('N'))))
$ErrorActionPreference='Stop'
$src=Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Force $Output|Out-Null
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
& $csc /nologo /target:exe /define:VI_RUNNER /main:ModQueueHarness /warnaserror+ /reference:System.Windows.Forms.dll /reference:System.Drawing.dll "/out:$Output\ModQueueHarness.exe" "$src\ViRunner.cs" "$src\ViDialog.cs" "$src\ViRestart.cs" "$src\Version.cs" "$PSScriptRoot\ModQueueHarness.cs"
if($LASTEXITCODE){throw 'Queue harness compile failed'}
& "$Output\ModQueueHarness.exe"
if($LASTEXITCODE){throw 'Queue harness failed'}