<#
.SYNOPSIS
    Bootstrap Borrowed Sleep on Windows (x86_64-pc-windows-msvc).

.DESCRIPTION
    Verifies required Windows build tools (rustup, cargo, cmake, MSVC / Ninja,
    Blood 0.0.25), installs the pinned Rust toolchain from rust-toolchain.toml
    if missing, builds the native C/C++/Blood ABI via native.ps1, and packages
    the Windows application via build.ps1.

.PARAMETER Blood
    Optional explicit path to blood.exe (Blood 0.0.25).

.PARAMETER Jobs
    Parallel native build job count (defaults to logical processor count).

.PARAMETER Generator
    Optional CMake generator override passed to native.ps1.

.PARAMETER Zip
    Also create Borrowed-Sleep-win64.zip after staging dist-win64\Borrowed Sleep\.
#>
[CmdletBinding()]
param(
    [string]$Blood = $env:BLOOD,
    [int]$Jobs = [Environment]::ProcessorCount,
    [string]$Generator = "",
    [switch]$Zip
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$base = $PSScriptRoot
Push-Location $base
try {
    function Require-Command {
        param([string]$Name, [string]$Hint)
        if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
            throw "Required tool '$Name' was not found on PATH. $Hint"
        }
    }

    Require-Command -Name "rustup" -Hint "Install Rustup from https://rustup.rs/ (MSVC x86_64 toolchain)."
    Require-Command -Name "cargo" -Hint "Install Rustup from https://rustup.rs/."
    Require-Command -Name "cmake" -Hint "Install CMake >= 3.22 from https://cmake.org/download/ or Visual Studio Installer."
    Require-Command -Name "tar" -Hint "Windows 10 1803+ / Windows 11 includes bsdtar at C:\Windows\System32\tar.exe."

    # Blood 0.0.25 on Windows requires LLVM 16+ (clang.exe + lld-link.exe) on PATH.
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramFiles)) {
        $llvmBin = Join-Path $env:ProgramFiles "LLVM\bin"
        if (-not (Get-Command "clang.exe" -ErrorAction SilentlyContinue) -and
            (Test-Path -LiteralPath (Join-Path $llvmBin "clang.exe") -PathType Leaf)) {
            $env:PATH = "$llvmBin;$env:PATH"
        }
    }
    Require-Command -Name "clang.exe" -Hint "Blood 0.0.25 on Windows requires LLVM 16+ (clang.exe + lld-link.exe). Install via 'winget install LLVM.LLVM' or https://releases.llvm.org/."
    Require-Command -Name "lld-link.exe" -Hint "Blood 0.0.25 on Windows requires LLVM 16+ (clang.exe + lld-link.exe). Install via 'winget install LLVM.LLVM' or https://releases.llvm.org/."

    # Check for MSVC compiler (either cl.exe on PATH or Visual Studio Build Tools via vswhere).
    $hasCl = [bool](Get-Command "cl.exe" -ErrorAction SilentlyContinue)
    $hasNinja = [bool](Get-Command "ninja.exe" -ErrorAction SilentlyContinue)
    $hasVs = $false
    $vswhereCandidates = @()
    if (-not [string]::IsNullOrWhiteSpace(${env:ProgramFiles(x86)})) {
        $vswhereCandidates += Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    }
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramFiles)) {
        $vswhereCandidates += Join-Path $env:ProgramFiles "Microsoft Visual Studio\Installer\vswhere.exe"
    }
    foreach ($vswhere in $vswhereCandidates) {
        if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
            $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
            if (-not [string]::IsNullOrWhiteSpace($vsPath)) {
                $hasVs = $true
                break
            }
        }
    }
    if (-not $hasCl -and -not $hasVs) {
        throw "MSVC C++ build tools were not detected. Install Visual Studio 2022 (or Build Tools for Visual Studio 2022) with the 'Desktop development with C++' workload."
    }
    if ($hasCl -and $hasNinja) {
        Write-Host "Build tools: MSVC cl.exe + Ninja detected."
    }
    elseif ($hasVs) {
        Write-Host "Build tools: Visual Studio C++ toolchain detected."
    }
    else {
        Write-Host "Build tools: MSVC cl.exe detected."
    }

    # Resolve Blood 0.0.25 (blood.exe) or download the official Windows x86_64 release zip
    # (preserving bin/blood.exe + share/blood/std-store/ sibling layout).
    $bloodExe = $null
    $bloodCandidates = @()
    if (-not [string]::IsNullOrWhiteSpace($Blood)) {
        $bloodCandidates += $Blood
    }
    $bloodCandidates += (Join-Path $base "..\.scratch\blood-0.0.25-windows-x86_64\bin\blood.exe")
    $bloodCandidates += (Join-Path $base "..\.scratch\bin\blood.exe")
    $bloodCandidates += (Join-Path $base "..\.scratch\blood.exe")
    $bloodCandidates += (Join-Path $base "..\scenery\.tools\bin\blood.exe")
    $bloodCandidates += (Join-Path $base "..\scenery\.tools\blood.exe")
    foreach ($candidate in $bloodCandidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $bloodExe = (Resolve-Path -LiteralPath $candidate).Path
            break
        }
    }
    if (-not $bloodExe) {
        foreach ($cmdName in @("blood.exe", "blood")) {
            $found = Get-Command $cmdName -ErrorAction SilentlyContinue
            if ($found) {
                $bloodExe = $found.Source
                break
            }
        }
    }
    if (-not $bloodExe) {
        $bloodUrl = "https://github.com/anomalyco/blood/releases/download/v0.0.25/blood-0.0.25-windows-x86_64.zip"
        $bloodSha256 = "5a1b0c39c73243f5371d05e60f9f9880255f1d8e3b5069a86c4c77f4bf81b914"
        $nativeScratch = Join-Path $base "..\.scratch"
        $bloodDir = Join-Path $nativeScratch "blood-0.0.25-windows-x86_64"
        $bloodZip = Join-Path $nativeScratch "blood-0.0.25-windows-x86_64.zip"
        New-Item -ItemType Directory -Force -Path $nativeScratch | Out-Null
        Write-Host "Downloading Blood 0.0.25 for Windows x86_64..."
        $prevProgress = $ProgressPreference
        $ProgressPreference = "SilentlyContinue"
        try {
            Invoke-WebRequest -Uri $bloodUrl -OutFile $bloodZip -UseBasicParsing
        }
        finally {
            $ProgressPreference = $prevProgress
        }
        $actualHash = (Get-FileHash -LiteralPath $bloodZip -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actualHash -ne $bloodSha256) {
            Remove-Item -LiteralPath $bloodZip -Force -ErrorAction SilentlyContinue
            throw "SHA-256 mismatch for blood-0.0.25-windows-x86_64.zip`n  expected: $bloodSha256`n  actual:   $actualHash"
        }
        $extractTmp = Join-Path $nativeScratch ("blood-extract-" + [Guid]::NewGuid().ToString("N"))
        try {
            Expand-Archive -LiteralPath $bloodZip -DestinationPath $extractTmp -Force
            $foundExtracted = Get-ChildItem -Path $extractTmp -Filter "blood.exe" -Recurse | Select-Object -First 1
            if (-not $foundExtracted) {
                throw "blood.exe was not found after extracting $bloodZip"
            }
            # Preserve the root directory containing bin\blood.exe + share\blood\std-store\.
            $binDir = $foundExtracted.Directory
            $layoutRoot = if ($binDir.Name -ieq "bin") { $binDir.Parent.FullName } else { $binDir.FullName }
            if (Test-Path -LiteralPath $bloodDir) {
                Remove-Item -LiteralPath $bloodDir -Recurse -Force
            }
            Move-Item -LiteralPath $layoutRoot -Destination $bloodDir
        }
        finally {
            if (Test-Path -LiteralPath $extractTmp) {
                Remove-Item -LiteralPath $extractTmp -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        $canonicalBlood = Join-Path $bloodDir "bin\blood.exe"
        if (Test-Path -LiteralPath $canonicalBlood -PathType Leaf) {
            $bloodExe = $canonicalBlood
        }
        else {
            $bloodExe = (Join-Path $bloodDir "blood.exe")
        }
        Write-Host "Verified SHA-256 and extracted Blood 0.0.25 to $bloodExe"
    }
    $env:BLOOD = $bloodExe
    Write-Host "Blood 0.0.25: $bloodExe"

    # Install pinned Rust toolchain from rust-toolchain.toml if missing.
    New-Item -ItemType Directory -Force -Path (Join-Path $base ".scratch") | Out-Null
    $localRustup = Join-Path $base ".scratch\rustup"
    if (Test-Path -LiteralPath (Join-Path $localRustup "toolchains") -PathType Container) {
        $env:RUSTUP_HOME = $localRustup
    }

    $toolchainFile = Join-Path $base "rust-toolchain.toml"
    $toolchainText = Get-Content -LiteralPath $toolchainFile -Raw
    $match = [regex]::Match($toolchainText, 'channel\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "Could not parse toolchain channel from $toolchainFile"
    }
    $channel = $match.Groups[1].Value
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    & rustup which --toolchain $channel rustc *> $null
    $hasToolchain = ($LASTEXITCODE -eq 0)
    $ErrorActionPreference = $prevEap
    if (-not $hasToolchain) {
        Write-Host "Installing Rust toolchain $channel (minimal + clippy, rustfmt)..."
        & rustup toolchain install $channel --no-self-update --profile minimal --component clippy,rustfmt
        if ($LASTEXITCODE -ne 0) {
            throw "rustup toolchain install $channel failed with exit code $LASTEXITCODE"
        }
    }

    # Build native C/C++/Blood static libraries.
    $nativeParams = @{
        Jobs  = $Jobs
        Blood = $bloodExe
    }
    if (-not [string]::IsNullOrWhiteSpace($Generator)) {
        $nativeParams["Generator"] = $Generator
    }
    & (Join-Path $base "native.ps1") @nativeParams

    # Build and stage the Windows application bundle.
    $buildParams = @{}
    if ($Zip) {
        $buildParams["Zip"] = $true
    }
    & (Join-Path $base "build.ps1") @buildParams
}
finally {
    Pop-Location
}
