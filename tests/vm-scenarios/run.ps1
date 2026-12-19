<#.
.SYNOPSIS
  Execute une campagne Windows VM en lecture seule et conserve les metadonnees/rapports.
.DESCRIPTION
  Ce runner ne cree pas, ne restaure pas et ne modifie pas de VM. Il execute uniquement
  info, scan, plan, sources verify/hash et l'export HTML, selon les options disponibles.
  Toute reparation destructive reste hors de ce script.
#>
[CmdletBinding()]
param(
    [string]$WincleanExe = "target\release\winclean.exe",
    [string]$ReportDir = "tests\vm-scenarios\reports",
    [string]$IsoPath,
    [string]$SourceManifest
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
try {
    $exe = (Resolve-Path $WincleanExe -ErrorAction Stop).Path
    New-Item -ItemType Directory -Force -Path $ReportDir | Out-Null
    $stamp = Get-Date -Format "yyyyMMdd-HHmmss"

    $infoPath = Join-Path $ReportDir "vm-info-$stamp.json"
    & $exe info --json | Set-Content -Path $infoPath -Encoding utf8
    if ($LASTEXITCODE -ne 0) { throw "winclean info a echoue" }

    & $exe scan --drivers --out $ReportDir
    if ($LASTEXITCODE -ne 0) { throw "winclean scan a echoue" }

    $scan = Get-ChildItem $ReportDir -Filter "winclean-scan-*.json" |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($null -eq $scan) { throw "Aucun rapport JSON de scan trouve" }

    $planPath = Join-Path $ReportDir "winclean-plan-$stamp.json"
    $planArgs = @("plan", "--input", $scan.FullName, "--out", $planPath)
    if ($SourceManifest) {
        $manifestDir = Join-Path $ReportDir "source-$stamp"
        New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null
        Copy-Item (Resolve-Path $SourceManifest).Path `
            (Join-Path $manifestDir "winclean-source.json") -Force
        $planArgs += @("--source", $manifestDir)
    }
    & $exe @planArgs
    if ($LASTEXITCODE -ne 0) { throw "winclean plan a echoue" }

    if ($SourceManifest) {
        & $exe sources verify --manifest $SourceManifest
        if ($LASTEXITCODE -ne 0) { throw "winclean sources verify a echoue" }
    }

    $os = Get-CimInstance Win32_OperatingSystem
    $ntVersion = Get-ItemProperty `
        "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
    $isoHash = $null
    if ($IsoPath) {
        $isoHash = (Get-FileHash (Resolve-Path $IsoPath).Path -Algorithm SHA256).Hash.ToLower()
    }
    $campaign = [ordered]@{
        schema_version = 1
        generated_at_utc = (Get-Date).ToUniversalTime().ToString("o")
        product = $os.Caption
        edition = $ntVersion.EditionID
        build = $os.BuildNumber
        ubr = $ntVersion.UBR
        language = (Get-Culture).Name
        iso_sha256 = $isoHash
        info_report = $infoPath
        scan_report = $scan.FullName
        plan_report = $planPath
        scan_modifications_allowed = $false
    }
    $campaignPath = Join-Path $ReportDir "vm-campaign-$stamp.json"
    $campaign | ConvertTo-Json -Depth 5 | Set-Content -Path $campaignPath -Encoding utf8
    Write-Host "Campagne VM generee : $campaignPath"
} finally {
    Pop-Location
}
