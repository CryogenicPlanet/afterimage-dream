<#
.SYNOPSIS
    Build the release Windows binary and stage the self-contained Borrowed Sleep package.

.DESCRIPTION
    Compiles `after-the-vows.exe` (`cargo build --release --locked`) with embedded
    Windows icon and version metadata (with PerMonitorV2 / SegmentHeap / Common
    Controls v6 manifest provided by gpui), then stages a self-contained folder at
    `dist-win64\Borrowed Sleep\`:
      - bin\after-the-vows.exe       (matches Resources::locate()'s ../Resources path)
      - bin\wedding.dll              (Blood 0.0.25 cdylib simulation runtime)
      - bin\exposure.dll             (Blood 0.0.25 cdylib layer rules runtime)
      - bin\scenery_recipe.dll       (Blood 0.0.25 cdylib scenery recipes runtime)
      - Resources\Wardrobe\
      - Resources\materials\
      - Resources\FastNoiseLite.h
      - Resources\*-LICENSE.txt / QuickJS-Notices.txt
      - Resources\moongate.ico
      - Borrowed Sleep.bat
      - Borrowed Sleep.lnk           (Windows Explorer shortcut with moongate.ico)

.PARAMETER Zip
    Also archive the staged `Borrowed Sleep` directory to `Borrowed-Sleep-win64.zip`
    and write its `Borrowed-Sleep-win64.zip.sha256` sidecar checksum.

.PARAMETER Installer
    Also build `Borrowed-Sleep-Setup-x64.exe` via Inno Setup 6 (`ui\BorrowedSleep.iss`)
    and write its `Borrowed-Sleep-Setup-x64.exe.sha256` sidecar checksum.

.PARAMETER OutDir
    Destination root directory (defaults to `dist-win64` beside this script).

.PARAMETER Version
    Optional version string passed to Inno Setup (defaults to Cargo.toml's package version).
#>
[CmdletBinding()]
param(
    [switch]$Zip,
    [switch]$Installer,
    [string]$OutDir = "",
    [string]$Version = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Write-Sha256Sidecar {
    param(
        [Parameter(Mandatory = $true)]
        [string]$ArtifactPath
    )
    $resolved = (Resolve-Path -LiteralPath $ArtifactPath).Path
    $hash = (Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash.ToLowerInvariant()
    $fileName = [System.IO.Path]::GetFileName($resolved)
    $sidecarPath = "$resolved.sha256"
    # Standard GNU sha256sum format (`<64-hex>  <filename>\n`), UTF-8 without BOM.
    [System.IO.File]::WriteAllText(
        $sidecarPath,
        "$hash  $fileName`n",
        (New-Object System.Text.UTF8Encoding($false))
    )
    Write-Host "Wrote SHA-256 checksum $sidecarPath ($hash)"
}

function Find-InnoSetupCompiler {
    foreach ($cmdName in @("ISCC.exe", "iscc")) {
        $found = Get-Command $cmdName -ErrorAction SilentlyContinue
        if ($found) {
            return $found.Source
        }
    }
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace(${env:ProgramFiles(x86)})) {
        $candidates += Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"
    }
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramFiles)) {
        $candidates += Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        $candidates += Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"
    }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    return $null
}

function Resolve-AppVersion {
    param(
        [string]$Override,
        [string]$CargoTomlPath
    )
    if (-not [string]::IsNullOrWhiteSpace($Override)) {
        return ($Override.Trim() -replace '^[vV]', '')
    }
    if (Test-Path -LiteralPath $CargoTomlPath -PathType Leaf) {
        $toml = Get-Content -LiteralPath $CargoTomlPath -Raw
        $match = [regex]::Match($toml, '(?m)^\s*version\s*=\s*"([^"]+)"')
        if ($match.Success) {
            return $match.Groups[1].Value
        }
    }
    return "0.1.0"
}

$base = $PSScriptRoot
Push-Location $base
$stage = $null
try {
    $iscc = $null
    $issScript = Join-Path $base "ui\BorrowedSleep.iss"
    if ($Installer) {
        $iscc = Find-InnoSetupCompiler
        if (-not $iscc) {
            throw "Inno Setup 6 compiler (ISCC.exe) was not found on PATH or in standard Program Files / LocalAppData directories. Install Inno Setup 6 (e.g. 'winget install JRSoftware.InnoSetup' or https://jrsoftware.org/isinfo.php) and re-run .\build.ps1 -Installer."
        }
        if (-not (Test-Path -LiteralPath $issScript -PathType Leaf)) {
            throw "Inno Setup script not found at $issScript"
        }
    }

    . (Join-Path $base "env.ps1")

    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --locked failed with exit code $LASTEXITCODE"
    }

    $exeSrc = Join-Path $env:CARGO_TARGET_DIR "release\after-the-vows.exe"
    if (-not (Test-Path -LiteralPath $exeSrc -PathType Leaf)) {
        throw "Expected release binary not found at $exeSrc"
    }

    $scratch = Join-Path $base ".scratch"
    New-Item -ItemType Directory -Force -Path $scratch | Out-Null
    $stage = Join-Path $scratch ("package-" + [Guid]::NewGuid().ToString("N"))

    $appName = "Borrowed Sleep"
    $stagedApp = Join-Path $stage $appName
    $stagedBin = Join-Path $stagedApp "bin"
    $stagedRes = Join-Path $stagedApp "Resources"
    $stagedMaterials = Join-Path $stagedRes "materials"

    New-Item -ItemType Directory -Force -Path $stagedBin, $stagedMaterials | Out-Null

    # Copy executable and Blood 0.0.25 cdylib DLLs into bin\.
    Copy-Item -LiteralPath $exeSrc -Destination (Join-Path $stagedBin "after-the-vows.exe") -Force

    function Find-BloodDll {
        param([string]$DllName)
        $releaseDir = Join-Path $env:CARGO_TARGET_DIR "release"
        foreach ($direct in @(
                (Join-Path $releaseDir $DllName),
                (Join-Path (Join-Path $releaseDir "deps") $DllName)
            )) {
            if (Test-Path -LiteralPath $direct -PathType Leaf) {
                return $direct
            }
        }
        $buildDir = Join-Path $releaseDir "build"
        if (Test-Path -LiteralPath $buildDir -PathType Container) {
            $found = Get-ChildItem -Path $buildDir -Filter $DllName -Recurse -File |
                Sort-Object -Property LastWriteTimeUtc -Descending |
                Select-Object -First 1
            if ($found) {
                return $found.FullName
            }
        }
        $nativeFallback = Join-Path $env:VOWS_NATIVE_LIBS $DllName
        if (Test-Path -LiteralPath $nativeFallback -PathType Leaf) {
            return $nativeFallback
        }
        return $null
    }

    foreach ($dll in @("wedding.dll", "exposure.dll", "scenery_recipe.dll")) {
        $dllPath = Find-BloodDll -DllName $dll
        if ($dllPath) {
            Copy-Item -LiteralPath $dllPath -Destination (Join-Path $stagedBin $dll) -Force
        }
        else {
            throw "Required Blood runtime DLL '$dll' was not found in '$env:CARGO_TARGET_DIR\release' or '$env:VOWS_NATIVE_LIBS'."
        }
    }

    # Bundle DirectX Shader Compiler (DXC) DLLs when available in the Windows SDK
    # so wgpu's Dx12Compiler::Auto uses Shader Model 6.x DXC instead of slow FXC.
    $dxcDir = $null
    if (-not [string]::IsNullOrWhiteSpace($env:WindowsSdkDir) -and
        -not [string]::IsNullOrWhiteSpace($env:WindowsSDKVersion)) {
        $verTrim = $env:WindowsSDKVersion.TrimEnd('\', '/')
        $candidate = Join-Path (Join-Path (Join-Path $env:WindowsSdkDir "bin") $verTrim) "x64"
        if ((Test-Path -LiteralPath (Join-Path $candidate "dxcompiler.dll") -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $candidate "dxil.dll") -PathType Leaf)) {
            $dxcDir = $candidate
        }
    }
    if ($dxcDir) {
        Copy-Item -LiteralPath (Join-Path $dxcDir "dxcompiler.dll") -Destination (Join-Path $stagedBin "dxcompiler.dll") -Force
        Copy-Item -LiteralPath (Join-Path $dxcDir "dxil.dll") -Destination (Join-Path $stagedBin "dxil.dll") -Force
    }

    Copy-Item -LiteralPath (Join-Path $base "..\wedding\anatomy\Wardrobe") -Destination $stagedRes -Recurse -Force

    $materialsSrc = Join-Path $base "..\wedding\materials"
    Get-ChildItem -LiteralPath $materialsSrc -File |
        Where-Object { @(".jpg", ".png", ".md") -contains $_.Extension.ToLowerInvariant() } |
        Copy-Item -Destination $stagedMaterials -Force

    Copy-Item -LiteralPath (Join-Path $base "..\wedding\vendor\FastNoiseLite.h") -Destination (Join-Path $stagedRes "FastNoiseLite.h") -Force

    # Third-party license notices (matching build.sh).
    $notices = @(
        @{ Src = (Join-Path $env:VOWS_NATIVE_LIBS "effekseer\Effekseer-LICENSE.txt"); Dst = "Effekseer-LICENSE.txt" },
        @{ Src = (Join-Path $env:VOWS_NATIVE_LIBS "qjs\quickjs.h"); Dst = "QuickJS-Notices.txt" },
        @{ Src = (Join-Path $env:VOWS_NATIVE_LIBS "jolt\JoltPhysics-5.7.0\LICENSE"); Dst = "Jolt-LICENSE.txt" },
        @{ Src = (Join-Path $env:VOWS_NATIVE_LIBS "nav\recastnavigation-1.6.0\License.txt"); Dst = "RecastNavigation-LICENSE.txt" }
    )
    foreach ($notice in $notices) {
        if (-not (Test-Path -LiteralPath $notice.Src -PathType Leaf)) {
            throw "Missing license/notice file: $($notice.Src)"
        }
        Copy-Item -LiteralPath $notice.Src -Destination (Join-Path $stagedRes $notice.Dst) -Force
    }

    $icoSrc = Join-Path $base "ui\moongate.ico"
    if (Test-Path -LiteralPath $icoSrc -PathType Leaf) {
        Copy-Item -LiteralPath $icoSrc -Destination (Join-Path $stagedRes "moongate.ico") -Force
    }

    # Top-level launcher batch script (ASCII, CRLF, zero BOM).
    $batContent = "@echo off`r`nsetlocal`r`nstart `"`" /D `"%~dp0`" `"%~dp0bin\after-the-vows.exe`" %*`r`n"
    [System.IO.File]::WriteAllText(
        (Join-Path $stagedApp "Borrowed Sleep.bat"),
        $batContent,
        [System.Text.Encoding]::ASCII
    )

    # Atomically swap the staged bundle into dist-win64\Borrowed Sleep.
    $distRoot = if ([string]::IsNullOrWhiteSpace($OutDir)) {
        Join-Path $base "dist-win64"
    }
    elseif ([System.IO.Path]::IsPathRooted($OutDir)) {
        $OutDir
    }
    else {
        Join-Path $base $OutDir
    }
    New-Item -ItemType Directory -Force -Path $distRoot | Out-Null

    $finalApp = Join-Path $distRoot $appName
    $backupApp = Join-Path $stage "previous"
    $movedOld = $false
    if (Test-Path -LiteralPath $finalApp) {
        Move-Item -LiteralPath $finalApp -Destination $backupApp
        $movedOld = $true
    }
    try {
        Move-Item -LiteralPath $stagedApp -Destination $finalApp
    }
    catch {
        if ($movedOld -and (Test-Path -LiteralPath $backupApp)) {
            Move-Item -LiteralPath $backupApp -Destination $finalApp
        }
        throw
    }

    # Generate Windows Explorer shortcut (.lnk) pointing to the final installed path.
    try {
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut((Join-Path $finalApp "Borrowed Sleep.lnk"))
        $shortcut.TargetPath = Join-Path $finalApp "bin\after-the-vows.exe"
        $shortcut.WorkingDirectory = $finalApp
        $shortcut.Description = "Borrowed Sleep"
        $finalIco = Join-Path $finalApp "Resources\moongate.ico"
        if (Test-Path -LiteralPath $finalIco -PathType Leaf) {
            $shortcut.IconLocation = "$finalIco,0"
        }
        $shortcut.Save()
    }
    catch {
        Write-Warning "Could not create 'Borrowed Sleep.lnk' shortcut (Borrowed Sleep.bat is still available): $_"
    }

    Write-Host "Built $finalApp"

    if ($Zip) {
        $zipPath = Join-Path $base "Borrowed-Sleep-win64.zip"
        if (Test-Path -LiteralPath $zipPath) {
            Remove-Item -LiteralPath $zipPath -Force
        }
        Compress-Archive -Path $finalApp -DestinationPath $zipPath -CompressionLevel Optimal -Force
        Write-Host "Packaged $zipPath"
        Write-Sha256Sidecar -ArtifactPath $zipPath
    }

    if ($Installer) {
        $appVersion = Resolve-AppVersion -Override $Version -CargoTomlPath (Join-Path $base "Cargo.toml")
        $installerBase = "Borrowed-Sleep-Setup-x64"
        $installerPath = Join-Path $base "$installerBase.exe"
        if (Test-Path -LiteralPath $installerPath) {
            Remove-Item -LiteralPath $installerPath -Force
        }
        $sourceDirClean = $finalApp.TrimEnd('\')
        $outputDirClean = $base.TrimEnd('\')
        Write-Host "Compiling Windows installer with $iscc (version $appVersion)..."
        & $iscc `
            "/DAppVersion=$appVersion" `
            "/DSourceDir=$sourceDirClean" `
            "/DOutputDir=$outputDirClean" `
            "/DOutputBaseFilename=$installerBase" `
            $issScript
        if ($LASTEXITCODE -ne 0) {
            throw "Inno Setup compiler ($iscc) failed with exit code $LASTEXITCODE"
        }
        if (-not (Test-Path -LiteralPath $installerPath -PathType Leaf)) {
            throw "Expected installer was not produced at $installerPath"
        }
        Write-Host "Built installer $installerPath"
        Write-Sha256Sidecar -ArtifactPath $installerPath
    }
}
finally {
    if ($stage -and (Test-Path -LiteralPath $stage)) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
