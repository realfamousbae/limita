#Requires -Version 7.4
# Run only against a locally built checkout with isolated demo profiles.
param(
    [switch]$Cycles,
    [switch]$WithProviders,
    [ValidateSet('x86_64-pc-windows-gnu','x86_64-pc-windows-msvc')]
    [string]$TargetTriple
)

$ErrorActionPreference = 'Stop'
$target = (Resolve-Path "$PSScriptRoot/../windows/target").Path
$configuration = if ($Cycles) { 'debug' } else { 'release' }
$build = if ($TargetTriple) { Join-Path $target $TargetTriple } else { $target }
$executable = (Resolve-Path "$build/$configuration/limita.exe").Path
$profileDir = Join-Path $target "profile-$([guid]::NewGuid().ToString('N'))"
$settings = New-Item -ItemType Directory -Path (Join-Path $profileDir 'Limita Demo')
@{
    enabledServices = @(if ($WithProviders) { "claude", "codex", "deepseek" })
    floating = $Cycles.IsPresent
    hoverPill = !$Cycles.IsPresent
    autoUpdateCheck = $false
} | ConvertTo-Json | Set-Content -LiteralPath "$settings/settings.json" -Encoding utf8NoBOM
$vars = @{
    LIMITA_FAKE_PROVIDERS = '1'
    LIMITA_DEMO_HOME = $profileDir
    LIMITA_PANEL_BENCH = if ($Cycles) { '1' } else { '0' }
}
if ($WithProviders) {
    $vars.LIMITA_CODEX_CLI = Join-Path $PSScriptRoot 'fake-codex.cmd'
    $vars.LIMITA_FAKE_CODEX = 'pro'
}
Write-Output "Limita $configuration measurements in $profileDir"
$process = Start-Process -FilePath $executable -ArgumentList '--autostart' -WindowStyle Hidden -Environment $vars -PassThru
$timer = [Diagnostics.Stopwatch]::StartNew()
$report = Join-Path $profileDir 'panel-bench.json'
$cpu = @{}
function Get-LimitaTreeSample {
    $children = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' OR Name='limita-cli.exe'"
    $ids = @($process.Id)
    do {
        $more = @($children | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids })
        foreach ($child in $more) { $ids += $child.ProcessId }
    } while ($more.Count)
    $all = @(Get-Process -Id $ids -ErrorAction SilentlyContinue)
    $elapsed = $timer.Elapsed.TotalSeconds
    $delta = 0
    foreach ($item in $all) {
        if (!$cpu.ContainsKey($item.Id)) { $cpu[$item.Id] = $item.CPU }
        $delta += $item.CPU - $cpu[$item.Id]
    }
    $progress = if ($Cycles -and (Test-Path -LiteralPath $report)) {
        try { (Get-Content -LiteralPath $report -Raw | ConvertFrom-Json).completed } catch { $null }
    }
    [pscustomobject]@{
        Seconds = [math]::Round($elapsed, 2)
        Cycles = $progress
        Processes = $all.Count
        MiB = [math]::Round(($all | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 2)
        Handles = ($all | Measure-Object HandleCount -Sum).Sum
        HostHandles = ($all | Where-Object Id -eq $process.Id).HandleCount
        CPUSeconds = [math]::Round($delta, 4)
    }
}
try {
    if (!$Cycles) {
        # The panel requests WebView2 suspension after 60 seconds hidden.
        Start-Sleep -Seconds 75
        $timer.Restart()
    }
    $samples = while (!$process.HasExited) {
        $sample = Get-LimitaTreeSample
        if (!$process.HasExited) {
            $sample | Export-Csv -NoTypeInformation -Append -LiteralPath "$profileDir/samples.csv"
            $sample
        }
        if (!$Cycles -and $timer.Elapsed.TotalSeconds -ge 60) { break }
        if ($timer.Elapsed.TotalSeconds -gt 330) { throw 'Panel benchmark timed out' }
        Start-Sleep -Seconds 5
    }
    $samples | Format-Table -AutoSize
    if ($Cycles) {
        $json = Get-Content -LiteralPath $report -Raw
        $json
        if (($json | ConvertFrom-Json).status -ne 'ok') { throw 'Benchmark did not complete' }
    } else {
        if ($process.HasExited -or $samples[-1].Processes -lt 2) { throw 'Demo process or WebView2 missing' }
        $percent = 100 * $samples[-1].CPUSeconds / ($samples[-1].Seconds - $samples[0].Seconds)
        "Idle % of one logical CPU = $([math]::Round($percent, 3))"
    }
} finally {
    # Never stop an installed Limita or a renderer by name.
    if (!$process.HasExited) { $process.Kill() }
    $process.Dispose()
}
