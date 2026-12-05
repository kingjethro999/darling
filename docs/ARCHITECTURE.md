# Architecture

```
voice/text in ──> Agent (jarvis-core) ──> LLM stream ──> tool calls ──> Tools
                        ^                      |              |
                        |                      v              v
                        +---------------- result (verified, truncated)
HUD (ui/) <── events ── Tauri shell (src-tauri) ──> Host callbacks
                                                         (confirm, timer,
                                                          voice, HUD hide)
```

Two entry paths, one brain:

- **Text:** HUD `ask` command -> `Agent::ask` -> local fastpath (unambiguous
  commands, no model) or the LLM loop (<=10 steps of streaming + tools).
- **Voice:** wake-word loop (openWakeWord ONNX: mel -> embedding ->
  classifier, threshold 0.75) or Ctrl+Alt+Space -> mic capture with adaptive
  VAD -> Groq Whisper -> wake phrase stripped -> the same `Agent::ask`,
  spoken aloud. The wake loop and the capture share one mic stream so words
  right after "Hey Darling" are never lost.

State lives in exactly three places: `Config` (providers + prefs, RwLock),
`AppState` in the shell (agent, speaker, sudo, confirmations), and the HUD's
own UI state mirrored from `PrefsView` events. Anything else is derived.

## Trust boundaries

- **Model -> tools:** the LLM proposes; tools dispose. Every tool validates
  input, verifies outcomes by reading state back, and returns `{ok, ...}`.
  The system prompt forbids claiming success without `ok: true`.
- **Tools -> user:** anything destructive asks first (authorization sheet,
  deny-by-default at 90s). Catastrophic shell patterns are blocked in code
  (`safety.rs`) regardless of approval. Sensitive files need approval
  because their contents would leave the machine to the AI provider.
- **Sudo:** password verified once, kept in memory (`Zeroizing`), handed to
  `sudo` through a private askpass helper. It never reaches argv, disk, or
  the model. See `SECURITY.md`.
- **Everything -> audit:** every tool call lands in
  `~/.local/share/darling/actions.log` with args, outcome, and duration.
