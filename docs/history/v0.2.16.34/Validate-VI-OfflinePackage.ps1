param(
 [Parameter(Mandatory=$true)][string]$PackageRoot,
 [string]$TestRoot,
 [string]$PreviousPackageRoot,
 [switch]$RequireGameplay
)
$ErrorActionPreference='Stop'
function Fail([string]$s){throw "VI offline release gate: $s"}
function CountBook([string]$path,[string]$magic){
 $f=[IO.File]::OpenRead($path);$r=New-Object IO.BinaryReader($f);$count=0
 try{
  if([Text.Encoding]::ASCII.GetString($r.ReadBytes(8)) -ne $magic){Fail "Bad header $path"}
  while($f.Position -lt $f.Length){
   if($f.Length-$f.Position -lt 4){Fail "Torn length $path"}
   $n=$r.ReadUInt32();if(!$n -or $n -gt ($f.Length-$f.Position)){Fail "Torn record $path"}
   $f.Position+=$n;$count++
  };return $count
 }finally{$r.Dispose()}
}
$base=(Resolve-Path -LiteralPath $PackageRoot).Path
$rt=Join-Path $base 'VI-Runtime';$core=Join-Path $rt 'VI-Core';$off=Join-Path $rt 'VI-Offline';$seed=Join-Path $rt 'VI-CatalogSeed'
foreach($n in 'GTA-VI.exe','VI-Settings.exe','VI-Runtime\VI-Runner.exe','VI-Runtime\VI-CatalogScan.exe','VI-Runtime\VI-Core\VI-Engine.exe','VI-Runtime\vi-runtime.json','VI-Runtime\VI-Offline\manifest.json'){
 if(!(Test-Path -LiteralPath (Join-Path $base $n) -PathType Leaf)){Fail "Missing $n"}
}
$m=Get-Content (Join-Path $off 'manifest.json') -Raw|ConvertFrom-Json
if($m.Count -lt 322){Fail "Dependency floor 322 not met"}
$unique=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
foreach($entry in $m){
 $rel=[string]$entry.Path
 if(!$rel -or [IO.Path]::IsPathRooted($rel) -or $rel.Split([char[]]@([char]92,[char]47)) -contains '..' -or $rel -match '^[a-zA-Z]+:'){Fail "Invalid manifest path $rel"}
 if(!$unique.Add($rel)){Fail "Duplicate $rel"}
 foreach($dir in $core,$off){
  $file=Join-Path $dir $rel
  if(!(Test-Path -LiteralPath $file -PathType Leaf)){Fail "Missing $file"}
  if((Get-Item -LiteralPath $file).Length -ne $entry.Bytes -or (Get-FileHash -LiteralPath $file).Hash -ne $entry.SHA256){Fail "Hash/size mismatch $file"}
 }
}
foreach($n in 'SDL3.dll','D3D12\D3D12Core.dll','D3D12\d3d12SDKLayers.dll','dlss\nvngx_dlss.dll','dlss\nvngx_dlssg.dll','fsr\amd_fidelityfx_framegeneration_dx12.dll','fsr\amd_fidelityfx_loader_dx12.dll'){
 if(!$unique.Contains($n)){Fail "Required model or runtime absent: $n"}
}
foreach($n in 'created-pipelines.bin','full-title-index.tsv','game-sha256.txt','quad-pipelines.txt','required-live-hashes.txt','static-discovered-index.tsv','static-required-hashes.txt','title-files.txt','README.txt'){
 if(!(Test-Path -LiteralPath (Join-Path $seed $n) -PathType Leaf) -or (Get-Item -LiteralPath (Join-Path $seed $n)).Length -eq 0){Fail "Missing catalog $n"}
}
$recipes=CountBook (Join-Path $seed 'created-pipelines.bin') 'VICPSOS1'
$required=@(Get-Content (Join-Path $seed 'required-live-hashes.txt'))
$extra=@(Get-Content (Join-Path $seed 'static-required-hashes.txt'))
$index=@(Import-Csv (Join-Path $seed 'full-title-index.tsv') -Delimiter ([char]9))
$all=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
foreach($row in $index){if($row.hash_blake3 -notmatch '^[0-9a-f]{64}$' -or !$all.Add($row.hash_blake3)){Fail 'Invalid or duplicate full-index hash'}}
$used=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
foreach($hash in @($required)+@($extra)){
 if(!$all.Contains($hash) -or !$used.Add($hash)){Fail 'Missing or duplicate required/extra hash'}
}
if($used.Count -ne $all.Count -or $recipes -lt 83570 -or $required.Count -lt 19100 -or $all.Count -lt 25956){Fail "Catalog baseline decreased or incomplete"}
$bad=@(Get-ChildItem -LiteralPath $base -Recurse -Force -File|Where-Object {$_.Name -in 'game_scarlett_master.exe','created-shaders.bin','static-discovered-shaders.bin','vi-launcher.json' -or $_.Extension -in '.rpf','.ttpf','.xvd','.dmp' -or $_.FullName -match '\\(VI-Data|VI-Logs|VI-PipelineCache|saves|blobs)\\'})
if($bad.Count){Fail "Disallowed package contents: $($bad[0].FullName)"}
$manifest=Get-Content (Join-Path $rt 'vi-runtime.json') -Raw|ConvertFrom-Json
$engine=(Get-FileHash (Join-Path $core 'VI-Engine.exe')).Hash
if($manifest.EngineSHA256 -ne $engine){Fail 'Engine hash mismatch'}
"PACKAGE_PASS dependencies=$($m.Count) recipes=$recipes required=$($required.Count) discovered=$($extra.Count) unique=$($all.Count) engine=$engine"
if($PreviousPackageRoot){
 $oldSeed=Join-Path (Resolve-Path -LiteralPath $PreviousPackageRoot).Path 'VI-Runtime\VI-CatalogSeed'
 function RecordSet([string]$path){
  $set=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
  $sha=[Security.Cryptography.SHA256]::Create()
  $r=New-Object IO.BinaryReader([IO.File]::OpenRead($path))
  try{
   if([Text.Encoding]::ASCII.GetString($r.ReadBytes(8)) -ne 'VICPSOS1'){Fail 'Previous recipe book header'}
   while($r.BaseStream.Position -lt $r.BaseStream.Length){
    if($r.BaseStream.Length-$r.BaseStream.Position -lt 4){Fail 'Torn recipe length'}
    $n=$r.ReadUInt32();if(!$n -or $n -gt 67108864 -or $n -gt ($r.BaseStream.Length-$r.BaseStream.Position)){Fail 'Torn recipe record'}
    $b=$r.ReadBytes([int]$n)
    [void]$set.Add([Convert]::ToBase64String($sha.ComputeHash($b)))
   }
   return ,$set
  }finally{$r.Dispose();$sha.Dispose()}
 }
 $old=RecordSet (Join-Path $oldSeed 'created-pipelines.bin')
 $new=RecordSet (Join-Path $seed 'created-pipelines.bin')
 if(!$old.IsSubsetOf($new)){Fail 'Previous exact recipes not preserved'}
 $newQ=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
 foreach($q in Get-Content (Join-Path $seed 'quad-pipelines.txt')){[void]$newQ.Add($q.Trim())}
 foreach($q in Get-Content (Join-Path $oldSeed 'quad-pipelines.txt')){if(!$newQ.Contains($q.Trim())){Fail 'Previous variant key missing'}}
  $requiredSet=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase);foreach($h in $required){[void]$requiredSet.Add($h)};foreach($h in Get-Content (Join-Path $oldSeed 'required-live-hashes.txt')){if(!$requiredSet.Contains($h)){Fail 'Previous required shader missing'}}
 foreach($h in Get-Content (Join-Path $oldSeed 'static-required-hashes.txt')){if(!$used.Contains($h)){Fail 'Previous discovered shader missing'}}
 "MONOTONIC_PASS previous=$($old.Count) current=$($new.Count)"
}
if(!$RequireGameplay){return}
if(!$PreviousPackageRoot){Fail 'Previous approved package root required for non-regression check'}
if(!$TestRoot){Fail 'Firewall-isolated gameplay evidence required'}
$t=(Resolve-Path -LiteralPath $TestRoot).Path
$testEngine=Join-Path $t 'VI-Runtime\VI-Core\VI-Engine.exe'
if((Get-FileHash $testEngine).Hash -ne $engine){Fail 'Test engine differs from package'}
foreach($rel in 'GTA-VI.exe','VI-Settings.exe','VI-Runtime\VI-Runner.exe','VI-Runtime\VI-CatalogScan.exe','VI-Runtime\VI-Offline\manifest.json','VI-Runtime\VI-CatalogSeed\created-pipelines.bin','VI-Runtime\VI-CatalogSeed\required-live-hashes.txt','VI-Runtime\VI-CatalogSeed\static-required-hashes.txt'){
 if((Get-FileHash (Join-Path $t $rel)).Hash -ne (Get-FileHash (Join-Path $base $rel)).Hash){Fail "Tested package differs: $rel"}
}
$proof=Join-Path $t 'firewall-verification.txt'
if(!(Test-Path $proof) -or !(Get-Content $proof|Where-Object {$_ -like 'VERIFIED:*'})){Fail 'Firewall receipt missing'}
$rules=@(Get-NetFirewallRule -PolicyStore ActiveStore -ErrorAction Stop|Where-Object {$_.Action -eq 'Block' -and $_.Enabled -eq 'True' -and $_.Profile -eq 'Any'})
if(@(Get-NetFirewallProfile -PolicyStore ActiveStore|Where-Object Enabled -ne True).Count){Fail 'Firewall profile disabled'}
foreach($rel in 'GTA-VI.exe','VI-Settings.exe','VI-Runtime\VI-Runner.exe','VI-Runtime\VI-CatalogScan.exe','VI-Runtime\VI-Core\VI-Engine.exe'){
 $file=Join-Path $t $rel
 foreach($direction in 'Inbound','Outbound'){
  $match=@($rules|Where-Object Direction -eq $direction|Where-Object {($_|Get-NetFirewallApplicationFilter).Program -eq $file})
  if(!$match.Count){Fail "Missing effective firewall block $direction $file"}
 }
}
# Play now performs preparation and title launch inside the same engine process.
# Requiring an earlier separate precompile log would certify unrelated work.
$play=Get-ChildItem (Join-Path $t 'VI-Logs') -Filter 'vi-play-*.log' -File|Sort-Object LastWriteTime -Descending|Select-Object -First 1
if(!$play){Fail 'No combined preparation/gameplay log'}
$playLines=@(Get-Content $play.FullName|ForEach-Object {$_ -replace '\x1b\[[0-9;]*m',''})
function FindLine([string]$pattern,[int]$after){
 for($i=$after+1;$i -lt $playLines.Count;$i++){if($playLines[$i] -match $pattern){return $i}}
 Fail "Missing ordered startup receipt: $pattern"
}
$cacheAt=FindLine '^VI_PRESTART_CACHE loaded=\d+ compiled=\d+ written=\d+ pending=0 write_failed=0 no_blob=0$' -1
$resultAt=FindLine '^VI_PRESTART_RESULT total=\d+ ready=\d+ existing_failures=0 unexpected_failures=0 pending=0$' $cacheAt
if($playLines[$resultAt] -notmatch '^VI_PRESTART_RESULT total=(\d+) ready=(\d+) existing_failures=0 unexpected_failures=0 pending=0$' -or [long]$Matches[1] -ne [long]$Matches[2] -or [long]$Matches[1] -lt $recipes){Fail 'Complete PSO receipt missing'}
$total=[long]$Matches[1]
$readyAt=FindLine ("^VI_STARTUP_READY completed="+$total+" pending=0 ") $resultAt
$releaseAt=FindLine '^VI_PRESTART_RELEASE$' $readyAt
$ackAt=FindLine '^VI_PRESTART_UI_ACKNOWLEDGED$' $releaseAt
$titleAt=FindLine '^VI_TITLE_STARTED$' -1
$windowAt=FindLine '^VI_WINDOW_RELEASED$' $releaseAt
if($titleAt -gt $readyAt -or $windowAt -gt $ackAt){Fail 'Incorrect hidden-startup handoff order'}
if(@($playLines|Where-Object {$_ -eq 'VI_TITLE_STARTED'}).Count -ne 1){Fail 'Unexpected repeated title launch'}
if(@($playLines|Select-Object -Skip ($windowAt+1)|Where-Object {$_ -match '^VI_STARTUP_PROGRESS '}).Count){Fail 'Repeated startup preparation after presentation release'}
foreach($f in Get-ChildItem $seed -File){
 $local=Join-Path (Join-Path $t 'VI-Runtime\VI-CatalogSeed') $f.Name
 if(!(Test-Path -LiteralPath $local) -or (Get-FileHash $local).Hash -ne (Get-FileHash $f.FullName).Hash){Fail "Tested catalog differs: $($f.Name)"}
}
if($playLines -match 'device removed|DXGI_ERROR_DEVICE_REMOVED|panicked at|^Error:|^VI exit: -?\d*[1-9]\d*$'){Fail 'Game log contains an error'}
$world=Join-Path $t 'gameplay-verification.txt'
if(!(Test-Path $world) -or !(Get-Content $world|Where-Object {$_ -eq "EngineSHA256=$engine"}) -or !(Get-Content $world|Where-Object {$_ -eq 'WorldImage=PASS'}) -or !(Get-Content $world|Where-Object {$_ -eq 'Input=PASS'})){Fail 'Observed gameplay and input verification missing'}
'GAMEPLAY_GATE_PASS'