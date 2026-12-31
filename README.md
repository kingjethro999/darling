<p align="center"><img src="assets/logo.svg" width="120" alt="Darling logo" /></p>

# Darling

**A Self Developing Desktop Assistant, built by [King Jethro](https://github.com/kingjethro999).** It turns what it learns into skills, fixes those skills when they turn out wrong, and keeps a picture of who you are from one session to the next. Say **"Hey Darling"** from anywhere and it acts on your computer through verified tools, speaks back, and hands big jobs to its team of AI models that plan, do and review the work.

[![CI](https://github.com/kingjethro999/darling/actions/workflows/ci.yml/badge.svg)](https://github.com/kingjethro999/darling/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/tag/kingjethro999/darling?label=version)](https://github.com/kingjethro999/darling/releases)

**Read this in:** [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português (BR)](README.pt.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh.md) · [Русский](README.ru.md)

![Darling HUD](assets/readme-hud.png)

## Install

**Linux** (`x86_64` and `aarch64` — auto-picks `.deb`, `.rpm`, or portable `.AppImage`):

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

Pass `--appimage` to install the portable AppImage into `~/.local/bin/darling` without root access. Direct downloads for `.deb`, `.rpm`, `.AppImage`, and universal `.tar.gz` are attached to every [Release](https://github.com/kingjethro999/darling/releases). Once a release publishes the signed APT repository, Ubuntu/Debian installs also receive updates through `sudo apt update && sudo apt upgrade` — see [docs/PACKAGING.md](docs/PACKAGING.md).

**Windows** 10/11 (PowerShell):

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

Both `.exe` (NSIS) and `.msi` installers are attached to every [Release](https://github.com/kingjethro999/darling/releases).

**macOS** (Apple silicon): download `Darling_<version>_aarch64.dmg` from [Releases](https://github.com/kingjethro999/darling/releases), drag Darling to Applications, and open it with right-click → **Open** the first time (the app isn't signed yet). Install FFmpeg for the microphone with `brew install ffmpeg`. macOS then asks you to allow the microphone, Accessibility (controlling the computer), Automation (controlling other apps) and Screen Recording (reading the screen) as Darling first needs each.

Darling checks for updates on launch and every 5 hours while running (foreground or tray), installs updates automatically when supported, and restarts to apply them. You can toggle this or click **Check now** under **Settings**.

New here? The **[setup and usage guide](docs/GUIDE.md)** walks through installing, the first run, talking to Darling, what to ask for, and fixing common problems.

The Linux and Windows installers fetch the latest release, check it against the published `SHA256SUMS`, and then offer to find AI keys you already have on the computer (see below). `--dry-run` / `-DryRun` shows each step first.

### Your AI

Darling runs on **your own AI keys**; no AI brain key ships inside the app. Built-in free **OCR.space** OCR is included out of the box (obfuscated) so text-only models can still read images, screens, and scanned PDFs — you can override it any time with your own Pro/Premium `OCR_API_KEY` from [ocr.space/ocrapi](https://ocr.space/ocrapi).

**It can find the keys you already have.** On first launch, after your name and admin password (or skipping it), Darling offers to look. It reads your shell profiles, `.env` files and other AI apps' settings, never browsers, password managers or SSH keys. It checks each key with its provider where that's free, and shows you only each key's name, where it was found, its last four characters and its length. Nothing is saved until you tick the keys you want. The values stay inside Darling and never reach an AI model. The installers make the same offer, and **Settings → AI Providers → Find keys on this computer** looks again any time.

You can also paste keys yourself in **Settings → AI Providers**: each one is checked with its provider before it's saved. Keys are stored only on your computer, in `~/.config/darling/.env` (`~/Library/Application Support/darling/.env` on a Mac), readable by your user account only.

**AI providers**, as Settings lists them:

| Provider                                                        | What it powers                                                                                                                                                             | Tier              |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------- |
| [OpenUncensored](https://openuncensored.com/credits)            | Uncensored mode: 70+ uncensored models (DeepSeek V4.1 Flash, Kimi K3.1 Pro, Ergo, GLM 5.3/5.4), uncensored images, image editing and image-to-video behind one key         | Uncensored        |
| [Venice AI](https://venice.ai/settings/api)                     | Uncensored mode: all Venice uncensored models (and image generation) while it's on                                                                                         | Uncensored        |
| [NoTrack](https://notrack.ai/api-keys)                          | Uncensored mode's second choice                                                                                                                                            | Uncensored        |
| [Groq](https://console.groq.com/keys)                           | The fast brain and speech-to-text (Whisper)                                                                                                                                | Recommended, free |
| [NVIDIA](https://build.nvidia.com/settings/api-keys)            | Large free models with up to 1M tokens of context for the deep team, plus pictures, video and sound understanding, translation, predictions and the autopilot safety check | Recommended, free |
| [OpenRouter](https://openrouter.ai/settings/keys)               | Fish Audio voice personalities and backup free team models                                                                                                                 | Recommended, free |
| [Google Gemini](https://aistudio.google.com/apikey)             | A long-context brain, screen reading, a backup voice                                                                                                                       | Recommended, free |
| [OpenAI](https://platform.openai.com/api-keys)                  | ChatGPT's models as a brain and for screen reading                                                                                                                         | Optional, paid    |
| [Anthropic Claude](https://console.anthropic.com/settings/keys) | Claude as a brain and for screen reading                                                                                                                                   | Optional, paid    |

**AI tools** for web search and reading pages. Search works with none of them; Darling uses whichever you add:

| Tool                                                | What it adds                                                                                                    |
| --------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| [Tavily](https://app.tavily.com/home)               | Search answers built for AI                                                                                     |
| [Exa](https://dashboard.exa.ai/api-keys)            | Search with the page text included                                                                              |
| [You.com](https://you.com/platform/api-keys)        | Web search with snippets                                                                                        |
| [TinyFish](https://agent.tinyfish.ai/api-keys)      | Search, and reading pages that need a real browser                                                              |
| [Firecrawl](https://www.firecrawl.dev/app/api-keys) | Search and clean page reading                                                                                   |
| [Jina](https://jina.ai/api-dashboard/key-manager)   | Search and page reading                                                                                         |
| [ZenRows](https://www.zenrows.com)                  | JavaScript-rendered and anti-bot protected pages                                                                |
| [OCR.space](https://ocr.space/ocrapi)               | OCR for text-only models, scanned PDFs, and canvas apps (built-in free tier; add a Pro/Premium key to override) |

When a page comes back nearly empty (sites that build themselves with scripts), Darling reads it again through one of these tools.

**Uncensored mode.** The switch in Settings, or saying "turn on uncensored mode", makes Darling think only with uncensored providers: OpenUncensored, Venice and NoTrack with your keys, then the free keyless APIsFreeLLM service, then a local model if you have one. APIsFreeLLM is a public service, so `DARLING_DISABLE_FREE_UNCENSORED=1` in `.env` leaves it out. Darling's own safety checks (approvals, hard blocks, the untrusted-content fence) still apply.

**Local models, for offline use.** In **Settings → AI Providers**, **Local model → Set up** finds models on [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) or llama.cpp running on this computer, or takes the address of any OpenAI-compatible server. When the internet is down, the status reads **Offline** and Darling thinks with the local model; switch on _Prefer it over cloud models_ to use it all the time. Pick a model that can call tools (about 8B or larger), and give Ollama a context of 8k tokens or more.

## What it does

- **Wake word and conversation.** "Hey Darling" is detected on-device; no audio leaves the machine until you say it. After it replies, it keeps listening for a moment, so you can answer, continue or say "yes" without the wake word, the way you'd talk to a person. Names and terms you add in Settings (_Words to spell right_) come out spelled the way you write them.
- **Talks you through the work.** Short phrases while it works ("Listing files in Desktop", "Checking the web") in a free voice, then the reply in your chosen voice, with a touch of feeling when it fits ([laugh], [sigh]).
- **The right model for each job.**
  - A fast brain (Groq or NVIDIA) answers in about a second and controls the desktop.
  - A **deep team** takes the big jobs: a planner writes the steps plus up to 3 parallel read-only scout tracks, a worker carries them out with coding tools (and can dispatch sub-agents), and a read-only tool-equipped reviewer verifies files and git state directly with up to 2 fix rounds. It runs first on NVIDIA's free models with up to 1M tokens of context (Nemotron, Kimi, Laguna for code), then OpenRouter's free models, then every other provider you have.
  - **Sub-agents in parallel.** When a request has independent parts ("compare these three laptops and check my calendar"), Darling dispatches up to six sub-agents at once (`research`, `code`, `review`, `plan`, `task`), optionally in the background (`background: true`), each on the models that suit its part, and puts their reports together. A sub-agent sees only its brief and can't drive your screen.
  - Long conversations move to a bigger-context brain, so nothing you said earlier is dropped.
- **Pictures and videos on request.** "Make me a logo for a restaurant called Ember": Darling draws it (NVIDIA FLUX, OpenUncensored, or Venice in Uncensored mode), saves it in `Pictures/Darling`, puts it up inside Darling and asks if you like it. With an OpenUncensored key it can also **edit pictures** while keeping the same character (up to 10 reference images) and **animate a picture into an MP4 video** (`Videos/Darling`) that plays right inside Darling.
- **Plays and edits your media inside Darling.** "Open Game of Thrones, episode 6 season 8": it matches show, season and episode across folders and plugged-in drives, collapses the side panels and plays it inside Darling. Say "pause", "go to 59:02", "go to 59.02", "skip forward 30 seconds", "rewind 15 seconds", "playback speed 1.5x" or "close it" (or press Esc) to control it hands-free. Ask to trim, crop, resize, rotate, flip, adjust brightness/contrast/grayscale/blur/sharpen, change speed, mute, extract a frame/audio or turn a clip into a GIF — Darling runs FFmpeg locally and opens the edited result right on stage. A format the built-in player can't play opens in your usual player.
- **Watches and listens.** "What happens in this video around minute three?", "who's speaking in this recording?": NVIDIA's video model watches up to 90 seconds at a time while the speech is transcribed alongside, and sound files are heard and transcribed. Quantum-calibration plots are read by NVIDIA's Ising model.
- **Translation and predictions.** Long texts and documents in 37 languages go through NVIDIA's translation model. Leave a column empty in some rows of a CSV table and "predict the missing ones" fills them in with NVIDIA Kumo, with a confidence or a likely range for each.
- **Works inside your apps** (Linux, Windows, and macOS). It reads a window's buttons, fields and menus through native accessibility trees (AT-SPI on Linux X11 and Wayland, bounded UI Automation on Windows with Per-Monitor V2 DPI and native `SendInput`/VirtualDesk, and `AXManualAccessibility` on macOS with Retina alignment, private `CGEventSource`, and Screen Recording TCC preflight). It matches controls with multi-attribute selectors (`role`, `name`, `id`, `class`, `placeholder` globs), waits for UI state (`wait_for`), re-resolves stale handles, and supports `toggle`, `select`, `expand`, `collapse`, `set_value`, `scroll_into_view`, `right_click`, `double_click`, `hover`, and `drag`. A capture-protected ring (`content_protected`) flashes around each control just before it acts. Buttons that pay, send, delete or sign out always wait for your yes, and it never types passwords or card numbers. Apps that show no controls (games, canvases, thin trees) automatically fall back to screen reading and OCR.space fusion. Move your mouse while it's working and it stops at once. When you summon it, it remembers the app you were in and reads that app while you're still speaking, so "click Save here" starts without a wait. For web jobs like booking a flight it takes the fastest route: a connected browser or travel MCP server first, clicking through pages last, and it always stops before paying. Chromium and Electron apps on GNOME need `gsettings set org.gnome.desktop.interface toolkit-accessibility true` and an app restart before they show their controls.
- **Reminders, commitments and routines that last.** "Remind me to call mum at 6", "every weekday at 8, sum up the tech news", "snooze that till tonight". They survive restarts, repeat on any schedule, and missed ones come back once. A routine is a job Darling does itself at that time, and its result lands in your conversation.
- **The web, with or without a key.** It searches (your AI tools first, then DuckDuckGo, Bing and Wikipedia), reads the best pages, and reads any page you name. Private and local addresses are refused, so a web page can't steer it into your network.
- **Email and cloud storage, with your own accounts.** "Email Ada the report on my desktop" sends from your Gmail (an app password in Darling's `.env`), and it always shows you the exact email and waits for your yes. "Upload this video and give me a link" puts it in your Cloudinary storage and hands back a share link; it can also list and delete what's there (deleting always asks).
- **Your day.** Weather and local time anywhere with no key; your calendar from its private iCal link ("am I free on Friday?"); and the first talk of each day opens with one line on what's on.
- **Notes, documents and pictures.** "Make a note…" goes to a Markdown notes folder (or your Obsidian vault) that it can search later. It reads PDFs, Word, LibreOffice and PowerPoint files, and looks at photos.
- **Your own voice shortcuts.** "When I say 'work mode', open VS Code and Slack and set the volume to 30": the phrase then runs those steps at once, with no AI call, even offline.
- **Focus sessions.** "Help me focus for 45 minutes": it glances at the window in front and nudges you back from YouTube, Reddit or games.
- **Always ready.** It can start in the tray when you log in, hears you offline through a local Whisper server, ignores its own voice coming back through the mic, and answers "how do I…?" from its built-in [guide](docs/GUIDE.md).
- **Background agents.** "Research flights to Madrid in the background" starts an agent (`team` or `quick` mode) on its own while you keep talking. Watch live progress — phase, steps, last action, and a **Stop** button — in the **Background Agents** strip in the right panel; history persists across restarts (`inspect`, `stop all`, `clear`).
- **A checklist you can watch.** For a job of several steps, Darling keeps a checklist in the activity panel and ticks each step off once it's verified; a big job shows the team's plan the same way.
- **It asks when only you can decide.** When a job reaches a choice only you can make (which account, overwrite or keep), Darling puts the question on screen with a few choices and, in a voice conversation, says it out loud. Click, type or just answer. With no answer in two minutes it takes the safest choice and tells you what it assumed.
- **Dictation.** Hold Ctrl+Alt+Shift+Space, speak, release: the words are typed into whatever app you're in.
- **A coding assistant.** It reads, searches and edits files exactly (an edit still lands when spacing or indentation drifted, and a patch across several files applies whole or not at all), notices when a file changed since it read it, runs builds and tests in any folder, follows a project's own `AGENTS.md` or `CLAUDE.md` (and those in the folders below), and runs what it changed before it reports. Dev servers and long builds run in the background while it keeps working; it reads their output and stops them, and quitting Darling stops them all. It can even work on Darling's own source.
- **Undo.** It keeps the earlier version of every file it writes or edits, so "undo that" puts back what the last request changed (and an undo can be undone).
- **Your way.** Tell it in Settings how you want it to be ("call me chief, short answers, dry humour"), and its replies follow that. The side panels can stay **collapsible** (open or folded until you change them) or appear **on hover**, out of sight until you point at the window's edge.
- **Grows with you.** See [How Darling learns](#how-darling-learns).
- **Proactive.** Delivers a daily morning/first-return briefing, 10-minute calendar heads-ups, completion notices when long background shell commands (`>= 20s`) finish, and a connectivity-restored notice after `>= 2 min` offline — plus alerts for low or fast-draining battery, full charge, disk at 90% / 95%, and sustained RAM or CPU spikes. Non-urgent speech respects quiet hours (23:00–07:00), and after a task it offers the one next step that actually helps.
- **Skills and MCP.** It uses the skills other AI agents on your computer keep (`~/.agents/skills`, `~/.claude/skills` and similar folders) and its own, plus MCP servers from your other agents' settings or `mcp.json` in Darling's settings folder.
- **Controls the desktop.**
  - Apps and windows, volume, brightness, media, Wi-Fi and Bluetooth.
  - Notifications and the clipboard; typing text and pressing keys.
  - Screenshots and screen reading, web search, and lock, suspend or reboot.
- **Admin tasks.**
  - On Linux and macOS you unlock sudo once with your password. With Autopilot on, commands then run without asking, and only irreversible ones (deleting, overwriting, uninstalling, power) ask first.
  - On Windows, Darling uses the normal Windows permission prompt (UAC) instead of a password.

## How Darling learns

Darling turns what happens in your conversations into lasting knowledge:

1. **Memory across sessions.** It keeps two stores: `USER.md` for who you are and `MEMORY.md` for how your machine and projects work. Both go into every conversation, and Darling also reads the memories other agents on your computer keep in the same format, so they all know the same you.
2. **Background review.** Some turns carry a lesson: you corrected it, said "remember", "always" or "stop doing X", or the work took many steps. After those, a quiet reviewer rereads the exchange. It saves only facts it can point to in the conversation, and it updates the skill that governs that kind of task.
3. **Skills that improve.** A skill that turns out wrong gets patched in place. A skill from another tool's folder is copied into Darling's own first, so the original stays untouched.
4. **Recall.** Every exchange is archived, so you can ask "what did we decide about the funding application?" or "what did we talk about yesterday?" across restarts.
5. **Rolling summary.** Older turns are condensed into a summary instead of being dropped.
6. **Skills you can see.** The quick brain sees a one-line index of its skills, Darling's own first, and opens the matching one before acting, so a lesson learned is a lesson used.
7. **Upkeep.** It never saves its own failures (a saved "couldn't do X" makes an assistant refuse again), never guesses facts from a request, and lets newer facts replace older ones. Once a week it tidies memory, merging duplicates and settling contradictions, and archives learned skills unused for 30 days (never deleting them; pin one with `pinned: true`).

All of it lives in `~/.local/share/darling/memories/` and `~/.config/darling/skills/`. You can read and edit those files, and turn learning off in Settings.

## How it avoids mistakes

| Layer               | What it does                                                                                                                                                                                                                                                |
| ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Verified tools      | Every action reads the system state back, for example the volume after setting it or whether the window actually appeared. The model may not claim success unless the result says `ok: true`.                                                               |
| Authorization sheet | Admin commands, closing windows, writing or editing files, killing processes, non-read-only shell commands, turning radios off and power actions need approval: by click or by saying yes or no. No answer in 90 seconds means no.                          |
| Autopilot           | With admin unlocked and Autopilot on, reversible actions run without asking. Read-only commands, including pipelines like `grep … \| head`, never ask. Irreversible ones always do.                                                                         |
| Second look         | Before Autopilot runs a command without asking, NVIDIA's decision model judges whether it's safe to run unasked; if it might be hard to undo, you're asked after all. Without an NVIDIA key the usual rules apply. It can add a question, never remove one. |
| Keys found          | Finding your keys reads settings files only, never browsers, password managers or SSH keys. Key values stay inside Darling and never reach an AI model; you see each one masked, and nothing is saved until you pick it.                                    |
| Hard blocks         | Commands like `rm -rf /`, `mkfs`, `dd` to disks, fork bombs and `curl \| sh` are never run, even with sudo, even if approved.                                                                                                                               |
| Sudo password       | Checked with `sudo -v`, kept only in memory (zeroed when freed), and passed to `sudo` through a private askpass helper. It is never written to disk, never put on a command line, and never sent to the AI.                                                 |
| Sensitive paths     | Reading or editing `.ssh`, `.env`, keyrings or browser profiles needs approval, because the contents would go to the AI provider.                                                                                                                           |
| Untrusted content   | Text from web pages, files, the screen, other apps, command output and MCP servers reaches the model inside an UNTRUSTED DATA fence; instructions inside it are never followed, and messages to other people stay drafts until you approve the exact text.  |
| Secrets in output   | API keys, tokens and passwords that turn up in command output or files are masked before the model sees them, before a long result is saved, and in the audit log.                                                                                          |
| Background work     | A dev server or build started in the background passes the same checks as any command, as does anything typed into it, can't use sudo, and stops when Darling quits.                                                                                        |
| Password managers   | Open password-manager and keyring windows are blacked out of every screenshot before it is saved or sent, and reading one asks first.                                                                                                                       |
| You take over       | Moving the mouse while Darling works in an app stops it immediately.                                                                                                                                                                                        |
| Loop guard          | A failing call is not retried unchanged a third time, an action that just worked is not repeated by accident (no second reminder, no text typed twice), and a model going round in circles is told to change course.                                        |
| Honest output       | Reasoning text from thinking models is hidden, a reply stuck repeating itself is stopped, and a long tool result is kept whole in a file instead of being cut off.                                                                                          |
| Undo                | Files Darling writes or edits keep their earlier version, so a change can be put back.                                                                                                                                                                      |
| Risky clicks        | Inside apps, buttons that pay, buy, send, post, delete or sign out always ask, Autopilot or not. Password fields are never read or typed into.                                                                                                              |
| Network guard       | Web search and page reading refuse private and local addresses on every redirect, so a page can't reach your router or local services.                                                                                                                      |
| Learner limits      | The background learner can touch only memory and Darling's own skills folder. It rejects anything that looks like a credential or an instruction aimed at the AI.                                                                                           |
| Audit log           | Every action, including what the learner saved, is recorded in `~/.local/share/darling/actions.log`.                                                                                                                                                        |

## Build from source

Linux:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev gstreamer1.0-plugins-good wmctrl xdotool ffmpeg
npm install
npm run dev        # development, with hot reload for the HUD
npm run build      # release package in target/release/bundle/
npm test           # Rust unit tests + TypeScript type-check
cargo run -p jarvis-core --example smoke -- "what's my battery?"   # brain + tools, no UI
```

macOS: install the Xcode command line tools (`xcode-select --install`), then `brew install node ffmpeg` and run the same `npm` commands; `npm run build` makes the `.app` and `.dmg`. Windows: install the [Tauri prerequisites](https://tauri.app/start/prerequisites/) and FFmpeg.

For development you can put keys in a `.env` file in the project root (see `.env.example`). It is git-ignored and never bundled. `.cargo/config.toml` builds C dependencies with `gcc-13` on Linux, because GCC 15 emits assembly that Ubuntu 24.04's binutils 2.42 can't read.

## Keys

| Key                          | Action                                                                          |
| ---------------------------- | ------------------------------------------------------------------------------- |
| "Hey Darling"                | Talk, hands-free                                                                |
| Ctrl+Alt+Space               | Talk (press again to stop early)                                                |
| Ctrl+Alt+D                   | Show or hide Darling                                                            |
| Ctrl+Alt+Shift+Space (hold)  | Dictate into the focused app                                                    |
| "Hey Darling" while it talks | Interrupt and ask something else                                                |
| Enter / send                 | Send the typed message                                                          |
| `/`                          | Focus the command bar                                                           |
| Esc                          | Stop speaking or cancel the current request; otherwise close a picture or video |
| ↑ / ↓                        | Previous commands                                                               |
| Ctrl+Enter / Esc             | Approve / deny an authorization                                                 |

Closing the window hides it to the tray. Quit from the tray menu.

## Layout

```
crates/jarvis-core   brain (agent, team, dispatch, learn), tools, NVIDIA specialists,
                     memory, skills, MCP, safety, sudo/UAC, voice, wake word, screen,
                     Linux/Windows/macOS back ends: no UI, fully testable
src-tauri            window, tray, hotkeys, wake loop, narration, watcher, IPC bridge
ui                   HUD (TypeScript, canvas reactor, spring motion — no framework)
assets               logo (SVG + exported icons), wake-word models
scripts/             version bumper used by the commit hook (+ tests)
install.sh / .ps1    one-line installers for Linux and Windows (they also offer to find your keys)
```

## Development

```bash
./scripts/setup-hooks.sh   # one-time: every commit bumps VERSION (see below)
npm run ui:dev             # HUD only in a browser (mock backend, port 1420)
```

Checks that must stay green: `npm test`, `cargo fmt --check`, `npm run format:check`
(Prettier) and `python3 scripts/version_bump.py --check`. CI also runs the core tests on
Windows and macOS and checks both installers parse. `CLAUDE.md` is the full working
agreement for agents and humans: architecture, safety model and commit rules.

## Versioning and releases

`VERSION` at the repo root is the single source of truth, and **every commit
bumps it by one step** automatically (pre-commit hook → `scripts/version_bump.py`):
patch carries at 9 (`0.0.9 → 0.1.0`), minor at 99 (`0.99.9 → 1.0.0`).

Pushing a `v*.*.*` tag runs the Release workflow. It builds the Linux `.deb`, the Windows
`-setup.exe` and the macOS `.dmg` and publishes them to GitHub Releases, where the
installers find them.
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

Darling's learning loop, memory format, skills format, MCP setup, importing from other agents and its sub-agent rules are inspired by [Hermes Agent](https://github.com/NousResearch/hermes-agent) by [Nous Research](https://nousresearch.com) (MIT). Darling reads Hermes' memories, skills and MCP configuration directly, so the two work side by side. Wake-word detection uses [openWakeWord](https://github.com/dscripka/openWakeWord) models. The specialist models (FLUX.3 Klein, Nemotron, Riva, Kumo, Ising and the team models) are served by [NVIDIA](https://build.nvidia.com) through the user's own key.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for setup, the granular-commit
convention and the PR checklist. Security reports: [`SECURITY.md`](SECURITY.md).

## License

MIT. See [`LICENSE`](LICENSE).
