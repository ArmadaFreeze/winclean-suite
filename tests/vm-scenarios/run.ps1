<#
.SYNOPSIS
  Execute une campagne Windows VM en lecture seule et conserve des rapports anonymises.
.DESCRIPTION
  Les sorties brutes sont stockees dans un dossier temporaire unique et supprimees a la fin.
  Seuls les rapports anonymises restent dans ReportDir. Aucune reparation n'est executee.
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
$tempDir = Join-Path ([IO.Path]::GetTempPath()) ("winclean-vm-" + [guid]::NewGuid().ToString("N"))
try {
    $exe = (Resolve-Path $WincleanExe -ErrorAction Stop).Path
    $reportRoot = [IO.Path]::GetFullPath($ReportDir)
    New-Item -ItemType Directory -Force -Path $reportRoot | Out-Null
    New-Item -ItemType Directory -Path $tempDir | Out-Null
    $stamp = Get-Date -Format "yyyyMMdd-HHmmss"

    $rawInfoPath = Join-Path $tempDir "info.json"
    & $exe info --json | Set-Content -Path $rawInfoPath -Encoding utf8
    if ($LASTEXITCODE -ne 0) { throw "winclean info a echoue" }
    $systemInfo = Get-Content -Path $rawInfoPath -Raw | ConvertFrom-Json -AsHashtable

    & $exe scan --drivers --out $tempDir
    if ($LASTEXITCODE -ne 0) { throw "winclean scan a echoue" }
    $rawScan = Get-ChildItem $tempDir -Filter "winclean-scan-*.json" |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($null -eq $rawScan) { throw "Aucun rapport JSON de scan trouve" }
    $scanData = Get-Content -Path $rawScan.FullName -Raw | ConvertFrom-Json -AsHashtable
    if ($scanData.read_only -ne $true) { throw "Le rapport de scan n'est pas marque lecture seule" }

    $rawPlanPath = Join-Path $tempDir "plan.json"
    $planArgs = @("plan", "--input", $rawScan.FullName, "--out", $rawPlanPath)
    if ($SourceManifest) {
        $sourceDir = Join-Path $tempDir "source"
        New-Item -ItemType Directory -Path $sourceDir | Out-Null
        Copy-Item (Resolve-Path $SourceManifest).Path `
            (Join-Path $sourceDir "winclean-source.json") -Force
        $planArgs += @("--source", $sourceDir)
    }
    & $exe @planArgs
    if ($LASTEXITCODE -ne 0) { throw "winclean plan a echoue" }
    if ($SourceManifest) {
        & $exe sources verify --manifest (Resolve-Path $SourceManifest).Path
        if ($LASTEXITCODE -ne 0) { throw "winclean sources verify a echoue" }
    }

    function Protect-Value($Value) {
        if ($null -eq $Value) { return $null }
        if ($Value -is [string]) {
            $safe = [regex]::Replace($Value, '(?i)(\\Users\\)[^\\]+', '${1}<USER>')
            $safe = [regex]::Replace($safe, '(?i)(\\Documents and Settings\\)[^\\]+', '${1}<USER>')
            foreach ($identity in @($env:USERNAME, $env:COMPUTERNAME)) {
                if (-not [string]::IsNullOrWhiteSpace($identity)) {
                    $safe = [regex]::Replace($safe, [regex]::Escape($identity), '<LOCAL_IDENTITY>', [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)
                }
            }
            return $safe
        }
        if ($Value -is [System.Collections.IDictionary]) {
            foreach ($key in @($Value.Keys)) { $Value[$key] = Protect-Value $Value[$key] }
            return $Value
        }
        if ($Value -is [System.Collections.IList]) {
            for ($index = 0; $index -lt $Value.Count; $index++) {
                $Value[$index] = Protect-Value $Value[$index]
            }
            return ,$Value
        }
        return $Value
    }

    $safeInfo = Protect-Value $systemInfo
    if ($safeInfo.Contains("windows_dir")) { $safeInfo.windows_dir = "<WINDOWS_DIR>" }
    if ($safeInfo.Contains("system_drive")) { $safeInfo.system_drive = "<SYSTEM_DRIVE>" }
    $safeScan = Protect-Value $scanData
    if ($safeScan.system.Contains("windows_dir")) { $safeScan.system.windows_dir = "<WINDOWS_DIR>" }
    if ($safeScan.system.Contains("system_drive")) { $safeScan.system.system_drive = "<SYSTEM_DRIVE>" }
    $safePlan = Get-Content -Path $rawPlanPath -Raw | ConvertFrom-Json -AsHashtable
    $safePlan = Protect-Value $safePlan
    if ($safePlan.system.Contains("windows_dir")) { $safePlan.system.windows_dir = "<WINDOWS_DIR>" }
    if ($safePlan.system.Contains("system_drive")) { $safePlan.system.system_drive = "<SYSTEM_DRIVE>" }

    $infoPath = Join-Path $reportRoot "vm-info-$stamp.json"
    $scanPath = Join-Path $reportRoot "winclean-scan-$stamp.json"
    $planPath = Join-Path $reportRoot "winclean-plan-$stamp.json"
    $htmlPath = Join-Path $reportRoot "winclean-scan-$stamp.html"
    $safeInfo | ConvertTo-Json -Depth 100 | Set-Content -Path $infoPath -Encoding utf8
    $safeScan | ConvertTo-Json -Depth 100 | Set-Content -Path $scanPath -Encoding utf8
    $safePlan | ConvertTo-Json -Depth 100 | Set-Content -Path $planPath -Encoding utf8
    & $exe export-html --input $scanPath --out $htmlPath
    if ($LASTEXITCODE -ne 0) { throw "winclean export-html a echoue" }

    $campaign = [ordered]@{
        schema_version = 1
        generated_at_utc = (Get-Date).ToUniversalTime().ToString("o")
        product = $systemInfo.product_name
        edition = $systemInfo.edition
        build = $systemInfo.build
        ubr = $systemInfo.ubr
        language = $systemInfo.language
        architecture = $systemInfo.architecture
        iso_sha256 = if ($IsoPath) { (Get-FileHash (Resolve-Path $IsoPath).Path -Algorithm SHA256).Hash.ToLower() } else { $null }
        info_report = [IO.Path]::GetFileName($infoPath)
        scan_report = [IO.Path]::GetFileName($scanPath)
        plan_report = [IO.Path]::GetFileName($planPath)
        html_report = [IO.Path]::GetFileName($htmlPath)
        reports_anonymized = $true
        scan_modifications_allowed = $false
    }
    $campaignPath = Join-Path $reportRoot "vm-campaign-$stamp.json"
    $campaign | ConvertTo-Json -Depth 5 | Set-Content -Path $campaignPath -Encoding utf8
    Write-Host "Campagne VM anonymisee generee : $campaignPath"
} finally {
    if (Test-Path $tempDir) { Remove-Item -LiteralPath $tempDir -Recurse -Force }
    Pop-Location
}
