# Copies the build made by package.ps1 to a folder (keeping its settings and history),
# adds it to the Start menu and opens it. Downloads nothing.
param([string]$Dir = "$PSScriptRoot\app")
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Dir | Out-Null
$Dir = (Resolve-Path $Dir).Path
$exe = "$Dir\Dictado.exe"
# only the copy being replaced
Get-Process Dictado -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -PassThru | Wait-Process
Copy-Item "$PSScriptRoot\dist\Dictado\*" $Dir -Recurse -Force
$s = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Dictado.lnk'))
$s.TargetPath = $exe
$s.WorkingDirectory = $Dir
$s.Save()
explorer.exe $s.FullName
"Installed in $Dir"
