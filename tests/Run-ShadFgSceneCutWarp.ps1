# Requires a Visual Studio Developer PowerShell (cl.exe) and Windows SDK fxc.exe.
param([string]$Fxc="fxc.exe",[string]$Output=(Join-Path $env:TEMP ("VI-shadfg-warp-"+[guid]::NewGuid().ToString("N"))))
$ErrorActionPreference="Stop"
$root=Split-Path $PSScriptRoot -Parent
$shader=Join-Path $root "engine\crates\larp-gpu\src\shadfg.hlsl"
New-Item -ItemType Directory $Output | Out-Null
Push-Location $Output
try {
    foreach($entry in @("scene_cut","opaque")){
        & $Fxc /nologo /T cs_5_1 /E $entry /O3 /Fo "$entry.cso" $shader
        if($LASTEXITCODE){throw "Shader $entry failed"}
    }
    & cl.exe /nologo /EHsc /O2 /std:c++17 (Join-Path $PSScriptRoot "ShadFgSceneCutWarp.cpp") /link d3d12.lib dxgi.lib /out:ShadFgSceneCutWarp.exe
    if($LASTEXITCODE){throw "WARP build failed"}
    & .\ShadFgSceneCutWarp.exe
    if($LASTEXITCODE){throw "WARP test failed"}
} finally {Pop-Location}
