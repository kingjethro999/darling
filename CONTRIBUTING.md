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

## Commits and versioning (read this before committing)

- **One logical change per commit** — a feature, a fix, a refactor, a docs
  section. Small commits are the point: any single change should be trivial
  to revert on its own.
- Message style: `feat(ui): ...`, `fix(anim): ...`, `docs(readme): ...`,
  `ci: ...`, `chore(repo): ...`. Imperative, lowercase after the colon.
- **Every commit bumps the version.** The committed pre-commit hook
  (`.githooks/pre-commit` -> `scripts/version_bump.py`) increments `VERSION`
  by one step and mirrors it into `Cargo.toml`, `Cargo.lock`, `package.json`
  and `src-tauri/tauri.conf.json`, staging those files into the same commit.
  Patch carries at 9 (`0.0.9 -> 0.1.0`), minor carries at 99
  (`0.99.9 -> 1.0.0`). Full rules: `CLAUDE.md`, "Versioning".
- Never hand-edit `VERSION` to set a release number. Hand-editing a mirror
  file's version is fine only if the bump hook immediately re-syncs it —
  simpler: let the hook do it.
- Escape hatch for a throwaway local commit: `DARLING_NO_BUMP=1 git commit ...`.

## Pull requests

- [ ] `npm test`, `cargo fmt --check`, and
      `python3 scripts/version_bump.py --check` all pass.
- [ ] UI changes include before/after screenshots at 1360x860.
- [ ] New behavior has a test or a `cargo run -p jarvis-core --example smoke`
      note explaining how it was verified.
- [ ] Match the surrounding code style; keep the HUD dependency-free
      (no UI frameworks — springs and canvas only).
- [ ] No secrets, `.env` files, or build artifacts (`target/`, `dist/`,
      `node_modules/`) in the diff.
