[CmdletBinding(SupportsShouldProcess=$true)]
param(
    [string]$TargetRoot = 'G:\GTA6.Xbox.v1.0.2.1',
    [string]$BackupRoot = 'C:\AI-Workspace\VI-VODKA-Migration\backups'
)
$ErrorActionPreference = 'Stop'
$OverlayRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$overlayFiles = @(
    'VI-Settings.exe','GTA-VI.exe','bin\VI-Runner.exe',
    'bin\engines\vodka\settings-schema.json','bin\engines\vodka\settings-keys.json','bin\engines\vodka\vodka.exe',
    'bin\engines\tequila\settings-schema.json','bin\engines\tequila\settings-keys.json','bin\engines\tequila\tequila.exe'
)
foreach ($rel in $overlayFiles) {
    if (!(Test-Path -LiteralPath (Join-Path $OverlayRoot $rel))) { throw "Overlay incomplete: $rel" }
}
$targetFiles = @(
    'vi-launcher.json'
)
foreach ($rel in $targetFiles) {
    if (!(Test-Path -LiteralPath (Join-Path $TargetRoot $rel))) { throw "Target is missing required existing runtime file: $rel" }
}
if (Get-Process -Name 'VI-Settings','GTA-VI','VI-Runner','VI-Engine','vodka','tequila','game_scarlett_master','Tequila-Launcher','VI-v','vi_t','VODKA-Launcher' -ErrorAction SilentlyContinue) {
    throw 'Close VI and all engine/game processes before installing.'
}
if (!$PSCmdlet.ShouldProcess($TargetRoot,'Install unified VI multi-engine launcher')) { return }
$backup = Join-Path $BackupRoot ('VI-MultiEngine-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Force -Path $backup | Out-Null
$backupItems = @(
    'VI-Settings.exe','GTA-VI.exe','bin\VI-Runner.exe',
    'bin\engines\vodka\settings-schema.json','bin\engines\vodka\settings-keys.json','bin\engines\vodka\vodka.exe',
    'bin\engines\tequila\settings-schema.json','bin\engines\tequila\settings-keys.json','bin\engines\tequila\tequila.exe',
    'vi-launcher.json'
)
foreach ($rel in $backupItems) {
    $src=Join-Path $TargetRoot $rel
    if (Test-Path -LiteralPath $src) {
        $dst=Join-Path $backup $rel
        New-Item -ItemType Directory -Force -Path (Split-Path $dst) | Out-Null
        Copy-Item -LiteralPath $src -Destination $dst -Force
    }
}
$standalone = Get-ChildItem (Join-Path $TargetRoot 'bin\engines') -Recurse -File -ErrorAction SilentlyContinue | Where-Object {
    $_.Name -match '^(Tequila-Launcher|VI-v|vi_t|VODKA-Launcher|vodka-launcher|tequila-launcher)\.exe$'
}
foreach ($file in $standalone) {
    $rel=$file.FullName.Substring($TargetRoot.Length).TrimStart('\')
    $dst=Join-Path $backup $rel
    New-Item -ItemType Directory -Force -Path (Split-Path $dst) | Out-Null
    Copy-Item -LiteralPath $file.FullName -Destination $dst -Force
}
Copy-Item (Join-Path $OverlayRoot 'VI-Settings.exe') $TargetRoot -Force
Copy-Item (Join-Path $OverlayRoot 'GTA-VI.exe') $TargetRoot -Force
Copy-Item (Join-Path $OverlayRoot 'bin\VI-Runner.exe') (Join-Path $TargetRoot 'bin') -Force
foreach ($engine in @('vodka','tequila')) { New-Item -ItemType Directory -Force -Path (Join-Path $TargetRoot ('bin\engines\'+$engine)) | Out-Null }
Copy-Item (Join-Path $OverlayRoot 'bin\engines\vodka\vodka.exe') (Join-Path $TargetRoot 'bin\engines\vodka') -Force
Copy-Item (Join-Path $OverlayRoot 'bin\engines\tequila\tequila.exe') (Join-Path $TargetRoot 'bin\engines\tequila') -Force
foreach ($engine in @('vodka','tequila')) {
    $src=Join-Path $OverlayRoot ('bin\engines\'+$engine)
    $dst=Join-Path $TargetRoot ('bin\engines\'+$engine)
    Copy-Item (Join-Path $src 'settings-schema.json') $dst -Force
    Copy-Item (Join-Path $src 'settings-keys.json') $dst -Force
}
Copy-Item (Join-Path $OverlayRoot 'vi-multi-engine-manifest.json') $TargetRoot -Force
Copy-Item (Join-Path $OverlayRoot 'README-MULTI-ENGINE-INTEGRATION.md') $TargetRoot -Force
foreach ($file in $standalone) { Remove-Item -LiteralPath $file.FullName -Force }
# Only VODKA and Tequila remain: earlier engines move into the backup.
foreach ($rel in @('bin\VI-Engine.exe','bin\runtimes')) {
    $src=Join-Path $TargetRoot $rel
    if (Test-Path -LiteralPath $src) {
        $dst=Join-Path $backup $rel
        New-Item -ItemType Directory -Force -Path (Split-Path $dst) | Out-Null
        Move-Item -LiteralPath $src -Destination $dst -Force
    }
}
$checks = @(
    'VI-Settings.exe','GTA-VI.exe','bin\VI-Runner.exe',
    'bin\engines\vodka\vodka.exe','bin\engines\tequila\tequila.exe',
    'bin\engines\vodka\settings-schema.json','bin\engines\tequila\settings-schema.json'
)
foreach ($rel in $checks) { if (!(Test-Path -LiteralPath (Join-Path $TargetRoot $rel))) { throw "Post-install check failed: $rel. Backup: $backup" } }
$expectedVodkaHash=(Get-FileHash (Join-Path $OverlayRoot 'bin\engines\vodka\vodka.exe') -Algorithm SHA256).Hash
$installedVodkaHash=(Get-FileHash (Join-Path $TargetRoot 'bin\engines\vodka\vodka.exe') -Algorithm SHA256).Hash
if ($installedVodkaHash -ne $expectedVodkaHash) { throw "VODKA binary hash mismatch after install. Backup: $backup" }
$expectedTequilaHash=(Get-FileHash (Join-Path $OverlayRoot 'bin\engines\tequila\tequila.exe') -Algorithm SHA256).Hash
$installedTequilaHash=(Get-FileHash (Join-Path $TargetRoot 'bin\engines\tequila\tequila.exe') -Algorithm SHA256).Hash
if ($installedTequilaHash -ne $expectedTequilaHash) { throw "Tequila binary hash mismatch after install. Backup: $backup" }
$settingsVersion=[Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $TargetRoot 'VI-Settings.exe')).FileVersion
$playVersion=[Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $TargetRoot 'GTA-VI.exe')).FileVersion
if ($settingsVersion -ne '1.2.7.16' -or $playVersion -ne '1.2.7.16') { throw "Wrong launcher versions ($settingsVersion / $playVersion). Backup: $backup" }
Write-Host "VI multi-engine launcher installed. Backup: $backup"
Write-Host 'Moved bin\VI-Engine.exe and bin\runtimes (if present) into the backup. Preserved vi-launcher.json, game files, data, saves, logs, caches and vendor DLLs. Replaced VODKA and Tequila executables with the tested local builds; prior executables are in the backup.'
Write-Host 'No game or engine was launched.'






