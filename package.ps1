# Builds dist\Dictado: the program with its icon, the base models, and with -Zip the download.
param([switch]$Zip)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; Set-Location $PSScriptRoot
# no paths of this PC inside the program
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
cargo build --release; if ($LASTEXITCODE) { exit 1 }
$out = "$PSScriptRoot\dist\Dictado"; New-Item -ItemType Directory -Force "$out\models" | Out-Null
Copy-Item target\release\dictado.exe "$out\Dictado.exe" -Force
Copy-Item LICENSE, NOTICE "$out\" -Force

# the icon goes in afterwards, so that no resource compiler is needed
Add-Type @'
using System; using System.IO; using System.Runtime.InteropServices;
public static class Icon {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr BeginUpdateResource(string f, bool clear);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateResource(IntPtr h, IntPtr type, IntPtr name, ushort lang, byte[] d, uint n);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool EndUpdateResource(IntPtr h, bool discard);
  public static void Set(string exe, string ico) {
    var b = File.ReadAllBytes(ico); int n = BitConverter.ToUInt16(b, 4);
    var group = new MemoryStream(); group.Write(b, 0, 6);
    var h = BeginUpdateResource(exe, false); bool ok = h != IntPtr.Zero;
    for (int i = 0; i < n; i++) {
      int e = 6 + 16 * i, size = BitConverter.ToInt32(b, e + 8); var img = new byte[size];
      Array.Copy(b, BitConverter.ToInt32(b, e + 12), img, 0, size);
      group.Write(b, e, 12); group.Write(BitConverter.GetBytes((ushort)(i + 1)), 0, 2);
      ok &= UpdateResource(h, (IntPtr)3, (IntPtr)(i + 1), 0, img, (uint)size);
    }
    ok &= UpdateResource(h, (IntPtr)14, (IntPtr)1, 0, group.ToArray(), (uint)group.Length);
    if (!EndUpdateResource(h, false) || !ok) throw new Exception("icon not written");
  }
}
'@
[Icon]::Set("$out\Dictado.exe", "$PSScriptRoot\assets\dictado.ico")

# models, checked against the official checksums
$rev = '0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239'
$files = Import-Csv models.csv
foreach ($f in $files) {
  $to = "$out\models\$($f.file)"
  if ((Test-Path $to) -and (Get-FileHash $to).Hash -eq $f.sha256) { continue }
  Invoke-WebRequest "https://huggingface.co/TelegramMessenger/TinyASR/resolve/$rev/models/$($f.file).gz" -OutFile "$to.gz" -UseBasicParsing
  $i = [IO.File]::OpenRead("$to.gz"); $z = New-Object IO.Compression.GZipStream $i, ([IO.Compression.CompressionMode]::Decompress); $o = [IO.File]::Create($to)
  $z.CopyTo($o); $o.Close(); $z.Close(); $i.Close(); Remove-Item "$to.gz"
  if ((Get-FileHash $to).Hash -ne $f.sha256) { Remove-Item $to; throw "$($f.file): wrong checksum" }
}
if ($Zip) {
  # only what belongs in it, never somebody's history or settings
  $stage = "$PSScriptRoot\dist\stage\Dictado"; if (Test-Path "$PSScriptRoot\dist\stage") { Remove-Item -Recurse "$PSScriptRoot\dist\stage" }
  New-Item -ItemType Directory "$stage\models" | Out-Null
  Copy-Item "$out\Dictado.exe", "$out\LICENSE", "$out\NOTICE" $stage; foreach ($f in $files) { Copy-Item "$out\models\$($f.file)" "$stage\models" }
  & "$env:SystemRoot\System32\tar.exe" -a -c -f dist\Dictado-windows-x64.zip -C dist\stage Dictado; if ($LASTEXITCODE) { throw 'zip' }
  Remove-Item -Recurse "$PSScriptRoot\dist\stage"
  Get-FileHash "$PSScriptRoot\dist\Dictado-windows-x64.zip" | Format-List Hash, Path
}
"built $out"
