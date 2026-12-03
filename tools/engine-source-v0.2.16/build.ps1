[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Source,
    [string]$Dxc,
    [string]$Profile,
    [switch]$CheckOnly
)

$ErrorActionPreference = 'Stop'
$tree = (Resolve-Path -LiteralPath $Source).Path
if (!(Test-Path -LiteralPath (Join-Path $tree '.victory-root') -PathType Leaf)) {
    throw 'Select the engine tree created by prepare.py.'
}
if (!$Dxc) {
    $Dxc = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe'
}
$dxcPath = (Resolve-Path -LiteralPath $Dxc).Path
$flags = @('-C', 'target-cpu=alderlake')
if ($Profile) {
    $profilePath = (Resolve-Path -LiteralPath $Profile).Path
    $flags += @('-C', "profile-use=$profilePath")
}
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$previousDxc = $env:VI_CARD_COMPARE_WAVE_DXC
Push-Location -LiteralPath $tree
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $env:VI_CARD_COMPARE_WAVE_DXC = $dxcPath
    $action = if ($CheckOnly) { 'check' } else { 'build' }
    & cargo '+1.98.1' $action '--release' '--locked' '-p' 'victory' '--target' 'x86_64-pc-windows-msvc'
    if ($LASTEXITCODE -ne 0) { throw "Cargo exited with code $LASTEXITCODE" }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    $env:VI_CARD_COMPARE_WAVE_DXC = $previousDxc
    Pop-Location
}
