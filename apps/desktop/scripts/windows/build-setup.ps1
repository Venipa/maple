#Requires -Version 7
<#
.SYNOPSIS
Builds Maple's own setup on this PC: the unpacker, maple.exe with it inside, and both as one file.

.DESCRIPTION
The unpacker comes first, since maple.exe carries it for its own removal. Whatever cargo reads from
the environment holds here too, such as CARGO_BUILD_JOBS and CARGO_TARGET_DIR.

.EXAMPLE
pwsh apps/desktop/scripts/windows/build-setup.ps1 -Test

.NOTES
-Test makes "Maple Test", which installs, updates and removes itself beside a real Maple without
touching it. It is for this PC only: the release workflow refuses to make one.
#>
param(
    [string]$Version,
    [string]$Output = "dist",
    [switch]$Test
)

$ErrorActionPreference = "Stop"
$desktop = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$Output = [IO.Path]::GetFullPath($Output, $desktop)
if (-not $Version) {
    $cargo = Get-Content (Join-Path $desktop "Cargo.toml") -Raw
    $Version = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version = "([^"]+)"').Groups[1].Value
}
$triple = "x86_64-pc-windows-msvc"
$target = [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR ?? "target", $desktop)
$built = Join-Path $target "$triple/release"
$setup = Join-Path $Output ($Test ? "Maple-Test-Setup.exe" : "Maple-Setup.exe")

function Build([string[]]$what) {
    cargo build --release --locked --target $triple @what
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

$before = @{}
foreach ($name in "MAPLE_VERSION", "MAPLE_CHANNEL", "MAPLE_COMMIT", "MAPLE_SETUP_KIND", "MAPLE_SWEEPER", "RUSTFLAGS") {
    $before[$name] = [Environment]::GetEnvironmentVariable($name)
}
Push-Location $desktop
try {
    $env:MAPLE_VERSION = $Version
    $env:MAPLE_CHANNEL = "stable"
    $env:MAPLE_COMMIT = (git rev-parse HEAD).Trim()
    $env:MAPLE_SETUP_KIND = $Test ? "test" : $null
    $env:MAPLE_SWEEPER = $null

    # A fresh Windows has no vcruntime140.dll, so the C runtime goes into the unpacker.
    $env:RUSTFLAGS = "-C target-feature=+crt-static"
    Build "--package", "setup", "--package", "install", "--bins"
    $env:RUSTFLAGS = $before["RUSTFLAGS"]

    $env:MAPLE_SWEEPER = Join-Path $built "maple-setup.exe"
    Build "--package", "maple"

    New-Item -ItemType Directory -Force $Output | Out-Null
    & (Join-Path $built "pack.exe") $env:MAPLE_SWEEPER (Join-Path $built "maple.exe") $Version $setup
    if ($LASTEXITCODE -ne 0) { throw "cannot pack the setup" }
} finally {
    Pop-Location
    foreach ($name in $before.Keys) { Set-Item "Env:$name" $before[$name] }
}
Get-Item (Join-Path $built "maple-setup.exe"), $setup |
    ForEach-Object { "{0,-24} {1,12:N0} bytes" -f $_.Name, $_.Length }
