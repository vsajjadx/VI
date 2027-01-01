param([string]$Output=(Join-Path $env:TEMP ('vi-glass-cleanup-'+[Guid]::NewGuid().ToString('N'))))
$ErrorActionPreference='Stop'
$src=Split-Path -Parent $PSScriptRoot
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$folder=Join-Path $Output 'car-screen'
New-Item -ItemType Directory -Force $Output,$folder,(Join-Path $folder 'scrcpy'),(Join-Path $Output 'external')|Out-Null
$helper=@"
using System;using System.Threading;
class FakeHelper {static void Main(){Console.WriteLine("mock helper");Thread.Sleep(60000);}}
"@
$engine=@"
using System;using System.Diagnostics;using System.IO;using System.Threading;
class FakeEngine {
 static int Main(){
  foreach(string path in new[]{"car-screen/car-screen.exe","car-screen/scrcpy/adb.exe","external/adb.exe"}) {
   var p=Process.Start(new ProcessStartInfo(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,path)){UseShellExecute=false,CreateNoWindow=true});
   Console.WriteLine(path+" PID "+p.Id);
  }
  Thread.Sleep(450);return 0;
 }
}
"@
[IO.File]::WriteAllText((Join-Path $Output 'Helper.cs'),$helper)
[IO.File]::WriteAllText((Join-Path $Output 'Engine.cs'),$engine)
& $csc /nologo /target:exe "/out:$folder\car-screen.exe" "$Output\Helper.cs"
if($LASTEXITCODE){throw 'fake helper compile failed'}
Copy-Item -LiteralPath "$folder\car-screen.exe" -Destination "$folder\scrcpy\adb.exe"
Copy-Item -LiteralPath "$folder\car-screen.exe" -Destination "$Output\external\adb.exe"
& $csc /nologo /target:exe "/out:$Output\FakeEngine.exe" "$Output\Engine.cs"
if($LASTEXITCODE){throw 'fake engine compile failed'}
& $csc /nologo /target:winexe /define:VI_RUNNER /optimize+ /warnaserror+ /reference:System.Windows.Forms.dll /reference:System.Drawing.dll "/out:$Output\VI-Runner.exe" "$src\ViRunner.cs" "$src\ViDialog.cs" "$src\ViRestart.cs" "$src\Version.cs"
if($LASTEXITCODE){throw 'runner compile failed'}
$prior=$env:VI_MOD_ACTIVE
$before=Start-Process -FilePath "$folder\scrcpy\adb.exe" -PassThru -WindowStyle Hidden
$other=$null
try {
 $env:VI_MOD_ACTIVE=('0'*112)+'1'+('0'*87) # Exercise a future catalog larger than 120.
 $p=Start-Process -FilePath "$Output\VI-Runner.exe" -ArgumentList @('"'+"$Output\FakeEngine.exe"+'"','"'+"$Output\out.log"+'"','run') -PassThru -WindowStyle Hidden
 if(!$p.WaitForExit(16000)){throw 'runner hung on inherited child pipes'}
 $log=Get-Content -LiteralPath "$Output\out.log" -Raw
 if($p.ExitCode -ne 0 -or !$log.Contains('VI exit: 0') -or !$log.Contains("closed this game's detached ADB")){throw $log}
 $ids=@{}
 foreach($m in [regex]::Matches($log,'(?m)^(car-screen/car-screen.exe|car-screen/scrcpy/adb.exe|external/adb.exe) PID (\d+)')){
  $ids[$m.Groups[1].Value]=[int]$m.Groups[2].Value
 }
 if($ids.Count -ne 3){throw 'fixture did not launch all three children'}
 if(Get-Process -Id $ids['car-screen/car-screen.exe'] -ErrorAction SilentlyContinue){throw 'owned helper survived'}
 if(Get-Process -Id $ids['car-screen/scrcpy/adb.exe'] -ErrorAction SilentlyContinue){throw 'owned detached ADB survived'}
 $other=Get-Process -Id $ids['external/adb.exe'] -ErrorAction Stop
 if($before.HasExited -or $other.HasExited){throw 'unrelated ADB was closed'}
 Write-Host 'PASS: game-owned helper and detached ADB closed, unrelated and pre-existing ADB processes retained, mod count 200.'
} finally {
 $env:VI_MOD_ACTIVE=$prior
 if(!$before.HasExited){$before.Kill();$before.WaitForExit()}
 if($other -and !$other.HasExited){$other.Kill();$other.WaitForExit()}
}