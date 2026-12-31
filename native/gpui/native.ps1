<#
.SYNOPSIS
    Build the Borrowed Sleep native static ABI dependencies on Windows (x86_64-pc-windows-msvc).

.DESCRIPTION
    Downloads, SHA-256 verifies, and compiles the pinned native libraries into
    native/gpui/.scratch/native:
      - Blood 0.0.25 simulation cdylib (wedding.dll + wedding.lib + wedding.h)
      - QuickJS-ng v0.19.0 amalgam (quickjs-amalgam.c + quickjs.h)
      - RecastNavigation / Detour v1.6.0 + NavBridge.cpp (Navigation.lib)
      - JoltPhysics v5.7.0 CPU compute, baseline SSE2 (VowsJolt.lib)
      - EffekseerForCpp 1.80.8 CPU graph (Effekseer.lib + Burst.efkefc)

    All MSVC C++ static libraries are built with the dynamic release CRT (/MD)
    to match Rust's default x86_64-pc-windows-msvc target linkage. Blood 0.0.25
    on Windows requires LLVM clang.exe (16+) and lld-link.exe on PATH.

.PARAMETER Jobs
    Parallel build job count (defaults to logical processor count).

.PARAMETER Blood
    Explicit path to blood.exe (Blood 0.0.25). Falls back to $env:BLOOD,
    ..\.scratch\blood.exe, ..\scenery\.tools\blood.exe, or PATH.

.PARAMETER Generator
    Optional CMake generator override (e.g. "Ninja" or "Visual Studio 17 2022").
    Defaults to "Ninja" when ninja.exe and cl.exe are on PATH, otherwise Visual Studio x64.
#>
[CmdletBinding()]
param(
    [int]$Jobs = [Environment]::ProcessorCount,
    [string]$Blood = $env:BLOOD,
    [string]$Generator = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ($Jobs -lt 1) {
    $Jobs = 4
}

$base = $PSScriptRoot
$out = Join-Path $base ".scratch\native"
$siblingCache = Resolve-Path (Join-Path $base "..\.scratch") -ErrorAction SilentlyContinue

foreach ($sub in @("sim", "qjs", "jolt", "nav", "effekseer")) {
    New-Item -ItemType Directory -Force -Path (Join-Path $out $sub) | Out-Null
}

function Require-Tool {
    param([string]$Name, [string]$Hint)
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        throw "Required tool '$Name' was not found on PATH. $Hint"
    }
}

# Ensure LLVM clang.exe + lld-link.exe are discoverable (required by Blood 0.0.25 on Windows).
$llvmBin = Join-Path $env:ProgramFiles "LLVM\bin"
if (-not (Get-Command "clang.exe" -ErrorAction SilentlyContinue) -and
    (Test-Path -LiteralPath (Join-Path $llvmBin "clang.exe") -PathType Leaf)) {
    $env:PATH = "$llvmBin;$env:PATH"
}

Require-Tool -Name "cmake" -Hint "Install CMake >= 3.22 (https://cmake.org/download/ or Visual Studio Installer)."
Require-Tool -Name "tar" -Hint "Windows 10 1803+ / Windows 11 includes bsdtar at C:\Windows\System32\tar.exe."
Require-Tool -Name "clang.exe" -Hint "Blood 0.0.25 on Windows requires LLVM 16+ (clang.exe + lld-link.exe). Install via 'winget install LLVM.LLVM' or https://releases.llvm.org/."
Require-Tool -Name "lld-link.exe" -Hint "Blood 0.0.25 on Windows requires LLVM 16+ (clang.exe + lld-link.exe). Install via 'winget install LLVM.LLVM' or https://releases.llvm.org/."

function Resolve-Blood {
    param([string]$Requested)
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($Requested)) {
        $candidates += $Requested
    }
    $candidates += (Join-Path $base "..\.scratch\blood-0.0.25-windows-x86_64\bin\blood.exe")
    $candidates += (Join-Path $base "..\.scratch\bin\blood.exe")
    $candidates += (Join-Path $base "..\.scratch\blood.exe")
    $candidates += (Join-Path $base "..\scenery\.tools\bin\blood.exe")
    $candidates += (Join-Path $base "..\scenery\.tools\blood.exe")
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    foreach ($cmdName in @("blood.exe", "blood")) {
        $onPath = Get-Command $cmdName -ErrorAction SilentlyContinue
        if ($onPath) {
            return $onPath.Source
        }
    }
    throw "Blood 0.0.25 (blood.exe) not found. Run .\setup.ps1 to download it automatically, or pass -Blood C:\path\to\bin\blood.exe (see docs\PORTABILITY.md)."
}

$bloodExe = Resolve-Blood -Requested $Blood
Write-Host "Using Blood compiler: $bloodExe"

# Build the reception simulation cdylib + MSVC import library and header via Blood.
# Blood 0.0.25 emits cdylib (.dll + .lib) on Windows rather than staticlib.
$simOut = Join-Path $out "sim"
Copy-Item -Path (Join-Path $base "..\wedding\sim\*.blood") -Destination $simOut -Force
Push-Location $simOut
try {
    & $bloodExe test
    if ($LASTEXITCODE -ne 0) { throw "blood test failed with exit code $LASTEXITCODE" }
    & $bloodExe build . --release --emit cdylib --rt-prefix wedding_rt --emit-header (Join-Path $out "wedding.h") -o (Join-Path $out "wedding.dll")
    if ($LASTEXITCODE -ne 0) { throw "blood build failed with exit code $LASTEXITCODE" }
}
finally {
    Pop-Location
}

function Get-VerifiedArchive {
    param(
        [string]$RelativePath,
        [string]$ExpectedSha256,
        [string]$Url
    )
    $dest = Join-Path $out $RelativePath
    if (-not (Test-Path -LiteralPath $dest -PathType Leaf)) {
        $reused = $false
        if ($siblingCache) {
            $cached = Join-Path $siblingCache.Path $RelativePath
            if (Test-Path -LiteralPath $cached -PathType Leaf) {
                Copy-Item -LiteralPath $cached -Destination $dest -Force
                $reused = $true
            }
        }
        if (-not $reused) {
            $tmp = "$dest.tmp"
            $attempts = 3
            for ($i = 1; $i -le $attempts; $i++) {
                try {
                    Write-Host "Downloading $Url (attempt $i/$attempts)..."
                    $prevProgress = $ProgressPreference
                    $ProgressPreference = "SilentlyContinue"
                    try {
                        Invoke-WebRequest -Uri $Url -OutFile $tmp -UseBasicParsing
                    }
                    finally {
                        $ProgressPreference = $prevProgress
                    }
                    Move-Item -LiteralPath $tmp -Destination $dest -Force
                    break
                }
                catch {
                    if (Test-Path -LiteralPath $tmp) {
                        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
                    }
                    if ($i -eq $attempts) {
                        throw
                    }
                    Start-Sleep -Seconds (2 * $i)
                }
            }
        }
    }

    $actual = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant()
    $expected = $ExpectedSha256.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for $RelativePath`n  expected: $expected`n  actual:   $actual"
    }
    Write-Host "Verified SHA-256: $RelativePath"
}

# Pinned dependency archives and SHA-256 digests (kept identical to native.sh).
Get-VerifiedArchive -RelativePath "qjs\q.zip" `
    -ExpectedSha256 "755a7a2f1c432402e31d7b7e903be09ce30d73a3be6ed4c9f219e1c0621946c7" `
    -Url "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/quickjs-amalgam.zip"

Get-VerifiedArchive -RelativePath "nav\nav.tar.gz" `
    -ExpectedSha256 "d48ca0121962fa0639502c0f56c4e3ae72f98e55d88727225444f500775c0074" `
    -Url "https://codeload.github.com/recastnavigation/recastnavigation/tar.gz/refs/tags/v1.6.0"

Get-VerifiedArchive -RelativePath "jolt\src.tar.gz" `
    -ExpectedSha256 "9a0a405f2375dc4bd9f72486c56e1cbc7794c6a62e42fc48fadea45dfc93dacc" `
    -Url "https://codeload.github.com/jrouwe/JoltPhysics/tar.gz/refs/tags/v5.7.0"

Get-VerifiedArchive -RelativePath "effekseer\sdk.zip" `
    -ExpectedSha256 "4206c2b3704fee9f84331e18c7f80d061f7989910b1fada82c7857b2b5efc035" `
    -Url "https://github.com/effekseer/Effekseer/releases/download/1808/EffekseerForCpp1.80.8.zip"

# Select CMake generator.
$cmakeGenArgs = @()
if (-not [string]::IsNullOrWhiteSpace($Generator)) {
    $cmakeGenArgs = @("-G", $Generator)
    if ($Generator -like "Visual Studio*") {
        $cmakeGenArgs += @("-A", "x64")
    }
}
elseif ((Get-Command "ninja" -ErrorAction SilentlyContinue) -and (Get-Command "cl" -ErrorAction SilentlyContinue)) {
    $cmakeGenArgs = @("-G", "Ninja")
}
else {
    # Default Visual Studio generator with explicit x64 platform.
    $cmakeGenArgs = @("-A", "x64")
}

# 1. Effekseer 1.80.8 (CPU effect graph only; wgpu owns rendering).
$fxRoot = Join-Path $out "effekseer"
Expand-Archive -LiteralPath (Join-Path $fxRoot "sdk.zip") -DestinationPath $fxRoot -Force
$fxSrc = Join-Path $fxRoot "EffekseerForCpp1.80.8"
$fxBuild = Join-Path $fxRoot "build"

& cmake @cmakeGenArgs -S $fxSrc -B $fxBuild `
    "-DCMAKE_BUILD_TYPE=Release" `
    "-DBUILD_EXAMPLES=OFF" `
    "-DBUILD_METAL=OFF" `
    "-DBUILD_GL=OFF" `
    "-DBUILD_VULKAN=OFF" `
    "-DBUILD_DX9=OFF" `
    "-DBUILD_DX11=OFF" `
    "-DBUILD_DX12=OFF" `
    "-DUSE_MSVC_RUNTIME_LIBRARY_DLL=ON"
if ($LASTEXITCODE -ne 0) { throw "CMake configure for Effekseer failed" }

& cmake --build $fxBuild --config Release --target Effekseer --parallel $Jobs
if ($LASTEXITCODE -ne 0) { throw "CMake build for Effekseer failed" }

Copy-Item -LiteralPath (Join-Path $fxSrc "Examples\Resources\Laser01.efkefc") -Destination (Join-Path $fxRoot "Burst.efkefc") -Force
Copy-Item -LiteralPath (Join-Path $fxSrc "LICENSE.txt") -Destination (Join-Path $fxRoot "Effekseer-LICENSE.txt") -Force

# 2. QuickJS-ng v0.19.0 amalgam.
Expand-Archive -LiteralPath (Join-Path $out "qjs\q.zip") -DestinationPath (Join-Path $out "qjs") -Force

# 3. RecastNavigation / Detour v1.6.0 & JoltPhysics v5.7.0.
& tar -xzf (Join-Path $out "nav\nav.tar.gz") -C (Join-Path $out "nav")
if ($LASTEXITCODE -ne 0) { throw "Failed to extract RecastNavigation archive" }

& tar -xzf (Join-Path $out "jolt\src.tar.gz") -C (Join-Path $out "jolt") `
    "JoltPhysics-5.7.0/Jolt" "JoltPhysics-5.7.0/Build" "JoltPhysics-5.7.0/LICENSE"
if ($LASTEXITCODE -ne 0) { throw "Failed to extract JoltPhysics archive" }

function Convert-ToCMakePath {
    param([string]$PathValue)
    return ($PathValue -replace "\\", "/")
}

$outCMake = Convert-ToCMakePath $out
$navBridgeCMake = Convert-ToCMakePath (Resolve-Path (Join-Path $base "..\wedding\NavBridge.cpp")).Path

$cmakeLists = @"
cmake_minimum_required(VERSION 3.22)
cmake_policy(SET CMP0091 NEW)
project(VowsNative LANGUAGES CXX)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded`$<$<CONFIG:Debug>:Debug>DLL")
add_subdirectory(JoltPhysics-5.7.0/Build)
set_target_properties(Jolt PROPERTIES
    OUTPUT_NAME VowsJolt
    ARCHIVE_OUTPUT_DIRECTORY "$outCMake/jolt"
    ARCHIVE_OUTPUT_DIRECTORY_RELEASE "$outCMake/jolt")
file(GLOB DETOUR "$outCMake/nav/recastnavigation-1.6.0/Detour/Source/*.cpp")
add_library(Navigation STATIC `${DETOUR} "$navBridgeCMake")
target_compile_features(Navigation PRIVATE cxx_std_17)
target_include_directories(Navigation PRIVATE "$outCMake/nav/recastnavigation-1.6.0/Detour/Include")
set_target_properties(Navigation PROPERTIES
    ARCHIVE_OUTPUT_DIRECTORY "$outCMake/nav"
    ARCHIVE_OUTPUT_DIRECTORY_RELEASE "$outCMake/nav")
"@

[System.IO.File]::WriteAllText(
    (Join-Path $out "jolt\CMakeLists.txt"),
    $cmakeLists,
    (New-Object System.Text.UTF8Encoding($false))
)

& cmake @cmakeGenArgs -S (Join-Path $out "jolt") -B (Join-Path $out "jolt\build") `
    "-DCMAKE_BUILD_TYPE=Release" `
    "-DUSE_STATIC_MSVC_RUNTIME_LIBRARY=OFF" `
    "-DINTERPROCEDURAL_OPTIMIZATION=OFF" `
    "-DGENERATE_DEBUG_SYMBOLS=OFF" `
    "-DDEBUG_RENDERER_IN_DEBUG_AND_RELEASE=OFF" `
    "-DPROFILER_IN_DEBUG_AND_RELEASE=OFF" `
    "-DENABLE_ALL_WARNINGS=OFF" `
    "-DENABLE_INSTALL=OFF" `
    "-DJPH_USE_MTL=OFF" `
    "-DJPH_USE_VK=OFF" `
    "-DJPH_USE_DX12=OFF" `
    "-DUSE_AVX2=OFF" `
    "-DUSE_AVX=OFF" `
    "-DUSE_SSE4_2=OFF" `
    "-DUSE_SSE4_1=OFF" `
    "-DUSE_LZCNT=OFF" `
    "-DUSE_TZCNT=OFF" `
    "-DUSE_F16C=OFF" `
    "-DUSE_FMADD=OFF" `
    "-DFLOATING_POINT_EXCEPTIONS_ENABLED=OFF"
if ($LASTEXITCODE -ne 0) { throw "CMake configure for Jolt/Navigation failed" }

& cmake --build (Join-Path $out "jolt\build") --config Release --target Jolt Navigation --parallel $Jobs
if ($LASTEXITCODE -ne 0) { throw "CMake build for Jolt/Navigation failed" }

Write-Host ""
Write-Host "Native ABI ready in $out (x86_64-pc-windows-msvc, jobs=$Jobs)"
Write-Host "Next steps in PowerShell (from native\gpui):"
Write-Host "  `$env:BLOOD = '$bloodExe'"
Write-Host "  . .\env.ps1"
Write-Host "  .\build.ps1       # or .\build.ps1 -Zip"
Write-Host "  .\run.ps1 --offline"
