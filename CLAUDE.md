# Darling — agent context & working agreement

Darling is a native desktop assistant (Tauri 2; Linux first, Windows and
macOS supported): say "Hey Darling" (detected on-device), and it controls the
machine through verified tools, with spoken replies and an authorization
sheet for anything risky. Big jobs go to a deep team of models, and a
Hermes-style learning loop grows its memory and skills over time.

## Commands

| Task                      | Command                                                                                         |
| ------------------------- | ----------------------------------------------------------------------------------------------- |
| Dev (HUD hot-reload)      | `npm run dev`                                                                                   |
| HUD only in browser       | `npm run ui:dev` (port 1420, mock backend)                                                      |
| Release build (.deb)      | `npm run build`                                                                                 |
| Tests + type-check        | `npm test`                                                                                      |
| Rust only                 | `cargo test --workspace`                                                                        |
| Format check              | `cargo fmt --check`                                                                             |
| Format TS, JSON, Markdown | `npm run format` (CI fails on unformatted files)                                                |
| Brain/tools smoke (no UI) | `cargo run -p jarvis-core --example smoke -- "question"`                                        |
| Learner probe             | `cargo run -p jarvis-core --example learn_probe`                                                |
| Dispatch probe            | `cargo run -p jarvis-core --example dispatch_probe`                                             |
| Live NVIDIA specialists   | `set -a; . ./.env; set +a; cargo test -p jarvis-core specialists_live -- --ignored --nocapture` |
| Live AI tools (web)       | `set -a; . ./.env; set +a; cargo test -p jarvis-core ai_tools_live -- --ignored --nocapture`    |
| Look for keys (no import) | `cargo run -p jarvis -- --import-keys < /dev/null`                                              |
| Version-sync check        | `python3 scripts/version_bump.py --check`                                                       |
| Bump-logic tests          | `python3 scripts/test_version_bump.py`                                                          |
| Release-notes tests       | `python3 scripts/test_release_notes.py`                                                         |
| Activate hooks (once)     | `./scripts/setup-hooks.sh`                                                                      |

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
scripts/            version_bump.py, release_notes.py + their tests.
.githooks/          Committed git hooks (pre-commit version bumper).
.github/workflows/  CI (Rust + frontend + version sync) and Release (.deb).
```

Python 3.10+ is needed for the hook scripts (stdlib only).

## Core (`crates/jarvis-core/src/`)

- `config.rs` — providers from env (process > the user key file, the
  platform config dir's `darling/.env` (`~/.config/darling/.env`; on macOS
  `~/Library/Application Support/darling/.env`) > project `.env`;
  `file_vars` reads the files alone). Quick order (`providers`): Groq,
  Groq-fast, NVIDIA (Lightning; vision Super-VL), NVIDIA-fast (Bolt),
  OpenRouter, Gemini, OpenAI, Claude (its OpenAI-compatible endpoint), the
  uncensored ones, and a local model (`LOCAL_LLM_*`, provider name
  `local-model`; first with `DARLING_PREFER_LOCAL`). `Provider.deep` and
  `extra` (merged into the body). `Team::build`: NVIDIA's role chain
  (`nvidia::team`) first, then the OpenRouter team model, then the rest.
  `Uncensored` (OpenUncensored's leaderboard quick/deep models with routing
  strategy, Venice's models, NoTrack, the keyless APIsFreeLLM unless
  `DARLING_DISABLE_FREE_UNCENSORED`, then a local model): the only brains while
  `Prefs.uncensored` is on (the `set_uncensored` tool and the fast path switch
  it; `Uncensored::keyed` also joins the normal order). `Prefs` (name/voice/
  toggles/mic/language/`vocabulary`/uncensored/`panels`, atomic JSON save,
  never secrets; `parse_vocabulary` cleans the Settings field), `Voice` (Fish
  Audio ids), per-provider token budgets, `web: WebKeys`, `nvidia_key`,
  `venice_key`.
- `keys.rs` — the key catalogue (`Kind` provider/tool, `Tier`
  uncensored/recommended/optional, prefixes, aliases, length range),
  `check` (typed: Works / Refused / NoFreeCheck / Unreachable) behind
  `verify`, atomic `save_many`, `mask`.
- `keyseek.rs` — finding keys already on the computer: shell profiles,
  `.env` files, other agents' configs (never browsers, keyrings, SSH,
  credential files); a key counts only with a plausible shape (prefix,
  length, charset, no placeholders); values are `Zeroizing` and never
  serialized (the HUD gets name, place, masked tail, length). `check` asks
  providers (four at a time), `best` picks the newest working key per name,
  `import` saves one per name, `import_cli` is `jarvis --import-keys`
  (exit 3 = keys await `--yes`). Found keys must never reach a model.
- `nvidia.rs` — the NVIDIA chat models (context, media, reasoning switch),
  `tune(model, deep)` (thinking off for quick replies) and the role chains.
- `specialists.rs` — NVIDIA models that aren't chat brains: Riva translation
  (`LANGUAGES`: only the 37 checked live; others answer in the wrong language
  without an error), the decision model (`safe_to_run_unasked`, the autopilot
  second look), Kumo predictions from CSV, FLUX images (`flux_aspect` maps to
  the shapes it accepts), Venice images, OpenUncensored images/reference-based
  editing/async image-to-video (`image_openuncensored`, `edit_image_openuncensored`,
  `video_openuncensored`, `save_video`), video (Super-VL), sound (Omni) and
  quantum-calibration plots (Ising). 429s are retried once.
- `dispatch.rs` — parallel sub-agents (max 4) for independent parts; code on
  the coder chain, the rest on the worker chain; a part sees only its brief,
  never gets `WITHHELD` tools (no agents within agents, no screen/keyboard,
  no memory writes); reports are joined. At most two dispatches a turn.
- `media.rs` — `find_media` / `search_episode` (media folders, Desktop,
  Documents, home, plugged-in drives; parses season/episode from queries and
  parent folders, newest first), `parse_timestamp` (`59:02`, `59.02`, spoken
  durations), `MediaCmd` stage playback control (`pause`/`play`/`seek`/`skip`/
  `rewind`/`speed`/`mute`/`fullscreen`), argv-safe `build_ffmpeg_edit` behind
  `edit_media`, and `Shown`, the file on the HUD's media stage.
- `llm.rs` — OpenAI-compatible streaming, provider fallback in `providers`
  order (only before any text was shown; offline, only local models run),
  cooldowns per provider _and model_ (`cool_key`, with `failure_cooldown`
  benching `content_filter`/refusals 60 s and deterministic zero-output empties
  45 s), `semantic_tool_stub` in `fit_budget` step 1 (preserving exit codes and
  trailing error lines), `nvidia::tune` and
  `Provider.extra` merged into every request, context-budget fitting that
  preserves tool-call pairing, Gemini thought-signature adaptation,
  `vision()`. Uncensored mode swaps every chain for `Uncensored`.
- `agent.rs` — the system prompt is byte-stable (no clock): time, front
  window, open reminders and running agents ride in a `<live-state>` block
  on the newest user message. `run_loop` is shared by every brain (loop guard: repeated
  near-identical calls, time budgets and the step limit force a text-only
  report), the quick turn (max 10 steps, 40-message history + rolling
  summary, checkpoint rollback on cancel, escalation to the team), system
  prompt rules ("act, don't describe", success only on `ok: true`,
  spoken-length replies with no filler, one optional emotion tag, proactive
  offers, never an invented result, batch independent lookups, memory as plain
  facts). In `run_loop`: tool names are folded to the catalogue (a routed-out
  real tool is added and run; others get "did you mean"); independent
  read-only calls in one reply run concurrently (`parallel_safe`); results over
  the limit are cut with the whole text saved under `data_dir/results`
  (`clip_or_spill`, which also masks secrets with `safety::redact_secrets`); the
  team gets a project's AGENTS.md/CLAUDE.md with the first call that touches its
  folder (`hints.rs`: root to leaf, up to 8 levels, `AGENTS.override.md` first)
  and is sent back once to run code it changed before reporting
  (`unverified_edits`). The loop owns `more_tools`, `delegate`, `dispatch`,
  `agents`, `checklist` and `ask_user` (`execute`); `LoopCfg.checklist` and
  `LoopCfg.can_ask` say which of the last two a loop may use. The user's persona text is
  `SOUL.md` next to prefs.json (`persona`, `save_persona`, capped at 1,500).
- `guard.rs` — Hermes' per-turn tool guardrails: identical failures noted at 2
  and refused at 3, distinct failures of one tool hinted at 3, unchanged
  lookups noted at 2 and refused at 4, a just-succeeded side effect not run
  again (live controls, shell and MCP may repeat), declined calls not re-asked,
  2–4-call cycles noted at 3 laps. Notes ride in the result as `loop_guard`.
- `args.rs` — tool-call argument parsing with lossless repairs and
  schema-guided coercion (`coerce`: stringified numbers/booleans/arrays/objects,
  optional null stripping); a truncated object is refused, and the history
  only ever holds valid JSON. Cross-harness aliases (`bash`, `grep`, `todo`,
  `clarify`, etc.) fold in `agent::normalize_tool_name`.
- `think.rs` — streaming scrubber for `<think>`-style reasoning blocks (in
  `llm::Accumulator`, also `vision`); `runaway.rs` — stops a stream stuck in a
  repetition loop (checked from 16 KB).
- `undo.rs` — copies of files before `write_file`/`edit_file` change them,
  grouped by request (`Tools::change_turn`), behind the `undo` tool; restores
  are recorded too, so undo is undoable. Newest 60 kept, 20 MB cap.
- `patch.rs` — `apply_patch` (Codex's `*** Begin Patch` format: add, update,
  delete; every hunk checked before any file is written; undoable) and the
  matcher behind `edit_file` (OpenCode's: exact, then trailing space, trimmed,
  normalized, keeping indentation). `Tools::check_fresh` refuses an edit to a
  file that changed since Darling read it (`read_stamps`).
- `checklist.rs` — the `checklist` tool (Hermes' todo, Codex's `update_plan`):
  whole-list writes or merges by id, one item in progress (the newest claim
  wins). The quick turn's list lives on `Agent` and rides in `<live-state>` for
  8 requests while unfinished (and keeps its tool routed); the team's plan
  seeds the worker's list as items 1..n. Each change is an `Event::Checklist`;
  ticks don't count as circling.
- `clarify.rs` — `ask_user` (Hermes' clarify, Codex's `request_user_input`): one
  question, up to 4 choices, through `Host::ask_user`; `None` (skipped,
  stopped, 2 minutes) tells the worker to take the safest choice and say what
  it assumed; questions after passwords, keys or codes are refused. Team only,
  and only a foreground team (`can_ask`: background
  agents run as turn 0); dispatch parts and the learner never ask.
- `procs.rs` — the `process` tool: background commands in their own process
  group (max 6 running; 2,000 lines of output each, colour codes and `\r`
  redraws stripped); `start` and what `write` types pass `Tools::shell_gate` (the blocks, approval
  and second look `run_shell` uses; no sudo); poll/log/wait (≤ 300 s)/write/
  kill (the whole group)/list. Running ones ride in `<live-state>`; the shell
  stops them all on `RunEvent::Exit`.
- `llm.rs` also routes a conversation that would only fit Groq by dropping
  turns to a ready provider that holds all of it (retention over speed).
- `tools.rs` — tools behind the `Host` trait (confirm / HUD visibility /
  voice / notice / scheduled / agent_done / highlight / show_media /
  close_media / ask_user) in three tiers:
  `quick_schemas` (desktop + web + ui + remind + memory + recall + skills
  view + delegate + agents + `more_tools`), `team_schemas` (+ edit/search/
  find files, skills, MCP) and `learning_schemas` (memory + skill writes).
  The quick brain gets a routed subset per request (`route`: a core set,
  keyword groups, every tool already in the history); `more_tools` widens
  it mid-turn. The core set is size-guarded by a test (< 2,200 tokens —
  keep descriptions terse). Results from web, files, screen, apps, shell
  and MCP are wrapped in an UNTRUSTED DATA fence (`fence`). Every tool
  verifies by reading state back. `narration()` gives the spoken progress
  phrase for slow tools. Specialist and media tools: `make_image` (gen or
  reference-based edit; shows via `Host::show_media`), `make_video`
  (OpenUncensored image-to-video; plays on stage), `edit_media` (local FFmpeg
  editing; previews on stage), `inspect_media`, `translate`, `predict`,
  `show`, `find_media`; `dispatch` is the loop's own (in `agent.rs`, like
  `delegate`), routed in by wording and for requests over 140 characters.
  `run_shell` on autopilot asks the decision model first (`second_look`): a
  low "safe unasked" score turns the run into an approval; no key or no
  answer changes nothing.
- `web.rs` — search through the user's AI tools first (`WebKeys`: Tavily,
  Exa, You.com, TinyFish, Firecrawl, Jina, in that order), then keyless
  (DuckDuckGo instant answer + lite links, Bing fallback, top 3 pages fetched
  in parallel, Wikipedia last); `html_to_text` preserves Markdown structure
  (headings, safe `http(s)` links, fenced code blocks, lists, tables);
  `read_page` fetches directly and, when the
  text is thin (< 400 chars) and the address is public, re-reads through a
  reader tool. Every fetch and redirect hop passes the SSRF guard (public
  addresses only, pinned connection, 512 KB cap). `WebKeys` never prints.
- `schedule.rs` — reminders, commitments and jobs in `schedule.json`
  (due/repeat parsing, wall-clock repeats, one catch-up for missed runs).
- `ui.rs` + `ui_atspi.py` — app control: AT-SPI (PyGObject helper) on
  Linux, UI Automation (`win::uia_script`) on Windows; indexed controls,
  act by id, re-read after each action, risky-click approval, no password
  fields; `click_at` on a 0–1000 grid (of the screen, or of one window) as
  the vision fallback (a single HUD hide/show wraps `click_at` bursts, and
  `wait` pauses 50–5000 ms between steps). If the pointer moves between actions the user has
  taken over: the tool returns `user_took_over` and `run_loop` stops the
  turn. `Tools::note_front_window` keeps the app in front when Darling was
  summoned and pre-reads it during the utterance.
- `agents.rs` — background team runs (max 3); reports return through
  `Host::agent_done` and `Agent::note_agent`.
- `email.rs` — SMTP send from the user's account (Gmail app password or
  `SMTP_*`; always confirmed); `cloud.rs` — Cloudinary upload/list/delete,
  requests signed locally (secret never sent). Both secrets are zeroized and
  redacted from Debug.
- `diag.rs` — redacted diagnostics report and the pre-filled GitHub issue link;
  `update.rs` — newer-release check.
- `guide.rs` — `docs/GUIDE.md` compiled in; the `guide` tool answers questions
  about Darling from it and reopens setup (`Host::open_setup`). Keep the guide's
  `## ` headings stable (tests look them up).
- `weather.rs` — Open-Meteo (no key), approximate area from the network address
  when no place is named. `calendar.rs` — private iCal addresses
  (`CALENDAR_ICS_URLS`, secrets: redacted Debug), RRULE expansion.
- `docs.rs` — `read_file` for PDFs (`pdftotext`), .docx/.odt/.pptx/.odp (zip XML)
  and pictures (vision). `notes.rs` — Markdown notes folder (`DARLING_NOTES_DIR`).
- `shortcuts.rs` — user-defined phrase → steps, run in `Agent::ask` before the
  fast path, through `Tools::call` (approvals apply); `focus.rs` — focus sessions,
  checked by the shell's `focus_loop`.
- `stt.rs` — speech-to-text chain: Groq → OpenAI → local Whisper server
  (`LOCAL_STT_*`). `voice.rs` (from Hex) — capture with a dBFS VAD,
  `record_with_tail` for push-to-talk, silence trimming, the Whisper prompt
  (`whisper_prompt`: the wake word, then `Prefs.vocabulary`) and transcript
  cleanup (wake word, prompt and vocabulary echoes, multilingual trailing
  subtitle credits, `tidy_cjk_spacing`, the user's spelling via `with_vocabulary`). `autostart.rs` — start at login (XDG entry / Run key,
  `--background` starts in the tray).
- `sys.rs` — verified wrappers: `wmctrl`/`xdotool` windows, `wpctl` volume,
  `AudioDuck` (lowers speakers during listening/dictation when `Prefs.duck_audio`
  is on and restores unless muted or changed), gdbus brightness/MPRIS, `/proc`
  telemetry. All subprocess calls go through `run`/`run_cmd` with hard timeouts.
- `team.rs` — the deep team behind the quick brain's `delegate` tool:
  planner (JSON plan) -> worker/coder (`team_schemas`: coding, skills, MCP)
  -> reviewer (judges the action log) -> one fix round -> optional lesson.
  Role model chains live in `config::Team` (free OpenRouter models first,
  then every other provider).
- `learn.rs` — Hermes' closed loop: background review after turns with
  signal (memory + skills only, `Tools::learn_call`, never asks; hygiene
  rules: no saved failures, no facts inferred from requests, newer wins),
  the weekly memory tidy, the session archive behind `recall`, and the
  rolling summary.
- `memory.rs` — USER.md / MEMORY.md in Hermes' format (§-separated,
  capped, one entry per fact, injection/secret scan), Hermes' memories
  merged read-only, the saved session.
- `skills.rs` — SKILL.md from Darling's folder, ~/.agents, ~/.hermes,
  ~/.claude; patching an outside skill copies it into Darling's folder.
  `scan_skill` blocks dangerous external/learned skills (unicode bidi, prompt
  injection, credential exfiltration, destructive pipe-to-shell, config
  persistence) and flags caution references. `index` feeds the quick prompt
  (own skills first); the curator archives Darling's own skills unused for 30
  days to `.archive/` (pinned exempt).
- `mcp.rs` — stdio + streamable-HTTP MCP client; servers from
  ~/.config/darling/mcp.json and Hermes' config.yaml.
- `watch.rs` — proactive heads-ups (battery, disk, RAM, CPU) with cooldowns.
- `win.rs` — the Windows back end (PowerShell, UAC, FFmpeg dshow). It
  compiles everywhere so its parsers are tested on Linux; call sites are
  `cfg(windows)` / `cfg!(windows)`.
- `mac.rs` — the macOS back end (osascript AppleScript/JXA for windows,
  volume, Music/Spotify, keys, notifications, power and Core Graphics clicks;
  ps/vm_stat/sysctl/netstat/pmset telemetry; screencapture; FFmpeg
  AVFoundation mic; `say`; a LaunchAgent; `.app` bundles). Same pattern as
  `win.rs`: compiled everywhere, parsers tested on Linux, call sites
  `cfg(target_os = "macos")`. Its gated code only compiles on a Mac (CI's
  `macos` job). The `ui` tool's read/act is not available on macOS yet (it
  says so); `click_at`, keys and screen reading work.
- `fastpath.rs` — regex intents (volume/brightness/media/mute/lock/
  screenshot/open-app when unambiguous) executed locally, no model call.

## Shell (`src-tauri/src/lib.rs`)

- `AppState` owns Config, Llm, Sudo, Agent (mutex), Speaker, confirmations.
- `TauriHost` implements `tools::Host`: confirmations become HUD sheets via
  oneshot channels (90 s timeout = deny), timers speak when they fire.
  `ask_user` questions wait beside them in `Confirmations` (one id counter,
  since they share the sheet; 120 s), are said aloud in a voice conversation,
  and a spoken answer goes back as said (`pending_question`, `awaiting_user`).
- The app is built, then run with an event callback: on `RunEvent::Exit` it
  stops the `process` tool's processes.
- Commands: `ask`, `cancel`, `confirm_reply`, `stats`, `set_volume`,
  `set_brightness`, `reset_conversation`, `get_prefs`, `save_prefs`,
  `preview_voice`, `unlock_admin`, `lock_admin`, `voice_start`, `voice_stop`,
  `keys_status`, `save_key`, `remove_key`, `open_key_page`, `restart_app`,
  `local_servers`, `save_local_model`, `remove_local_model`, `list_mics`,
  `save_diagnostics`, `report_problem`, `seek_keys` (the HUD gets masked
  found keys; the values stay in `AppState.seek`), `import_keys` (by id),
  `open_shown` (the file on the media stage, in the default app),
  `answer_question` (a choice or typed words; `None` skips).
- Events to the HUD: `agent`, `prefs`, `confirm`, `confirm_closed`, `voice`,
  `voice_level`, `speech`, `notice`, `timer`, `connectivity`, `open_setup`,
  `media` (`media::Shown`), `media_close`, `question` (`ask_user`).
- `TauriHost::show_media` opens only the shown file to the webview
  (`asset_protocol_scope().allow_file`; the configured scope is empty) and
  brings Darling to the front. The CSP allows `asset:` for img/media only.
- `jarvis --import-keys [--yes] [--report FILE]` (main.rs) runs the key
  look for the installers before any Tauri setup.
- Background loops: `watch_loop` (alerts), `focus_loop` (focus sessions, every
  20 s), `schedule_loop` (reminders and
  jobs every 15 s; jobs run as turns only when idle), `connectivity_loop`
  (20 s internet check → `Llm::set_online`), `maintenance_loop` (hourly:
  skill curator, weekly memory tidy), `update_loop` (daily release check).
- Hotkeys: Ctrl+Alt+Space (talk), Ctrl+Alt+D (show/hide), hold
  Ctrl+Alt+Shift+Space (dictate into the focused app). Closing the window
  hides to tray; quiet from the tray.
- Desktop-only code (tray, menus, hotkeys, single-instance, the highlight
  window, start at login) is `#[cfg(desktop)]` in `hotkeys`, `desktop_plugins`
  and `desktop_setup`. Gate any new desktop-only Tauri API the same way.
  `src-tauri/Info.plist` (merged into the macOS bundle) declares the
  microphone and Apple Events use.
- A transcript that repeats Darling's own speech from the last 20 s (4+ words, 80%
  in order: `voice::is_echo`) is dropped as an echo; short answers always pass.
- Wake loop pauses while listening or transcribing; while Darling speaks it
  keeps listening at `barge_in_threshold` (stricter) so "Hey Darling"
  interrupts. On detect the same mic stream feeds capture with the 2 s ring
  buffer as prefix. The wake models are first run in a `--wake-probe` child
  (once per version) so an unsupported CPU can't crash the app.
- The highlight overlay is a second, click-through window (`overlay.html`,
  a separate Vite entry) shown for 420 ms before ui actions.
- Replies are spoken once per finished reply (free-tier TTS quota), not
  per sentence — `voice::Sentences` exists and is tested but intentionally
  unused in the app path.
- Narration (`Event::Narrate`) is voiced only if the turn is still running
  after 1.2 s, at most every 4 s, through `Speaker::narrate` (free voices,
  never Fish) and only into silence; a live turn keeps the follow-up
  window closed. `watch_loop` speaks proactive alerts when idle.

## Frontend (`ui/src/`)

- `main.ts` — HUD state machine and DOM wiring. Element IDs are a contract
  with `index.html`; keep them stable when restyling. The activity feed keeps
  one checklist row per request (`data-list`, from `plan` and `checklist`
  events); the confirm sheet has a question mode (`ConfirmReq.choices`:
  choice buttons, 1–4 keys, a typed answer, Skip) in the accent hue.
- `springs.ts` — interruptible DOM springs. Any element a user can summon,
  dismiss, or drag MUST animate through this (presentation value +
  velocity preserved on re-target), never CSS keyframes. Enter and exit
  along the same path; anchor popovers to their trigger (`transform-origin`).
- `spring.ts` — the physics primitive (Apple damping ratio + response).
  Critically damped (1.0) by default; ~0.8 only after a momentum gesture.
- `reactor.ts` — canvas reactor; springs drive spin/glow/bars/sweep/color
  per state. Pauses while the document is hidden.
- `backend.ts` — Tauri IPC, or a browser-preview mock when not in Tauri
  (preview admin password is literally `preview` in the mock; a picture
  request shows the logo on the media stage; the key look returns made-up
  masked keys). `mediaUrl` turns a path into an asset URL.
- `keys.ts` — the AI Providers / AI tools sheet (tiers, manual paste,
  the find-keys row); on first run and mid-entry a click beside it doesn't
  close it. `seek.ts` — the found-keys checklist (one key per provider)
  shared by the sheet and the welcome's key step.
- `panels.ts` — the side panels: `room` (grid share, `--lw`/`--rw`) and
  `shown` (slide, `--shown`) springs per side; collapsible (remembered in
  localStorage) or hover (`Prefs.panels`: edge strips slide them in over the
  stage); `makeRoom` folds both for media whatever the mode; folded panels
  are inert. `media.ts` — the media stage over the reactor (picture, video,
  song), Esc/close/`media_close` take it down.
- The welcome: name/voice/admin → find keys (`ob-seek`) → how-to; after an
  import the how-to's button restarts Darling (it asks for the sudo password
  again, which is never saved).
- Layout: telemetry left, reactor+dialogue center (the media stage shares the
  reactor's cell), activity right, and a
  **centered composer pill** (max-width 760px) at the bottom center —
  mic left, input center, voice toggle + send right. Do not stretch the
  composer full-width again.
- Respect `prefers-reduced-motion` (cross-fades, no travel),
  `prefers-reduced-transparency`, and `prefers-contrast` in every new
  surface. Theme browser chrome (selection, scrollbars, caret) from tokens.

## Safety model (do not weaken)

Layers, in order: untrusted-content fence (outside text is data) ->
verified tools (read state back; the model never claims
success without `ok: true`) -> authorization sheet (sudo, close window,
write file, kill, non-read-only shell, radios off, power actions; 90 s
no-answer = deny) -> hard blocks (`rm -rf /`, `mkfs`, `dd` to disks, fork
bombs, `curl|sh` — never run, even approved) -> sensitive-path approval
(`.ssh`, `.env`, keyrings, browser profiles) -> risky-click approval in apps
(pay, send, delete, sign out — always asks, even on autopilot; password
fields never touched) -> password managers and keyrings blacked out of
screenshots and asked about before `ui` reads them (`safety::is_sensitive_window`)
-> the user moving the mouse stops app work -> SSRF guard on web fetches ->
secrets masked in tool results, spill files and the log (`safety::redact_secrets`:
keys, PEM blocks, credentialed URLs, connstrs, auth headers, JWTs)
-> secret env vars scrubbed from child processes (`safety::scrub_child_env` in
`run_shell`, `procs` and `mcp`) -> actionable failure hints (`safety::terminal_hint`
on failed `run_shell`) -> background processes pass the same `shell_gate` and never get sudo -> audit log
(`~/.local/share/darling/actions.log`). On autopilot, the decision model's
second look can only add an approval, never remove one.

Key-finding rules: settings files only (never browsers, password managers,
keyrings, SSH or credential stores); values stay in the shell, zeroized,
never serialized, never in a prompt or tool result; the HUD and the CLI show
masked tails and lengths only; nothing is saved without the user's tick (or
`--yes`).

Sudo rules: password verified with `sudo -v`, kept only in memory
(`Zeroizing`), passed via a private 0700 askpass helper — never on disk,
never on argv, never to the AI. Any change here needs a test and a
dedicated commit.

Sensitive-content rule: file contents read by tools go to the AI
provider. Treat `.env` contents and credentials as untouchable in commits,
docs, and screenshots — refer to keys by name only.

## Versioning (the rules — follow exactly)

- `VERSION` at the repo root is the single source of truth. It starts at
  `0.0.0` before the first commit.
- **Every commit bumps VERSION by one step**, via the committed pre-commit
  hook (`.githooks/pre-commit` -> `scripts/version_bump.py`, activated by
  `./scripts/setup-hooks.sh` or `git config core.hooksPath .githooks`):
  - patch + 1, but patch carries at 9: `0.0.9 -> 0.1.0`, `0.1.9 -> 0.2.0`
  - minor carries at 99: `0.99.9 -> 1.0.0`, `1.99.9 -> 2.0.0`
  - Therefore commit 1 is `0.0.1` and commit 10 is `0.1.0`.
- The hook mirrors the new version into `Cargo.toml` (`[workspace.package]`),
  `Cargo.lock` (workspace members `jarvis` + `jarvis-core` only),
  `package.json`, and `src-tauri/tauri.conf.json`, and stages all of them so
  the bump lands inside the same commit. Verify any time with
  `python3 scripts/version_bump.py --check` (CI runs this too).
- Escape hatches: `DARLING_NO_BUMP=1` for a throwaway local commit; merge
  commits never bump. Never hand-edit `VERSION` to jump to a release number.
- Git tags are cut manually at milestones (`git tag v<VERSION>`); pushing a
  `v*.*.*` tag runs the Release workflow, which builds the `.deb`, the
  Windows `-setup.exe` and the (unsigned, Apple silicon) macOS `.dmg` and
  publishes a GitHub release. The hook itself never tags.

## Commit workflow (follow exactly)

- Work in **granular commits**: every feature, fix, refactor, and edit gets
  its own commit when it is complete and coherent. Never bundle unrelated
  changes; never leave a logical change uncommitted in the tree.
- If a piece of work contains many distinct fixes, land them as many commits
  (one per fix where practical) so history reads as a story anyone can
  revert hunk by hunk.
- Message format: `<type>(<scope>): <imperative summary>` — types:
  `feat`, `fix`, `refactor`, `style`, `perf`, `docs`, `test`, `ci`, `chore`.
  Scopes: `ui`, `anim`, `logo`, `icons`, `core`, `shell`, `hook`, `readme`,
  `repo`, `deps`. Example: `fix(anim): mic ring uses transform, not shadow`.
- Each commit should leave the tree buildable (`cargo test` / `tsc` not
  broken) — for CSS/docs-only commits, at least type-check if TS changed.
- After a run of commits, sanity-check: `git log --oneline | head`,
  `cat VERSION`, `python3 scripts/version_bump.py --check`, `git status`.

## Known tradeoffs (settled — don't re-litigate)

- TTS is one request per finished reply (free Fish Audio quota ~50/day);
  `voice::Sentences` stays unused until a paid/streaming tier exists.
- Canvas `shadowBlur` in the reactor core is deliberate (the "light is the
  only effect" look); don't optimize it away without a visual check.
- GNOME/X11 + PipeWire are assumed on Linux (`wmctrl`, `xdotool`,
  `wpctl`, gdbus, `pw-record`, `pw-dump`, PyGObject + AT-SPI for `ui`). Wayland support is a future project, not a
  bug to patch around in passing. Windows goes through PowerShell and
  FFmpeg (installed by install.ps1); macOS through osascript and FFmpeg
  (`brew install ffmpeg`); no extra native crates.
- Releases never contain API keys (the owner's decision): users add their
  own free keys in the first-run sheet. Never bundle `.env` values.
- Team workers can't write skills; only the learner and the reviewer's
  lesson can, under Hermes' class-level rules.
- The pre-commit hook stages the mirrored version files whole
  (`tauri.conf.json`, `package.json`, Cargo files): commit other edits to
  those files on their own, or they ride along with whatever commits first.
- `assets/*.tflite` are legacy openWakeWord variants; the ONNX trio is the
  live path. Keep the `.tflite` files until someone retrains the wake word.
- 3-column HUD grid (286 / 1fr / 316, 250 / 1fr / 270 under 1180px) with a
  1040px minimum window; the side columns fold to 0 (`panels.ts`) and the
  stage takes the room. The composer stays centered and capped at 760px at
  every width.
- Screenshots for docs come from the browser preview
  (`npm run ui:dev`, mock backend) at 1360x860 — never from a real session
  with private data on screen.
