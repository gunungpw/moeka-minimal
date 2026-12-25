#Requires -Version 5.1
<#
.SYNOPSIS
    Minimal per-user installer for Moeka on Windows.
.DESCRIPTION
    Copies Moeka.exe (plus moeka.ico when available) to the install
    directory, writes uninstall.ps1 next to it, registers an uninstall
    entry under Settings > Apps, and creates a Start Menu shortcut.
    No administrator rights are required.

    Source exe resolution order:
      1. -SourceExe parameter
      2. Moeka.exe / moeka.exe next to this script (release zip contents)
      3. target\release\moeka.exe (developer build in this repo)
      4. Latest release zip from GitHub (Moeka-windows-<arch>.zip)

    Run:
      powershell -ExecutionPolicy Bypass -File .\install.ps1
      powershell -ExecutionPolicy Bypass -File .\install.ps1 -SourceExe C:\path\to\Moeka.exe

    Uninstall via Settings > Apps, or directly:
      powershell -ExecutionPolicy Bypass -File "<install dir>\uninstall.ps1"
#>
[CmdletBinding()]
param(
    [string]$SourceExe,
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\Moeka'),
    [string]$Repo = 'MoekaProject/moeka',
    [string]$Version,
    [switch]$NoShortcut
)

$ErrorActionPreference = 'Stop'
$ExeName = 'Moeka.exe'
$InstalledExe = Join-Path $InstallDir $ExeName
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Moeka'
$ShortcutPath = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Moeka.lnk'

function Get-ReleaseExe {
    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x86_64' }
    $assetName = "Moeka-windows-$arch.zip"
    $headers = @{ 'User-Agent' = 'MoekaInstaller' }
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers
    $asset = $release.assets | Where-Object { $_.name -eq $assetName } | Select-Object -First 1
    if (-not $asset) { throw "Release asset $assetName not found in $Repo latest release." }
    $tempDir = Join-Path $env:TEMP ("moeka-install-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $tempDir | Out-Null
    $zipPath = Join-Path $tempDir $assetName
    Invoke-WebRequest -Uri $asset.browser_download_url -Headers $headers -OutFile $zipPath
    Expand-Archive -Path $zipPath -DestinationPath $tempDir -Force
    $exe = Join-Path $tempDir 'Moeka.exe'
    if (-not (Test-Path $exe)) { throw "Moeka.exe not found in $assetName." }
    $exe
}

if (-not $SourceExe) {
    foreach ($candidate in @(
        (Join-Path $PSScriptRoot 'Moeka.exe'),
        (Join-Path $PSScriptRoot 'moeka.exe'),
        (Join-Path $PSScriptRoot '..\..\target\release\moeka.exe')
    )) {
        if (Test-Path $candidate) { $SourceExe = (Resolve-Path $candidate).Path; break }
    }
}
if (-not $SourceExe) { $SourceExe = Get-ReleaseExe }
if (-not (Test-Path $SourceExe)) { throw "Moeka executable not found: $SourceExe" }
$SourceExe = (Resolve-Path $SourceExe).Path

if (-not $Version) {
    $Version = (Get-Item $SourceExe).VersionInfo.FileVersion
    if (-not $Version) {
        $cargoToml = Join-Path $PSScriptRoot '..\..\Cargo.toml'
        if (Test-Path $cargoToml) {
            $match = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
            if ($match) { $Version = $match.Matches[0].Groups[1].Value }
        }
    }
    if (-not $Version) { $Version = '0.0.0' }
}

# Ask a running instance from the install dir to close so it can flush its
# session/settings before replacing the executable; force only as a fallback.
Get-Process -Name 'Moeka' -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -eq $InstalledExe } catch { $false }
} | ForEach-Object {
    if ($_.HasExited) { return }
    $closed = $false
    try { $closed = $_.CloseMainWindow() } catch {}
    if (-not ($closed -and $_.WaitForExit(5000))) {
        Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
        $null = $_.WaitForExit(2000)
    }
}

New-Item -ItemType Directory -Force $InstallDir | Out-Null
Copy-Item -Force $SourceExe $InstalledExe

$iconPath = $InstalledExe
$icoCandidates = @(
    (Join-Path (Split-Path $SourceExe) 'moeka.ico'),
    (Join-Path $PSScriptRoot 'moeka.ico')
)
foreach ($candidate in $icoCandidates) {
    if (Test-Path $candidate) {
        Copy-Item -Force $candidate (Join-Path $InstallDir 'moeka.ico')
        $iconPath = Join-Path $InstallDir 'moeka.ico'
        break
    }
}

$uninstallTemplate = @'
#Requires -Version 5.1
# Uninstalls Moeka (per-user install). Removes the Start Menu shortcut,
# the Settings > Apps registration, and the install directory.
$ErrorActionPreference = 'Stop'
$InstallDir = '__INSTALLDIR__'
$ExePath = Join-Path $InstallDir 'Moeka.exe'
$ShortcutPath = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Moeka.lnk'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Moeka'

Get-Process -Name 'Moeka' -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -eq $ExePath } catch { $false }
} | ForEach-Object {
    if ($_.HasExited) { return }
    $closed = $false
    try { $closed = $_.CloseMainWindow() } catch {}
    if (-not ($closed -and $_.WaitForExit(5000))) {
        Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
        $null = $_.WaitForExit(2000)
    }
}

if (Test-Path $ShortcutPath) { Remove-Item -Force $ShortcutPath }
if (Test-Path $UninstallKey) { Remove-Item -Recurse -Force $UninstallKey }

# This script runs from inside $InstallDir, so schedule the directory
# removal for just after it exits.
$cmd = 'timeout /t 2 /nobreak >nul & rmdir /s /q "' + $InstallDir + '"'
Start-Process -FilePath 'cmd.exe' -ArgumentList '/c', $cmd -WindowStyle Hidden
Write-Host 'Moeka uninstalled.'
'@
$uninstallScript = $uninstallTemplate.Replace('__INSTALLDIR__', $InstallDir)
Set-Content -Path (Join-Path $InstallDir 'uninstall.ps1') -Value $uninstallScript -Encoding UTF8

if (-not $NoShortcut) {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($ShortcutPath)
    $shortcut.TargetPath = $InstalledExe
    $shortcut.WorkingDirectory = $InstallDir
    $shortcut.IconLocation = "$iconPath,0"
    $shortcut.Description = 'Moeka - local-first Markdown editor'
    $shortcut.Save()
}

New-Item -Path $UninstallKey -Force | Out-Null
$uninstallCmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\uninstall.ps1`""
Set-ItemProperty $UninstallKey -Name DisplayName -Value 'Moeka'
Set-ItemProperty $UninstallKey -Name DisplayVersion -Value $Version
Set-ItemProperty $UninstallKey -Name Publisher -Value 'MoekaProject'
Set-ItemProperty $UninstallKey -Name InstallLocation -Value $InstallDir
Set-ItemProperty $UninstallKey -Name DisplayIcon -Value $iconPath
Set-ItemProperty $UninstallKey -Name UninstallString -Value $uninstallCmd
Set-ItemProperty $UninstallKey -Name QuietUninstallString -Value $uninstallCmd
Set-ItemProperty $UninstallKey -Name NoModify -Value 1 -Type DWord
Set-ItemProperty $UninstallKey -Name NoRepair -Value 1 -Type DWord
$sizeKb = [math]::Round((Get-Item $InstalledExe).Length / 1KB)
Set-ItemProperty $UninstallKey -Name EstimatedSize -Value $sizeKb -Type DWord

Write-Host "Moeka $Version installed to $InstallDir"
if (-not $NoShortcut) { Write-Host "Start Menu shortcut: $ShortcutPath" }
Write-Host 'Uninstall anytime from Settings > Apps, or run uninstall.ps1 in the install directory.'
