# Drives the real program with injected keys and a recorded voice, into a text box of its own.
param([string]$Exe = "$PSScriptRoot\..\dist\Dictado\Dictado.exe", [string]$Wav, [double]$Seconds, [string]$Shot)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class K {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte sc, uint f, UIntPtr x);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct L { public uint n; public uint t; } [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref L l);
  public static int Idle() { var l = new L(); l.n = 8; GetLastInputInfo(ref l); return Environment.TickCount - (int)l.t; }
}
'@
[void][K]::SetProcessDPIAware()
$env:DICTADO_TEST_WAV = $Wav
# Not while somebody is typing
$e = [Diagnostics.Stopwatch]::StartNew(); while ([K]::Idle() -lt 4000) { if ($e.Elapsed.TotalSeconds -gt 75) { 'PC in use: not run'; exit 3 }; Start-Sleep -Milliseconds 200 }
if (Get-Process dictado -ErrorAction SilentlyContinue) { 'quit Dictado first'; exit 4 }
$app = Start-Process $Exe -ArgumentList '--background' -PassThru
$f = New-Object Windows.Forms.Form -Property @{ Text = 'Dictado test'; TopMost = $true; Width = 900; Height = 420; StartPosition = 'Manual'; BackColor = 'SteelBlue' }
$t = New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill' }
$a = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea; $f.Location = New-Object Drawing.Point ([int]($a.Left + $a.Width / 2 - 450)), ($a.Bottom - 420)
$t.Dock = 'Top'; $t.Height = 150; $f.Controls.Add($t); $f.Show(); $f.Activate(); [void]$t.Focus()
function Pump($s) { $e = [Diagnostics.Stopwatch]::StartNew(); while ($e.Elapsed.TotalSeconds -lt $s) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 5 } }
function Key($vk, $down) {
  if ($down -and [K]::GetForegroundWindow() -ne $f.Handle) { throw 'another window has the focus: test aborted' }
  $x = 0; if ($vk -eq 0x5B) { $x = 1 }; if (-not $down) { $x = $x -bor 2 }
  [K]::keybd_event($vk, 0, $x, [UIntPtr]::Zero); Pump 0.04
}
function Await($what) {
  $n = $t.TextLength; $e = [Diagnostics.Stopwatch]::StartNew()
  while ($t.TextLength -eq $n -and $e.Elapsed.TotalSeconds -lt 6) { Pump 0.01 }
  "$what : $($e.ElapsedMilliseconds) ms -> [$($t.Text.Substring($n))]"; Pump 1
}
$clip = [Windows.Forms.Clipboard]::GetText(); $C = 0xA2; $W = 0x5B; $S = 0x20
try {
  Pump 1.5; foreach ($i in 1..5) { if ([K]::GetForegroundWindow() -eq $f.Handle) { break }; $f.WindowState = 'Minimized'; $f.WindowState = 'Normal'; $f.Activate(); [void][K]::SetForegroundWindow($f.Handle); Pump 0.2 }; [void]$t.Focus()
  $cpu = $app.TotalProcessorTime.TotalSeconds; Key $C 1; Key $W 1
  $n = if ($Shot) { 8 } else { 1 }
  foreach ($i in 1..$n) {
    Pump ($Seconds / $n)
    if ($Shot) { $b = New-Object Drawing.Bitmap 700, 190; $g = [Drawing.Graphics]::FromImage($b)
      $g.CopyFromScreen([int]($a.Left + $a.Width / 2 - 350), $a.Bottom - 190, 0, 0, $b.Size); $b.Save("$Shot$i.png") }
  }
  $app.Refresh(); "CPU while talking: $([math]::Round(($app.TotalProcessorTime.TotalSeconds - $cpu) / $Seconds * 25, 1)) % of the PC (4 cores)"
  Key $W 0; Key $C 0; Await 'hold'
  "focus kept: $([K]::GetForegroundWindow() -eq $f.Handle)"
  Key $C 1; Key $W 1; Key $S 1; Key $S 0; Key $W 0; Key $C 0; Pump $Seconds
  Key $C 1; Key $W 1; Key $S 1; Key $S 0; Key $W 0; Key $C 0; Await 'hands-free'
  $n = $t.TextLength
  Key $C 1; Key $W 1; Key $S 1; Key $S 0; Key $W 0; Key $C 0; Pump 1; Key 0x1B 1; Key 0x1B 0; Pump 1.5
  "cancelled writes nothing: $($t.TextLength -eq $n)"
  "clipboard given back: $([Windows.Forms.Clipboard]::GetText() -ceq $clip)"
  $app.Refresh(); "RAM $([int]($app.WorkingSet64/1MB)) MB, private $([int]($app.PrivateMemorySize64/1MB)) MB, CPU so far $([math]::Round($app.TotalProcessorTime.TotalSeconds,1)) s"
} finally { foreach ($k in $S, $W, $C) { [K]::keybd_event($k, 0, $(if ($k -eq $W) { 3 } else { 2 }), [UIntPtr]::Zero) }; $f.Close(); Stop-Process $app }
