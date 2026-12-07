param(
 [string]$Fxc="C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\fxc.exe",
 [string]$VcVars="H:\VisualStudio\Community\VC\Auxiliary\Build\vcvars64.bat",
 [string]$Out=(Join-Path $env:TEMP ("VI-FG-HISTORY-"+[guid]::NewGuid().ToString("N")))
)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$shader=Join-Path $root 'engine\crates\larp-gpu\src\shadfg.hlsl'
New-Item -ItemType Directory $Out|Out-Null
foreach($entry in @('clear_inputs','scene_cut','opaque')){
 & $Fxc /nologo /T cs_5_1 /E $entry /O3 /Fo "$Out\$entry.cso" $shader
 if($LASTEXITCODE){throw "Shader $entry compile failed"}
}
Copy-Item (Join-Path $PSScriptRoot 'ShadFgCompactHistoryWarpTest.cpp') "$Out\shader-test.cpp"
@('@echo off',('call "'+$VcVars+'"'),'if errorlevel 1 exit /b 1','cl /nologo /std:c++17 /EHsc /O2 shader-test.cpp /link d3d12.lib dxgi.lib /OUT:shader-test.exe','if errorlevel 1 exit /b 1','shader-test.exe')|Set-Content "$Out\test.cmd" -Encoding ASCII
Push-Location $Out
try{cmd /c test.cmd;if($LASTEXITCODE){throw 'WARP test failed'}}finally{Pop-Location}
