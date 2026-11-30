$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$stage=Join-Path $root '.downloads'
New-Item -ItemType Directory -Force $stage | Out-Null
$zip=Join-Path $stage 'sing-box-1.14.6.zip'
Invoke-WebRequest 'https://github.com/SagerNet/sing-box/releases/download/v1.14.6/sing-box-1.14.6-windows-amd64.zip' -OutFile $zip
if((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower() -ne 'c298c9c295d320ac838aa284a36121cd6f1450feb6768b56fa4ed59f0d24517b'){throw 'sing-box SHA256 mismatch'}
Expand-Archive -LiteralPath $zip -DestinationPath $stage -Force
$bin=Join-Path $root 'src-tauri\binaries'
New-Item -ItemType Directory -Force $bin | Out-Null
Copy-Item -LiteralPath (Join-Path $stage 'sing-box-1.14.6-windows-amd64\sing-box.exe') -Destination (Join-Path $bin 'sing-box-x86_64-pc-windows-msvc.exe') -Force
Copy-Item -LiteralPath (Join-Path $stage 'sing-box-1.14.6-windows-amd64\LICENSE') -Destination (Join-Path $root 'docs\CORE-LICENSE.txt') -Force
$geodata=Join-Path $bin 'geodata'
New-Item -ItemType Directory -Force $geodata | Out-Null
$lock=Get-Content -LiteralPath (Join-Path $root 'docs\geodata-lock.json') -Raw | ConvertFrom-Json
foreach($file in $lock){
  $target=Join-Path $geodata $file.name
  Invoke-WebRequest $file.url -OutFile $target
  if((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLower() -ne $file.sha256){throw "Geodata hash mismatch: $($file.name)"}
}
Write-Output 'Pinned sing-box and geodata verified.'
& (Join-Path $PSScriptRoot 'download-xray.ps1')
