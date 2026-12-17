# Darling installer for Windows 10/11 (x64).
#
#   irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
#
# Downloads the latest Windows setup from GitHub Releases, makes sure FFmpeg is present
# (Darling plays its voice and records the microphone through it), and installs Darling
# for the current user. Administrator actions inside Darling use the normal Windows
# permission prompt (UAC) when you approve them; no password is ever stored. Then it offers
# to find AI keys you already have on this computer.
#   -Version v0.19.0   install a specific release instead of the latest
#   -DryRun            show what would happen, change nothing
#   -SkipVerify        install a release that has no SHA256SUMS (older than v0.24)
#   -NoKeySearch       don't offer to look for AI keys already on this computer

param(
    [string]$Version = "latest",
    [switch]$DryRun,
    [switch]$SkipVerify,
    [switch]$NoKeySearch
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
    if (-not $NoKeySearch) { Write-Host "Would offer:    jarvis.exe --import-keys (find AI keys already on this computer)" }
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

# ---------------------------------------------------------------- your AI keys
# Darling can reuse AI keys already on this computer. The look runs locally: the keys never
# reach an AI model, only their last four characters and lengths are shown, and nothing is
# saved until you agree. Darling is a windowed app with no console, so it writes what it
# found to a report file, which is shown here and deleted.

# Where the per-user installer put Darling: %LOCALAPPDATA%\Darling, or what its uninstall
# entry says.
function Find-Darling {
    $places = @()
    $entry = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" -ErrorAction SilentlyContinue |
        Where-Object { $_.DisplayName -eq "Darling" } | Select-Object -First 1
    if ($entry -and $entry.InstallLocation) { $places += Join-Path $entry.InstallLocation.Trim('"') "jarvis.exe" }
    if ($entry -and $entry.DisplayIcon) { $places += ($entry.DisplayIcon -replace ',\d+$', '').Trim('"') }
    $places += Join-Path $env:LOCALAPPDATA "Darling\jarvis.exe"
    $places | Where-Object { $_ -like "*.exe" -and (Test-Path $_) } | Select-Object -First 1
}

# Runs `jarvis.exe --import-keys` with extra arguments, shows its report, returns its exit code.
function Invoke-KeySearch($Exe, [string[]]$Extra) {
    $report = Join-Path $env:TEMP "darling-keys-$PID.txt"
    $argv = @("--import-keys") + $Extra + @("--report", "`"$report`"")
    $p = Start-Process -FilePath $Exe -ArgumentList $argv -Wait -PassThru -WindowStyle Hidden
    if (Test-Path $report) {
        Get-Content $report | ForEach-Object { Write-Host "  $_" }
        Remove-Item $report -Force -ErrorAction SilentlyContinue
    }
    $p.ExitCode
}

$interactive = [Environment]::UserInteractive -and -not ([Environment]::GetCommandLineArgs() -match '^-NonI')
if (-not $NoKeySearch -and $interactive) {
    $exe = Find-Darling
    if ($exe) {
        Write-Host ""
        Write-Host "Look for AI keys you already have on this computer?" -ForegroundColor White
        Write-Host "Darling reads PowerShell profiles, .env files and other AI apps' settings, never" -ForegroundColor DarkGray
        Write-Host "browsers, password managers or SSH keys. Keys stay on this computer and never reach" -ForegroundColor DarkGray
        Write-Host "an AI model; you see only their last four characters." -ForegroundColor DarkGray
        if ((Read-Host "Look now? [Y/n]") -match '^[nN]') {
            Ok "skipped (Darling can look later, from Settings > AI Providers)"
        } elseif ((Invoke-KeySearch $exe @()) -eq 3) {
            # 3: keys were found and nothing is imported until you say so.
            if ((Read-Host "Import the keys marked +? [Y/n]") -match '^[nN]') {
                Ok "nothing imported"
            } elseif ((Invoke-KeySearch $exe @("--yes")) -ne 0) {
                Write-Host "! The keys weren't saved. Add them in Darling instead." -ForegroundColor Yellow
            }
        }
    }
}

Write-Host @"

Next
  1. Open Darling from the Start menu.
  2. On first launch it offers to find your keys, and links to free ones (Groq, NVIDIA,
     OpenRouter, Gemini) if you need them. Keys stay on this computer.
  3. Say "Hey Darling", or press Ctrl+Alt+Space, and ask for anything.

Uninstall any time from Settings → Apps → Darling.
"@
