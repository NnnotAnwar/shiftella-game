# Scans files with Microsoft Defender (MpCmdRun) and fails if anything is detected.
#
#   pwsh scripts/defender-scan.ps1 <file> [<file> ...]
#
# Used by .github/workflows/windows.yml on the freshly built executables: unsigned Rust GUI
# executables are a classic source of heuristic false positives, so we want to know before a
# release ships. Exit code: 0 clean, 1 threat found, 2 the scan itself failed.
param([Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)][string[]]$Paths)

$ErrorActionPreference = 'Continue'
$mp = Join-Path $env:ProgramFiles 'Windows Defender\MpCmdRun.exe'
if (-not (Test-Path $mp)) {
    Write-Host "::error::MpCmdRun.exe not found at $mp"
    exit 2
}

Write-Host '--- Defender status'
Get-MpComputerStatus | Format-List AMServiceEnabled, AntivirusEnabled, RealTimeProtectionEnabled,
    IsTamperProtected, AMProductVersion, AMEngineVersion, AntivirusSignatureVersion,
    AntivirusSignatureLastUpdated | Out-String | Write-Host
Get-MpPreference | Format-List MAPSReporting, SubmitSamplesConsent, CloudBlockLevel,
    DisableBlockAtFirstSeen | Out-String | Write-Host

Write-Host '--- Signature update'
& $mp -SignatureUpdate
Write-Host "SignatureUpdate exit code: $LASTEXITCODE"
Get-MpComputerStatus | Format-List AMEngineVersion, AntivirusSignatureVersion,
    AntivirusSignatureLastUpdated | Out-String | Write-Host

$result = 0
foreach ($p in $Paths) {
    $file = (Resolve-Path $p).Path
    $hash = (Get-FileHash -Algorithm SHA256 $file).Hash
    Write-Host "--- Scan $file"
    Write-Host "SHA256 $hash, $((Get-Item $file).Length) bytes"
    & $mp -Scan -ScanType 3 -File $file -DisableRemediation
    $code = $LASTEXITCODE
    switch ($code) {
        0 { Write-Host "CLEAN: $file" }
        2 {
            Write-Host "::error::Defender found a threat in $file"
            $result = [Math]::Max($result, 1)
        }
        default {
            Write-Host "::error::Defender scan of $file failed (MpCmdRun exit code $code)"
            $result = 2
        }
    }
}

Write-Host '--- Detections recorded by Defender'
$threats = Get-MpThreatDetection -ErrorAction SilentlyContinue
if ($threats) {
    $threats | ForEach-Object {
        $t = Get-MpThreat -ThreatID $_.ThreatID -ErrorAction SilentlyContinue
        [pscustomobject]@{
            Threat    = $t.ThreatName
            Severity  = $t.SeverityID
            Resources = ($_.Resources -join '; ')
            Detected  = $_.InitialDetectionTime
        }
    } | Format-List | Out-String | Write-Host
} else {
    Write-Host 'none'
}
exit $result
