param(
 [Parameter(Mandatory=$true)][string]$PackageRoot,
 [Parameter(Mandatory=$true)][string]$OutputZip
)
$ErrorActionPreference='Stop'
# Package integrity and archiving only. Gameplay evidence is a separate release gate.
# This script never downloads components, changes personal files, or publishes.
$base=(Resolve-Path -LiteralPath $PackageRoot).Path.TrimEnd([char[]]@([char]92,[char]47))
if([IO.Path]::GetFileName($base) -cne 'VI'){throw 'PackageRoot must be the VI directory; the ZIP preserves its top-level VI/ folder'}
$output=[IO.Path]::GetFullPath($OutputZip)
$prefix=$base+[IO.Path]::DirectorySeparatorChar
if($output.StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)){throw 'Place the output archive outside the package directory'}
$report=$output+'.validation.json'
foreach($path in $output,$report){if(Test-Path -LiteralPath $path){throw "Use a new output path; existing file preserved: $path"}}
$parent=Split-Path -Parent $output
if($parent){New-Item -ItemType Directory -Force $parent|Out-Null}
& "$PSScriptRoot\Validate-VI-OfflinePackage.ps1" -PackageRoot $base -StrictPayload -ReportPath $report
if($LASTEXITCODE -ne 0){throw "Package validation failed with exit code $LASTEXITCODE; no archive was created"}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$temporary=$output+'.'+[Guid]::NewGuid().ToString('N')+'.partial'
try{
 [IO.Compression.ZipFile]::CreateFromDirectory($base,$temporary,[IO.Compression.CompressionLevel]::Optimal,$true)
 [IO.File]::Move($temporary,$output)
}finally{
 if(Test-Path -LiteralPath $temporary){Remove-Item -LiteralPath $temporary}
}
Get-FileHash -LiteralPath $output -Algorithm SHA256
