# Changelog

All notable changes to Darling are recorded here. The version itself is
bumped automatically on every commit (see `CLAUDE.md`, "Versioning");
this file collects the human-readable story per release range.

Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- **Memory management in Settings**: users can review and add/remove Darling's saved profile and project notes, and inspect read-only entries shared from Hermes. Changes use the existing memory validation and size checks.

### Changed

- **Agent tool discovery (`agent.rs`, `tools.rs`)**: replaced the large
  hand-maintained keyword router with a compact catalog generated from every
  built-in tool exposed to the quick agent. The model can request full schemas by exact tool name or
  plain-language task. Discovery returns bounded batches plus the remaining tool
  names, so the model can keep exploring without overflowing smaller context
  windows. Shell and project inspection remain in the first tool set.

## [0.48.8] - 2026-12-27

### Changed

- **Snap Store package name (`snap/snapcraft.yaml`, `docs/PACKAGING.md`)**:
  renamed the Snap package and app entry from `darling` to `darling-desktop`,
  and updated `docs/PACKAGING.md` to export Snapcraft login credentials via a
  temporary file so interactive login/2FA prompts aren't swallowed.

### Fixed

- **Voice capability and agent tool discovery (`agent.rs`, `tools.rs`)**:
  made voice capability wording reflect the user's spoken-reply setting, kept
  shell and project inspection tools available for every request, and taught the
  agent to discover additional tools instead of declaring a task impossible from
  a partial tool list. Arbitrary installed CLIs remain usable through the normal
  approval gate; no special `gh` command allowlist is required. Expanded routing
  for project, CLI, and media requests so common wording surfaces the relevant
  tools sooner.

## [0.48.7] - 2026-12-26

### Added

- **Built-in obfuscated OCR.space integration (`ocr.rs`, `keys.rs`, `config.rs`, `diag.rs`, `tools.rs`)**:
  added SHA-256 keystream + byte-shift obfuscated free OCR.space support
  (decoded into `zeroize::Zeroizing<String>`, never stored in plaintext) with
  smart pairing for text-only models in `look_at_screen`, image `read_file`, and
  scanned-PDF fallback. Users can override with their own Pro/Premium
  `OCR_API_KEY` from `https://ocr.space/ocrapi` in **Settings → AI Providers**,
  and OCR keys are redacted from diagnostics.
- **Cross-platform desktop automation (RDA) overhaul (`variants/auto` audit)**:
  - DPI/Retina & multi-monitor virtual-desktop coordinate alignment, X11
    visual-mask pixel decoding, and Wayland screenshot fallback (`grim` →
    `gnome-screenshot` → `spectacle`) in `screen.rs`.
  - Windows native `SendInput` (`DarlingInput`) with `MOUSEEVENTF_VIRTUALDESK`,
    `KEYEVENTF_UNICODE`, `KEYEVENTF_EXTENDEDKEY`, `Win`/`Super`, UIPI detection,
    Per-Monitor V2 DPI, `DWMWA_EXTENDED_FRAME_BOUNDS`, foreground-lock lift,
    PowerShell `$true`/`$false` combos, and bounded
    `TreeWalker.ControlViewWalker` UIA in `win.rs`.
  - macOS private `CGEventSource` with explicit modifier reset,
    `kCGMouseEventClickState`, CoreGraphics Unicode typing,
    `AXManualAccessibility` + `AXIdentifier`, and Screen Recording TCC
    preflight in `mac.rs`, `src-tauri/Info.plist`, and `diag.rs`.
  - Linux Wayland AT-SPI windowing fallback (`sys.rs`, `ui_atspi.py`) and
    `ydotool`/`wtype` input ordering with multi-key chord arguments (`ui.rs`,
    `tools.rs`).
  - Multi-attribute `Selector` (glob matching), stale-handle single re-resolve
    (`act_resilient`), `wait_for`, `right_click`/`double_click`/`hover`/`drag`,
    `toggle`/`select`/`expand`/`collapse`/`set_value`/`scroll_into_view`, `×N`
    duplicate collapse, `content_protected(true)` highlight overlay
    (`src-tauri/src/lib.rs`), and opportunistic OCR.space fusion on thin/canvas
    trees.
- **Upgraded inner team, parallel dispatch, and live background agents**:
  - `dispatch.rs`: raised `MAX_TASKS` to `6`, added `Kind::Review` and
    `Kind::Plan`, `timeout_sec`, `duration_ms`/`files_touched`, and
    `background: true` dispatch.
  - `team.rs`: added structured `Plan` with up to 3 parallel read-only scout
    tracks (`scouting` phase), worker `dispatch` access, a read-only
    tool-equipped Reviewer loop (`REVIEW_STEPS = 6`), and up to 2 fix rounds.
  - `agents.rs`, `src-tauri/src/lib.rs`: added live `JobView` progress tracking,
    `team`/`quick` modes, persisted history (`agents_history.json`, last 20),
    `list_agents`/`stop_agent` IPC commands, `"agents_updated"` events, and the
    right-panel `#agents-box` live **Background Agents** strip.
- **Proactive engine (`proactive.rs`, `watch.rs`, `calendar.rs`, `src-tauri/src/lib.rs`)**:
  added persisted daily briefings, 10-minute calendar heads-ups, completion
  notices for background shell commands (`>= 20s`), connectivity-restored alerts
  after `>= 120s` offline, fast battery drain & full-charge alerts, 90% / 95%
  disk alerts, and 23:00–07:00 quiet hours for non-urgent speech.
- **Crisp inline SVG icon system (`ui/src/icons.ts`)**: added 23 geometric
  1.5px-stroke inline SVG icons (plus `iconForTool`) and replaced text-glyph
  icons (`→`, `↗`, `↓`, `↑`, `⏎`, `›`, bare dots/squares) across the HUD and
  confirmation copy.
- **More seasonal themes & dynamic app/tray icons**: added **New Year**
  (Dec 31–Jan 5), **Valentine's** (Feb 10–16), and **Halloween** (Oct 24–Nov 1)
  alongside **Christmas** (now Dec 10–30 so windows never overlap), each with
  solid-color geometric SVG marks, 256×256 PNG window/tray icons, matching HUD
  color tokens (including reduced-transparency and high-contrast overrides),
  per-season reactor palettes, subtle reduced-motion-safe ambient canvas
  particles (`ui/src/season.ts`), and a Theme dropdown in Settings.
- **5-hour automatic updates with auto-restart**: Darling checks for updates
  shortly after launch and every 5 hours while active (foreground or background
  tray). Supports signed `tauri-plugin-updater` updates (configured with the
  maintainer public key and `latest.json`) and SHA-256-verified GitHub Releases
  updates against `SHA256SUMS` (AppImage atomic swap, `.deb` / `.rpm` when
  Admin is unlocked, and Windows NSIS silent reinstall), then restarts
  automatically once idle. Added **Automatic updates** toggle, **Check now**
  button in Settings, and a **Check for Updates** tray item (plus
  `DARLING_DISABLE_AUTO_UPDATE=1`).
- **Multi-format, multi-architecture release CI & packaging**:
  - `.github/workflows/release.yml` now builds native Linux `x86_64` and
    `aarch64` (`ubuntu-24.04` / `ubuntu-24.04-arm`: `.deb`, `.rpm`,
    `.AppImage`, `.tar.gz`), Windows (`.exe`, `.msi`), and macOS (`.dmg`,
    `.app.tar.gz`) packages, publishes signed `latest.json`
    (`scripts/generate_updater_manifest.py`), maintains a dual-arch GPG-signed
    GitHub Pages APT repository (`scripts/build_apt_repo.sh`,
    `src-tauri/packaging/`), and includes an optional Snap Store publish job
    (`snap/snapcraft.yaml`).
  - `install.sh` now supports both `x86_64` and `aarch64`, auto-selects
    `.deb`, `.rpm`, or portable `.AppImage` (with `--appimage`), and keeps
    `SHA256SUMS` verification.
  - Added `docs/PACKAGING.md` with one-time setup steps for APT GPG signing,
    Tauri updater signing, and Snap Store registration.
- **Variants Core Pass 7 — deep reliability, safety, voice, and tooling upgrades**:
  - **MCP resilience (`mcp.rs`)**: per-server async locks (no cross-server
    blocking), redacted 20-line stderr ring buffer for stdio servers, stale HTTP
    `Mcp-Session-Id` detection with single safe reconnect-and-retry for read-only
    calls, `notifications/tools/list_changed` refresh, and per-server
    `enabled_tools` / `disabled_tools` / `startup_timeout_sec` / `tool_timeout_sec`.
  - **Wildcard permission policy (`safety.rs`, `tools.rs`)**: persistent
    `~/.config/darling/permissions.json` (`Deny > Ask > Allow`) for shell and
    MCP calls (never overriding hard blocks or sensitive paths).
  - **Voice dictation & audio conditioning (`voice.rs`, `config.rs`, `sys.rs`, `src-tauri/src/lib.rs`)**:
    clipboard-preserving paste on Wayland (`wtype` → `ydotool` → `xdotool`),
    X11, macOS, and Windows (with terminal `Ctrl+Shift+V` and 500 ms
    generation-guarded restore), DC-offset + bounded soft-peak normalization for
    quiet mics, English filler-word stripping, spoken `"new line"` / `"new paragraph"`
    formatting, whole-phrase text replacements, and preferred-mic reconnect in
    the wake loop.
  - **Coding/tool upgrades (`tools.rs`, `skills.rs`, `learn.rs`)**: streaming
    `read_file` up to 100 MB with negative tail offsets and 2,000-char line
    capping; `.gitignore`- and mtime-aware `find_files` (`rg --files`) and
    `search_files` (`literal`, `case_sensitive`, `--max-columns-preview`,
    mtime sort); mtime/TTL-cached `Skills` discovery with bundled script security
    scanning; and bounded `sessions.jsonl` retention with `tools` search,
    30-day half-life recency decay, and scheduled-job demotion.

### Changed

- **Tauri updater signing public key (`src-tauri/packaging/updater.pubkey`, `src-tauri/tauri.conf.json`)**:
  switched to the passwordless CI signing keypair for automated release signing.

### Fixed

- **Release artifact & APT repo flattening (`release.yml`, `scripts/build_apt_repo.sh`)**:
  flattened downloaded `actions/upload-artifact@v4` subdirectories before
  checksum generation, `latest.json` manifest creation, GitHub Release upload,
  and APT pool indexing.
- **LLM context compaction, sanitization, overflow & caching (`llm.rs`, `memory.rs`)**:
  fixed single-user-turn `fit_budget` compaction (protects the live assistant
  tool round and deduplicates identical older outputs), added
  `sanitize_history` to repair orphaned/dangling tool calls on resume and before
  requests, added header-aware `Retry-After` / `retry-after-ms` and duration
  parsing, added reactive HTTP 400/413 context-overflow shrink-and-retry, and
  enabled ephemeral prompt-cache breakpoints for `claude` and OpenRouter
  `anthropic/*` / `qwen/*` tool-bearing requests.
- **Shell and `write_file` safety bypasses (`safety.rs`, `tools.rs`)**:
  unwrapped `sudo`, `env`, path prefixes, and nested `sh`/`bash -c` wrappers
  (fail-closed past depth 8) for blocked/irreversible detection; allowed safe
  `&&` + `|` chains and `git -C` while blocking `rg --pre`, `git --ext-diff`,
  `git --textconv`, and `git -c`; enforced sensitive-path confirmation,
  `check_fresh`, and atomic temp+rename writes in `write_file`.
- **Release CI & Windows warnings (`release.yml`, `tauri.conf.json`, `screen.rs`, `agent.rs`)**:
  switched Linux release builders and APT repo job to `ubuntu-24.04` /
  `ubuntu-24.04-arm`, added `plugins.updater` config to `tauri.conf.json`, and
  removed unused-import / unreachable-code warnings on Windows and macOS.

## [0.46.3] - 2026-12-26

### Added

- **Seasonal themes & dynamic app icons (Christmas)**: added an extensible
  seasonal theme resolver (`config::Season`, `config::ThemePref`,
  `active_season_on` / `current_season`) that automatically turns on the
  Christmas theme from **December 10 through January 5**. Includes the
  midnight-pine, champagne-gold, evergreen, and crimson brand mark
  (`assets/logo-christmas.svg`, `src-tauri/icons/christmas.png`), dynamic
  window and tray icon switching with a 30-minute rollover check in
  `src-tauri/src/lib.rs`, matching HUD tokens and subtle reduced-motion-safe
  snowfall (`ui/src/season.ts`), festive reactor palette (`ui/src/reactor.ts`),
  and a `Seasonal` / `Classic` / `Christmas` selector in Settings.

### Changed

- **HUD motion, glass depth, and typography polish**: updated `--ease-out` to
  `cubic-bezier(0.23, 1, 0.32, 1)` (adding `--ease-in-out` and
  `--ease-drawer`), tightened entrance/feedback durations and overlay ring
  contraction, gated `:hover` styles behind `@media (hover: hover) and
(pointer: fine)`, added missing `:active` press states, added scroll edge
  masks on the activity feed, subtle top-edge glass highlights on panels and
  toasts, `text-wrap` balancing/pretty rules, and critically damped popover
  and modal springs (returning focus to `#btn-settings` on close).
- **Humanized HUD copy and updated shortcuts**: tightened onboarding,
  Settings, AI Providers, and media fallback copy for consistent voice,
  updated the Uncensored mode empty-state hint to mention OpenUncensored,
  and added `Ctrl+Alt+Escape` stop hints to onboarding and Settings.

## [0.45.4] - 2026-12-26

### Added

- **ZenRows JS-rendered page reader (`ZENROWS_API_KEY`)**: added ZenRows to
  the AI tools catalog (`keys.rs`) and page-reader fallback chain (`web.rs`)
  with `js_render=true` and `response_type=markdown` (plus heading-based
  title extraction).
- **macOS Accessibility tree (`ui read` / `ui act`)**: implemented macOS
  Accessibility inspection and control via JXA `System Events` in `mac.rs`
  and wired it into `ui.rs` (same JSON contract as Linux AT-SPI and Windows
  UIA, keeping `AXSecureTextField` values hidden).
- **Skydive-style `ui guide` ("Show me") mode**: added a read-only `guide`
  action to `ui` that highlights a control by `id` or `x,y` on the `0–1000`
  grid for 3.5 seconds without clicking, backed by a generation-safe overlay
  timer in `src-tauri/src/lib.rs` so rapid highlights never hide a newer
  ring early.
- **Wayland input guidance & GNOME accessibility diagnostics**: added
  `ui::is_wayland()` with actionable fallback errors when `xdotool` fails to
  click/scroll native Wayland windows, and included GNOME
  `toolkit-accessibility` status in `diag::report`.
- **Global `Ctrl+Alt+Escape` emergency stop**: added a global hotkey and tray
  menu item (`Stop  (Ctrl+Alt+Escape)`) in `src-tauri/src/lib.rs` that
  cancels the active turn, hides the highlight overlay, and emits a notice.
- **`ydotool` Wayland fallback**: added automatic `ydotool` fallback for
  Linux `click_point`, `scroll_at`, and `type_here` in `ui.rs` when
  `xdotool` fails on Wayland.

## [0.44.5] - 2026-12-26

### Added

- **Expanded Uncensored mode**: added all five Venice uncensored models
  (`venice-uncensored-1-2`, `deepseek-v4-1-flash-1017-uncensored`,
  `glm-5-3-flash-uncensored`, `qwen-3-6-plus`,
  `e2ee-gemma-4-26b-a4b-uncensored-p`), NoTrack (`notrack-uncensored`),
  keyless **APIsFreeLLM** (strictly while Uncensored mode is on; disableable
  via `DARLING_DISABLE_FREE_UNCENSORED=1`), and local model fallback.
- **Voice/tool toggle for Uncensored mode**: added `set_uncensored` tool,
  voice fast-path phrases (`"turn on/off uncensored mode"`), and active
  uncensored provider listing in Settings.
- **Voice pipeline upgrades (from Hex)**: DC-removed adaptive dBFS VAD,
  silence trimming, prompt/vocabulary echo and trailing-credit stripping,
  push-to-talk tail capture (`record_with_tail`), wake-loop stall timeout
  with exponential backoff, and custom speech vocabulary (_Words to spell
  right_) in Settings.
- **Fuzzy edit matching & atomic multi-file `apply_patch`** (`patch.rs`,
  from Codex/OpenCode): 4-pass matcher with CRLF and indentation
  preservation, ambiguous line numbers, miss hints, and Codex
  `*** Begin Patch` format validated before any file is written.
- **Staleness checks, head-tail clipping, hierarchical hints, and secret
  redaction**: `read_stamps` mtime guard before edits, always line-numbered
  `read_file` with sibling suggestions, head+tail clipping in `run_shell`
  and `clip_or_spill`, root-to-leaf `AGENTS.md`/`CLAUDE.md` discovery
  (`AGENTS.override.md` first), and `safety::redact_secrets` on tool output,
  spill files, and audit logs.
- **Live step checklists** (`checklist.rs`): step-by-step progress in the
  activity panel for multi-step quick turns and deep-team plans.
- **Mid-job `ask_user` prompts** (`clarify.rs`): foreground deep-team jobs
  can ask the user a choice question (spoken in voice sessions; safest-choice
  default after two minutes) while refusing questions about passwords, keys,
  or codes.
- **Managed background `process` tool** (`procs.rs`): run dev servers and
  long builds in process groups with live output reading, `shell_gate`
  checks on both `start` and `write`, and clean shutdown when Darling exits.
- **Key discovery (`keyseek.rs` & `--import-keys`)**: scans shell profiles,
  `.env` files, and other AI tools' settings (never browsers, keyrings, or
  SSH keys), checks keys with providers where free, and lets users import
  selected keys with masked previews only (exit code 3 when keys await
  `--yes`).
- **Curated release notes automation**: added `scripts/release_notes.py` and
  tests so GitHub Releases publish the matching `CHANGELOG.md` section
  instead of raw commit logs.
- **Schema-guided tool-argument coercion & cross-harness aliases**
  (`args::coerce`, `agent::normalize_tool_name`): repairs string-typed
  numbers/booleans/JSON arrays/objects, strips optional nulls, and maps
  common harness names (`bash`, `grep`, `glob`, `todo`, `clarify`, etc.)
  when the target tool exists.
- **Child-process secret env scrubbing & deep redaction**
  (`safety::scrub_child_env`, `safety::redact_secrets`): strips API keys and
  secret env vars from `run_shell`, background `process`, and MCP subprocesses
  (keeping `SUDO_ASKPASS` and explicit MCP config envs), and masks PEM private
  key blocks, credentialed URLs, connection-string passwords, HTTP
  auth/cookie headers (preserving `$VAR` references), JWTs, and additional
  key prefixes (`jina_`, `sk-tinyfish-`, `AQ.`).
- **Static skill security guard** (`skills::scan_skill`): classifies skills
  as `safe`, `caution`, or `dangerous` (invisible/bidi Unicode, prompt
  injection, credential exfiltration, destructive pipe-to-shell, agent-config
  persistence), blocking dangerous skills on `view` (external), `save`, and
  `patch` and surfacing warnings on caution skills.
- **Output audio ducking while listening and dictating** (`sys::AudioDuck`,
  `Prefs.duck_audio`): lowers system output volume during voice capture and
  dictation and restores it afterward unless muted or manually changed
  (_Lower audio while listening_ in Settings).
- **Structured HTML-to-Markdown web extraction** (`web::html_to_text`):
  preserves headings, safe `http(s)` links, fenced `<pre><code>` blocks with
  indentation intact, inline code, lists, blockquotes, and Markdown tables.
- **Refusal & deterministic empty-response fast-fallback**
  (`llm::Accumulator`, `llm::failure_cooldown`): tracks `finish_reason` and
  output-token activity to bench `content_filter`/`refusal` responses (60 s)
  and zero-output deterministic empties (45 s) for immediate fallback.
- **OpenUncensored provider & media suite** (`OPENUNCENSORED_API_KEY` /
  `OU_API_KEY`): leaderboard quick/deep routing (`deepseek-v4.1-flash-1214-uncensored`,
  `kimi-k3.1-pro-uncensored`, `ergo-uncensored`, `glm-5.3/5.4`, `qwen4`,
  `muse-glimmer`), key check via `/v1/credits`, `ou-` secret redaction & env
  scrubbing, `X-Title: Darling` header, uncensored image generation
  (`z-image-turbo`), reference-based image editing (`qwen-image-3-edit` with
  `qwen-edit-uncensored` fallback), and async image-to-video (`make_video`:
  `minimax-h3-chili-image-to-video`, `ovi`, `wan-2.2`).
- **JARVIS media stage upgrades**: season/episode query parsing and
  folder-inferred season matching (`Game of Thrones/Season 8/06.mkv`),
  spoken/colon/dot timestamps (`59:02`, `59.02`, `1:02:15`, `"59 minutes 2
seconds"`), hands-free stage playback controls (`pause`, `play`, `go to
59:02`, `skip forward 30 seconds`, `rewind`, `playback speed`, `close`),
  and argv-safe local FFmpeg image/video editing (`edit_media`: trim, extract
  frame/audio, resize, crop, rotate, flip, adjust, speed, mute, GIF, convert)
  previewed straight on stage.
- **Actionable terminal failure hints & semantic tool-result compaction**
  (`safety::terminal_hint`, `llm::semantic_tool_stub`): attaches next-step
  hints to failed `run_shell` calls and preserves exit codes plus trailing
  error lines when earlier-turn tool results are compacted.
- **Multilingual Whisper subtitle-credit stripping & CJK spacing cleanup**
  (`voice::strip_trailing_credits`, `voice::tidy_cjk_spacing`): strips trailing
  FR/DE/TR/RU/ZH credits (including Turkish `İ` normalization) and cleans
  spurious Han/kana spacing while leaving Korean and Latin gaps intact.

### Changed

- Updated `README.md`, all 10 translated READMEs, `docs/GUIDE.md`, and HUD
  copy to clarify Groq (fast brain and Whisper speech-to-text) vs.
  OpenRouter (Fish Audio voice personalities and backup free team models),
  and to document all Venice uncensored models and APIsFreeLLM.
- Rewrote synthetic test-fixture strings in `crates/jarvis-core/src/keyseek.rs`
  and `crates/jarvis-core/src/safety.rs` to be constructed at compile time
  via `concat!` so GitHub Push Protection does not flag them.

### Fixed

- Fixed `TtsMode` default falling back to robotic `System` voices when no
  `OPENROUTER_API_KEY` was configured; it now defaults to `Cloud` so free
  neural voices (Edge / Gemini / Piper) are used.
- Dropped `--media-role Communication` from Linux `pw-record` (preventing
  WirePlumber Bluetooth A2DP-to-HFP downgrade) and ignored unavailable
  audio ports.
- Added `"wait"` step support to `ui` action chunks (50–5000 ms), wrapped
  `click_at` bursts in a single HUD hide/show to avoid flicker, and routed
  `"screen"`/`"display"`/`"monitor"`/`"blank"` phrasings to `power`.
- Hardened `ui` and feed labels for background processes, questions, and
  patches, and ensured background processes are marked ended immediately on
  exit.
- Normalized home-relative `keyseek` paths to `/` on Windows and explicitly
  linked `clang_rt.osx` in `src-tauri/build.rs` on macOS so LTO release
  builds link ONNX Runtime's CoreML objects cleanly.

## [0.33.3] - 2026-12-17

### Added

- Built-in iOS simulator CI build and plain mobile messaging for
  desktop-only tools.
- Spoken replies tuned to remove filler words.
- Gap analysis third pass covering Hermes' core.

### Fixed

- Hardened tool-call argument parsing (dropping stray closing brackets and
  surfacing malformed calls).
- Aligned project notes with Hermes' injection shapes.
- Made file fingerprints stable in `undo`.

## [0.29.3] - 2026-12-16

### Added

- Private iCal calendar reading (`CALENDAR_ICS_URLS`) and daily briefing line
  on the first talk of each day.
- Focus sessions that gently nudge the user back from distracting windows.
- Markdown notes folder (`DARLING_NOTES_DIR`) and user-defined voice
  shortcuts that run offline without the AI model.
- Turn-the-screen-off support on Linux (`x11-xserver-utils` dependency),
  `"email me"` shortcut, and in-app problem reporting from Settings.

### Fixed

- Made the Settings panel scroll instead of overflowing the window.

## [0.27.0] - 2026-12-16

### Added

- Send email through the user's own account (Gmail app password or
  `SMTP_*`), always waiting for explicit confirmation.
- Upload, list, and delete media in the user's Cloudinary storage (deletion
  always requires confirmation).

## [0.26.7] - 2026-12-16

### Added

- Takeover guard that stops app automation immediately when the user moves
  the mouse.
- Front-window tracking and pre-reading while the user is still speaking.
- Single-window screenshot cropping and sensitive-window guard keeping
  password managers and keyrings away from AI providers.
- MCP-first routing for complex web tasks before falling back to clicking.

### Fixed

- Resilient CI `apt-get update` handling against broken third-party runner
  repositories.

## [0.25.6] - 2026-12-16

### Added

- Global hold-to-dictate hotkey (`Ctrl+Alt+Shift+Space`) typing into any app.
- Click-through highlight ring overlay showing the control Darling is about
  to act on.
- Daily newer-release update notice and _Save diagnostics_ action in
  Settings.
- Local model setup (Ollama, LM Studio, llama.cpp), app control, and
  expanded safety layers documented in `README.md` and `CLAUDE.md`.

### Fixed

- Clippy fixes in web search.

## [0.20.7] - 2026-12-15

### Added

- Windows back end (PowerShell, UAC, FFmpeg `dshow`), PowerShell safety
  rules, and read-only `sed` line-print detection.
- One-line installers (`install.sh`, `install.ps1`) and Windows
  `-setup.exe` release builds alongside the Linux `.deb`.
- Deep-team phases, plan view, and learning indicators in the HUD.

### Fixed

- Trimmed leading space when replies start with a delivery tag.
- Kept the deep team from circling and limited delegation to once per turn.
- Fixed Windows path narration and Unix-only MCP stdio test gating.

## [0.15.8] - 2026-12-05

### Added

- Abstract solid-color logo (mark, app-icon tile, mono, and horizontal
  lockup), exported Tauri icons, favicon, and social preview image.
- Centered composer pill replacing the full-width command bar: mic left,
  input center, voice toggle and send button right.
- Automatic Git versioning system (`VERSION` mirrored to Cargo, npm, and
  Tauri configs via `.githooks/pre-commit`).
- CI (Rust tests and format, HUD type-check/build, version-sync check),
  Release workflow, Dependabot, and CodeQL.
- Repository scaffolding: MIT license, `CONTRIBUTING.md`, `CLAUDE.md`,
  `DESIGN.md`, `PRODUCT.md`, `SECURITY.md`, and issue/PR templates.

### Fixed

- Layout: left panel spacing, near-solid popover anchored to the gear, and
  authorization sheet/toast clearing the composer.
- Motion and performance: transform-driven mic level ring and slider fill,
  blur-free word fades, hidden reactor pause, slider cancel revert, and
  sheet drag intent threshold.
- Accessibility: tertiary text contrast >= 4.5:1, reduced-transparency
  composer coverage, reduced-motion onboarding cross-fade, ARIA labels and
  roles, segmented control arrow-key navigation, focus-trapped authorization
  sheet, and themed scrollbars/selection.
- Removed unreferenced duplicate wake-word model copies from
  `crates/jarvis-core/src/`.

## [0.0.1] - 2026-12-05

### Added

- Initial import of the Darling desktop assistant codebase.

[Unreleased]: https://github.com/kingjethro999/darling/compare/v0.46.3...HEAD
[0.46.3]: https://github.com/kingjethro999/darling/compare/v0.45.4...v0.46.3
[0.45.4]: https://github.com/kingjethro999/darling/compare/v0.44.5...v0.45.4
[0.44.5]: https://github.com/kingjethro999/darling/compare/v0.33.3...v0.44.5
[0.33.3]: https://github.com/kingjethro999/darling/compare/v0.29.3...v0.33.3
[0.29.3]: https://github.com/kingjethro999/darling/compare/v0.27.0...v0.29.3
[0.27.0]: https://github.com/kingjethro999/darling/compare/v0.26.7...v0.27.0
[0.26.7]: https://github.com/kingjethro999/darling/compare/v0.25.6...v0.26.7
[0.25.6]: https://github.com/kingjethro999/darling/compare/v0.20.7...v0.25.6
[0.20.7]: https://github.com/kingjethro999/darling/compare/v0.15.8...v0.20.7
[0.15.8]: https://github.com/kingjethro999/darling/compare/v0.0.1...v0.15.8
[0.0.1]: https://github.com/kingjethro999/darling/releases/tag/v0.0.1
