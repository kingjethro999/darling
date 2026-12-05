# Contributing to Darling

Thanks for helping. Darling is a single-developer project with an
AI-assisted workflow, so the rules below exist to keep the history easy to
review and revert.

## Before you start

System packages (Ubuntu 24.04):

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev build-essential pkg-config \
  wmctrl xdotool ffmpeg
```

Node 20+ and a current stable Rust toolchain are also required.
`.cargo/config.toml` pins `gcc-13` for C dependencies on this machine class —
see `README.md`.

## Run it

```bash
npm install
./scripts/setup-hooks.sh   # one-time: activate the version-bump hook
npm run dev                # Tauri dev with HUD hot-reload (port 1420)
npm run ui:dev             # HUD only, in a browser (mock backend)
npm test                   # cargo test --workspace + tsc --noEmit -p ui
cargo fmt --check          # formatting must stay clean
```

Copy `.env.example` to `.env` (or `~/.config/darling/.env`) and fill in at
least one provider key.
