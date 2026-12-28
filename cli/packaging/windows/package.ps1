$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Test-CommandVersion([string] $File) {
    $version = & $File --version
    if ($LASTEXITCODE -ne 0 -or $version -ne "lcommit-recap $env:VERSION") {
        throw 'Unexpected executable version'
    }

    & $File --help
    if ($LASTEXITCODE -ne 0) {
        throw 'Help command failed'
    }
}

function Test-InstallPath([string] $Directory) {
    $path = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $entries = $path.Split(';') | ForEach-Object { $_.TrimEnd('\') }
    return $entries -contains $Directory
}

function Invoke-Installer([string] $Action, [string] $File, [string] $Log) {
    $arguments = '{0} "{1}" /qn /norestart /l*v "{2}"' -f $Action, $File, $Log
    $program = Join-Path $env:SystemRoot 'System32\msiexec.exe'

    $process = Start-Process -FilePath $program -ArgumentList $arguments -PassThru -Wait
    if ($process.ExitCode -ne 0) {
        Get-Content -LiteralPath $Log -Tail 60
        throw "Windows Installer failed with exit code $($process.ExitCode)"
    }
}

function New-Msi([string] $Version, [string] $Channel, [string] $File) {
    $objectFile = "stage\$Channel.wixobj"
    $definitions = @("-dVersion=$Version", "-dChannel=$Channel")
    & $candle -nologo -arch x64 @definitions -out $objectFile packaging\windows\installer.wxs
    if ($LASTEXITCODE -ne 0) {
        throw 'WiX compilation failed'
    }

    & $light -nologo -ext WixUIExtension -spdb -out $File $objectFile
    if ($LASTEXITCODE -ne 0) {
        throw 'WiX linking failed'
    }
}

function Test-RegisteredVersion([string] $Version) {
    $uninstall = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
    $products = @(
        Get-ChildItem $uninstall |
            Where-Object { $_.GetValue('DisplayName') -eq 'lcommit-recap' }
    )

    if ($products.Count -ne 1 -or $products[0].GetValue('DisplayVersion') -ne $Version) {
        throw 'Unexpected Windows Installer registration'
    }
}

function New-PortableArchive([string] $File) {
    $portable = (Resolve-Path 'stage\portable').Path
    $scratch = Join-Path $env:RUNNER_TEMP 'portable smoke'
    [IO.Compression.ZipFile]::CreateFromDirectory($portable, $File)

    $expected = @('lcommit-recap.exe', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'README.md', 'README.en.md')
    $archive = [IO.Compression.ZipFile]::OpenRead($File)
    try {
        if (Compare-Object $expected $archive.Entries.FullName -CaseSensitive) {
            throw 'Unexpected ZIP contents'
        }
    } finally {
        $archive.Dispose()
    }

    [IO.Compression.ZipFile]::ExtractToDirectory($File, $scratch)
    Test-CommandVersion (Join-Path $scratch 'lcommit-recap.exe')
}

function Write-InstallerLicense {
    # WixUI_Minimal expects RTF. Escape literal braces and represent Unicode
    # as signed UTF-16 code units so the installer matches the shipped license.
    $license = Get-Content -LiteralPath 'LICENSE' -Raw -Encoding utf8
    $escaped = [regex]::Replace($license, '[\\{}]', '\$0')
    $encoded = [regex]::Replace($escaped, '[^\x00-\x7F]', {
        param($Match)
        $unit = [int][char]$Match.Value
        if ($unit -gt 32767) {
            $unit -= 65536
        }
        return "\u${unit}?"
    })

    $body = $encoded -replace '\r?\n', '\par '
    Set-Content -LiteralPath 'stage\license.rtf' -Value "{\rtf1\ansi\uc1 $body}" -Encoding ascii
}

function Test-InstalledFiles([string] $Directory, [string] $Command) {
    Test-RegisteredVersion $env:VERSION
    Test-CommandVersion $Command

    $expected = (Get-FileHash -LiteralPath 'stage\msi\lcommit-recap.exe').Hash
    $installed = (Get-FileHash -LiteralPath $Command).Hash
    if ($installed -ne $expected) {
        throw 'MSI did not install the staged executable'
    }
    if (-not (Test-InstallPath $Directory)) {
        throw 'MSI did not add its directory to the machine Path'
    }
}

function Test-MsiUpgrade([string] $Previous, [string] $Current) {
    $directory = Join-Path $env:ProgramFiles 'lcommit-recap'
    $command = Join-Path $directory 'lcommit-recap.exe'
    if ((Test-Path -LiteralPath $directory) -or (Test-InstallPath $directory)) {
        throw 'MSI smoke requires a clean runner'
    }

    Invoke-Installer '/i' $Previous (Join-Path $env:RUNNER_TEMP 'install.log')
    Test-RegisteredVersion $previousVersion

    Invoke-Installer '/i' $Current (Join-Path $env:RUNNER_TEMP 'upgrade.log')
    try {
        Test-InstalledFiles -Directory $directory -Command $command
    } finally {
        Invoke-Installer '/x' $Current (Join-Path $env:RUNNER_TEMP 'uninstall.log')
    }

    if ((Test-Path -LiteralPath $command) -or (Test-InstallPath $directory)) {
        throw 'MSI removal left an executable or a Path entry'
    }
}

$dist = New-Item -ItemType Directory -Path 'dist' -Force
$base = Join-Path $dist.FullName "lcommit-recap-${env:VERSION}-windows-x64"
New-PortableArchive -File "$base.zip"
Write-InstallerLicense

$wix = $env:WIX
if (-not $wix) {
    $wix = Join-Path ${env:ProgramFiles(x86)} 'WiX Toolset v3.14'
}
$candle = Join-Path $wix 'bin\candle.exe'
$light = Join-Path $wix 'bin\light.exe'

$previousVersion = '0.0.1'
$previous = Join-Path $env:RUNNER_TEMP 'previous.msi'
$msi = "$base.msi"
New-Msi -Version $previousVersion -Channel 'portable' -File $previous
New-Msi -Version $env:VERSION -Channel 'msi' -File $msi

Test-MsiUpgrade -Previous $previous -Current $msi
