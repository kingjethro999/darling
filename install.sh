#!/usr/bin/env bash
# Darling installer for Linux (Ubuntu/Debian, GNOME on X11).
#
#   curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
#
# Downloads the latest .deb from GitHub Releases and installs it with apt, which also pulls
# in what Darling uses to control the desktop (wmctrl, xdotool, ffmpeg, PipeWire tools,
# and PyGObject with AT-SPI for working inside apps), then offers to find AI keys you
# already have on this computer.
# Options:  --version v0.19.0   install a specific release instead of the latest
#           --dry-run           show what would happen, change nothing
#           --skip-verify       install a release that has no SHA256SUMS (older than v0.24)
#           --no-key-search     don't offer to look for AI keys already on this computer
set -euo pipefail

REPO="kingjethro999/darling"
VERSION="latest"
DRY_RUN=0
VERIFY=1
SEEK=1

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a tag, e.g. v0.19.0}"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    --skip-verify) VERIFY=0; shift ;;
    --no-key-search) SEEK=0; shift ;;
    -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

bold=$'\033[1m'; dim=$'\033[2m'; green=$'\033[32m'; red=$'\033[31m'; reset=$'\033[0m'
ok()   { printf '%s✓%s %s\n' "$green" "$reset" "$*"; }
step() { printf '%s→%s %s\n' "$bold" "$reset" "$*"; }
die()  { printf '%s✗ %s%s\n' "$red" "$*" "$reset" >&2; exit 1; }

cat <<'BANNER'
┌─────────────────────────────────────────────────────────┐
│                 Darling Installer                       │
├─────────────────────────────────────────────────────────┤
│  The self-improving desktop AI that grows with you.     │
└─────────────────────────────────────────────────────────┘
BANNER

# ---------------------------------------------------------------- checks
[ "$(uname -s)" = "Linux" ] || die "This installer is for Linux. On Windows use install.ps1."
case "$(uname -m)" in
  x86_64|amd64) ;;
  *) die "Darling ships for x86_64 only right now (found $(uname -m))." ;;
esac
command -v apt-get >/dev/null 2>&1 || die "apt was not found. Darling's package is a .deb for Ubuntu/Debian."
command -v curl >/dev/null 2>&1 || die "curl is required: sudo apt-get install -y curl"
ok "prerequisites ok (Linux x86_64, apt, curl)"

if [ "${XDG_SESSION_TYPE:-x11}" = "wayland" ]; then
  printf '%s! You are on Wayland. Darling controls windows through X11; log in with "Ubuntu on Xorg" for full control.%s\n' "$dim" "$reset"
fi

# ---------------------------------------------------------------- find the release
if [ "$VERSION" = "latest" ]; then
  api="https://api.github.com/repos/$REPO/releases/latest"
else
  api="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
fi
step "Looking up the ${VERSION} release"
json="$(curl -fsSL -H 'Accept: application/vnd.github+json' "$api")" \
  || die "Could not reach GitHub releases for $REPO ($VERSION)."
url="$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*_amd64\.deb"' | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/')"
tag="$(printf '%s' "$json" | grep -o '"tag_name": *"[^"]*"' | head -n1 | sed 's/.*"\([^"]*\)"$/\1/')"
sums_url="$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*/SHA256SUMS"' | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/')"
[ -n "$url" ] || die "Release $VERSION has no .deb asset yet."
ok "found Darling $tag"

if [ "$DRY_RUN" = 1 ]; then
  echo "Would download: $url"
  echo "Would run:      sudo apt-get install -y ./$(basename "$url")"
  [ "$SEEK" = 1 ] && echo "Would offer:    jarvis --import-keys (find AI keys already on this computer)"
  exit 0
fi

# ---------------------------------------------------------------- download + install
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
deb="$tmp/$(basename "$url")"
step "Downloading $(basename "$url")"
curl -fL --progress-bar "$url" -o "$deb" || die "Download failed."
[ -s "$deb" ] || die "The download is empty."
ok "downloaded"

# The release lists the SHA-256 of every file; a download that doesn't match is refused.
if [ "$VERIFY" = 1 ]; then
  [ -n "$sums_url" ] || die "Release $tag publishes no SHA256SUMS, so the download can't be verified. Re-run with --skip-verify only if you trust it."
  command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required to verify the download (coreutils)."
  curl -fsSL "$sums_url" -o "$tmp/SHA256SUMS" || die "Could not download SHA256SUMS."
  want="$(grep " $(basename "$deb")\$" "$tmp/SHA256SUMS" | awk '{print $1}' | head -n1)"
  [ -n "$want" ] || die "SHA256SUMS doesn't list $(basename "$deb")."
  got="$(sha256sum "$deb" | awk '{print $1}')"
  [ "$want" = "$got" ] || die "Checksum mismatch for $(basename "$deb"): the download is corrupt or not the published file. Nothing was installed."
  ok "checksum verified"
fi

step "Installing (apt will ask for your password)"
sudo apt-get install -y "$deb" || die "apt could not install the package."
ok "Darling $tag installed"

# ---------------------------------------------------------------- your AI keys
# Darling can reuse AI keys already on this computer. The look runs locally: the keys never
# reach an AI model, only their last four characters and lengths are shown, and nothing is
# saved until you agree. Under `curl | bash` the script itself is on stdin, so questions
# are read from the terminal.
if [ "$SEEK" = 1 ] && (: </dev/tty) 2>/dev/null && command -v jarvis >/dev/null 2>&1; then
  printf '\n%sLook for AI keys you already have on this computer?%s\n' "$bold" "$reset"
  printf '%sDarling reads shell profiles, .env files and other AI apps'"'"' settings, never\n' "$dim"
  printf 'browsers, password managers or SSH keys. Keys stay on this computer and never reach\n'
  printf 'an AI model; you see only their last four characters.%s\n' "$reset"
  printf 'Look now? [Y/n] '
  read -r answer </dev/tty || answer=n
  case "$answer" in
    [nN]*) ok "skipped (Darling can look later, from Settings › AI Providers)" ;;
    *) jarvis --import-keys </dev/tty \
         || printf '%s! The key search didn'"'"'t finish. Add your keys in Darling instead.%s\n' "$dim" "$reset" ;;
  esac
fi

cat <<EOF

${bold}Next${reset}
  1. Open ${bold}Darling${reset} from your app menu (or run: jarvis).
  2. On first launch it offers to find your keys, and links to free ones (Groq, NVIDIA,
     OpenRouter, Gemini) if you need them. Keys stay on this computer.
  3. Say ${bold}"Hey Darling"${reset}, or press Ctrl+Alt+Space, and ask for anything.

${dim}Uninstall any time:  sudo apt-get remove darling${reset}
EOF
