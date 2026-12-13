# Nekomata Engine installer (Windows)
#
# Usage:
#   irm https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.ps1 | iex
#
# To pin a version or change the install dir, set environment variables
# before piping into iex:
#   $env:NekoVersion = 'v0.7.0'; irm https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.ps1 | iex
#   $env:NekoInstall = 'C:\tools\nekomata'; irm https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.ps1 | iex
#
# Source: https://github.com/nekomata-engine/nekomata/blob/main/scripts/install.ps1

#Requires -Version 5

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Windows PowerShell 5.1 defaults to TLS 1.0/1.1, which GitHub rejects.
[Net.ServicePointManager]::SecurityProtocol =
    [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$GithubRepo = 'nekomata-engine/nekomata'
$UserAgent = 'nekomata-installer'

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'Nekomata only publishes 64-bit Windows builds.'
}

# Version: env var > GitHub "latest" redirect
$Version = if ($env:NekoVersion) { $env:NekoVersion } else { '' }
if (-not $Version) {
    Write-Host 'Resolving latest release...'
    $api = "https://api.github.com/repos/$GithubRepo/releases/latest"
    $rel = Invoke-RestMethod -Uri $api -UseBasicParsing -Headers @{ 'User-Agent' = $UserAgent }
    $Version = $rel.tag_name
}

if ($Version -notmatch '^v[0-9]') {
    throw "Invalid version: '$Version' (expected vMAJOR.MINOR.PATCH)"
}

$VerNoV = $Version.TrimStart('v')
$Archive = "nekomata-$VerNoV-windows-x86_64.zip"
$Checksum = "$Archive.sha256"
$BaseUrl = "https://github.com/$GithubRepo/releases/download/$Version"

$InstallDir = if ($env:NekoInstall) { $env:NekoInstall } else { Join-Path $env:USERPROFILE '.local' }
$BinDir = Join-Path $InstallDir 'bin'
$Exe = Join-Path $BinDir 'nekomata.exe'

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

$Tmp = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null

try {
    Write-Host "Installing Nekomata $Version (windows-x86_64) to $Exe"

    $ArchivePath = Join-Path $Tmp $Archive
    $ChecksumPath = Join-Path $Tmp $Checksum

    Write-Host "Downloading $Archive..."
    Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ArchivePath `
        -UseBasicParsing -Headers @{ 'User-Agent' = $UserAgent }

    Write-Host "Downloading $Checksum..."
    Invoke-WebRequest -Uri "$BaseUrl/$Checksum" -OutFile $ChecksumPath `
        -UseBasicParsing -Headers @{ 'User-Agent' = $UserAgent }

    Write-Host 'Verifying checksum...'
    $ExpectedLine = (Get-Content -Path $ChecksumPath -Raw).Trim()
    $Expected = (($ExpectedLine -split '\s+')[0]).ToLower()
    if (-not ($Expected -match '^[0-9a-f]{64}$')) {
        throw "Malformed checksum file: $ExpectedLine"
    }
    $Actual = (Get-FileHash -Algorithm SHA256 -Path $ArchivePath).Hash.ToLower()
    if ($Expected -ne $Actual) {
        throw "Checksum mismatch for ${Archive}: expected=$Expected actual=$Actual"
    }

    Write-Host 'Extracting...'
    $ExtractDir = Join-Path $Tmp 'extract'
    Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force

    $Src = Get-ChildItem -Path $ExtractDir -Recurse -Filter 'nekomata.exe' -File |
        Select-Object -First 1
    if (-not $Src) {
        throw 'Could not find nekomata.exe inside archive'
    }

    if (Test-Path $Exe) { Remove-Item -Path $Exe -Force }
    Move-Item -Path $Src.FullName -Destination $Exe

    # Append to user PATH (HKCU) if missing. Never touch machine PATH.
    $UserPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not $UserPath) { $UserPath = '' }
    $Entries = $UserPath -split ';' | Where-Object { $_ -ne '' }
    if ($Entries -notcontains $BinDir) {
        $NewPath = if ($UserPath) { "$UserPath;$BinDir" } else { $BinDir }
        [Environment]::SetEnvironmentVariable('Path', $NewPath, 'User')
        $env:Path = "$env:Path;$BinDir"
        Write-Host ''
        Write-Host "Added $BinDir to your user PATH (new terminals will pick it up)."
    }

    Write-Host ''
    Write-Host "Installed: $Exe"
    # Earlier versions of this installer used %USERPROFILE%\.neko\bin (some as
    # neko.exe). Point at a leftover copy rather than deleting it: two copies
    # on PATH means the first one wins.
    $OldBinDir = Join-Path $env:USERPROFILE '.neko\bin'
    if ($OldBinDir -ne $BinDir) {
        foreach ($OldName in @('nekomata.exe', 'neko.exe')) {
            $OldExe = Join-Path $OldBinDir $OldName
            if (Test-Path $OldExe) {
                Write-Host ''
                Write-Warning "An older install is still at $OldExe"
                Write-Host "Nekomata now installs to $BinDir. Remove the old copy with:"
                Write-Host ''
                Write-Host "  Remove-Item '$OldExe'"
                Write-Host ''
                Write-Host "and delete $OldBinDir from your user PATH (Settings > System > About > Advanced system settings > Environment Variables)."
            }
        }
    }

    Write-Host ''
    Write-Host 'Get started: nekomata help'
}
finally {
    Remove-Item -Recurse -Force -Path $Tmp -ErrorAction SilentlyContinue
}
