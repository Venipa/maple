<#
.SYNOPSIS
Builds a Maple release on this Windows machine: the same Windows assets, signed SHA256SUMS and
notes as .github/workflows/release.yml, and with -Publish the same draft on GitHub.

.EXAMPLE
pwsh apps/desktop/scripts/release-local.ps1 v1.2.0
pwsh apps/desktop/scripts/release-local.ps1 v1.2.0 -Publish

.NOTES
Needs Inno Setup 6, openssl (Git for Windows ships one) and, for -Publish, gh signed in.
The update signing key is the ed25519 PEM at $env:MAPLE_UPDATE_SIGNING_KEY_FILE, by default
%APPDATA%\maple-release\update-key.pem. Without it the build is not signed and cannot be published.
The draft holds only Windows assets; the macOS DMG still needs a Mac.
#>
param(
    [Parameter(Mandatory)][string]$Tag,
    [switch]$Publish,
    [switch]$AllowDirty
)

$ErrorActionPreference = "Stop"
$desktop = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $desktop

function Fail([string]$message) { throw "release: $message" }

# ---- the tag, the version and the tree -------------------------------------------------------
if ($Tag -notmatch '^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { Fail "tag $Tag is not vX.Y.Z" }
$number = $Tag.TrimStart("v")
$stable = $Tag -notmatch '-'
$changelog = Get-Content CHANGELOG.md
if ($stable -and -not ($changelog | Where-Object { $_.StartsWith("## [$number]") })) {
    Fail "CHANGELOG.md has no '## [$number]' section (see the release-maple skill)"
}
$cargo = Get-Content Cargo.toml -Raw
$declared = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version = "([^"]+)"').Groups[1].Value
if ($declared -ne $number) { Fail "Cargo.toml says $declared, the tag says $number; bump and commit first" }
$dirty = git status --porcelain --untracked-files=no
if ($dirty -and -not $AllowDirty) { Fail "the working tree has uncommitted changes (-AllowDirty to build anyway)" }
$commit = (git rev-parse HEAD).Trim()

# ---- tools and keys --------------------------------------------------------------------------
$iscc = @(
    (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6/ISCC.exe")
    (Join-Path $env:LOCALAPPDATA "Programs/Inno Setup 6/ISCC.exe")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { Fail "Inno Setup 6 is not installed (winget install JRSoftware.InnoSetup)" }
$openssl = (Get-Command openssl -ErrorAction SilentlyContinue)?.Source
if (-not $openssl) {
    $openssl = @("$env:ProgramFiles\Git\usr\bin\openssl.exe", "$env:ProgramFiles\Git\mingw64\bin\openssl.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $openssl) { Fail "openssl is not on PATH" }

$keyFile = $env:MAPLE_UPDATE_SIGNING_KEY_FILE ?? (Join-Path $env:APPDATA "maple-release/update-key.pem")
$canSign = Test-Path $keyFile
if (-not $canSign) { Write-Warning "no signing key at ${keyFile}: SHA256SUMS stays unsigned" }
if ($Publish -and -not $canSign) { Fail "an unsigned build cannot be published" }

# The key the app checks SHA256SUMS.sig with; without it the build never installs updates.
if (-not $env:MAPLE_UPDATE_PUBKEY) {
    $env:MAPLE_UPDATE_PUBKEY = (gh variable get MAPLE_UPDATE_PUBKEY 2>$null)
}
if (-not $env:MAPLE_UPDATE_PUBKEY) { Fail "MAPLE_UPDATE_PUBKEY is neither set nor readable with gh" }
if ($canSign) {
    $pubDer = Join-Path ([IO.Path]::GetTempPath()) "maple-pub.der"
    & $openssl pkey -in $keyFile -pubout -outform DER -out $pubDer
    $bytes = [IO.File]::ReadAllBytes($pubDer); Remove-Item $pubDer
    $derived = [Convert]::ToBase64String($bytes[($bytes.Length - 32)..($bytes.Length - 1)])
    if ($derived -ne $env:MAPLE_UPDATE_PUBKEY.Trim()) { Fail "the signing key does not match MAPLE_UPDATE_PUBKEY" }
}

# ---- build -----------------------------------------------------------------------------------
$target = $env:CARGO_TARGET_DIR ?? (Join-Path $desktop "target")
$triple = "x86_64-pc-windows-msvc"
$env:CARGO_PROFILE_RELEASE_STRIP = "debuginfo"
$packages = @("--package", "maple")
$hasLauncher = Test-Path (Join-Path $desktop "crates/launcher")
if ($hasLauncher) { $packages += @("--package", "launcher") }
cargo build --release --locked @packages --target $triple
if ($LASTEXITCODE -ne 0) { Fail "cargo build failed" }
$bin = Join-Path $target "$triple/release"

$dist = Join-Path $desktop "dist"
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory $dist | Out-Null
$meta = Join-Path $dist "build.json"
@{ version = $number; channel = "stable"; commit = $commit } | ConvertTo-Json | Set-Content -Encoding utf8NoBOM $meta

$env:MAPLE_VERSION = $number
$env:MAPLE_EXE = Join-Path $bin "maple.exe"
$env:MAPLE_DIST = $dist
$env:MAPLE_BUILD_METADATA = $meta
$env:MAPLE_ARCH = "x64compatible"
$env:MAPLE_SETUP = "Maple-Setup"
if ($hasLauncher) { $env:MAPLE_LAUNCHER_EXE = Join-Path $bin "maple-launcher.exe" }
& $iscc (Join-Path $desktop "scripts/windows/maple.iss")
if ($LASTEXITCODE -ne 0) { Fail "Inno Setup failed with exit code $LASTEXITCODE" }
Remove-Item $meta
Copy-Item $env:MAPLE_EXE (Join-Path $dist "maple-$Tag-windows-x64.exe")

# ---- checksums and signature (the format shasum -a 256 writes in CI) --------------------------
$sums = Join-Path $dist "SHA256SUMS"
$lines = Get-ChildItem $dist -File | Sort-Object Name | ForEach-Object {
    "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)"
}
[IO.File]::WriteAllText($sums, ($lines -join "`n") + "`n")
if ($canSign) {
    $sig = Join-Path $dist "SHA256SUMS.sig"
    & $openssl pkeyutl -sign -rawin -inkey $keyFile -in $sums -out $sig
    if ((Get-Item $sig).Length -ne 64) { Fail "SHA256SUMS.sig is not a 64-byte ed25519 signature" }
    $pub = Join-Path ([IO.Path]::GetTempPath()) "maple-pub.pem"
    & $openssl pkey -in $keyFile -pubout -out $pub
    & $openssl pkeyutl -verify -rawin -pubin -inkey $pub -in $sums -sigfile $sig | Out-Null
    $verified = $LASTEXITCODE -eq 0
    Remove-Item $pub
    if (-not $verified) { Fail "the signature does not verify" }
}

# ---- notes -----------------------------------------------------------------------------------
$previous = (gh release view --json tagName --jq .tagName 2>$null)
$notes = New-Object System.Collections.Generic.List[string]
if ($stable) {
    $on = $false
    foreach ($line in $changelog) {
        if ($line.StartsWith("## [$number]")) { $on = $true; continue }
        if ($on -and $line -match '^## \[') { break }
        if ($on) { $notes.Add($line) }
    }
} else {
    $range = if ($previous) { "$previous..HEAD" } else { "HEAD" }
    $log = git log --no-merges --format='%s (%h)' $range
    foreach ($section in @(@("Features", '^feat(\(|!|:)'), @("Fixes", '^fix(\(|!|:)'),
                           @("Other changes", '^(perf|refactor|revert)(\(|!|:)'))) {
        $hits = $log | Where-Object { $_ -match $section[1] }
        if ($hits) { $notes.Add("## $($section[0])"); $notes.Add(""); $hits | ForEach-Object { $notes.Add("- $_") }; $notes.Add("") }
    }
}
if ($previous) { $notes.Add(""); $notes.Add("**Full changelog**: https://github.com/Venipa/maple/compare/$previous...$Tag") }
$notesFile = Join-Path $desktop "release-notes.md"
[IO.File]::WriteAllText($notesFile, ($notes -join "`n").Trim() + "`n")

Write-Host "`nbuilt $Tag from $($commit.Substring(0, 7)) into $dist" -ForegroundColor Green
Get-ChildItem $dist | ForEach-Object { Write-Host ("  {0,-34} {1,10:N0} bytes" -f $_.Name, $_.Length) }
Write-Host "  notes: $notesFile"

# ---- the draft -------------------------------------------------------------------------------
if (-not $Publish) { Write-Host "`nre-run with -Publish to put it on a GitHub draft"; return }
git fetch -q origin
if (-not (git branch -r --contains $commit)) { Fail "$($commit.Substring(0, 7)) is not pushed; push it first" }
$assets = Get-ChildItem $dist -File | ForEach-Object FullName
gh release view $Tag *> $null
if ($LASTEXITCODE -eq 0) {
    gh release upload $Tag @assets --clobber
    gh release edit $Tag --notes-file $notesFile
} else {
    $pre = if ($stable) { @() } else { @("--prerelease") }
    gh release create $Tag @assets --draft @pre --target $commit --title "Maple $Tag" --notes-file $notesFile
}
if ($LASTEXITCODE -ne 0) { Fail "gh could not create or update the draft" }
Write-Host "draft $Tag is on GitHub; publishing it stays a manual step" -ForegroundColor Green
