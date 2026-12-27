#!/usr/bin/env bash
# Build and GPG-sign a multi-arch (amd64 + arm64) APT repository for GitHub Pages.
#
# Usage:
#   scripts/build_apt_repo.sh --debs <dir> --out <dir> --key-id <fpr> \
#       [--existing-pool <dir>] [--keep 3] [--repo kingjethro999/darling]
#
# Environment:
#   GPG_PASSPHRASE  Optional passphrase for the signing key (empty for passwordless keys).
set -euo pipefail

DEBS_DIR=""
OUT_DIR=""
KEY_ID=""
EXISTING_POOL=""
KEEP=3
REPO="kingjethro999/darling"

while [ $# -gt 0 ]; do
  case "$1" in
    --debs) DEBS_DIR="${2:?--debs requires a directory}"; shift 2 ;;
    --out) OUT_DIR="${2:?--out requires a directory}"; shift 2 ;;
    --key-id) KEY_ID="${2:?--key-id requires a GPG key id/fingerprint}"; shift 2 ;;
    --existing-pool) EXISTING_POOL="${2:?--existing-pool requires a directory}"; shift 2 ;;
    --keep) KEEP="${2:?--keep requires a positive integer}"; shift 2 ;;
    --repo) REPO="${2:?--repo requires owner/name}"; shift 2 ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

[ -n "$DEBS_DIR" ] && [ -d "$DEBS_DIR" ] || { echo "Error: --debs directory missing" >&2; exit 2; }
[ -n "$OUT_DIR" ] || { echo "Error: --out directory required" >&2; exit 2; }
[ -n "$KEY_ID" ] || { echo "Error: --key-id required" >&2; exit 2; }

command -v dpkg-scanpackages >/dev/null 2>&1 || { echo "Error: dpkg-scanpackages not found (install dpkg-dev)" >&2; exit 1; }
command -v apt-ftparchive >/dev/null 2>&1 || { echo "Error: apt-ftparchive not found (install apt-utils)" >&2; exit 1; }
command -v gpg >/dev/null 2>&1 || { echo "Error: gpg not found" >&2; exit 1; }

mkdir -p "$OUT_DIR/pool/main"
if [ -n "$EXISTING_POOL" ] && [ -d "$EXISTING_POOL" ]; then
  find "$EXISTING_POOL" -maxdepth 1 -name '*.deb' -exec cp -n {} "$OUT_DIR/pool/main/" \;
fi

mapfile -t debs < <(find "$DEBS_DIR" -type f -name '*.deb' | sort)
copied=0
for deb in "${debs[@]}"; do
  cp -f "$deb" "$OUT_DIR/pool/main/"
  copied=$((copied + 1))
done
if [ "$copied" -eq 0 ]; then
  echo "Error: no .deb files found in $DEBS_DIR" >&2
  exit 1
fi

# Keep only the newest --keep packages per architecture so gh-pages stays under 1 GB.
for arch in amd64 arm64; do
  mapfile -t pkgs < <(find "$OUT_DIR/pool/main" -maxdepth 1 -name "*_${arch}.deb" -printf '%f\n' | sort -Vr)
  if [ "${#pkgs[@]}" -gt "$KEEP" ]; then
    for old in "${pkgs[@]:$KEEP}"; do
      rm -f "$OUT_DIR/pool/main/$old"
    done
  fi
done

# Generate per-arch Packages indices from OUT_DIR so paths stay relative (pool/main/...).
(
  cd "$OUT_DIR"
  for arch in amd64 arm64; do
    dir="dists/stable/main/binary-${arch}"
    mkdir -p "$dir"
    dpkg-scanpackages --arch "$arch" --multiversion pool/main > "${dir}/Packages"
    gzip -9 -c "${dir}/Packages" > "${dir}/Packages.gz"
  done

  apt-ftparchive \
    -o APT::FTPArchive::Release::Origin="Darling" \
    -o APT::FTPArchive::Release::Label="Darling" \
    -o APT::FTPArchive::Release::Suite="stable" \
    -o APT::FTPArchive::Release::Codename="stable" \
    -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
    -o APT::FTPArchive::Release::Components="main" \
    -o APT::FTPArchive::Release::Description="Darling desktop AI assistant APT repository" \
    release dists/stable > dists/stable/Release
)

gpg_args=(--batch --yes --pinentry-mode loopback --local-user "$KEY_ID")
if [ -n "${GPG_PASSPHRASE:-}" ]; then
  gpg_args+=(--passphrase "$GPG_PASSPHRASE")
else
  gpg_args+=(--passphrase "")
fi

gpg "${gpg_args[@]}" --clearsign -o "$OUT_DIR/dists/stable/InRelease" "$OUT_DIR/dists/stable/Release"
gpg "${gpg_args[@]}" -abs -o "$OUT_DIR/dists/stable/Release.gpg" "$OUT_DIR/dists/stable/Release"
gpg --export "$KEY_ID" > "$OUT_DIR/darling-archive-keyring.gpg"

owner="${REPO%%/*}"
name="${REPO#*/}"
pages_url="https://${owner}.github.io/${name}/apt"
parent_dir="$(dirname "$OUT_DIR")"
mkdir -p "$parent_dir"
cat > "$parent_dir/index.html" <<EOF
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Darling APT Repository</title>
  <style>
    body { font-family: system-ui, sans-serif; max-width: 720px; margin: 3rem auto; padding: 0 1.25rem; background: #04070a; color: #e4f3f9; line-height: 1.55; }
    pre { background: #0c141a; border: 1px solid rgba(130,220,255,0.2); padding: 1rem; border-radius: 10px; overflow-x: auto; }
    a { color: #74e2ff; }
  </style>
</head>
<body>
  <h1>Darling APT Repository</h1>
  <p>Ubuntu and Debian packages (<code>amd64</code> &amp; <code>arm64</code>) for <a href="https://github.com/${REPO}">Darling</a>.</p>
  <pre><code>curl -fsSL ${pages_url}/darling-archive-keyring.gpg | sudo tee /usr/share/keyrings/darling-archive-keyring.gpg &gt; /dev/null
echo "deb [arch=amd64,arm64 signed-by=/usr/share/keyrings/darling-archive-keyring.gpg] ${pages_url} stable main" | sudo tee /etc/apt/sources.list.d/darling.list &gt; /dev/null
sudo apt update &amp;&amp; sudo apt install darling</code></pre>
</body>
</html>
EOF

echo "APT repository built in $OUT_DIR (keeping up to $KEEP versions per arch)"
