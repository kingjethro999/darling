# Darling installer for Windows 10/11 (x64).
#
#   irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
#
# Downloads the latest Windows setup from GitHub Releases, makes sure FFmpeg is present
# (Darling plays its voice and records the microphone through it), and installs Darling
# for the current user. Administrator actions inside Darling use the normal Windows
# permission prompt (UAC) when you approve them; no password is ever stored.
#   -Version v0.19.0   install a specific release instead of the latest
#   -DryRun            show what would happen, change nothing
#   -SkipVerify        install a release that has no SHA256SUMS (older than v0.24)

param(
    [string]$Version = "latest",
    [switch]$DryRun,
    [switch]$SkipVerify
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$Repo = "kingjethro999/darling"

function Ok($m)   { Write-Host "✓ $m" -ForegroundColor Green }
function Step($m) { Write-Host "→ $m" -ForegroundColor White }
function Die($m)  { Write-Host "✗ $m" -ForegroundColor Red; exit 1 }

Write-Host @"
┌─────────────────────────────────────────────────────────┐
│                 Darling Installer                       │
├─────────────────────────────────────────────────────────┤
│  The self-improving desktop AI that grows with you.     │
└─────────────────────────────────────────────────────────┘
"@

# ---------------------------------------------------------------- checks
if (-not [Environment]::Is64BitOperatingSystem) { Die "Darling ships for 64-bit Windows only." }
if ([Environment]::OSVersion.Version.Major -lt 10) { Die "Darling needs Windows 10 or 11." }
Ok "prerequisites ok (Windows x64)"

# ---------------------------------------------------------------- find the release
$api = if ($Version -eq "latest") { "https://api.github.com/repos/$Repo/releases/latest" }
       else { "https://api.github.com/repos/$Repo/releases/tags/$Version" }
Step "Looking up the $Version release"
try {
    $release = Invoke-RestMethod -Uri $api -Headers @{ Accept = "application/vnd.github+json" }
} catch { Die "Could not reach GitHub releases for $Repo ($Version)." }
$asset = $release.assets | Where-Object { $_.name -like "*-setup.exe" } | Select-Object -First 1
if (-not $asset) { Die "Release $($release.tag_name) has no Windows setup yet." }
Ok "found Darling $($release.tag_name)"

$hasFfmpeg = [bool](Get-Command ffplay -ErrorAction SilentlyContinue)
if ($DryRun) {
    Write-Host "Would download: $($asset.browser_download_url)"
    if (-not $hasFfmpeg) { Write-Host "Would run:      winget install --id Gyan.FFmpeg -e" }
    Write-Host "Would run:      $($asset.name) /S"
    exit 0
}

# ---------------------------------------------------------------- FFmpeg (voice in and out)
if (-not $hasFfmpeg) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Step "Installing FFmpeg (for Darling's voice and microphone)"
        winget install --id Gyan.FFmpeg -e --accept-source-agreements --accept-package-agreements --silent | Out-Null
        Ok "FFmpeg installed (open a new terminal for it to be on PATH)"
    } else {
        Write-Host "! winget is missing, so FFmpeg wasn't installed. Darling can still type and act, but voice needs FFmpeg: https://www.gyan.dev/ffmpeg/builds/" -ForegroundColor Yellow
    }
} else {
    Ok "FFmpeg already installed"
}

# ---------------------------------------------------------------- download + install
$setup = Join-Path $env:TEMP $asset.name
Step "Downloading $($asset.name)"
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $setup
if ((Get-Item $setup).Length -le 0) { Die "The download is empty." }
Ok "downloaded"

# The release lists the SHA-256 of every file; a download that doesn't match is refused.
if (-not $SkipVerify) {
    $sums = $release.assets | Where-Object { $_.name -eq "SHA256SUMS" } | Select-Object -First 1
    if (-not $sums) {
        Remove-Item $setup -Force -ErrorAction SilentlyContinue
        Die "Release $($release.tag_name) publishes no SHA256SUMS, so the download can't be verified. Re-run with -SkipVerify only if you trust it."
    }
    $listing = (Invoke-WebRequest -Uri $sums.browser_download_url -UseBasicParsing).Content
    if ($listing -is [byte[]]) { $listing = [System.Text.Encoding]::UTF8.GetString($listing) }
    $line = ($listing -split "`n") | Where-Object { $_ -match ("\s\*?" + [regex]::Escape($asset.name) + "\s*$") } | Select-Object -First 1
    if (-not $line) { Remove-Item $setup -Force -ErrorAction SilentlyContinue; Die "SHA256SUMS doesn't list $($asset.name)." }
    $want = ($line -split "\s+")[0].ToLower()
    $got = (Get-FileHash -Algorithm SHA256 -Path $setup).Hash.ToLower()
    if ($want -ne $got) {
        Remove-Item $setup -Force -ErrorAction SilentlyContinue
        Die "Checksum mismatch for $($asset.name): the download is corrupt or not the published file. Nothing was installed."
    }
    Ok "checksum verified"
}

Step "Installing"
$p = Start-Process -FilePath $setup -ArgumentList "/S" -Wait -PassThru
Remove-Item $setup -Force -ErrorAction SilentlyContinue
if ($p.ExitCode -ne 0) { Die "The installer exited with code $($p.ExitCode)." }
Ok "Darling $($release.tag_name) installed"

Write-Host @"

Next
  1. Open Darling from the Start menu.
  2. On first launch it walks you through free AI keys (Groq, Gemini, OpenRouter…)
     with a link to each provider's free sign-up. Keys stay on this computer.
  3. Say "Hey Darling", or press Ctrl+Alt+Space, and ask for anything.

Uninstall any time from Settings → Apps → Darling.
"@
