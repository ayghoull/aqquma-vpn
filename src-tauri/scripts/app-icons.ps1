Add-Type -AssemblyName System.Drawing -ErrorAction SilentlyContinue
$iconCount=0
foreach($entry in $items){
  if($iconCount -ge 160){break}
  $icon=$null;$bitmap=$null;$stream=$null
  try {
    $icon=[Drawing.Icon]::ExtractAssociatedIcon($entry.path)
    if($icon){
      $bitmap=$icon.ToBitmap();$stream=[IO.MemoryStream]::new()
      $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
      $bytes=$stream.ToArray()
      if($bytes.Length -le 16000){$entry | Add-Member -NotePropertyName icon -NotePropertyValue ('data:image/png;base64,'+[Convert]::ToBase64String($bytes));$iconCount++}
    }
  } catch {} finally {if($stream){$stream.Dispose()};if($bitmap){$bitmap.Dispose()};if($icon){$icon.Dispose()}}
}
