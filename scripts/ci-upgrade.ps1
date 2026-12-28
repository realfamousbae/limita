# Only for the disposable hosted VM in the dedicated upgrade job.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'This installer test requires a GitHub-hosted Windows runner.'
}

$install = Join-Path $env:LOCALAPPDATA 'Limita'
$profilePath = Join-Path $env:APPDATA 'Limita'
if ((Test-Path -LiteralPath $install) -or (Test-Path -LiteralPath $profilePath)) {
    throw 'The upgrade test requires a clean runner.'
}
$candidateDir = Join-Path $env:RUNNER_TEMP 'candidate'
$candidates = @(Get-ChildItem -LiteralPath $candidateDir -File -Filter '*_x64-setup.exe')
if ($candidates.Count -ne 1) { throw 'Expected a single x64 NSIS installer.' }
$hashes = Get-Content -LiteralPath (Join-Path $candidateDir 'payload.json') -Raw | ConvertFrom-Json -AsHashtable

function Install-LimitaFixture([string]$Installer, [string[]]$Flags, [string[]]$Binaries) {
    $process = Start-Process -FilePath $Installer -ArgumentList $Flags -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "NSIS exited with $($process.ExitCode)" }
    foreach ($binary in $Binaries) {
        if (-not (Test-Path -LiteralPath (Join-Path $install $binary) -PathType Leaf)) {
            throw "NSIS did not install $binary"
        }
    }
}

# Pinned to the published SHA-256 for the exact v0.28.1 asset.
$baseline = Join-Path $env:RUNNER_TEMP 'baseline.exe'
$url = 'https://github.com/realfamousbae/limita/releases/download/v0.28.1/Limita_0.28.1_x64-setup.exe'
Invoke-WebRequest -Uri $url -OutFile $baseline
if ((Get-FileHash -LiteralPath $baseline -Algorithm SHA256).Hash -ne '57390076283523818e32c5c48698f03106f681afa2e5a30124a3e20226a089bf') {
    throw 'Unexpected v0.28.1 installer digest, refusing to run it.'
}
Install-LimitaFixture $baseline @('/S') @('limita.exe', 'limita-cli.exe')

# Seed the same roaming folder used by the baseline. No real credentials or CLI hooks.
New-Item -ItemType Directory -Path $profilePath | Out-Null
$fixtures = @{
    'settings.json' = '{"enabledServices":["codex"],"hoverPill":false,"liveIntervals":{"codex":600}}'
    'activity.json' = '{"codex":{"2026-10-25":25000}}'
    'deepseek-balance.json' = '{"currency":"USD","samples":[{"date":"2026-10-25T00:00:00Z","total":25}]}'
    'wrapped-statusline.json' = '{"command":"echo demo"}'
    'resets.json' = '{"limitResets":1}'
    'openrouter-spend.json' = '{"currency":"USD","days":{"2026-10-25":{"demo":1.5}}}'
}
foreach ($name in $fixtures.Keys) {
    Set-Content -LiteralPath (Join-Path $profilePath $name) -Value $fixtures[$name] -NoNewline -Encoding utf8NoBOM
}

# Omit /R so neither application launches or calls real providers on the runner.
$binaries = 'limita.exe', 'limita-cli.exe', 'cli/limita.exe'
$pathBefore = [Environment]::GetEnvironmentVariable('Path', 'User')
Install-LimitaFixture $candidates[0].FullName @('/S', '/UPDATE') $binaries
foreach ($binary in $binaries) {
    if ((Get-FileHash -LiteralPath (Join-Path $install $binary) -Algorithm SHA256).Hash -ne $hashes[$binary]) {
        throw "The installed $binary does not match the candidate build."
    }
}
foreach ($name in $fixtures.Keys) {
    if ((Get-Content -LiteralPath (Join-Path $profilePath $name) -Raw) -cne $fixtures[$name]) {
        throw "Update changed $name"
    }
}

# The command: on PATH once, also after a second install, and gone after uninstalling.
$commandDir = Join-Path $install 'cli'
Install-LimitaFixture $candidates[0].FullName @('/S', '/UPDATE') $binaries
$entries = @([Environment]::GetEnvironmentVariable('Path', 'User') -split ';' | Where-Object { $_ -eq $commandDir })
if ($entries.Count -ne 1) { throw "Expected the command's folder on PATH once, found $($entries.Count)." }
$version = & (Join-Path $commandDir 'limita.exe') --version
if ($version -notmatch '^limita \d') { throw "Unexpected answer from the limita command: $version" }
& (Join-Path $commandDir 'limita.exe') path remove
if ("$([Environment]::GetEnvironmentVariable('Path', 'User'))" -ne "$pathBefore") { throw 'Removing the command changed the rest of PATH.' }
