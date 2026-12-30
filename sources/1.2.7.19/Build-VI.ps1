param([string]$Output=(Join-Path $PSScriptRoot 'output'))
$ErrorActionPreference='Stop'
$Output=[IO.Path]::GetFullPath($Output)
Push-Location -LiteralPath (Join-Path $PSScriptRoot 'engine')
try {
    $target=if ($env:CARGO_TARGET_DIR) {[IO.Path]::GetFullPath($env:CARGO_TARGET_DIR)} else {Join-Path $PWD 'target'}
    cargo build --locked --release -p suspect --bin victory-suspect
    if ($LASTEXITCODE -ne 0) { throw 'VI build failed' }
    cargo test --locked -p suspect-game --lib
    if ($LASTEXITCODE -ne 0) { throw 'VI game tests failed' }
    $folder=Join-Path $Output 'bin\engines\vi'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    Copy-Item -LiteralPath (Join-Path $target 'release\victory-suspect.exe') -Destination (Join-Path $folder 'VI-RenderDX12.exe')
    Copy-Item -Path "$PSScriptRoot\catalog\*.json" -Destination $folder
} finally { Pop-Location }
& "$PSScriptRoot\launcher\launcher\Build-VI-Launchers.ps1" -Output $Output
