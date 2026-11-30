$ErrorActionPreference='Stop'
$projectRoot=Split-Path $PSScriptRoot -Parent
$lock=Get-Content -LiteralPath (Join-Path $projectRoot 'docs\xray-lock.json') -Raw | ConvertFrom-Json
$stage=Join-Path $projectRoot '.downloads\xray-26.11.9'
New-Item -ItemType Directory -Path $stage -Force | Out-Null
$archive=Join-Path $stage 'Xray-windows-64.zip'
Invoke-WebRequest -Uri $lock.archive -OutFile $archive
if((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLower() -ne $lock.archiveSha256){throw 'Xray archive checksum mismatch'}
$expanded=Join-Path $stage 'expanded'
Expand-Archive -LiteralPath $archive -DestinationPath $expanded -Force
$exe=Join-Path $expanded 'xray.exe'
if((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLower() -ne $lock.executableSha256){throw 'Xray executable checksum mismatch'}
Copy-Item -LiteralPath $exe -Destination (Join-Path $projectRoot 'src-tauri\binaries\xray-x86_64-pc-windows-msvc.exe') -Force
Copy-Item -LiteralPath (Join-Path $expanded 'LICENSE') -Destination (Join-Path $projectRoot 'docs\XRAY-LICENSE.txt') -Force
$source=Join-Path $projectRoot 'docs\xray-26.11.9-source.tar.gz'
Invoke-WebRequest -Uri $lock.source -OutFile $source
if((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLower() -ne $lock.sourceSha256){throw 'Xray source checksum mismatch'}
Write-Output 'Pinned Xray binary and matching sources verified.'
