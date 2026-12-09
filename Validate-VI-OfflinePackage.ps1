# Read-only integrity check for a Vi offline runtime. No downloads or process control.
# An optional report is written only outside the checked package directory.
[CmdletBinding()]
param(
    [string]$PackageRoot = $PSScriptRoot,
    [switch]$StrictPayload,
    [string]$ReportPath
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$viReportFull = $null

function Assert-ViNoReparse([string]$Target) {
    $viCursor = [IO.Path]::GetFullPath($Target)
    while ($viCursor) {
        $viItem = Get-Item -LiteralPath $viCursor -Force -ErrorAction SilentlyContinue
        if ($null -ne $viItem -and ($viItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Symbolic links and junctions are not allowed in a managed path: $viCursor"
        }
        $viParent = [IO.Path]::GetDirectoryName($viCursor)
        if ($viParent -eq $viCursor) { break }
        $viCursor = $viParent
    }
}

function Write-ViResult($Result) {
    $viJson = ConvertTo-Json -InputObject $Result -Depth 5
    if ($viReportFull) {
        $viParent = [IO.Path]::GetDirectoryName($viReportFull)
        [void][IO.Directory]::CreateDirectory($viParent)
        [IO.File]::WriteAllText($viReportFull, $viJson + [Environment]::NewLine, (New-Object Text.UTF8Encoding($false)))
    }
    Write-Output $viJson
}

try {
    $viRoot = [IO.Path]::GetFullPath($PackageRoot)
    $viVolumeRoot = [IO.Path]::GetPathRoot($viRoot)
    if ($viRoot.Length -gt $viVolumeRoot.Length) {
        $viRoot = $viRoot.TrimEnd([IO.Path]::DirectorySeparatorChar)
    }
    $viPrefix = $viRoot.TrimEnd([IO.Path]::DirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    Assert-ViNoReparse $viRoot
    if (-not [IO.Directory]::Exists($viRoot)) { throw "Package directory not found: $viRoot" }
    if ($ReportPath) {
        $viCandidate = [IO.Path]::GetFullPath($ReportPath)
        if ($viCandidate.Equals($viRoot, [StringComparison]::OrdinalIgnoreCase) -or
            $viCandidate.StartsWith($viPrefix, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'The optional report must be outside the package directory.'
        }
        Assert-ViNoReparse $viCandidate
        $viReportFull = $viCandidate
    }
    $viManifestPath = Join-Path $viRoot 'vi-package.json'
    Assert-ViNoReparse $viManifestPath
    $viRows = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($viManifestPath))
    if ($viRows -isnot [Array] -or $viRows.Count -eq 0) { throw 'vi-package.json must be a nonempty JSON array.' }
    $viNames = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
    $viTotal = [long]0
    foreach ($viRow in $viRows) {
        $viName = [string]$viRow.path
        if ([string]::IsNullOrWhiteSpace($viName) -or $viName -match '[\\:<>"|?*\x00]' -or $viName.StartsWith('/')) {
            throw "Unsafe manifest path: $viName"
        }
        $viParts = $viName.Split('/')
        foreach ($viPart in $viParts) {
            if ($viPart -in @('', '.', '..') -or $viPart.EndsWith('.') -or $viPart.EndsWith(' ') -or
                $viPart -match '^(?i:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)') {
                throw "Unsafe Windows path component: $viName"
            }
        }
        if (($viParts.Count -gt 1 -and $viParts[0] -ine 'bin') -or
            $viParts[0] -in @('data','saves','save','cache','storage','temp','logs','.git','.env','AppxManifest.xml','game.exe',
                              'vi-launcher.json','options.ini','game-dir.txt','vi-package.json')) {
            throw "A runtime manifest cannot own this protected or non-runtime path: $viName"
        }
        if (-not $viNames.Add($viName)) { throw "Duplicate case-insensitive manifest path: $viName" }
        if (($viRow.bytes -isnot [int] -and $viRow.bytes -isnot [long]) -or $viRow.bytes -lt 0 -or
            ([string]$viRow.sha256) -cnotmatch '^[0-9a-f]{64}$') {
            throw "Invalid size/SHA-256 record: $viName"
        }
        $viFull = [IO.Path]::GetFullPath((Join-Path $viRoot ($viName.Replace('/', [IO.Path]::DirectorySeparatorChar))))
        if (-not $viFull.StartsWith($viPrefix, [StringComparison]::OrdinalIgnoreCase)) {
            throw "Manifest path escapes package: $viName"
        }
        Assert-ViNoReparse $viFull
        $viFile = Get-Item -LiteralPath $viFull -Force
        if ($viFile.PSIsContainer -or $viFile.Length -ne [long]$viRow.bytes) { throw "Missing file or size mismatch: $viName" }
        $viHash = (Get-FileHash -LiteralPath $viFull -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($viHash -cne [string]$viRow.sha256) { throw "SHA-256 mismatch: $viName" }
        $viTotal += [long]$viRow.bytes
    }
    if ($StrictPayload) {
        $viStack = New-Object 'System.Collections.Generic.Stack[string]'
        $viStack.Push($viRoot)
        while ($viStack.Count -gt 0) {
            $viFolder = $viStack.Pop()
            foreach ($viItem in (Get-ChildItem -LiteralPath $viFolder -Force)) {
                if ($viItem.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                    throw "Unexpected symbolic link or junction in pristine payload: $($viItem.FullName)"
                }
                if ($viItem.PSIsContainer) { $viStack.Push($viItem.FullName); continue }
                $viRelative = $viItem.FullName.Substring($viPrefix.Length).Replace('\', '/')
                if ($viRelative -ine 'vi-package.json' -and -not $viNames.Contains($viRelative)) {
                    throw "Unlisted file in pristine payload: $viRelative"
                }
            }
        }
    }
    Write-ViResult ([ordered]@{
        status = 'passed'; managed_files = $viRows.Count; managed_bytes = $viTotal
        manifest_sha256 = (Get-FileHash -LiteralPath $viManifestPath -Algorithm SHA256).Hash.ToLowerInvariant()
        strict_payload = [bool]$StrictPayload; package_modified = $false
        user_files_modified = $false; runtime_downloads = $false
    })
    exit 0
} catch {
    Write-ViResult ([ordered]@{ status = 'failed'; reason = $_.Exception.Message; package_modified = $false })
    exit 1
}
