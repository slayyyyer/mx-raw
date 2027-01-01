param(
    [string]$InstallDir,
    [switch]$NoRegister
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms

function Say([string]$message, [string]$title, [System.Windows.Forms.MessageBoxIcon]$icon) {
    [System.Windows.Forms.MessageBox]::Show($message, $title, [System.Windows.Forms.MessageBoxButtons]::OK, $icon) | Out-Null
}

try {
    $versionPath = Join-Path $PSScriptRoot 'version.txt'
    $payloadPath = Join-Path $PSScriptRoot 'payload.zip'
    $uninstallerPath = Join-Path $PSScriptRoot 'uninstall.ps1'
    if (-not (Test-Path -LiteralPath $payloadPath -PathType Leaf) -or -not (Test-Path -LiteralPath $uninstallerPath -PathType Leaf)) {
        throw 'The installer is missing its game files.'
    }
    $version = (Get-Content -LiteralPath $versionPath -Raw).Trim()

    if ([string]::IsNullOrWhiteSpace($InstallDir)) {
        $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\Rutline'
        $answer = [System.Windows.Forms.MessageBox]::Show(
            "Install Rutline $version for this Windows user?`n`n$InstallDir",
            'Rutline Setup',
            [System.Windows.Forms.MessageBoxButtons]::YesNo,
            [System.Windows.Forms.MessageBoxIcon]::Question
        )
        if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) { exit 0 }
    }
    $InstallDir = [IO.Path]::GetFullPath($InstallDir)

    $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rutline'
    $registered = Get-ItemProperty -LiteralPath $uninstallKey -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $InstallDir) {
        $oldProcess = Get-Process -Name 'mx-raw' -ErrorAction SilentlyContinue
        if ($oldProcess) { throw 'Close Rutline before installing or updating it.' }
        if ($registered -and [IO.Path]::GetFullPath($registered.InstallLocation) -eq $InstallDir) {
            $answer = [System.Windows.Forms.MessageBox]::Show(
                "Update the existing Rutline installation?`n`n$InstallDir",
                'Rutline Setup',
                [System.Windows.Forms.MessageBoxButtons]::YesNo,
                [System.Windows.Forms.MessageBoxIcon]::Question
            )
            if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) { exit 0 }
        } elseif ((Get-ChildItem -LiteralPath $InstallDir -Force | Select-Object -First 1)) {
            throw "The selected installation folder already contains files:`n$InstallDir"
        }
    }

    $work = Join-Path $env:TEMP ('RutlineSetup-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $work | Out-Null
    Expand-Archive -LiteralPath $payloadPath -DestinationPath $work
    $source = Get-ChildItem -LiteralPath $work -Directory | Select-Object -First 1
    if (-not $source -or -not (Test-Path -LiteralPath (Join-Path $source.FullName 'mx-raw.exe'))) {
        throw 'The game files in this installer are incomplete.'
    }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Copy-Item -Path (Join-Path $source.FullName '*') -Destination $InstallDir -Recurse -Force
    Copy-Item -LiteralPath $uninstallerPath -Destination (Join-Path $InstallDir 'uninstall.ps1') -Force
    Set-Content -LiteralPath (Join-Path $InstallDir '.rutline-install') -Value $version -Encoding ASCII

    if (-not $NoRegister) {
        $programs = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
        New-Item -ItemType Directory -Path $programs -Force | Out-Null
        $shortcutPath = Join-Path $programs 'Rutline.lnk'
        $exePath = Join-Path $InstallDir 'mx-raw.exe'
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut($shortcutPath)
        $shortcut.TargetPath = $exePath
        $shortcut.WorkingDirectory = $InstallDir
        $shortcut.Save()

        New-Item -Path $uninstallKey -Force | Out-Null
        $uninstallCommand = '"{0}" -NoLogo -NoProfile -ExecutionPolicy Bypass -File "{1}"' -f (Join-Path $PSHOME 'powershell.exe'), (Join-Path $InstallDir 'uninstall.ps1')
        $size = (Get-ChildItem -LiteralPath $InstallDir -File -Recurse | Measure-Object -Property Length -Sum).Sum
        Set-ItemProperty -LiteralPath $uninstallKey -Name DisplayName -Value 'Rutline'
        Set-ItemProperty -LiteralPath $uninstallKey -Name DisplayVersion -Value $version
        Set-ItemProperty -LiteralPath $uninstallKey -Name Publisher -Value 'MX Raw'
        Set-ItemProperty -LiteralPath $uninstallKey -Name InstallLocation -Value $InstallDir
        Set-ItemProperty -LiteralPath $uninstallKey -Name DisplayIcon -Value $exePath
        Set-ItemProperty -LiteralPath $uninstallKey -Name UninstallString -Value $uninstallCommand
        Set-ItemProperty -LiteralPath $uninstallKey -Name QuietUninstallString -Value $uninstallCommand
        New-ItemProperty -LiteralPath $uninstallKey -Name NoModify -PropertyType DWord -Value 1 -Force | Out-Null
        New-ItemProperty -LiteralPath $uninstallKey -Name NoRepair -PropertyType DWord -Value 1 -Force | Out-Null
        New-ItemProperty -LiteralPath $uninstallKey -Name EstimatedSize -PropertyType DWord -Value ([math]::Ceiling($size / 1024)) -Force | Out-Null
    }

    Remove-Item -LiteralPath $work -Recurse -Force
    Say "Rutline $version is installed. Open it from the Start menu." 'Rutline Setup' ([System.Windows.Forms.MessageBoxIcon]::Information)
} catch {
    Say $_.Exception.Message 'Rutline Setup' ([System.Windows.Forms.MessageBoxIcon]::Error)
    exit 1
}
