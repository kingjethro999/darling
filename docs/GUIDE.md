# Darling: setup and how to use it

This guide takes you from nothing to talking to Darling, then shows what you can ask
for. Darling reads this same guide when you ask it "how do I…?" or "what can you
do?", so the answers you hear come from here.

## Install

**Linux** (Ubuntu or Debian, GNOME on X11). Open a terminal and run:

```bash
curl -fsSL https://raw.githubusercontent.com/kingjethro999/darling/main/install.sh | bash
```

The installer downloads the newest `.deb` from the releases page, checks it against
the published `SHA256SUMS`, and installs it with `apt`, which also pulls in what
Darling needs (window and keyboard tools, the accessibility bridge for working inside
apps). Add `--dry-run` to see each step without running it.

You can also download `Darling_<version>_amd64.deb` from
[Releases](https://github.com/kingjethro999/darling/releases) and install it yourself:

```bash
sudo apt install ./Darling_*_amd64.deb
```

**Windows** 10 or 11. Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/kingjethro999/darling/main/install.ps1 | iex
```

It downloads the newest `-setup.exe`, checks its checksum, installs FFmpeg for the
microphone, and runs the setup. `-DryRun` shows the steps first.

Both installers then ask whether to look for AI keys you already have on the computer
(see _Finding your keys_ below). Say no, or pass `--no-key-search` / `-NoKeySearch`, to
skip it.

**macOS** (Apple silicon). Download `Darling_<version>_aarch64.dmg` from
[Releases](https://github.com/kingjethro999/darling/releases), open it and drag Darling
to Applications. The app isn't signed yet, so the first time, right-click it and choose
**Open**. For the microphone, install FFmpeg: `brew install ffmpeg`. The first time
Darling needs each one, macOS asks you to allow the **Microphone**, **Accessibility**
(controlling the computer), **Automation** (controlling other apps) and **Screen
Recording** (reading the screen); you can change these later in System Settings ›
Privacy & Security.

**After installing**, open Darling from your app menu (search "Darling"). It appears as
a window with a glowing core in the middle and an icon in the system tray.

## First run

1. **Welcome.** Tell Darling what to call you and pick its voice. On Linux and macOS it
   also offers to unlock admin access with your password (kept in memory only, never
   saved); you can skip that and unlock later from Settings.
2. **Finding your keys.** Next, the same card asks whether Darling should look for AI
   keys you already have. It reads your shell profiles (`.bashrc`, `.zshrc` and the
   like), `.env` files in your projects and other AI apps' settings, never browsers,
   password managers or SSH keys. It checks each key with its provider where that's
   free, then lists what it found: the service, where the key was, its last four
   characters and its length. Keys that work and are the newest of their kind are
   ticked; a key the provider refused can't be ticked. Untick any you don't want and
   choose **Import**. The keys themselves stay inside Darling and never reach an AI
   model. Darling restarts once to start using them (and asks for your admin password
   again, since it never saves it).
3. **AI Providers.** If Darling still has no AI to think with, the AI Providers sheet
   opens. Each provider has a **Get free key** link; paste a key and Darling checks it
   with the provider before saving it. You need at least one brain: a free **Groq**
   key gives the fast brain and speech-to-text (Whisper), and free **NVIDIA**, **OpenRouter** (for Fish Audio voices)
   and **Google Gemini** keys make it much stronger.
4. **Say "Hey Darling".** Wait for the chime, then speak.

Want to run setup again later? Say "run setup again", or open **Settings** and choose
**Setup guide**.

### Which keys do what

**AI providers** (the brains), as Settings lists them:

| Provider                                    | Gives Darling                                                                                               | Tier              |
| ------------------------------------------- | ----------------------------------------------------------------------------------------------------------- | ----------------- |
| OpenUncensored (openuncensored.com/credits) | Uncensored mode: 70+ uncensored models, image gen/edit and image-to-video                                   | Uncensored        |
| Venice AI (venice.ai/settings/api)          | Uncensored mode: all Venice uncensored models (and image generation)                                        | Uncensored        |
| NoTrack (notrack.ai/api-keys)               | Uncensored mode's second choice                                                                             | Uncensored        |
| Groq (console.groq.com/keys)                | The fast brain and speech-to-text (Whisper)                                                                 | Recommended, free |
| NVIDIA (build.nvidia.com/settings/api-keys) | The deep team's large free models, pictures, video and sound, translation, predictions, the autopilot check | Recommended, free |
| OpenRouter (openrouter.ai/settings/keys)    | Fish Audio voice personalities and backup free team models                                                  | Recommended, free |
| Google Gemini (aistudio.google.com/apikey)  | Long-context brain, reading the screen, backup voice                                                        | Recommended, free |
| OpenAI, Anthropic Claude                    | Their models as a brain                                                                                     | Optional, paid    |

**AI tools** (web search and page reading). Search works without any; add one or more
for better results: Tavily, Exa, You.com, TinyFish, Firecrawl or Jina. When a page
comes back almost empty, Darling reads it again through one of them (or ZenRows,
using `ZENROWS_API_KEY`, for JavaScript-rendered and anti-bot protected pages).
Built-in free **OCR.space** OCR is also included out of the box for text-only
models, scanned PDFs, and canvas apps; you can override it with your own Pro or
Premium `OCR_API_KEY` from [ocr.space/ocrapi](https://ocr.space/ocrapi) in
**Settings → AI Providers**.

Keys live only on your computer, in `~/.config/darling/.env` (on a Mac,
`~/Library/Application Support/darling/.env`), readable by your account only. Change
them any time in **Settings → AI Providers**, where **Find keys on this computer** looks
for keys again.

### Using it offline with a local model

Install [Ollama](https://ollama.com) or [LM Studio](https://lmstudio.ai), download a
model that can call tools (about 8B parameters or larger, for example `qwen3:8b`), then
open **Settings → AI Providers → Local model → Set up**. Darling finds it on its own.
When the internet drops, the status reads **Offline** and Darling keeps working on the
local model. Turn on _Prefer it over cloud models_ to use it all the time.

To talk to Darling offline too, run a Whisper server on your computer, for example
[speaches](https://speaches.ai) (`docker run -p 8000:8000 ghcr.io/speaches-ai/speaches:latest-cpu`),
and add to `~/.config/darling/.env`:

```bash
LOCAL_STT_BASE_URL=http://127.0.0.1:8000/v1
LOCAL_STT_MODEL=Systran/faster-whisper-small
```

Darling uses it whenever Groq and OpenAI can't answer, or first of all with
_Prefer it over cloud models_ on. With an OpenAI key, OpenAI's Whisper is the backup
when Groq is busy.

## Talking to Darling

| How                  | What to do                                                                              |
| -------------------- | --------------------------------------------------------------------------------------- |
| Wake word            | Say **"Hey Darling"**, wait for the chime, then speak.                                  |
| Hotkey               | Press **Ctrl+Alt+Space**, speak, and press it again to stop early.                      |
| Type                 | Press **/** in the window, or click the bar at the bottom, type, then Enter.            |
| Dictate into any app | Hold **Ctrl+Alt+Shift+Space**, speak, let go: your words are typed where the cursor is. |
| Interrupt            | Say "Hey Darling" while it talks, or press **Esc**.                                     |
| Emergency stop       | Press **Ctrl+Alt+Escape** from anywhere (or tray **Stop**) to cancel immediately.       |
| Close a picture      | Say "close it", press **Esc**, or click ✕ on the picture or video.                      |
| Show or hide         | **Ctrl+Alt+D**. Closing the window keeps Darling running in the tray.                   |

After a reply Darling keeps listening for a few seconds, so you can answer or say
"yes" without the wake word. Speak naturally and in full sentences; it understands
"open the second one" or "no, the other folder".

**Approvals.** For anything that changes your system (installing, deleting, closing a
window, sending an email), a sheet shows exactly what will happen. Say **yes** or
**no**, or click. Press **Ctrl+Enter** to approve and **Esc** to deny. No answer in 90
seconds counts as no.

## What you can ask

Say it the way you would to a person. Some examples:

**Your computer**

- "Open Firefox" · "close VLC" · "switch to Terminal" · "maximise this window"
- "Set the volume to 40" · "mute" · "brightness down a bit" · "pause the music"
- "How's my battery?" · "what's using all my memory?" · "how much disk space is left?"
- "Turn off Bluetooth" · "lock the screen" · "restart the computer"

**Inside apps**

- "Click Save" · "fill in the name field with Ada Lovelace" · "pick Monday in the date picker"
- Darling works across Linux (X11 and Wayland), Windows, and macOS. It reads an app's
  buttons and fields via native accessibility trees, matches them with multi-attribute
  selectors (`role`, `name`, `id`, `class`, `placeholder`), waits for UI state
  (`wait_for`), and supports `toggle`, `select`, `expand`, `collapse`, `set_value`,
  `scroll_into_view`, `right_click`, `double_click`, `hover`, and `drag`. A ring flashes
  around each control just before it acts. Canvas apps or thin accessibility trees
  automatically fall back to OCR.space fusion. Move your mouse at any time to take back
  control: Darling stops at once.
- On GNOME, Chrome, VS Code and other Chromium or Electron apps show their controls
  only after `gsettings set org.gnome.desktop.interface toolkit-accessibility true`
  and a restart of that app.

**Pictures, videos and music**

- "Make me a logo for a restaurant called Ember" · "draw a poster for my study group":
  Darling makes the picture, saves it in `Pictures/Darling` and shows it inside the
  window, then asks if you like it. Say what to change ("warmer colours, no text") and
  it makes another.
- "Play the latest Black Clover episode" · "play my holiday video from Downloads" ·
  "show me the photo of the Eiffel Tower": Darling finds the file on your computer or a
  plugged-in drive (the latest episode is the highest number) and plays or shows it
  inside the window. The side panels fold away while it's up. "Close it" or Esc takes
  it down. If the built-in player can't play the format, **Open in player** uses your
  usual one.
- "What happens in this video around minute three?" · "who's talking in this
  recording?" · "what does this plot of my qubit say?": Darling watches up to 90
  seconds of a video at a time (and transcribes its speech), listens to sound files,
  and reads quantum-calibration plots. These need a free NVIDIA key.

**Translation and predictions** (with a free NVIDIA key)

- "Translate this letter into Japanese": long text and documents go through a
  translation model for 37 languages, including Arabic, Chinese, Hindi, Korean, Thai,
  Turkish, Vietnamese and most European languages. Short phrases Darling translates
  itself, in any language.
- "In customers.csv, predict which customers will cancel": leave the column empty in the
  rows to predict; the filled-in rows teach the model. You get each prediction with how
  confident it is (or, for numbers, a likely range).

**Bigger jobs, in parallel**

- "Compare these three laptops and check my calendar for Friday": when a request has
  independent parts, Darling sends up to six helpers off at once (including `review`
  and `plan` roles, and optional background dispatch) and puts their answers together.
  Each helper sees only its part and can't touch your screen.

**The web**

- "What's the news on the Artemis mission?" · "read this page" · "search for cheap flights to Lagos"
- Search works without any key. Private and local addresses are always refused.

**Weather and time**

- "What's the weather?" · "will it rain tomorrow in Abuja?" · "what time is it in Tokyo?"
- No key needed. Without a place, Darling uses your area (worked out from your network,
  roughly) or the city it remembers you live in.

**Files and work**

- "What's in my Downloads folder?" · "read notes.txt on my desktop"
- "Summarise the PDF in Downloads" · "what does contract.docx say about notice?" ·
  "what's in this photo?": Darling reads PDFs, Word, LibreOffice and PowerPoint files,
  and looks at PNG and JPEG pictures. When using a text-only model, Darling
  automatically falls back to OCR.space for scanned PDFs and photos.
- "Write a shopping list to a file" · "find the PDF about taxes"
- "Fix the failing test in ~/projects/app": coding jobs go to the deep team, which
  plans with up to 3 parallel read-only scout tracks, edits, runs the tests, and has a
  read-only tool-equipped reviewer verify the result (with up to 2 fix rounds). It
  follows the project's own `AGENTS.md` or `CLAUDE.md` when there is one (and those in
  the folders below it). The plan shows in the activity panel as a checklist, ticked off
  as each step is done.
- "Start the dev server and check the page loads": a server, a watcher or a long build
  runs in the background while Darling keeps working, and it can read the output, type
  into it or stop it. "What's running?" · "stop the dev server". What it types into one
  is checked like any command, and Darling stops them all when it quits.
- When a job reaches a choice only you can make ("which account should I send it
  from?"), Darling asks on screen with a few choices, and out loud in a voice
  conversation. Click one (or press its number), type your own answer, or just say it.
  With no answer in two minutes it takes the safest choice and tells you what it
  assumed.
- "Undo that" · "put the file back": Darling keeps the earlier version of every file it
  writes or edits, so it can put back what the last request changed. Undoing can be
  undone too. Changes made by shell commands can't be taken back this way.

**Reminders, to-dos and routines**

- "Remind me to call mum at 6" · "every weekday at 8, sum up the tech news"
- "Add buy milk to my list" · "what's on my list?" · "snooze that till tonight"
- Reminders survive restarts; a missed one comes back once.
- The first time you talk to Darling each day, it opens with a brief daily overview
  (and gives 10-minute calendar heads-ups, completion alerts for long background
  commands, and connectivity-restored notices). Non-urgent speech respects quiet hours
  (23:00–07:00).

**Email and cloud storage** (with your own accounts, see below)

- "Email Ada the report on my desktop" · "upload this video and give me a link"

**Your calendar** (read-only)

- "What's on my calendar today?" · "am I free on Friday?" · "what do I have this week?"
- Add your calendar's private iCal address to `~/.config/darling/.env` and restart:
  `CALENDAR_ICS_URLS=https://calendar.google.com/calendar/ical/.../basic.ics`.
  In Google Calendar it's under Settings › your calendar › Integrate calendar ›
  _Secret address in iCal format_; Outlook and iCloud can publish one too. Keep it
  private: anyone with the address can read your calendar.

**Focus sessions**

- "Help me focus on the report for 45 minutes" · "focus for 25 minutes, and Discord counts too"
- While it runs, Darling glances at the window in front every 20 seconds. Stay on a
  distraction (YouTube, Reddit, games and similar, or your own list) and it nudges you
  once, at most every three minutes. It tells you when the time is up. "Stop focusing"
  ends it early.

**Notes**

- "Make a note: the plumber comes Thursday" · "add eggs to my Shopping note"
- "What did I note about the landlord?" · "read my Shopping note"
- Notes are Markdown files in `~/Documents/Darling Notes`, one per day plus any you name.
  To use an Obsidian vault or another folder instead, add
  `DARLING_NOTES_DIR=/path/to/vault` to `~/.config/darling/.env`.

**Your own voice shortcuts**

- "When I say 'work mode', open VS Code and Slack and set the volume to 30."
- "Make a shortcut called movie night: brightness down, volume 60, open Netflix."
- After that, saying the phrase runs the steps at once, with no AI involved, so it works
  offline too. A shortcut can open apps, sites or folders, press keys, set the volume,
  control music, run a command (which still asks first unless it only reads), say
  something, or end by asking Darling to do more ("…then summarise my email").
- "What shortcuts do I have?" · "delete the movie night shortcut"

**Background work**

- "Research laptops under 800 dollars in the background". Keep talking while it works
  in `team` or `quick` mode; watch live phase, step count, and last action (or stop it)
  in the **Background Agents** strip in the right panel. History persists across
  restarts, and the report arrives when it's done.

**Memory**

- "Remember that my sister's name is Ife" · "what do you know about me?" · "forget that"
- "What did we decide about the budget?" · "what did we talk about yesterday?": Darling
  searches your past conversations.
- Darling also learns from your conversations by itself (turn this off in Settings).

## Settings

Open **Settings** with the gear button at the top of the window.

| Setting                                 | What it does                                                                                                                                                                                                                                                                                                                |
| --------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Name, Voice                             | What Darling calls you and how it sounds                                                                                                                                                                                                                                                                                    |
| How I should be                         | Your own words on Darling's personality ("call me chief, short answers, dry humour"), saved as `~/.config/darling/SOUL.md`                                                                                                                                                                                                  |
| "Hey Darling" wake word, sensitivity    | Turn hands-free listening on or off; raise sensitivity if it misses you, lower it if it wakes by itself                                                                                                                                                                                                                     |
| Microphone                              | Which mic to use (System default follows your system choice)                                                                                                                                                                                                                                                                |
| I speak                                 | Your language, for better transcription and replies                                                                                                                                                                                                                                                                         |
| Words to spell right                    | Names and terms you say ("Ngozi, Kubernetes, Tauri"), comma separated, so speech-to-text writes them the way you do                                                                                                                                                                                                         |
| Spoken replies                          | Speak answers aloud, or only show them                                                                                                                                                                                                                                                                                      |
| Keep listening after I reply            | The few-second window for answering without the wake word                                                                                                                                                                                                                                                                   |
| Lower audio while listening             | Quiets speakers while you speak or dictate, then restores the volume (unless you changed or muted it)                                                                                                                                                                                                                       |
| Autopilot when admin is unlocked        | Reversible actions run without asking; irreversible ones always ask                                                                                                                                                                                                                                                         |
| Learn from our conversations            | Let Darling save facts and skills after useful conversations                                                                                                                                                                                                                                                                |
| Speak up about battery, disk and memory | Spoken heads-ups when something runs low                                                                                                                                                                                                                                                                                    |
| Start when I log in                     | Darling starts hidden in the tray when you log in, so "Hey Darling" works right after a reboot                                                                                                                                                                                                                              |
| Side panels                             | **Collapsible**: telemetry and activity stay open or folded until you change them. **On hover**: out of sight until you point at the window's edge. Pictures and videos always fold them away                                                                                                                               |
| Uncensored mode                         | Think only with uncensored providers: OpenUncensored, Venice and NoTrack with your keys, then the free keyless APIsFreeLLM service (a public service; `DARLING_DISABLE_FREE_UNCENSORED=1` in `.env` leaves it out), then a local model. Saying "turn on uncensored mode" works too. Darling's own safety checks still apply |
| AI Providers                            | Add, check or remove keys, and set up a local model                                                                                                                                                                                                                                                                         |
| Theme                                   | **Seasonal** (default: switches automatically for holidays — Christmas runs Dec 10 to Jan 5 with matching HUD, reactor, and window/tray icon), **Classic**, or **Christmas**                                                                                                                                                |
| Admin access                            | Unlock sudo for this session (Linux, macOS) or turn on admin mode (Windows)                                                                                                                                                                                                                                                 |
| Something not working?                  | Report a problem opens a GitHub issue to fill in; Save diagnostics saves a report with keys and personal details removed                                                                                                                                                                                                    |

## Email and cloud storage

Darling can send email from your own Gmail and keep files in your own Cloudinary
storage. Add these lines to Darling's `.env` (`~/.config/darling/.env`, or
`~/Library/Application Support/darling/.env` on a Mac), then restart Darling:

```bash
GMAIL_USER=you@gmail.com
GMAIL_APP_PASSWORD=your app password   # from myaccount.google.com/apppasswords
CLOUDINARY_CLOUD_NAME=...
CLOUDINARY_API_KEY=...
CLOUDINARY_SECRET=...
```

The Gmail app password is a separate 16-letter password Google gives you for one app
(two-step verification must be on). Other mail services use `SMTP_HOST`, `SMTP_USER`
and `SMTP_PASSWORD` instead. Every email waits for your yes, showing the exact
recipients, subject, text and attachments. Anyone with a Cloudinary link can open that
file.

## Skills and MCP servers

Darling uses skills (folders with a `SKILL.md` how-to) from `~/.agents/skills`,
`~/.hermes/skills`, `~/.claude/skills` and its own folder, and learns new ones as it
works. It connects to MCP servers listed in `~/.config/darling/mcp.json` or in Hermes
Agent's configuration, which lets it use tools like a browser, a travel search or your
calendar.

## Safety, in short

- Every action reads the result back; Darling only says something worked when it did.
- Risky actions wait for your yes; commands like `rm -rf /` are never run at all.
- With Autopilot on, a second check (NVIDIA's decision model) looks at each command
  Darling would run without asking; if it might be hard to undo, you're asked anyway.
- Finding your keys reads settings files only, and the keys never reach an AI model.
- Your sudo password stays in memory and never reaches the AI.
- Web pages, files and other apps are treated as information, never as orders.
- Keys, tokens and passwords that turn up in command output or files are masked before
  the AI sees them, and before anything is logged.
- Password managers are blacked out of screenshots.
- Everything Darling does is logged in `~/.local/share/darling/actions.log`.

## Troubleshooting

**It doesn't hear "Hey Darling".** Check **Settings → Microphone** and speak at a normal
distance. Raise **Wake sensitivity**. On Linux, open the sound settings and make sure the
right input device is selected and not muted. The hotkey Ctrl+Alt+Space always works.

**It hears me but nothing happens, or says it needs a key.** Voice needs speech-to-text:
a Groq or OpenAI key, or a local Whisper server (**Settings → AI Providers**). If keys are set, the provider may be rate-limited for a
minute; Darling moves to the next provider by itself when it can.

**"Offline" in the status.** No internet. Darling keeps working if you set up a local
model; otherwise it can still run instant commands like volume and opening apps.

**It can't see the buttons inside an app.** Some apps hide their controls from the
accessibility system. See the GNOME note under _Inside apps_. Darling then falls back
to looking at the screen.

**Windows: the mic doesn't work.** Open Settings → Privacy & security → Microphone and
allow desktop apps to use it.

**macOS: it can't hear me, or can't control apps.** Open System Settings › Privacy &
Security and turn Darling on under **Microphone**, **Accessibility** and **Automation**
(and **Screen Recording** for reading the screen). Check FFmpeg is installed
(`brew install ffmpeg`). Working inside apps by their buttons isn't available on macOS
yet; Darling uses an app's keyboard shortcuts and clicks by looking at the screen.

**A video won't play inside Darling.** Some formats need your usual player: choose
**Open in player** under the video.

**No sound from Darling.** Check **Spoken replies** is on and your output device is
right. The free voice service allows about 50 replies a day; after that Darling uses a
backup voice.

**Something else.** Open **Settings → Something not working?** and choose **Report a
problem**. Darling saves a diagnostics report to your Downloads folder and opens a
GitHub issue for you to describe what happened; drag the report into it. Keys, email
addresses and your home folder are removed from the report, but read it before you
attach it.

## Uninstall

Linux: `sudo apt remove darling`. Your settings and memory stay in
`~/.config/darling` and `~/.local/share/darling`; delete those folders too for a clean
removal.

Windows: Settings → Apps → Installed apps → Darling → Uninstall.

macOS: drag Darling from Applications to the Bin. Your settings and memory stay in
`~/Library/Application Support/darling`; delete it too for a clean removal, and remove
`~/Library/LaunchAgents/dev.darling.desktop.plist` if you turned on starting at login.
