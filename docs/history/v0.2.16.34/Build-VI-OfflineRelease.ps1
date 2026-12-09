param(
 [Parameter(Mandatory=$true)][string]$PackageRoot,
 [Parameter(Mandatory=$true)][string]$PreviousPackageRoot,
 [Parameter(Mandatory=$true)][string]$TestRoot,
 [Parameter(Mandatory=$true)][string]$OutputZip
)
$ErrorActionPreference='Stop'
# No public upload is performed by this script.
# The same exact package must have passed the isolated gameplay gate.
& "$PSScriptRoot\Validate-VI-OfflinePackage.ps1" -PackageRoot $PackageRoot -PreviousPackageRoot $PreviousPackageRoot -TestRoot $TestRoot -RequireGameplay
if(Test-Path -LiteralPath $OutputZip){throw 'Use a new archive path; existing package preserved'}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$parent=Split-Path -Parent $OutputZip
if($parent){New-Item -ItemType Directory -Force $parent|Out-Null}
[IO.Compression.ZipFile]::CreateFromDirectory((Resolve-Path -LiteralPath $PackageRoot).Path,$OutputZip,[IO.Compression.CompressionLevel]::Optimal,$false)
Get-FileHash -LiteralPath $OutputZip