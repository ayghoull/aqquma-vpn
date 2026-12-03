$ErrorActionPreference='Stop'
$version=(Get-Content -LiteralPath 'package.json' -Raw | ConvertFrom-Json).version
$root=(Get-Location).Path
$stage=Join-Path $root 'release\portable-stage'
$app=Join-Path $stage 'AQQUMA VPN'
New-Item -ItemType Directory -Force -Path $app | Out-Null
$buildTarget=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{Join-Path $root 'src-tauri\target'}
Copy-Item -LiteralPath (Join-Path $buildTarget 'release\aqquma-vpn.exe') -Destination (Join-Path $app 'AQQUMA VPN.exe') -Force
Copy-Item -LiteralPath 'src-tauri\binaries\sing-box-x86_64-pc-windows-msvc.exe' -Destination (Join-Path $app 'sing-box.exe') -Force
Copy-Item -LiteralPath 'src-tauri\binaries\xray-x86_64-pc-windows-msvc.exe' -Destination (Join-Path $app 'xray.exe') -Force
Copy-Item -LiteralPath 'src-tauri\binaries\geodata' -Destination $app -Recurse -Force
foreach($file in @('CORE-LICENSE.txt','XRAY-LICENSE.txt','THIRD-PARTY-NOTICES.txt','GPL-3.0.txt','UPSTREAM.md')){Copy-Item -LiteralPath (Join-Path 'docs' $file) -Destination $app -Force}
New-Item -ItemType Directory -Force -Path (Join-Path $app 'source') | Out-Null
foreach($file in @('sing-box-1.14.6-source.tar.gz','xray-26.11.9-source.tar.gz')){Copy-Item -LiteralPath (Join-Path 'docs' $file) -Destination (Join-Path $app 'source') -Force}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive=Join-Path $root "release\AQQUMA-VPN-$version-Portable.zip"
if(Test-Path -LiteralPath $archive){throw 'Portable archive already exists'}
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$archive,[IO.Compression.CompressionLevel]::Optimal,$false)
