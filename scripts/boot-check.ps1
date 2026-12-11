# Boots the game for a few seconds, stops it and checks its log (shiftella.log): the run must
# reach "boot done" and must not panic. GitHub's Windows runners have no audio output device,
# so in CI this is also the "boots without sound" check (the log then says
# "warn  audio: no output device, running without sound").
#
#   pwsh scripts/boot-check.ps1 <shiftella-game.exe> [seconds]
#
# Run it from the repository root (the game reads assets/ from the working directory).
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$Seconds = 20
)

$saves = Join-Path ([System.IO.Path]::GetTempPath()) "shiftella-boot-check"
Remove-Item -Recurse -Force $saves -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $saves | Out-Null
$env:SHIFTELLA_SAVES = $saves
$env:SHIFTELLA_HIDDEN = "1"

$out = Join-Path $saves "stdout.txt"
$err = Join-Path $saves "stderr.txt"
$proc = Start-Process -FilePath (Resolve-Path $Exe) -WorkingDirectory (Get-Location) -PassThru `
    -RedirectStandardOutput $out -RedirectStandardError $err
$null = $proc.Handle  # keeps ExitCode readable after the process is gone
Start-Sleep -Seconds $Seconds
$exited = $proc.HasExited
if (-not $exited) {
    Stop-Process -Id $proc.Id -Force
}

$proc.WaitForExit(5000) | Out-Null
foreach ($f in @($out, $err)) {
    if ((Test-Path $f) -and (Get-Item $f).Length -gt 0) {
        Write-Host "---- $(Split-Path -Leaf $f) ----"
        Get-Content $f | Select-Object -Last 40 | Write-Host
    }
}
if ($exited) { Write-Host "exit code: $($proc.ExitCode)" }

$log = Join-Path $saves "shiftella.log"
if (-not (Test-Path $log)) {
    Write-Error "no log at $log (exited on its own: $exited)"
    exit 1
}
Write-Host "---- shiftella.log ----"
Get-Content $log | Write-Host
Write-Host "-----------------------"

$text = Get-Content -Raw $log
$failed = $false
if ($exited) {
    Write-Host "::error::the game exited by itself within $Seconds s (code $($proc.ExitCode))"
    $failed = $true
}
if ($text -match "PANIC") {
    Write-Host "::error::the log has a PANIC"
    $failed = $true
}
if ($text -notmatch "boot done") {
    Write-Host "::error::the game did not finish booting within $Seconds s"
    $failed = $true
}
if ($failed) { exit 1 }
Write-Host "boot check passed"
