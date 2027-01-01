$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms

$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rutline'
$installDir = [IO.Path]::GetFullPath((Split-Path -Parent $MyInvocation.MyCommand.Path))
$registered = Get-ItemProperty -LiteralPath $uninstallKey -ErrorAction SilentlyContinue
if (-not $registered -or [IO.Path]::GetFullPath($registered.InstallLocation) -ne $installDir -or -not (Test-Path -LiteralPath (Join-Path $installDir '.rutline-install'))) {
    [System.Windows.Forms.MessageBox]::Show('The Rutline install record does not match this folder. Nothing was removed.', 'Rutline Uninstall', 'OK', 'Error') | Out-Null
    exit 1
}

if (Get-Process -Name 'mx-raw' -ErrorAction SilentlyContinue) {
    [System.Windows.Forms.MessageBox]::Show('Close Rutline before uninstalling it.', 'Rutline Uninstall', 'OK', 'Warning') | Out-Null
    exit 1
}

$answer = [System.Windows.Forms.MessageBox]::Show(
    "Remove Rutline from this computer?`n`nYour saved games and settings in Saved Games will be kept.",
    'Rutline Uninstall',
    [System.Windows.Forms.MessageBoxButtons]::YesNo,
    [System.Windows.Forms.MessageBoxIcon]::Question
)
if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) { exit 0 }

$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Rutline.lnk'
Remove-Item -LiteralPath $shortcut -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $uninstallKey -Recurse -Force
$command = 'timeout /t 2 /nobreak >nul & rmdir /s /q "{0}"' -f $installDir
Start-Process -FilePath $env:ComSpec -ArgumentList "/c $command" -WindowStyle Hidden
