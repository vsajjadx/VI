param(
 [Parameter(Mandatory=$true)][string]$TargetDirectory,
 [string]$VisualStudioPath,
 [ValidateSet('x86-64','x86-64-v3')][string]$TargetCpu='x86-64',
 [switch]$Offline
)
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
$target=[IO.Path]::GetFullPath($TargetDirectory)
if(!$VisualStudioPath){
 $where=Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
 if(!(Test-Path $where)){throw 'Visual Studio Installer not found'}
 $VisualStudioPath=& $where -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
if(!$VisualStudioPath){throw 'Complete Visual Studio C++ installation not found'}
$vc=Join-Path $VisualStudioPath 'VC\Auxiliary\Build\vcvars64.bat'
if(!(Test-Path $vc)){throw 'MSVC environment missing'}
$dx=if($env:DXC){$env:DXC}else{Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe'}
if(!(Test-Path $dx)){throw 'DXC is missing; set DXC to an installed SDK compiler'}
foreach($n in @('CARGO_ENCODED_RUSTFLAGS','CARGO_BUILD_RUSTFLAGS','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','RUSTC','CFLAGS','CXXFLAGS','CL','_CL_')){Remove-Item "Env:$n" -ErrorAction SilentlyContinue}
$env:RUSTFLAGS="-C target-cpu=$TargetCpu"
$env:CARGO_TARGET_DIR=$target
$env:DXC=$dx
$env:CARGO_BUILD_JOBS='4'
$cfg=& rustc.exe +1.98.1 --print cfg --target x86_64-pc-windows-msvc -C "target-cpu=$TargetCpu"
if($LASTEXITCODE){throw 'Rust target query failed'}
$allowed=@('cmpxchg16b','fxsr','sse','sse2','sse3')
$features=@($cfg|Where-Object {$_ -match '^target_feature='}|ForEach-Object {$_.Split('"')[1]})
if($TargetCpu -eq 'x86-64' -and @($features|Where-Object {$_ -notin $allowed}).Count){throw "Unexpected portable target features: $features"}
New-Item -ItemType Directory -Force $target|Out-Null
$cfg|Set-Content -Encoding ASCII (Join-Path $target 'portable-target-cfg.txt')
$batch=Join-Path $target 'build-portable.cmd'
$offlineFlag=if($Offline){' --offline'}else{''}
$lines=@('@echo off',('call "'+$vc+'"'),'if errorlevel 1 exit /b 1',('cd /d "'+(Join-Path $root 'engine')+'"'),('cargo +1.98.1 build --release --locked --target x86_64-pc-windows-msvc -p vi --bin vi'+$offlineFlag),'exit /b %errorlevel%')
[IO.File]::WriteAllLines($batch,$lines,[Text.Encoding]::ASCII)
& cmd.exe /d /c $batch
if($LASTEXITCODE){throw "Portable build failed: $LASTEXITCODE"}
$exe=Join-Path $target 'x86_64-pc-windows-msvc\release\vi.exe'
if(!(Test-Path $exe)){throw 'Engine output not found'}
& $exe --version
if($LASTEXITCODE){throw 'Engine version smoke test failed'}
Get-FileHash $exe
