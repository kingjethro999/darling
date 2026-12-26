#!/usr/bin/env bash
# Darling installer for Linux (x86_64 and aarch64).
#
#   curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
#
# Picks the best package for this computer from GitHub Releases:
#   - Ubuntu/Debian (apt-get): .deb (auto-registers APT repo when signed)
#   - Fedora/RHEL/openSUSE (dnf/zypper/rpm): .rpm
#   - Any other distro (or --appimage): portable AppImage in ~/.local/bin/darling
#
# Verifies every download against the release's SHA256SUMS, then offers to find AI keys
# you already have on this computer.
# Options:  --version v0.46.3   install a specific release instead of the latest
#           --appimage          install the portable AppImage instead of a native package
#           --dry-run           show what would happen, change nothing
#           --skip-verify       install a release that has no SHA256SUMS (older than v0.24)
#           --no-key-search     don't offer to look for AI keys already on this computer
set -euo pipefail

REPO="kingjethro999/darling"
VERSION="latest"
DRY_RUN=0
VERIFY=1
SEEK=1
FORCE_APPIMAGE=0

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a tag, e.g. v0.46.3}"; shift 2 ;;
    --appimage) FORCE_APPIMAGE=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --skip-verify) VERIFY=0; shift ;;
    --no-key-search) SEEK=0; shift ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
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
raw_arch="$(uname -m)"
case "$raw_arch" in
  x86_64|amd64)
    deb_arch="amd64"
    rpm_arch="x86_64"
    appimage_pat="_(amd64|x86_64)\.AppImage"
    arch_label="x86_64"
    ;;
  aarch64|arm64)
    deb_arch="arm64"
    rpm_arch="aarch64"
    appimage_pat="_(aarch64|arm64)\.AppImage"
    arch_label="aarch64"
    ;;
  *)
    die "Darling ships for x86_64 and aarch64 Linux (found ${raw_arch})."
    ;;
esac
command -v curl >/dev/null 2>&1 || die "curl is required to download Darling."

if [ "$FORCE_APPIMAGE" = 1 ]; then
  mode="appimage"
elif command -v apt-get >/dev/null 2>&1; then
  mode="deb"
elif command -v dnf >/dev/null 2>&1 || command -v zypper >/dev/null 2>&1 || command -v rpm >/dev/null 2>&1; then
  mode="rpm"
else
  mode="appimage"
fi
ok "prerequisites ok (Linux ${arch_label}, format: ${mode}, curl)"

if [ "${XDG_SESSION_TYPE:-x11}" = "wayland" ]; then
  printf '%s! You are on Wayland. Darling runs natively and uses ydotool/AT-SPI where available; X11 gives the fullest window control.%s\n' "$dim" "$reset"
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
tag="$(printf '%s' "$json" | grep -o '"tag_name": *"[^"]*"' | head -n1 | sed 's/.*"\([^"]*\)"$/\1/')"
sums_url="$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*/SHA256SUMS"' | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/')"

find_url() {
  local pattern="$1"
  printf '%s' "$json" | grep -Eo "\"browser_download_url\": *\"[^\"]*${pattern}\"" | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/' || true
}

url=""
case "$mode" in
  deb)
    url="$(find_url "_${deb_arch}\.deb")"
    if [ -z "$url" ]; then
      url="$(find_url "$appimage_pat")"
      [ -n "$url" ] && mode="appimage"
    fi
    ;;
  rpm)
    url="$(find_url "\.${rpm_arch}\.rpm")"
    if [ -z "$url" ]; then
      url="$(find_url "$appimage_pat")"
      [ -n "$url" ] && mode="appimage"
    fi
    ;;
  appimage)
    url="$(find_url "$appimage_pat")"
    ;;
esac

[ -n "$url" ] || die "Release $VERSION has no compatible ${mode} asset for ${arch_label} yet."
ok "found Darling $tag ($(basename "$url"))"

if [ "$DRY_RUN" = 1 ]; then
  echo "Would download: $url"
  case "$mode" in
    deb) echo "Would run:      sudo apt-get install -y ./$(basename "$url")" ;;
    rpm)
      if command -v dnf >/dev/null 2>&1; then
        echo "Would run:      sudo dnf install -y ./$(basename "$url")"
      elif command -v zypper >/dev/null 2>&1; then
        echo "Would run:      sudo zypper --non-interactive install --allow-unsigned-rpm ./$(basename "$url")"
      else
        echo "Would run:      sudo rpm -Uvh ./$(basename "$url")"
      fi
      ;;
    appimage)
      echo "Would install:  ${HOME}/.local/bin/darling (plus desktop entry)"
      ;;
  esac
  [ "$SEEK" = 1 ] && echo "Would offer:    jarvis --import-keys (find AI keys already on this computer)"
  exit 0
fi

# ---------------------------------------------------------------- download + verify
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
pkg="$tmp/$(basename "$url")"
step "Downloading $(basename "$url")"
curl -fL --progress-bar "$url" -o "$pkg" || die "Download failed."
[ -s "$pkg" ] || die "The download is empty."
ok "downloaded"

# The release lists the SHA-256 of every file; a download that doesn't match is refused.
if [ "$VERIFY" = 1 ]; then
  [ -n "$sums_url" ] || die "Release $tag publishes no SHA256SUMS, so the download can't be verified. Re-run with --skip-verify only if you trust it."
  command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required to verify the download (coreutils)."
  curl -fsSL "$sums_url" -o "$tmp/SHA256SUMS" || die "Could not download SHA256SUMS."
  want="$(grep " $(basename "$pkg")\$" "$tmp/SHA256SUMS" | awk '{print $1}' | head -n1)"
  [ -n "$want" ] || die "SHA256SUMS doesn't list $(basename "$pkg")."
  got="$(sha256sum "$pkg" | awk '{print $1}')"
  [ "$want" = "$got" ] || die "Checksum mismatch for $(basename "$pkg"): the download is corrupt or not the published file. Nothing was installed."
  ok "checksum verified"
fi

# ---------------------------------------------------------------- install
launch_bin="jarvis"
case "$mode" in
  deb)
    step "Installing .deb (apt will ask for your password)"
    sudo apt-get install -y "$pkg" || die "apt could not install the package."
    ;;
  rpm)
    step "Installing .rpm (your package manager will ask for your password)"
    if command -v dnf >/dev/null 2>&1; then
      sudo dnf install -y "$pkg" || die "dnf could not install the package."
    elif command -v zypper >/dev/null 2>&1; then
      sudo zypper --non-interactive install --allow-unsigned-rpm "$pkg" || die "zypper could not install the package."
    else
      sudo rpm -Uvh "$pkg" || die "rpm could not install the package."
    fi
    ;;
  appimage)
    step "Installing portable AppImage to ${HOME}/.local/bin/darling"
    mkdir -p "${HOME}/.local/bin" "${HOME}/.local/share/applications"
    install -m 0755 "$pkg" "${HOME}/.local/bin/darling"
    cat > "${HOME}/.local/share/applications/darling.desktop" <<EOF
[Desktop Entry]
Name=Darling
Comment=Desktop AI assistant with real system control
Exec=${HOME}/.local/bin/darling
Terminal=false
Type=Application
Categories=Utility;
StartupNotify=true
EOF
    launch_bin="${HOME}/.local/bin/darling"
    ;;
esac
ok "Darling $tag installed"

# ---------------------------------------------------------------- your AI keys
if [ "$SEEK" = 1 ] && (: </dev/tty) 2>/dev/null && command -v "$launch_bin" >/dev/null 2>&1; then
  printf '\n%sLook for AI keys you already have on this computer?%s\n' "$bold" "$reset"
  printf '%sDarling reads shell profiles, .env files and other AI apps'"'"' settings, never\n' "$dim"
  printf 'browsers, password managers or SSH keys. Keys stay on this computer and never reach\n'
  printf 'an AI model; you see only their last four characters.%s\n' "$reset"
  printf 'Look now? [Y/n] '
  read -r answer </dev/tty || answer=n
  case "$answer" in
    [nN]*) ok "skipped (Darling can look later, from Settings › AI Providers)" ;;
    *) "$launch_bin" --import-keys </dev/tty \
         || printf '%s! The key search didn'"'"'t finish. Add your keys in Darling instead.%s\n' "$dim" "$reset" ;;
  esac
fi

cat <<EOF

${bold}Next${reset}
  1. Open ${bold}Darling${reset} from your app menu (or run: ${launch_bin}).
  2. On first launch it offers to find your keys, and links to free ones (Groq, NVIDIA,
     OpenRouter, Gemini) if you need them. Keys stay on this computer.
  3. Say ${bold}"Hey Darling"${reset}, or press Ctrl+Alt+Space, and ask for anything.

${dim}Uninstall any time:  $(case "$mode" in deb) echo "sudo apt-get remove darling" ;; rpm) echo "sudo dnf remove darling" ;; appimage) echo "rm -f ~/.local/bin/darling ~/.local/share/applications/darling.desktop" ;; esac)${reset}
EOF
