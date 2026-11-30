param([Parameter(Mandatory=$true)][int]$ProcessId,[Parameter(Mandatory=$true)][string]$Destination)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AqqumaIconInspection {
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr window,uint message,IntPtr wParam,IntPtr lParam);
  [DllImport("user32.dll",EntryPoint="GetClassLongPtrW")] public static extern IntPtr GetClassLongPtrW(IntPtr window,int index);
}
'@
$appProcess=Get-Process -Id $ProcessId
$handle=$appProcess.MainWindowHandle
if($handle -eq [IntPtr]::Zero){throw 'Native window not found'}
$iconHandle=[AqqumaIconInspection]::SendMessageW($handle,0x7f,[IntPtr]0,[IntPtr]0)
if($iconHandle -eq [IntPtr]::Zero){$iconHandle=[AqqumaIconInspection]::GetClassLongPtrW($handle,-34)}
if($iconHandle -eq [IntPtr]::Zero){throw 'Small window icon not found'}
$icon=[Drawing.Icon]::FromHandle($iconHandle)
$bitmap=$icon.ToBitmap()
$bitmap.Save($Destination,[Drawing.Imaging.ImageFormat]::Png)
$result=@{width=$bitmap.Width;height=$bitmap.Height;cornerAlpha=[int]$bitmap.GetPixel(0,0).A;windowIconPresent=$true}
$bitmap.Dispose()
$result | ConvertTo-Json -Compress
