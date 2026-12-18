<#
.SYNOPSIS
  Compile winclean Suite (release) et produit les empreintes SHA-256 et le SBOM.
  Script de build uniquement : il ne contient aucune logique de reparation.
#>
param(
    [string]$OutputDir = "dist"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    cargo build --workspace --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build a echoue" }

    New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
    $sums = Join-Path $OutputDir "SHA256SUMS.txt"
    if (Test-Path $sums) { Remove-Item $sums }

    $names = @("winclean.exe", "winclean-agent.exe", "winclean-recovery.exe", "winclean-ui.exe")
    foreach ($n in $names) {
        $src = Join-Path "target\release" $n
        if (Test-Path $src) {
            Copy-Item $src $OutputDir -Force
            $hash = (Get-FileHash $src -Algorithm SHA256).Hash.ToLower()
            "$hash  $n" | Out-File -Append -Encoding ascii $sums
            Write-Host "OK $n  sha256=$hash"
        } else {
            Write-Warning "Binaire absent : $src"
        }
    }
    Copy-Item README.md $OutputDir -Force
    Copy-Item LICENSE $OutputDir -Force
    & (Join-Path $PSScriptRoot "sbom.ps1") -OutputPath (Join-Path $OutputDir "sbom.cdx.json")
} finally {
    Pop-Location
}
