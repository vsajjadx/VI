param([string]$Output=(Join-Path $PSScriptRoot 'output'))
$ErrorActionPreference='Stop'
$Icon=Join-Path $PSScriptRoot 'VI.ico'
if((Get-FileHash $Icon).Hash -ne (Get-FileHash (Join-Path $PSScriptRoot '..\engine\apps\larp\VI.ico')).Hash){throw 'Engine and Settings icon sources must match'}
New-Item -ItemType Directory -Force $Output,(Join-Path $Output 'bin')|Out-Null
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$common=@('/nologo','/target:winexe','/optimize+','/warnaserror+','/reference:System.Windows.Forms.dll','/reference:System.Drawing.dll','/reference:System.Web.Extensions.dll','/reference:System.Management.dll','/reference:System.IO.Compression.dll','/reference:System.IO.Compression.FileSystem.dll',"/win32icon:$Icon","/resource:$PSScriptRoot\Controller.png,VI.Controller.png")
$src=@('VisionLauncher.cs','VisionRuntime.cs','VisionControllerInput.cs','ViGameBooster.cs','ViPreparation.cs','Version.cs')|ForEach-Object {Join-Path $PSScriptRoot $_}
& $csc @common "/out:$Output\VI-Settings.exe" @src
if($LASTEXITCODE){throw 'Settings launcher compile failed'}
& $csc @common /define:DIRECT_PLAY "/out:$Output\GTA-VI.exe" @src
if($LASTEXITCODE){throw 'Play launcher compile failed'}
& $csc /nologo /target:winexe /optimize+ /warnaserror+ /reference:System.Windows.Forms.dll "/win32icon:$Icon" "/out:$Output\bin\VI-Runner.exe" "$PSScriptRoot\ViRunner.cs" "$PSScriptRoot\Version.cs"
if($LASTEXITCODE){throw 'Runner compile failed'}
