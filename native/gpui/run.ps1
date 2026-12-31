<#
.SYNOPSIS
    Run Borrowed Sleep on Windows via Cargo or the staged dist-win64 bundle.

.DESCRIPTION
    Examples:
        .\run.ps1 --offline
        .\run.ps1 --offline --seed 1737324
        .\run.ps1 -Bundled --offline

.PARAMETER Bundled
    Launch the packaged `dist-win64\Borrowed Sleep\bin\after-the-vows.exe`
    instead of building/running through `cargo run --release --locked`.

.PARAMETER GameArgs
    Arguments forwarded directly to `after-the-vows.exe`.
#>
[CmdletBinding()]
param(
    [switch]$Bundled,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$GameArgs = @()
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$base = $PSScriptRoot
Push-Location $base
try {
    if ($Bundled) {
        $exe = Join-Path $base "dist-win64\Borrowed Sleep\bin\after-the-vows.exe"
        if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
            throw "Bundled executable not found at '$exe'. Run .\build.ps1 first."
        }
        & $exe @GameArgs
        exit $LASTEXITCODE
    }

    . (Join-Path $base "env.ps1")
    if ($GameArgs.Count -gt 0) {
        & cargo run --release --locked -- @GameArgs
    }
    else {
        & cargo run --release --locked
    }
    exit $LASTEXITCODE
}
finally {
    Pop-Location
}
