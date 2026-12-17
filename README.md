<p align="center"><img src="assets/logo.svg" width="120" alt="Darling logo" /></p>

# Darling

**A desktop AI that learns as you use it, built by [King Jethro](https://github.com/kingjethro999).** It turns what it learns into skills, fixes those skills when they turn out wrong, and keeps a picture of who you are from one session to the next. Say **"Hey Darling"** from anywhere and it acts on your computer through verified tools, speaks back, and hands big jobs to a team of AI models that plan, do and review the work.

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

New here? The **[setup and usage guide](docs/GUIDE.md)** walks through installing, the first run, talking to Darling, what to ask for, and fixing common problems.

Both installers fetch the latest release from [GitHub Releases](https://github.com/kingjethro999/darling/releases) (`.deb` for Linux, `-setup.exe` for Windows) and print what they will do with `--dry-run` / `-DryRun`. You can also download the package from the releases page and install it by hand.

### Your AI providers

Darling runs on **your own AI providers**; no key ships inside the app. The first time it opens, a setup sheet lists each provider with a **Get free key** link, checks every key you paste with the provider before saving it, and restarts with them. Change them any time in **Settings → AI Providers**. Keys are stored only on your computer, in `~/.config/darling/.env` (readable by your user account only).

| Provider                                                        | What it powers                                                     | Needed?             |
| --------------------------------------------------------------- | ------------------------------------------------------------------ | ------------------- |
| [Groq](https://console.groq.com/keys)                           | The fast voice brain and speech-to-text                            | **Yes** (for voice) |
| [OpenRouter](https://openrouter.ai/settings/keys)               | The deep team's free large-context models and the Fish Audio voice | Recommended         |
| [Google Gemini](https://aistudio.google.com/apikey)             | Long-context brain, screen reading, backup voice                   | Recommended         |
| [OpenAI](https://platform.openai.com/api-keys)                  | ChatGPT's models as a brain and for screen reading (paid)          | Optional            |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | Claude as a brain and for screen reading (paid)                    | Optional            |
| [NVIDIA NIM](https://build.nvidia.com/settings/api-keys)        | A backup reasoning brain                                           | Optional            |
| [Tavily](https://app.tavily.com/home)                           | Sharper web search (search works without it)                       | Optional            |

**Local models, for offline use.** In the same sheet, **Local model → Set up** finds models on [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) or llama.cpp running on this computer, or takes the address of any OpenAI-compatible server. When the internet is down, the status reads **Offline** and Darling thinks with the local model; switch on _Prefer it over cloud models_ to use it all the time. Pick a model that can call tools (about 8B or larger), and give Ollama a context of 8k tokens or more.

## What it does

- **Wake word and conversation.** "Hey Darling" is detected on-device; no audio leaves the machine until you say it. After it replies, it keeps listening for a moment, so you can answer, continue or say "yes" to a question without the wake word, the way you'd talk to a person.
- **Talks you through the work.** Short phrases while it works ("Listing files in Desktop", "Checking the web") in a free voice, then the reply in your chosen voice, with a touch of feeling when it fits ([laugh], [sigh]).
- **Two brains.**
  - A fast one (Groq) answers in about a second and controls the desktop.
  - A **deep team** takes the big jobs: a planner writes the steps, a worker carries them out with coding tools, and a reviewer checks the evidence and sends it back once for fixes if needed.
  - The team runs on large-context free models and falls back across every provider you have keys for.
  - Long conversations automatically move to a bigger-context brain, so nothing you said earlier is dropped.
- **Works inside your apps.** It reads a window's buttons, fields and menus through the accessibility tree (AT-SPI on Linux, UI Automation on Windows), then clicks and types by name, checking the window again after every step. A ring flashes around each control just before it acts. Buttons that pay, send, delete or sign out always wait for your yes, and it never types passwords or card numbers. Apps that show no controls (games, canvases) fall back to reading the screen (or just one window) and clicking a point. Move your mouse while it's working and it stops at once and hands control back. When you summon it, it remembers the app you were in and reads that app while you're still speaking, so "click Save here" starts without a wait. For web jobs like booking a flight it takes the fastest route: a connected browser or travel MCP server first, clicking through pages last, and it always stops before paying. Chromium and Electron apps on GNOME need `gsettings set org.gnome.desktop.interface toolkit-accessibility true` and an app restart before they show their controls.
- **Reminders, commitments and routines that last.** "Remind me to call mum at 6", "every weekday at 8, sum up the tech news", "snooze that till tonight". They survive restarts, repeat on any schedule, and missed ones come back once. A routine is a job Darling does itself at that time, and its result lands in your conversation.
- **The web without a key.** It searches (DuckDuckGo, then Bing, then Wikipedia), reads the best pages, and reads any page you name. Private and local addresses are refused, so a web page can't steer it into your network.
- **Email and cloud storage, with your own accounts.** "Email Ada the report on my desktop" sends from your Gmail (an app password in `~/.config/darling/.env`), and it always shows you the exact email and waits for your yes. "Upload this video and give me a link" puts it in your Cloudinary storage and hands back a share link; it can also list and delete what's there (deleting always asks).
- **Your day.** Weather and local time anywhere with no key; your calendar from its private iCal link ("am I free on Friday?"); and the first talk of each day opens with one line on what's on.
- **Notes, documents and pictures.** "Make a note…" goes to a Markdown notes folder (or your Obsidian vault) that it can search later. It reads PDFs, Word, LibreOffice and PowerPoint files, and looks at photos.
- **Your own voice shortcuts.** "When I say 'work mode', open VS Code and Slack and set the volume to 30": the phrase then runs those steps at once, with no AI call, even offline.
- **Focus sessions.** "Help me focus for 45 minutes": it glances at the window in front and nudges you back from YouTube, Reddit or games.
- **Always ready.** It can start in the tray when you log in, hears you offline through a local Whisper server, ignores its own voice coming back through the mic, and answers "how do I…?" from its built-in [guide](docs/GUIDE.md).
- **Background agents.** "Research flights to Madrid in the background" starts the team on its own while you keep talking; the report comes back when it's done.
- **Dictation.** Hold Ctrl+Alt+Shift+Space, speak, release: the words are typed into whatever app you're in.
- **A coding assistant.** It reads, searches and edits files exactly, runs builds and tests in any folder, follows a project's own `AGENTS.md` or `CLAUDE.md`, and runs what it changed before it reports. It can even work on Darling's own source.
- **Undo.** It keeps the earlier version of every file it writes or edits, so "undo that" puts back what the last request changed (and an undo can be undone).
- **Your way.** Tell it in Settings how you want it to be ("call me chief, short answers, dry humour"), and its AI replies follow that.
- **Grows with you.** See [How Darling learns](#how-darling-learns).
- **Proactive.** It speaks up about low battery, a nearly full disk, or memory and CPU that stay maxed out, and after a task it offers the one next step that actually helps.
- **Skills and MCP.** It uses the skills in `~/.agents/skills`, `~/.hermes/skills`, `~/.claude/skills` and its own folder, plus the MCP servers configured for [Hermes Agent](https://github.com/NousResearch/hermes-agent) or in `~/.config/darling/mcp.json`.
- **Controls the desktop.**
  - Apps and windows, volume, brightness, media, Wi-Fi and Bluetooth.
  - Notifications and the clipboard; typing text and pressing keys.
  - Screenshots and screen reading, web search, and lock, suspend or reboot.
- **Admin tasks.**
  - On Linux you unlock sudo once with your password. With Autopilot on, commands then run without asking, and only irreversible ones (deleting, overwriting, uninstalling, power) ask first.
  - On Windows, Darling uses the normal Windows permission prompt (UAC) instead of a password.

## How Darling learns

Darling's learning loop follows [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research:

1. **Memory across sessions.** It keeps two stores: `USER.md` for who you are and `MEMORY.md` for how your machine and projects work. Both go into every conversation, and Darling also reads Hermes' memories, so both assistants know the same you.
2. **Background review.** Some turns carry a lesson: you corrected it, said "remember", "always" or "stop doing X", or the work took many steps. After those, a quiet reviewer rereads the exchange. It saves only facts it can point to in the conversation, and it updates the skill that governs that kind of task.
3. **Skills that improve.** A skill that turns out wrong gets patched in place. A skill from another tool's folder is copied into Darling's own first, so the original stays untouched.
4. **Recall.** Every exchange is archived, so you can ask "what did we decide about the funding application?" or "what did we talk about yesterday?" across restarts.
5. **Rolling summary.** Older turns are condensed into a summary instead of being dropped.
6. **Skills you can see.** The quick brain sees a one-line index of its skills, Darling's own first, and opens the matching one before acting, so a lesson learned is a lesson used.
7. **Upkeep.** It never saves its own failures (a saved "couldn't do X" makes an assistant refuse again), never guesses facts from a request, and lets newer facts replace older ones. Once a week it tidies memory, merging duplicates and settling contradictions, and archives learned skills unused for 30 days (never deleting them; pin one with `pinned: true`).

All of it lives in `~/.local/share/darling/memories/` and `~/.config/darling/skills/`. You can read and edit those files, and turn learning off in Settings.

## How it avoids mistakes

| Layer               | What it does                                                                                                                                                                                                                                               |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Verified tools      | Every action reads the system state back, for example the volume after setting it or whether the window actually appeared. The model may not claim success unless the result says `ok: true`.                                                              |
| Authorization sheet | Admin commands, closing windows, writing or editing files, killing processes, non-read-only shell commands, turning radios off and power actions need approval: by click or by saying yes or no. No answer in 90 seconds means no.                         |
| Autopilot           | With admin unlocked and Autopilot on, reversible actions run without asking. Read-only commands, including pipelines like `grep … \| head`, never ask. Irreversible ones always do.                                                                        |
| Hard blocks         | Commands like `rm -rf /`, `mkfs`, `dd` to disks, fork bombs and `curl \| sh` are never run, even with sudo, even if approved.                                                                                                                              |
| Sudo password       | Checked with `sudo -v`, kept only in memory (zeroed when freed), and passed to `sudo` through a private askpass helper. It is never written to disk, never put on a command line, and never sent to the AI.                                                |
| Sensitive paths     | Reading or editing `.ssh`, `.env`, keyrings or browser profiles needs approval, because the contents would go to the AI provider.                                                                                                                          |
| Untrusted content   | Text from web pages, files, the screen, other apps, command output and MCP servers reaches the model inside an UNTRUSTED DATA fence; instructions inside it are never followed, and messages to other people stay drafts until you approve the exact text. |
| Password managers   | Open password-manager and keyring windows are blacked out of every screenshot before it is saved or sent, and reading one asks first.                                                                                                                      |
| You take over       | Moving the mouse while Darling works in an app stops it immediately.                                                                                                                                                                                       |
| Loop guard          | A failing call is not retried unchanged a third time, an action that just worked is not repeated by accident (no second reminder, no text typed twice), and a model going round in circles is told to change course.                                       |
| Honest output       | Reasoning text from thinking models is hidden, a reply stuck repeating itself is stopped, and a long tool result is kept whole in a file instead of being cut off.                                                                                         |
| Undo                | Files Darling writes or edits keep their earlier version, so a change can be put back.                                                                                                                                                                     |
| Risky clicks        | Inside apps, buttons that pay, buy, send, post, delete or sign out always ask, Autopilot or not. Password fields are never read or typed into.                                                                                                             |
| Network guard       | Web search and page reading refuse private and local addresses on every redirect, so a page can't reach your router or local services.                                                                                                                     |
| Learner limits      | The background learner can touch only memory and Darling's own skills folder. It rejects anything that looks like a credential or an instruction aimed at the AI.                                                                                          |
| Audit log           | Every action, including what the learner saved, is recorded in `~/.local/share/darling/actions.log`.                                                                                                                                                       |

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

| Key                          | Action                                      |
| ---------------------------- | ------------------------------------------- |
| "Hey Darling"                | Talk, hands-free                            |
| Ctrl+Alt+Space               | Talk (press again to stop early)            |
| Ctrl+Alt+D                   | Show or hide Darling                        |
| Ctrl+Alt+Shift+Space (hold)  | Dictate into the focused app                |
| "Hey Darling" while it talks | Interrupt and ask something else            |
| Enter / send                 | Send the typed message                      |
| `/`                          | Focus the command bar                       |
| Esc                          | Stop speaking or cancel the current request |
| ↑ / ↓                        | Previous commands                           |
| Ctrl+Enter / Esc             | Approve / deny an authorization             |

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

Checks that must stay green: `npm test`, `cargo fmt --check`, `npm run format:check`
(Prettier) and `python3 scripts/version_bump.py --check`. CI also builds an iOS
simulator app; on a phone Darling is the HUD and the brain, since there is no desktop
to control. `CLAUDE.md` is the full working agreement for agents and humans:
architecture, safety model and commit rules.

## Versioning and releases

`VERSION` at the repo root is the single source of truth, and **every commit
bumps it by one step** automatically (pre-commit hook → `scripts/version_bump.py`):
patch carries at 9 (`0.0.9 → 0.1.0`), minor at 99 (`0.99.9 → 1.0.0`).

Pushing a `v*.*.*` tag runs the Release workflow. It builds the Linux `.deb` and the Windows
`-setup.exe` and publishes them to GitHub Releases, where the installers find them.
Releases contain no API keys. Each release also publishes `SHA256SUMS`, and both
installers refuse a download that doesn't match it. Darling checks once a day for a
newer release and says when one is out.

When something doesn't work, **Settings → Report a problem** saves a report to Downloads
with keys and personal details removed and opens a GitHub issue to attach it to.

## Mission

The Internet's own AI assistant: open source, and part of the open source movement.
I train models, build agents and develop infrastructure to accelerate the adoption of open intelligence globally.

**Mission: advancing human rights and freedoms.** I believe that powerful AI should be in the hands of the many rather than the privileged few. Our aim is to create and democratize access to the world's best intelligence.

**Research: understanding the intelligence frontier.** My primary research focus areas include agents, model architecture, data synthesis, fine-tuning and reasoning, all aimed at advancing our understanding of models and how they can benefit humanity.

## Credits

Many ideas here come from studying other open assistants and their issue trackers: keyless web search, untrusted-content fencing, the microphone picker, the no-speech filter, dictation and redacted diagnostics from [isair/jarvis](https://github.com/isair/jarvis); reminders, scheduled jobs, background agents and working inside apps from [EricTechPro/jarvis](https://github.com/EricTechPro/jarvis). See [`docs/variants-gap-analysis.md`](docs/variants-gap-analysis.md).

Darling's learning loop, memory format, skills format and MCP setup are inspired by [Hermes Agent](https://github.com/NousResearch/hermes-agent) by [Nous Research](https://nousresearch.com) (MIT). Darling reads Hermes' memories, skills and MCP configuration directly, so the two work side by side. Wake-word detection uses [openWakeWord](https://github.com/dscripka/openWakeWord) models.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup, the granular-commit
convention and the PR checklist. Security reports: [`SECURITY.md`](SECURITY.md).

## License

MIT. See [`LICENSE`](LICENSE).
