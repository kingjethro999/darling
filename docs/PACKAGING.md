# Packaging, Repositories & Signed Auto-Updates

Darling's release pipeline (`.github/workflows/release.yml`) builds native packages across four GitHub-hosted runners whenever a `v*.*.*` tag is pushed:

- **Linux (`x86_64` & `aarch64`):** `.deb`, `.rpm`, `.AppImage`, and universal `.tar.gz`
- **Windows (`x86_64`):** `.exe` (NSIS) and `.msi`
- **macOS (`aarch64`):** `.dmg` and `.app.tar.gz`

Three optional maintainer-only secrets unlock automated publishing for:

1. **Self-registering GitHub Pages APT repository** (`sudo apt update && sudo apt upgrade` on Ubuntu/Debian)
2. **Signed Tauri in-app auto-updater manifest** (`latest.json` for 5-hour background updates & auto-restart)
3. **Ubuntu Snap Store** (`snap/snapcraft.yaml`)

Until each secret is added, the corresponding release job skips cleanly and Darling still ships all binaries plus `SHA256SUMS`.

---

## 1. APT Repository (GitHub Pages + GPG)

1. Generate a passwordless GPG signing key locally (or set `GPG_PASSPHRASE` as a second secret if you use a passphrase):

   ```bash
   gpg --batch --passphrase '' --quick-gen-key "Darling Releases <releases@darling.dev>" rsa4096 sign 0
   ```

2. Export the binary public keyring into the repo (safe to commit — this gets bundled into `/usr/share/keyrings/darling-archive-keyring.gpg` inside every `.deb`):

   ```bash
   gpg --export "Darling Releases" > src-tauri/packaging/darling-archive-keyring.gpg
   ```

3. Upload the private key to GitHub Actions secrets (never commit it):

   ```bash
   gpg --armor --export-secret-keys "Darling Releases" | gh secret set GPG_PRIVATE_KEY
   ```

4. Enable **GitHub Pages** in repository **Settings → Pages → Source: Deploy from a branch → `gh-pages` / `(root)`** (after the first release creates the `gh-pages` branch, or run `gh api` once the branch exists).

After that, installing any `.deb` once automatically registers `/etc/apt/sources.list.d/darling.list` and `/usr/share/keyrings/darling-archive-keyring.gpg` so `sudo apt update && sudo apt upgrade` picks up future releases for both `amd64` and `arm64`.

If `apt update` reports `Could not connect to kingjethro999.github.io:443`,
the machine could not reach GitHub Pages; this is a transport failure before APT
can check the repository signature or package index. Confirm that the Pages
deployment succeeded, then retry with `sudo apt-get update -o Acquire::Retries=3`.
Other repositories may still update, and APT can continue using older cached
Darling indexes until the Pages host is reachable again.

---

## 2. Signed Tauri Auto-Updater (5-Hour Check + Auto-Restart)

Darling checks for updates on launch and every 5 hours while active (foreground or background tray). When a signed `latest.json` is configured, it verifies signatures cryptographically before downloading, installing, and restarting. Without a signing key, Darling falls back to SHA-256-verified downloads from GitHub Releases (against `SHA256SUMS`).

1. Generate a Tauri signing keypair locally:

   ```bash
   npx tauri signer generate -w ~/.tauri/darling.key
   ```

2. Upload the private key (and password, if you entered one) to GitHub Secrets:

   ```bash
   gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/darling.key
   # If you set a password:
   gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
   ```

3. Paste the contents of `~/.tauri/darling.key.pub` into `src-tauri/packaging/updater.pubkey` and commit it.

Once populated, CI passes `--config src-tauri/packaging/tauri.updater.conf.json`, generates `.sig` files alongside release artifacts, and publishes `latest.json` to GitHub Releases.

---

## 3. Snap Store (`snap/snapcraft.yaml`)

1. Register the Snap name (must be globally unique on Snapcraft):

   ```bash
   snapcraft register darling-desktop
   ```

   If you choose a different name, update `name:` and `apps:` in `snap/snapcraft.yaml` to match.

2. Export a store credential scoped to this snap to a temporary file (piping stdout directly hides Snapcraft's interactive login prompt), upload it to GitHub Secrets, and delete the temp file:

   ```bash
   snapcraft export-login --snaps=darling-desktop \
     --acls=package_access,package_push,package_update,package_release /tmp/snap.cred
   gh secret set SNAPCRAFT_STORE_CREDENTIALS < /tmp/snap.cred
   rm -f /tmp/snap.cred
   ```

3. Because Darling controls desktop windows, audio, accessibility APIs, and runs user-requested shell commands, `snap/snapcraft.yaml` uses `confinement: classic`. Canonical requires a quick manual review request on the Snapcraft forum before classic-confinement snaps can be released to the `stable` channel.
