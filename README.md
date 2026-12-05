<p align="center"><img src="assets/logo.svg" width="120" alt="Darling logo" /></p>

# Darling

A native Linux desktop assistant with a HUD interface and real control over the machine. Say **"Hey Darling"** from anywhere. Built with Tauri 2: a Rust backend in the system WebKit view, so it starts fast and uses little memory.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/tags)

**Read this in:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## What it does

- **Wake word and voice.** "Hey Darling" is detected on-device (openWakeWord models running on ONNX Runtime; no audio leaves the machine until you've said it). Whatever you say right after the wake phrase is kept, and listening stops when you stop talking. Ctrl+Alt+Space also starts listening.
- **Speaks back.** Replies are spoken aloud as soon as they are complete — one voice request per reply, to stay within the free cloud-voice quota — using Fish Audio through OpenRouter, with the system voice (`spd-say`) as an automatic fallback. There are three voices (female, male, friendly). Switch in Settings, or just say "switch to the male voice".
- **Controls the desktop.** It can open, focus, close and arrange apps and windows; set volume, brightness and mute; control media players; manage Wi-Fi, Bluetooth, timers, notifications and the clipboard; type text and press keys; open files and URLs; lock, suspend or reboot.
- **Admin tasks.** It can install packages, run updates and change system settings with sudo. You unlock it with your password, and every command still needs your approval.
- **Sees and searches.** It can read your screen through a screenshot sent to a vision model, and search the web through Tavily.
- **Centered composer.** One floating pill at the bottom center (mic, input, voice toggle, send) — the one obvious place to talk or type, in every window state.
- **Live telemetry.** CPU, memory, disk, network, battery, volume and brightness, with sliders you can drag directly.

## How it avoids mistakes

| Layer               | What it does                                                                                                                                                                                                                                                                                                        |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Verified tools      | Every action reads the system state back, for example the volume after setting it or whether the window actually appeared. The model may not claim success unless the result says `ok: true`.                                                                                                                       |
| Authorization sheet | Admin (sudo) commands, closing windows, writing files, killing processes, non-read-only shell commands, turning radios off and power actions all need your approval. The sheet denies after 90 seconds with no answer.                                                                                              |
| Hard blocks         | Commands like `rm -rf /`, `mkfs`, `dd` to disks, fork bombs and `curl \| sh` are never run, even with sudo, even if approved.                                                                                                                                                                                       |
| Sudo password       | Asked for when Darling starts and checked with `sudo -v`. It is kept only in memory (zeroed when freed) and passed to `sudo` through a private askpass helper. It is never written to disk, never put on a command line, and never sent to the AI. It is forgotten when Darling quits or when you click the shield. |
| Sensitive paths     | Reading `.ssh`, `.env`, keyrings or browser profiles needs approval, because the contents would go to the AI provider.                                                                                                                                                                                              |
| Local fast path     | Unambiguous commands such as "volume 30", "mute", "next song", "open firefox" or "lock" run locally in about 100 ms with no model involved.                                                                                                                                                                         |
| Provider fallback   | Tries Groq first, then Gemini, NVIDIA and OpenRouter. It only switches provider before any text has been shown.                                                                                                                                                                                                     |
| Audit log           | Every action is recorded in `~/.local/share/darling/actions.log`.                                                                                                                                                                                                                                                   |

## Setup

One-time system packages:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
```

Keys are read from `.env` in this folder, or from `~/.config/darling/.env` for an installed build:

| Variable                                                 | Used for                                                |
| -------------------------------------------------------- | ------------------------------------------------------- |
| `GROQ_API_KEY`, `GROQ_MODEL`                             | Main brain and voice transcription (required for voice) |
| `GEMINI_API_KEY`, `NVIDIA_API_KEY`, `OPENROUTER_API_KEY` | Fallback brains; OpenRouter also provides the voice     |
| `TAVILY_API_KEY`                                         | Web search                                              |
| `DARLING_TTS`                                            | `cloud` (default), `system` (spd-say) or `off`          |

Your name, voice and toggles are saved in `~/.config/darling/prefs.json`. The password is never saved there or anywhere else.

The wake-word models are in `assets/` (`melspectrogram.onnx`, `embedding_model.onnx`, `hey_darling.onnx` + `.data`) and are bundled into release builds.

## Run

```bash
npm install
npm run dev        # development, with hot reload for the HUD
npm run build      # release .deb in target/release/bundle/deb/
npm test           # Rust unit tests + TypeScript type-check
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # brain + tools, no UI
```

`.cargo/config.toml` builds C dependencies with `gcc-13`. This machine's GCC 15 emits assembly that Ubuntu 24.04's binutils 2.42 can't read.

## Keys

| Key              | Action                                      |
| ---------------- | ------------------------------------------- |
| "Hey Darling"    | Talk, hands-free                            |
| Ctrl+Alt+Space   | Talk (press again to stop early)            |
| Ctrl+Alt+D       | Show or hide Darling                        |
| Enter / send     | Send the typed message                      |
| `/`              | Focus the command bar                       |
| Esc              | Stop speaking or cancel the current request |
| ↑ / ↓            | Previous commands                           |
| Ctrl+Enter / Esc | Approve / deny an authorization             |

Closing the window hides it to the tray. Quit from the tray menu.

## Layout

```
crates/jarvis-core   brain, tools, safety, sudo, voice, wake word, screen capture — no UI, fully testable
src-tauri            window, tray, hotkeys, wake loop, IPC bridge
ui                   HUD (TypeScript, canvas reactor, spring motion — no framework)
assets               logo (SVG + exported icons), wake-word models
scripts/             version bumper used by the commit hook (+ tests)
.githooks/           committed git hooks (activate via scripts/setup-hooks.sh)
```

## Development

```bash
./scripts/setup-hooks.sh   # one-time: every commit bumps VERSION (see below)
npm run ui:dev             # HUD only in a browser (mock backend, port 1420)
```

Checks that must stay green: `npm test`, `cargo fmt --check`, and
`python3 scripts/version_bump.py --check` (all mirrored versions in sync).
The `CLAUDE.md` file is the full working agreement for agents and humans —
architecture, safety model, and commit rules included.

## Versioning & releases

`VERSION` at the repo root is the single source of truth, and **every commit
bumps it by one step** automatically (pre-commit hook -> `scripts/version_bump.py`,
mirrored into the Cargo, npm, and Tauri configs):

- patch carries at 9: `0.0.9 -> 0.1.0`
- minor carries at 99: `0.99.9 -> 1.0.0`
- so commit 1 is `v0.0.1` and commit 10 is `v0.1.0`

Tags are cut manually at milestones; pushing a `v*.*.*` tag runs the Release
workflow, which builds the `.deb` and publishes a GitHub release. Full rules:
[`CLAUDE.md`](CLAUDE.md#versioning-the-rules--follow-exactly).

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup, the granular-commit
convention, and the PR checklist. Security reports: [`SECURITY.md`](SECURITY.md).

## License

MIT — see [`LICENSE`](LICENSE).
