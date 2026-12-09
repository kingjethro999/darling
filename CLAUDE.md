# Darling — agent context & working agreement

Darling is a native Linux desktop assistant (Tauri 2): say "Hey Darling"
(detected on-device), and it controls the machine through verified tools,
with spoken replies and an authorization sheet for anything risky.

## Commands

| Task                      | Command                                                  |
| ------------------------- | -------------------------------------------------------- |
| Dev (HUD hot-reload)      | `npm run dev`                                            |
| HUD only in browser       | `npm run ui:dev` (port 1420, mock backend)               |
| Release build (.deb)      | `npm run build`                                          |
| Tests + type-check        | `npm test`                                               |
| Rust only                 | `cargo test --workspace`                                 |
| Format check              | `cargo fmt --check`                                      |
| Brain/tools smoke (no UI) | `cargo run -p jarvis-core --example smoke -- "question"` |
| Version-sync check        | `python3 scripts/version_bump.py --check`                |
| Bump-logic tests          | `python3 scripts/test_version_bump.py`                   |
| Activate hooks (once)     | `./scripts/setup-hooks.sh`                               |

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

## Core (`crates/jarvis-core/src/`)

- `config.rs` — providers from env (process > `~/.config/darling/.env` >
  project `.env`), `Prefs` (name/voice/toggles, atomic JSON save, never
  secrets), `Voice` (Fish Audio ids), per-provider token budgets.
- `llm.rs` — OpenAI-compatible streaming, provider fallback
  (Groq -> Groq-fast -> Gemini -> NVIDIA -> OpenRouter, only before any text
  was shown), per-provider cooldowns, context-budget fitting that preserves
  tool-call pairing, Gemini thought-signature adaptation, `vision()`.
- `agent.rs` — turn loop (max 10 steps, 40-message history, checkpoint
  rollback on cancel), fastpath first, system prompt rules ("act, don't
  describe", success only on `ok: true`, spoken-length replies).
- `tools.rs` — 27 tools behind the `Host` trait (confirm / HUD visibility /
  timer / voice). Every tool verifies by reading state back. Tool schemas
  are size-guarded by a test (< ~2,600 tokens): keep descriptions terse.
- `sys.rs` — verified wrappers: `wmctrl`/`xdotool` windows, `wpctl` volume,
  gdbus brightness/MPRIS, `/proc` telemetry. All subprocess calls go through
  `run`/`run_cmd` with hard timeouts.
- `fastpath.rs` — regex intents (volume/brightness/media/mute/lock/
  screenshot/open-app when unambiguous) executed locally, no model call.

## Shell (`src-tauri/src/lib.rs`)

- `AppState` owns Config, Llm, Sudo, Agent (mutex), Speaker, confirmations.
- `TauriHost` implements `tools::Host`: confirmations become HUD sheets via
  oneshot channels (90 s timeout = deny), timers speak when they fire.
- Commands: `ask`, `cancel`, `confirm_reply`, `stats`, `set_volume`,
  `set_brightness`, `reset_conversation`, `get_prefs`, `save_prefs`,
  `preview_voice`, `unlock_admin`, `lock_admin`, `voice_start`, `voice_stop`.
- Events to the HUD: `agent`, `prefs`, `confirm`, `confirm_closed`, `voice`,
  `voice_level`, `speech`, `notice`, `timer`.
- Hotkeys: Ctrl+Alt+Space (talk), Ctrl+Alt+D (show/hide). Closing the window
  hides to tray; quiet from the tray.
- Wake loop pauses while listening/speaking (never hears itself); on detect
  the same mic stream feeds capture with the 2 s ring buffer as prefix.
- Replies are spoken once per finished reply (free-tier TTS quota), not
  per sentence — `voice::Sentences` exists and is tested but intentionally
  unused in the app path.

## Frontend (`ui/src/`)

- `main.ts` — HUD state machine and DOM wiring. Element IDs are a contract
  with `index.html`; keep them stable when restyling.
- `springs.ts` — interruptible DOM springs. Any element a user can summon,
  dismiss, or drag MUST animate through this (presentation value +
  velocity preserved on re-target), never CSS keyframes. Enter and exit
  along the same path; anchor popovers to their trigger (`transform-origin`).
- `spring.ts` — the physics primitive (Apple damping ratio + response).
  Critically damped (1.0) by default; ~0.8 only after a momentum gesture.
- `reactor.ts` — canvas reactor; springs drive spin/glow/bars/sweep/color
  per state. Pauses while the document is hidden.
- `backend.ts` — Tauri IPC, or a browser-preview mock when not in Tauri
  (preview admin password is literally `preview` in the mock).
- Layout: telemetry left, reactor+dialogue center, activity right, and a
  **centered composer pill** (max-width 760px) at the bottom center —
  mic left, input center, voice toggle + send right. Do not stretch the
  composer full-width again.
- Respect `prefers-reduced-motion` (cross-fades, no travel),
  `prefers-reduced-transparency`, and `prefers-contrast` in every new
  surface. Theme browser chrome (selection, scrollbars, caret) from tokens.

## Safety model (do not weaken)

Layers, in order: verified tools (read state back; the model never claims
success without `ok: true`) -> authorization sheet (sudo, close window,
write file, kill, non-read-only shell, radios off, power actions; 90 s
no-answer = deny) -> hard blocks (`rm -rf /`, `mkfs`, `dd` to disks, fork
bombs, `curl|sh` — never run, even approved) -> sensitive-path approval
(`.ssh`, `.env`, keyrings, browser profiles) -> audit log
(`~/.local/share/darling/actions.log`).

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
  `v*.*.*` tag runs the Release workflow, which builds the `.deb` and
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
- GNOME/X11 + PipeWire are assumed throughout (`wmctrl`, `xdotool`,
  `wpctl`, gdbus, `pw-record`). Wayland support is a future project, not a
  bug to patch around in passing.
- `assets/*.tflite` are legacy openWakeWord variants; the ONNX trio is the
  live path. Keep the `.tflite` files until someone retrains the wake word.
- Fixed 3-column HUD grid (286 / 1fr / 316) with a 1040px minimum window;
  the composer stays centered and capped at 760px at every width.
- Screenshots for docs come from the browser preview
  (`npm run ui:dev`, mock backend) at 1360x860 — never from a real session
  with private data on screen.
