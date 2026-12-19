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
    if ([string]::IsNullOrWhiteSpace($IsoPath)) { throw "-IsoPath est obligatoire pour conserver l'empreinte SHA-256 de l'ISO de la campagne" }
    $resolvedIsoPath = (Resolve-Path -LiteralPath $IsoPath -ErrorAction Stop).Path
    if (-not (Test-Path -LiteralPath $resolvedIsoPath -PathType Leaf)) { throw "-IsoPath doit designer un fichier ISO existant" }
    if ([IO.Path]::GetExtension($resolvedIsoPath) -ine ".iso") { throw "-IsoPath doit designer un fichier avec extension .iso" }

    $exe = (Resolve-Path $WincleanExe -ErrorAction Stop).Path
    $reportRoot = [IO.Path]::GetFullPath($ReportDir)
    New-Item -ItemType Directory -Force -Path $reportRoot | Out-Null
    New-Item -ItemType Directory -Path $tempDir | Out-Null
    $stamp = Get-Date -Format "yyyyMMdd-HHmmss"

    $rawInfo = (& $exe info --json | Out-String)
    if ($LASTEXITCODE -ne 0) { throw "winclean info a echoue" }
    $systemInfo = ConvertFrom-Json -InputObject $rawInfo

    & $exe scan --drivers --out $tempDir
    if ($LASTEXITCODE -ne 0) { throw "winclean scan a echoue" }
    $rawScan = Get-ChildItem $tempDir -Filter "winclean-scan-*.json" |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($null -eq $rawScan) { throw "Aucun rapport JSON de scan trouve" }
    $scanData = ConvertFrom-Json -InputObject (Get-Content -Path $rawScan.FullName -Raw)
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
        if ($Value -is [System.Management.Automation.PSCustomObject]) {
            foreach ($property in @($Value.PSObject.Properties)) {
                $property.Value = Protect-Value $property.Value
            }
            return $Value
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

    function Set-ReportProperty($Object, [string]$Name, $Value) {
        $property = $Object.PSObject.Properties[$Name]
        if ($null -ne $property) { $property.Value = $Value }
    }

    $safeInfo = Protect-Value $systemInfo
    Set-ReportProperty $safeInfo "windows_dir" "<WINDOWS_DIR>"
    Set-ReportProperty $safeInfo "system_drive" "<SYSTEM_DRIVE>"
    $safeScan = Protect-Value $scanData
    Set-ReportProperty $safeScan.system "windows_dir" "<WINDOWS_DIR>"
    Set-ReportProperty $safeScan.system "system_drive" "<SYSTEM_DRIVE>"
    $safePlan = ConvertFrom-Json -InputObject (Get-Content -Path $rawPlanPath -Raw)
    $safePlan = Protect-Value $safePlan
    Set-ReportProperty $safePlan.system "windows_dir" "<WINDOWS_DIR>"
    Set-ReportProperty $safePlan.system "system_drive" "<SYSTEM_DRIVE>"

    $infoPath = Join-Path $reportRoot "vm-info-$stamp.json"
    $scanPath = Join-Path $reportRoot "winclean-scan-$stamp.json"
    $planPath = Join-Path $reportRoot "winclean-plan-$stamp.json"
    $htmlPath = Join-Path $reportRoot "winclean-scan-$stamp.html"
    $utf8NoBom = New-Object System.Text.UTF8Encoding -ArgumentList $false
    [IO.File]::WriteAllText($infoPath, ($safeInfo | ConvertTo-Json -Depth 100), $utf8NoBom)
    [IO.File]::WriteAllText($scanPath, ($safeScan | ConvertTo-Json -Depth 100), $utf8NoBom)
    [IO.File]::WriteAllText($planPath, ($safePlan | ConvertTo-Json -Depth 100), $utf8NoBom)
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
        iso_sha256 = (Get-FileHash -LiteralPath $resolvedIsoPath -Algorithm SHA256).Hash.ToLowerInvariant()
        info_report = [IO.Path]::GetFileName($infoPath)
        scan_report = [IO.Path]::GetFileName($scanPath)
        plan_report = [IO.Path]::GetFileName($planPath)
        html_report = [IO.Path]::GetFileName($htmlPath)
        reports_anonymized = $true
        scan_modifications_allowed = $false
    }
    $campaignPath = Join-Path $reportRoot "vm-campaign-$stamp.json"
    [IO.File]::WriteAllText($campaignPath, ($campaign | ConvertTo-Json -Depth 5), $utf8NoBom)
    Write-Host "Campagne VM anonymisee generee : $campaignPath"
} finally {
    if (Test-Path $tempDir) { Remove-Item -LiteralPath $tempDir -Recurse -Force }
    Pop-Location
}
