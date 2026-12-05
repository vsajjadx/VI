param([string]$Output=(Join-Path $PSScriptRoot 'output'), [string]$Icon=(Join-Path $PSScriptRoot 'VI.ico'))
$ErrorActionPreference='Stop'
New-Item -ItemType Directory -Force $Output,(Join-Path $Output 'VI-Runtime')|Out-Null
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$common=@('/nologo','/target:winexe','/optimize+','/warnaserror+','/reference:System.Windows.Forms.dll','/reference:System.Drawing.dll','/reference:System.Web.Extensions.dll','/reference:System.Management.dll',"/win32icon:$Icon","/resource:$PSScriptRoot\Controller.png,VI.Controller.png")
$src=@('VisionLauncher.cs','VisionRuntime.cs','VisionControllerInput.cs','Version.cs')|ForEach-Object {Join-Path $PSScriptRoot $_}
& $csc @common "/out:$Output\VI-Settings.exe" @src
if($LASTEXITCODE){throw 'Settings launcher compile failed'}
& $csc @common /define:DIRECT_PLAY "/out:$Output\GTA-VI.exe" @src
if($LASTEXITCODE){throw 'Play launcher compile failed'}
& $csc /nologo /target:winexe /optimize+ /warnaserror+ /reference:System.Windows.Forms.dll "/out:$Output\VI-Runtime\VI-Runner.exe" "$PSScriptRoot\ViRunner.cs"
if($LASTEXITCODE){throw 'Runner compile failed'}
