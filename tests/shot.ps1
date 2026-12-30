# Pictures of the window of a copy of Dictado (never of another one that is open). Overwrites its settings.txt.
param([string]$Exe, [string]$Out, [string[]]$Uis = @('es'), [switch]$Settings, [int]$Scroll = 0, [int]$Height = 0)
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public static class S { public struct R { public int l,t,r,b; } [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f); [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][S]::SetProcessDPIAware(); $cfg = Join-Path (Split-Path $Exe) 'settings.txt'
foreach ($u in $Uis) {
  "dictate=es,en,de`ninterface=$u" | Set-Content $cfg -Encoding ascii
  $a = @('--window'); if ($Settings) { $a += 'settings' }
  $p = Start-Process $Exe -ArgumentList $a -PassThru; $h = [IntPtr]::Zero
  foreach ($i in 1..40) { $p.Refresh(); $h = $p.MainWindowHandle; if ($h -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 100 }
  if ($h -eq [IntPtr]::Zero) { throw 'no window' }
  $r = New-Object S+R; [void][S]::GetWindowRect($h, [ref]$r)
  if ($Height) { [void][S]::SetWindowPos($h, [IntPtr]::Zero, $r.l, 0, $r.r - $r.l, $Height, 0x14); [void][S]::GetWindowRect($h, [ref]$r) }
  Start-Sleep -Milliseconds 400
  if ($Scroll) { [void][S]::SendMessage($h, 0x20A, [IntPtr](-$Scroll * 65536), [IntPtr]::Zero); Start-Sleep -Milliseconds 700 }
  $b = New-Object Drawing.Bitmap ($r.r - $r.l), ($r.b - $r.t); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [void][S]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $b.Save("$Out$u.png")
  $p.Refresh(); "$u $($r.r - $r.l)x$($r.b - $r.t), RAM $([int]($p.WorkingSet64/1MB)) MB"
  [void][S]::SendMessage($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); if (-not $p.WaitForExit(2000)) { 'did not close'; Stop-Process $p }
}
