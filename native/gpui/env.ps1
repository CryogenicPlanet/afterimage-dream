<#
.SYNOPSIS
    Configure Cargo, Blood, and native ABI environment variables for Borrowed Sleep on Windows.

.DESCRIPTION
    Dot-source from native\gpui before running Cargo commands:
        . .\env.ps1

    Sets process environment variables without polluting the caller's shell scope:
      - CARGO_TARGET_DIR = <repo>\native\gpui\target
      - RUSTUP_HOME      = <repo>\native\gpui\.scratch\rustup (if present)
      - BLOOD            = resolved absolute path to blood.exe
      - VOWS_NATIVE_LIBS = resolved path to prebuilt Blood/Jolt/Detour/Effekseer/QuickJS libs
#>
& {
    Set-StrictMode -Version Latest
    $ErrorActionPreference = "Stop"

    $base = $PSScriptRoot
    $env:CARGO_TARGET_DIR = Join-Path $base "target"

    $localRustup = Join-Path $base ".scratch\rustup"
    if (Test-Path -LiteralPath (Join-Path $localRustup "toolchains") -PathType Container) {
        $env:RUSTUP_HOME = $localRustup
    }

    # Ensure LLVM (clang.exe + lld-link.exe) is on PATH when installed in default Program Files.
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramFiles)) {
        $llvmBin = Join-Path $env:ProgramFiles "LLVM\bin"
        if (-not (Get-Command "clang.exe" -ErrorAction SilentlyContinue) -and
            (Test-Path -LiteralPath (Join-Path $llvmBin "clang.exe") -PathType Leaf)) {
            $env:PATH = "$llvmBin;$env:PATH"
        }
    }

    # Resolve Blood 0.0.25 (blood.exe, preserving bin/ + share/blood/std-store/ layout).
    $resolvedBlood = $null
    if (-not [string]::IsNullOrWhiteSpace($env:BLOOD)) {
        $candidate = $env:BLOOD
        if (-not [System.IO.Path]::IsPathRooted($candidate)) {
            $candidate = Join-Path $base $candidate
        }
        if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            throw "BLOOD is set to '$($env:BLOOD)', but that file does not exist."
        }
        $resolvedBlood = (Resolve-Path -LiteralPath $candidate).Path
    }
    else {
        foreach ($candidate in @(
                (Join-Path $base "..\.scratch\blood-0.0.25-windows-x86_64\bin\blood.exe"),
                (Join-Path $base "..\.scratch\blood\bin\blood.exe"),
                (Join-Path $base "..\.scratch\bin\blood.exe"),
                (Join-Path $base "..\.scratch\blood.exe"),
                (Join-Path $base "..\scenery\.tools\bin\blood.exe"),
                (Join-Path $base "..\scenery\.tools\blood.exe")
            )) {
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                $resolvedBlood = (Resolve-Path -LiteralPath $candidate).Path
                break
            }
        }
        if (-not $resolvedBlood) {
            foreach ($cmdName in @("blood.exe", "blood")) {
                $found = Get-Command $cmdName -ErrorAction SilentlyContinue
                if ($found) {
                    $resolvedBlood = $found.Source
                    break
                }
            }
        }
    }
    if (-not $resolvedBlood) {
        throw "Blood 0.0.25 (blood.exe) not found. Run .\setup.ps1 to download it automatically, or set `$env:BLOOD (see docs\PORTABILITY.md)."
    }
    $env:BLOOD = $resolvedBlood

    # Resolve VOWS_NATIVE_LIBS.
    $nativeDir = $null
    if (-not [string]::IsNullOrWhiteSpace($env:VOWS_NATIVE_LIBS)) {
        $candidate = $env:VOWS_NATIVE_LIBS
        if (-not [System.IO.Path]::IsPathRooted($candidate)) {
            $candidate = Join-Path $base $candidate
        }
        if (-not (Test-Path -LiteralPath $candidate -PathType Container)) {
            throw "VOWS_NATIVE_LIBS is set to '$($env:VOWS_NATIVE_LIBS)', but that directory does not exist."
        }
        $nativeDir = (Resolve-Path -LiteralPath $candidate).Path
    }
    else {
        foreach ($candidate in @(
                (Join-Path $base ".scratch\native"),
                (Join-Path $base "..\.scratch")
            )) {
            $hasBurst = Test-Path -LiteralPath (Join-Path $candidate "effekseer\Burst.efkefc") -PathType Leaf
            $hasWedding = (Test-Path -LiteralPath (Join-Path $candidate "wedding.dll") -PathType Leaf) -or
                          (Test-Path -LiteralPath (Join-Path $candidate "wedding.lib") -PathType Leaf) -or
                          (Test-Path -LiteralPath (Join-Path $candidate "wedding.a") -PathType Leaf)
            if ($hasBurst -and $hasWedding) {
                $nativeDir = (Resolve-Path -LiteralPath $candidate).Path
                break
            }
        }
    }
    if (-not $nativeDir) {
        throw "No Blood/Jolt/Detour/Effekseer native build found. Run .\native.ps1 first."
    }

    # Validate required MSVC static libraries and generated assets.
    $missing = @()
    $requiredStaticLibs = @(
        @{ Subdir = "jolt"; Name = "VowsJolt.lib" },
        @{ Subdir = "nav"; Name = "Navigation.lib" },
        @{ Subdir = "effekseer\build\src\Effekseer"; Name = "Effekseer.lib" }
    )
    foreach ($lib in $requiredStaticLibs) {
        $direct = Join-Path $nativeDir (Join-Path $lib.Subdir $lib.Name)
        $release = Join-Path $nativeDir (Join-Path (Join-Path $lib.Subdir "Release") $lib.Name)
        if (-not (Test-Path -LiteralPath $direct -PathType Leaf) -and
            -not (Test-Path -LiteralPath $release -PathType Leaf)) {
            $missing += (Join-Path $lib.Subdir $lib.Name)
        }
    }
    foreach ($relFile in @(
            "effekseer\Burst.efkefc",
            "qjs\quickjs-amalgam.c",
            "qjs\quickjs.h"
        )) {
        if (-not (Test-Path -LiteralPath (Join-Path $nativeDir $relFile) -PathType Leaf)) {
            $missing += $relFile
        }
    }
    if ($missing.Count -gt 0) {
        throw ("Incomplete native ABI directory '$nativeDir'. Missing: " + ($missing -join ", ") + ". Re-run .\native.ps1.")
    }

    $env:VOWS_NATIVE_LIBS = $nativeDir
}
