<#
.SYNOPSIS
  Construit une image ISO WinPE contenant winrepair-recovery.exe.
  Prerequis : Windows ADK + Windows PE add-on, console "Deployment and Imaging Tools Environment" en administrateur.
  Script de preparation de media uniquement : aucune logique de reparation.
#>
param(
    [string]$RecoveryExe = "target\release\winrepair-recovery.exe",
    [string]$Arch = "amd64",
    [string]$WorkDir = "$env:TEMP\WinRepairWinPE",
    [string]$OutputIso = "out\winrepair-recovery.iso"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$copype = Get-Command copype.cmd -ErrorAction SilentlyContinue
if (-not $copype) {
    throw "copype.cmd introuvable. Installer le Windows ADK et le module Windows PE add-on, puis ouvrir 'Deployment and Imaging Tools Environment'."
}
if (-not (Test-Path $RecoveryExe)) {
    throw "Binaire introuvable : $RecoveryExe. Lancer d'abord : cargo build --release -p winrepair-recovery"
}

if (Test-Path $WorkDir) { Remove-Item -Recurse -Force $WorkDir }
& copype.cmd $Arch $WorkDir
if ($LASTEXITCODE -ne 0) { throw "copype a echoue" }

# Composants optionnels utiles au diagnostic hors ligne.
& Dism.exe /Mount-Wim "/MountDir:$WorkDir\mount" "/WimFile:$WorkDir\media\sources\boot.wim" /Index:1
if ($LASTEXITCODE -ne 0) { throw "montage de boot.wim impossible" }
try {
    & Dism.exe "/Image:$WorkDir\mount" /Add-Package "/PackagePath:$env:WinPERoot\WinPE_OCs\WinPE-WMI.cab"
    & Dism.exe "/Image:$WorkDir\mount" /Add-Package "/PackagePath:$env:WinPERoot\WinPE_OCs\fr-fr\WinPE-WMI_fr-fr.cab" 2>$null
    & Dism.exe "/Image:$WorkDir\mount" /Add-Package "/PackagePath:$env:WinPERoot\WinPE_OCs\WinPE-Scripting.cab"
    New-Item -ItemType Directory -Force -Path "$WorkDir\mount\Windows\System32" | Out-Null
    Copy-Item $RecoveryExe "$WorkDir\mount\Windows\System32\winrepair-recovery.exe" -Force
    $startnet = "@echo off`r`nwpeinit`r`nwinrepair-recovery.exe`r`n"
    Set-Content -Path "$WorkDir\mount\Windows\System32\startnet.cmd" -Value $startnet -Encoding ascii
} finally {
    & Dism.exe /Unmount-Wim "/MountDir:$WorkDir\mount" /Commit
}

New-Item -ItemType Directory -Force -Path (Split-Path -Parent $OutputIso) | Out-Null
$makeiso = Get-Command MakeWinPEMedia.cmd
& $makeiso.Source /ISO $WorkDir $OutputIso
if ($LASTEXITCODE -ne 0) { throw "MakeWinPEMedia a echoue" }
Write-Host "ISO creee : $OutputIso"
