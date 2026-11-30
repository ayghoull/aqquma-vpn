$ErrorActionPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$items=@(Get-Process | ForEach-Object {
  $binary=$_.Path
  if($binary -and $binary.EndsWith('.exe',[StringComparison]::OrdinalIgnoreCase)){
    $label=$_.MainWindowTitle
    if(-not $label){$label=$_.FileVersionInfo.FileDescription}
    if(-not $label){$label=$_.ProcessName}
    [pscustomobject]@{name=[string]$label;path=[string]$binary;source='running'}
  }
} | Sort-Object path -Unique | Select-Object -First 1024)
ConvertTo-Json -InputObject @($items) -Depth 3 -Compress
