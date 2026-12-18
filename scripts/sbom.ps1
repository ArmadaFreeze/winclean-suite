<#
.SYNOPSIS
  Genere un SBOM CycloneDX 1.5 (JSON) a partir de `cargo metadata`.
  Script de chaine d'approvisionnement uniquement : aucune logique de reparation.
#>
param(
    [string]$OutputPath = "sbom.cdx.json"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
$tmp = Join-Path ([IO.Path]::GetTempPath()) "winclean-metadata-$PID.json"
try {
    # Redirection vers un fichier temporaire : la progression de cargo peut ecrire sur stderr.
    $ErrorActionPreference = "Continue"
    & cargo metadata --format-version 1 --locked > $tmp 2>$null
    $code = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    if ($code -ne 0) { throw "cargo metadata a echoue (code $code)" }

    $meta = Get-Content -Raw -Encoding utf8 $tmp | ConvertFrom-Json

    $workspaceMembers = @($meta.workspace_members)
    $rootName = if ($meta.root_package) { $meta.root_package.name } else { "winclean-suite" }

    $components = @()
    foreach ($p in ($meta.packages | Sort-Object name, version)) {
        if ($workspaceMembers -contains $p.id) { continue }
        $license = "NOASSERTION"
        if ($p.license) { $license = [string]$p.license }
        $components += [ordered]@{
            type     = "library"
            name     = [string]$p.name
            version  = [string]$p.version
            purl     = "pkg:cargo/$($p.name)@$($p.version)"
            licenses = @(@{ license = @{ id = $license } })
        }
    }

    $timestamp = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    $cliPkg = $meta.packages | Where-Object { $_.name -eq "winclean-cli" } | Select-Object -First 1
    $version = if ($cliPkg) { [string]$cliPkg.version } else { "0.0.0" }
    $bom = [ordered]@{
        bomFormat   = "CycloneDX"
        specVersion = "1.5"
        version     = 1
        metadata    = [ordered]@{
            timestamp = $timestamp
            tools     = @(@{ vendor = "ArmadaFreeze"; name = "winclean-sbom"; version = "1.0.0" })
            component = [ordered]@{
                type    = "application"
                name    = $rootName
                version = $version
            }
        }
        components  = $components
    }

    $outDir = Split-Path -Parent $OutputPath
    if ($outDir -and -not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
    $bom | ConvertTo-Json -Depth 12 | Out-File -Encoding utf8 $OutputPath
    Write-Host "SBOM CycloneDX ecrit : $OutputPath ($($components.Count) composants)"
} finally {
    if (Test-Path $tmp) { Remove-Item $tmp -Force }
    Pop-Location
}
