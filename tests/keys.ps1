# Plays key sequences into a window of its own and shows what Dictado saw. Quit Dictado first.
param([string]$Exe, [string]$Wav, [string[]]$Scripts)
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System; using System.Runtime.InteropServices; public static class K { [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte sc, uint f, UIntPtr x); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct L { public uint n; public uint t; } [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref L l);
  public static int Idle() { var l = new L(); l.n = 8; GetLastInputInfo(ref l); return Environment.TickCount - (int)l.t; } }'
# Not while somebody is typing
$e = [Diagnostics.Stopwatch]::StartNew(); while ([K]::Idle() -lt 4000) { if ($e.Elapsed.TotalSeconds -gt 75) { 'PC in use: not run'; exit 3 }; Start-Sleep -Milliseconds 200 }
if (Get-Process dictado -ErrorAction SilentlyContinue) { 'quit Dictado first'; exit 4 }
$env:DICTADO_TEST_WAV = $Wav; $env:DICTADO_TRACE = '1'
$log = Join-Path (Split-Path $Exe) 'dictado.log'
$app = Start-Process $Exe -ArgumentList '--background' -PassThru
$f = New-Object Windows.Forms.Form -Property @{ Text = 'Dictado test'; TopMost = $true; Width = 500; Height = 150; StartPosition = 'CenterScreen' }
$t = New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill' }
$f.Controls.Add($t); $f.Show(); $f.Activate(); [void]$t.Focus()
function Pump($ms) { $e = [Diagnostics.Stopwatch]::StartNew(); do { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 2 } while ($e.ElapsedMilliseconds -lt $ms) }
$keys = @{ c = 0xA2; w = 0x5B; s = 0x20; r = 0xA3; e = 0x1B; x = 0x27 }
function Key($k, $down) { $x = 0; if ('wrx'.Contains($k)) { $x = 1 }; if (-not $down) { $x = $x -bor 2 }; [K]::keybd_event($keys[$k], 0, $x, [UIntPtr]::Zero) }
try {
  Pump 1500; foreach ($i in 1..5) { if ([K]::GetForegroundWindow() -eq $f.Handle) { break }; $f.WindowState = 'Minimized'; $f.WindowState = 'Normal'; $f.Activate(); [void][K]::SetForegroundWindow($f.Handle); Pump 200 }
  foreach ($s in $Scripts) {
    Key "e" $true; Pump 20; Key "e" $false; Pump 300; if (Test-Path $log) { Clear-Content $log }; $t.Text = ''
    foreach ($p in $s.Split(' ')) {
      if ($p -match '^\d+$') { Pump ([int]$p); continue }
      if ($p[0] -eq '+' -and [K]::GetForegroundWindow() -ne $f.Handle) { throw 'another window has the focus: test aborted' }
      Key ([string]$p[1]) ($p[0] -eq '+'); Pump 15
    }
    Pump 1600; "#### $s"; Get-Content $log | ForEach-Object { $_ -replace '^\d+ ', '' }; "text box: [$($t.Text)]"
  }
} finally { foreach ($k in 's', 'r', 'w', 'c') { Key $k $false }; $f.Close(); Stop-Process $app }
