param([Parameter(Mandatory=$true)][int]$ProcessId)
$ErrorActionPreference='Stop'
$process = Get-CimInstance Win32_Process -Filter "ProcessId=$ProcessId"
if (-not $process -or $process.CommandLine -notmatch '(?:^|\s)--preview(?:\s|$)') {
  throw 'Only the isolated preview process is accepted'
}

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class PreviewTrayClick {
  delegate bool EnumCallback(IntPtr hwnd, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback callback, IntPtr data);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder name, int capacity);
  [DllImport("user32.dll", SetLastError = true)] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

  public static bool RightClick(uint previewId) {
    IntPtr target = IntPtr.Zero;
    EnumWindows((hwnd, data) => {
      uint pid;
      GetWindowThreadProcessId(hwnd, out pid);
      if (pid != previewId) return true;
      var name = new StringBuilder(128);
      GetClassName(hwnd, name, name.Capacity);
      if (name.ToString() != "tray_icon_app") return true;
      target = hwnd;
      return false;
    }, IntPtr.Zero);
    // tray-icon 0.27 uses Shell_NotifyIcon callback 6002 with WM_RBUTTONUP.
    return target != IntPtr.Zero && PostMessageW(target, 6002, IntPtr.Zero, new IntPtr(0x0205));
  }
}
'@
if (-not [PreviewTrayClick]::RightClick([uint32]$ProcessId)) {
  throw 'Unable to send the first tray event to the preview window'
}
