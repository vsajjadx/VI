# Developer check for a staged VI package. Does not start VI or use a game directory.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$PackageRoot,
    [string]$Dxc = "$([Environment]::GetFolderPath('ProgramFilesX86'))\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe"
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $PackageRoot).Path
$identity = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'SOURCE-IDENTITY.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$origin = Get-Content -LiteralPath (Join-Path $root 'VI-Engine-Origin.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$engine = Join-Path $root 'bin\VI-Engine.exe'
$compiler = (Get-Command -Name $Dxc -CommandType Application -ErrorAction Stop).Source
$engineHash = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.ToLowerInvariant()
if ($engineHash -cne $identity.engine_sha256 -or $engineHash -cne $origin.engine_sha256 -or
    $origin.engine_source_tree -cne $identity.engine_source_tree -or
    $origin.distribution_version -cne $identity.distribution_version) {
    throw 'The packaged VI engine does not match this source snapshot.'
}
$work = Join-Path ([IO.Path]::GetTempPath()) ('VI-shader-check-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($work)
try {
    foreach ($id in '0873f80dd84a3c5c','32ed072b9f845048') {
        $inputFile = Join-Path $PSScriptRoot "engine\shaders\replace\$id.compute.hlsl"
        $compiled = Join-Path $work "$id.compute.dxil"
        $shipped = Join-Path $root "bin\shader-replace\$id.compute.dxil"
        & $compiler -nologo -T cs_6_6 -E main -HV 2021 -O3 -Qstrip_reflect $inputFile -Fo $compiled
        if ($LASTEXITCODE -ne 0) { throw "Compilation failed for $id" }
        $hash = (Get-FileHash -LiteralPath $compiled -Algorithm SHA256).Hash
        if ($hash -cne (Get-FileHash -LiteralPath $shipped -Algorithm SHA256).Hash) {
            throw "The shader $id differs from the pinned SDK output."
        }
        [pscustomobject]@{ Shader=$id; SHA256=$hash.ToLowerInvariant(); Version=$identity.distribution_version }
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force
}
