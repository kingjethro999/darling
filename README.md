<p align="center"><img src="assets/logo.svg" width="120" alt="Darling logo" /></p>

# Darling

**The self-improving desktop AI that grows with you, built by [King Jethro](https://github.com/kingjethro999).** The only desktop assistant with a built-in learning loop: it creates skills from experience, improves them during use, nudges itself to persist knowledge, and builds a deepening model of who you are across sessions. Say **"Hey Darling"** from anywhere and it acts on your computer through verified tools, speaks back, and hands big jobs to a team of AI models that plan, do and review the work.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**Read this in:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## Install

**Linux** (Ubuntu/Debian, GNOME on X11):

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

**Windows** 10/11 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

Both installers fetch the latest release from [GitHub Releases](https://github.com/kingjethro999/darling/releases) (`.deb` for Linux, `-setup.exe` for Windows) and print what they will do with `--dry-run` / `-DryRun`. You can also download the package from the releases page and install it by hand.

### Your AI keys

Darling runs on **your own free API keys**; no key ships inside the app. The first time it opens, a setup sheet lists each provider with a **Get free key** link, checks every key you paste with the provider before saving it, and restarts with them. Change them any time in **Settings → AI keys**. Keys are stored only on your computer, in `~/.config/darling/.env` (readable by your user account only).

| Provider                                         | What it powers                                                     | Needed?             |
| ------------------------------------------------ | ------------------------------------------------------------------ | ------------------- |
| [Groq](https://console.groq.com/keys)            | The fast voice brain and speech-to-text                            | **Yes** (for voice) |
| [OpenRouter](https://openrouter.ai/settings/keys) | The deep team's free large-context models and the Fish Audio voice | Recommended         |
| [Google Gemini](https://aistudio.google.com/apikey) | Long-context brain, screen reading, backup voice                | Recommended         |
| [Tavily](https://app.tavily.com/home)            | Web search with sources (1,000 free searches a month)              | Recommended         |
| [NVIDIA NIM](https://build.nvidia.com/settings/api-keys) | A backup reasoning brain                                   | Optional            |

## What it does

- **Wake word and conversation.** "Hey Darling" is detected on-device; no audio leaves the machine until you say it. After it replies, it keeps listening for a moment, so you can answer, continue or say "yes" to a question without the wake word, the way you'd talk to a person.
- **Talks you through the work.** Short phrases while it works ("Listing files in Desktop", "Checking the web") in a free voice, then the reply in your chosen voice, with a touch of feeling when it fits ([laugh], [sigh]).
- **Two brains.**
  - A fast one (Groq) answers in about a second and controls the desktop.
  - A **deep team** takes the big jobs: a planner writes the steps, a worker carries them out with coding tools, and a reviewer checks the evidence and sends it back once for fixes if needed.
  - The team runs on large-context free models and falls back across every provider you have keys for.
  - Long conversations automatically move to a bigger-context brain, so nothing you said earlier is dropped.
- **A coding assistant.** It reads, searches and edits files exactly, runs builds and tests in any folder, and verifies its own work. It can even work on Darling's own source.
- **Grows with you.** See [How Darling learns](#how-darling-learns).
- **Proactive.** It speaks up about low battery, a nearly full disk, or memory and CPU that stay maxed out, and after a task it offers the one next step that actually helps.
- **Skills and MCP.** It uses the skills in `~/.agents/skills`, `~/.hermes/skills`, `~/.claude/skills` and its own folder, plus the MCP servers configured for [Hermes Agent](https://github.com/NousResearch/hermes-agent) or in `~/.config/darling/mcp.json`.
- **Controls the desktop.**
  - Apps and windows, volume, brightness, media, Wi-Fi and Bluetooth.
  - Timers, notifications and the clipboard; typing text and pressing keys.
  - Screenshots and screen reading, web search, and lock, suspend or reboot.
- **Admin tasks.**
  - On Linux you unlock sudo once with your password. With Autopilot on, commands then run without asking, and only irreversible ones (deleting, overwriting, uninstalling, power) ask first.
  - On Windows, Darling uses the normal Windows permission prompt (UAC) instead of a password.

## How Darling learns

Darling's learning loop follows [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research:

1. **Memory across sessions.** It keeps two stores: `USER.md` for who you are and `MEMORY.md` for how your machine and projects work. Both go into every conversation, and Darling also reads Hermes' memories, so both assistants know the same you.
2. **Background review.** Some turns carry a lesson: you corrected it, said "remember", "always" or "stop doing X", or the work took many steps. After those, a quiet reviewer rereads the exchange. It saves only facts it can point to in the conversation, and it updates the skill that governs that kind of task.
3. **Skills that improve.** A skill that turns out wrong gets patched in place. A skill from another tool's folder is copied into Darling's own first, so the original stays untouched.
4. **Recall.** Every exchange is archived, so you can ask "what did we decide about the funding application last week?" across restarts.
5. **Rolling summary.** Older turns are condensed into a summary instead of being dropped.

All of it lives in `~/.local/share/darling/memories/` and `~/.config/darling/skills/`. You can read and edit those files, and turn learning off in Settings.

## How it avoids mistakes

| Layer               | What it does                                                                                                                                                                                                                       |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Verified tools      | Every action reads the system state back, for example the volume after setting it or whether the window actually appeared. The model may not claim success unless the result says `ok: true`.                                      |
| Authorization sheet | Admin commands, closing windows, writing or editing files, killing processes, non-read-only shell commands, turning radios off and power actions need approval: by click or by saying yes or no. No answer in 90 seconds means no. |
| Autopilot           | With admin unlocked and Autopilot on, reversible actions run without asking. Read-only commands, including pipelines like `grep … \| head`, never ask. Irreversible ones always do.                                                 |
| Hard blocks         | Commands like `rm -rf /`, `mkfs`, `dd` to disks, fork bombs and `curl \| sh` are never run, even with sudo, even if approved.                                                                                                       |
| Sudo password       | Checked with `sudo -v`, kept only in memory (zeroed when freed), and passed to `sudo` through a private askpass helper. It is never written to disk, never put on a command line, and never sent to the AI.                        |
| Sensitive paths     | Reading or editing `.ssh`, `.env`, keyrings or browser profiles needs approval, because the contents would go to the AI provider.                                                                                                  |
| Learner limits      | The background learner can touch only memory and Darling's own skills folder. It rejects anything that looks like a credential or an instruction aimed at the AI.                                                                  |
| Audit log           | Every action, including what the learner saved, is recorded in `~/.local/share/darling/actions.log`.                                                                                                                               |

## Build from source

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # development, with hot reload for the HUD
npm run build      # release package in target/release/bundle/
npm test           # Rust unit tests + TypeScript type-check
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # brain + tools, no UI
```

For development you can put keys in a `.env` file in the project root (see `.env.example`). It is git-ignored and never bundled. `.cargo/config.toml` builds C dependencies with `gcc-13` on Linux, because GCC 15 emits assembly that Ubuntu 24.04's binutils 2.42 can't read.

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
crates/jarvis-core   brain (agent, team, learn), tools, memory, skills, MCP, safety,
                     sudo/UAC, voice, wake word, screen — no UI, fully testable
src-tauri            window, tray, hotkeys, wake loop, narration, watcher, IPC bridge
ui                   HUD (TypeScript, canvas reactor, spring motion — no framework)
assets               logo (SVG + exported icons), wake-word models
scripts/             version bumper used by the commit hook (+ tests)
install.sh / .ps1    one-line installers for Linux and Windows
```

## Development

```bash
./scripts/setup-hooks.sh   # one-time: every commit bumps VERSION (see below)
npm run ui:dev             # HUD only in a browser (mock backend, port 1420)
```

Checks that must stay green: `npm test`, `cargo fmt --check`, and
`python3 scripts/version_bump.py --check`. `CLAUDE.md` is the full working
agreement for agents and humans: architecture, safety model and commit rules.

## Versioning and releases

`VERSION` at the repo root is the single source of truth, and **every commit
bumps it by one step** automatically (pre-commit hook → `scripts/version_bump.py`):
patch carries at 9 (`0.0.9 → 0.1.0`), minor at 99 (`0.99.9 → 1.0.0`).

Pushing a `v*.*.*` tag runs the Release workflow. It builds the Linux `.deb` and the Windows
`-setup.exe` and publishes them to GitHub Releases, where the installers find them.
Releases contain no API keys.

## Mission

The Internet's own AI assistant: open source, and part of the open source movement.
I train models, build agents and develop infrastructure to accelerate the adoption of open intelligence globally.

**Mission: advancing human rights and freedoms.** I believe that powerful AI should be in the hands of the many rather than the privileged few. Our aim is to create and democratize access to the world's best intelligence.

**Research: understanding the intelligence frontier.** My primary research focus areas include agents, model architecture, data synthesis, fine-tuning and reasoning, all aimed at advancing our understanding of models and how they can benefit humanity.

## Credits

Darling's learning loop, memory format, skills format and MCP setup are inspired by [Hermes Agent](https://github.com/NousResearch/hermes-agent) by [Nous Research](https://nousresearch.com) (MIT). Darling reads Hermes' memories, skills and MCP configuration directly, so the two work side by side. Wake-word detection uses [openWakeWord](https://github.com/dscripka/openWakeWord) models.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup, the granular-commit
convention and the PR checklist. Security reports: [`SECURITY.md`](SECURITY.md).

## License

MIT — see [`LICENSE`](LICENSE).
