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
