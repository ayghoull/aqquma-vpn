$ErrorActionPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$items=[System.Collections.Generic.List[object]]::new()
$locations=@('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*')
Get-ItemProperty $locations | ForEach-Object {
  if($_.DisplayName -and $_.DisplayIcon){
    $binary=[Environment]::ExpandEnvironmentVariables([string]$_.DisplayIcon).Trim()
    if($binary -match '^"([^"]+\.exe)"'){$binary=$Matches[1]}
    elseif($binary -match '^(.+?\.exe)(?:,\s*-?\d+)?$'){$binary=$Matches[1]}
    if($binary.EndsWith('.exe',[StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $binary -PathType Leaf)){
      $items.Add([pscustomobject]@{name=[string]$_.DisplayName;path=$binary;source='installed'})
    }
  }
}
$shell=New-Object -ComObject WScript.Shell
$menus=@([Environment]::GetFolderPath('CommonStartMenu'),[Environment]::GetFolderPath('StartMenu'))
Get-ChildItem -LiteralPath $menus -Filter '*.lnk' -Recurse -File | Select-Object -First 1200 | ForEach-Object {
  $link=$shell.CreateShortcut($_.FullName)
  $binary=[Environment]::ExpandEnvironmentVariables([string]$link.TargetPath)
  if($binary.EndsWith('.exe',[StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $binary -PathType Leaf) -and $_.BaseName -notmatch '(?i)uninstall|удалени'){
    $items.Add([pscustomobject]@{name=$_.BaseName;path=$binary;source='installed'})
  }
}
ConvertTo-Json -InputObject @($items | Sort-Object path -Unique | Select-Object -First 1024) -Depth 3 -Compress
