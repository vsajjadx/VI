param([string]$Output=(Join-Path $env:TEMP ('vi-runner-drain-'+[Guid]::NewGuid().ToString('N'))))
$ErrorActionPreference='Stop'
$src=Split-Path -Parent $PSScriptRoot
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
New-Item -ItemType Directory -Force $Output|Out-Null
$helper=@"
using System;using System.Threading;
class Helper { static void Main(){ Console.WriteLine("inherited output"); Thread.Sleep(30000); } }
"@
$engine=@"
using System;using System.Diagnostics;using System.IO;using System.Threading;
class FakeEngine { static int Main(){var p=Process.Start(new ProcessStartInfo(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"PipeHelper.exe")){UseShellExecute=false,CreateNoWindow=true}); Console.WriteLine("PIPE_HELPER_PID "+p.Id); Thread.Sleep(300); return 0;} }
"@
[IO.File]::WriteAllText((Join-Path $Output 'Helper.cs'),$helper)
[IO.File]::WriteAllText((Join-Path $Output 'Engine.cs'),$engine)
& $csc /nologo /target:exe "/out:$Output\PipeHelper.exe" "$Output\Helper.cs"
if($LASTEXITCODE){throw 'helper compile failed'}
& $csc /nologo /target:exe "/out:$Output\FakeEngine.exe" "$Output\Engine.cs"
if($LASTEXITCODE){throw 'engine compile failed'}
& $csc /nologo /target:winexe /define:VI_RUNNER /optimize+ /warnaserror+ /reference:System.Windows.Forms.dll /reference:System.Drawing.dll "/out:$Output\VI-Runner.exe" "$src\ViRunner.cs" "$src\ViDialog.cs" "$src\ViRestart.cs" "$src\Version.cs"
if($LASTEXITCODE){throw 'runner compile failed'}
# Check the actual separately built runner, not the launcher compilation.
$assembly=[Reflection.Assembly]::LoadFile((Join-Path $Output 'VI-Runner.exe'))
$method=$assembly.GetType('ViRunner').GetMethod('ShouldReportExit',[Reflection.BindingFlags]'Static,NonPublic')
if(!$method){throw 'runner gate method not found'}
foreach($case in @(
 @($true,$true,$false,$false,$false),
 @($true,$true,$true,$false,$true),
 @($true,$false,$false,$false,$true),
 @($true,$false,$false,$true,$false)
)){
 $actual=$method.Invoke($null,[object[]]@($case[0],$case[1],$case[2],$case[3]))
 if($actual -ne $case[4]){throw 'incorrect runner exit reporting gate'}
}
'PASS runner exit reporting and discovery gates.'

$prior=$env:VI_MOD_ACTIVE
$p=$null;$child=$null
try{
 $env:VI_MOD_ACTIVE='0'*209+'1'
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $p=Start-Process -FilePath "$Output\VI-Runner.exe" -ArgumentList @('"'+("$Output\FakeEngine.exe")+'"','"'+("$Output\out.log")+'"','run') -WindowStyle Hidden -PassThru
 if(!$p.WaitForExit(12000)){throw 'non-Glass runner hung on inherited output pipe'}
 $log=Get-Content -LiteralPath "$Output\out.log" -Raw
 if($p.ExitCode -ne 0 -or $log -notmatch 'VI exit: 0' -or $log -notmatch 'bounded stdout drain after title exit'){throw $log}
 $m=[regex]::Match($log,'PIPE_HELPER_PID (\d+)');if(!$m.Success){throw 'test helper unavailable'}
 $child=Get-Process -Id ([int]$m.Groups[1].Value) -ErrorAction Stop
 if($child.Path -ne "$Output\PipeHelper.exe"){throw 'test PID mismatch'}
 if($child.HasExited){throw 'unrelated child not preserved'}
 "PASS non-Glass runner exits in $([math]::Round($timer.Elapsed.TotalSeconds,2)) seconds with inherited pipes; helper remains alive."
}finally{
 $env:VI_MOD_ACTIVE=$prior
 if($child -and !$child.HasExited -and $child.Path -eq "$Output\PipeHelper.exe"){Stop-Process -Id $child.Id -ErrorAction SilentlyContinue}
 if($p -and !$p.HasExited -and $p.Path -eq "$Output\VI-Runner.exe"){Stop-Process -Id $p.Id -ErrorAction SilentlyContinue}
}
