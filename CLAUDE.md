# Darling — agent context & working agreement

Darling is a native Linux desktop assistant (Tauri 2): say "Hey Darling"
(detected on-device), and it controls the machine through verified tools,
with spoken replies and an authorization sheet for anything risky.

## Commands

| Task | Command |
| --- | --- |
| Dev (HUD hot-reload) | `npm run dev` |
| HUD only in browser | `npm run ui:dev` (port 1420, mock backend) |
| Release build (.deb) | `npm run build` |
| Tests + type-check | `npm test` |
| Rust only | `cargo test --workspace` |
| Format check | `cargo fmt --check` |
| Brain/tools smoke (no UI) | `cargo run -p jarvis-core --example smoke -- "question"` |
| Version-sync check | `python3 scripts/version_bump.py --check` |
| Bump-logic tests | `python3 scripts/test_version_bump.py` |
| Activate hooks (once) | `./scripts/setup-hooks.sh` |

## Layout

```
crates/jarvis-core   Config, LLM client, agent loop, tools, sys wrappers,
                     safety, sudo, voice, wake word, screen, apps, fastpath.
                     No UI. Fully unit-testable.
src-tauri/          Tauri shell only: window, tray, hotkeys, wake loop,
                     voice sessions, IPC commands/events, Host impl.
ui/                 HUD (TypeScript, no framework): canvas reactor,
                     spring system, panels, composer, sheets.
assets/             Wake-word ONNX models (used) + legacy .tflite variants,
                     logo SVGs + exported app icons.
scripts/            version_bump.py (commit hook logic) + its tests.
.githooks/          Committed git hooks (pre-commit version bumper).
.github/workflows/  CI (Rust + frontend + version sync) and Release (.deb).
```

Python 3.10+ is needed for the hook scripts (stdlib only).
