# Product brief — Darling

## Purpose

Darling is a native Linux desktop assistant with a HUD interface and real,
verified control over the machine. The owner says "Hey Darling" (or presses
Ctrl+Alt+Space), speaks or types a request, and Darling acts on the desktop —
opening apps, setting volume, searching the web, looking at the screen —
speaking short replies back. Risky or admin actions always wait for the
owner's explicit approval in the HUD.

## Users

One owner per machine, technical enough to hold API keys and a sudo password,
who wants a calm, Jarvis-like presence without handing an AI unsupervised
root access. Secondary: contributors improving the assistant itself.

## Mode

Operate. Success is task completion under time pressure: glanceable state,
one obvious input, predictable confirmations. Brand lives in precise details
(the reactor, the solid-color orb mark, spring motion), never in decoration
that slows the task down.

## Experience principles

- **Earned trust.** Every action is verified by reading the system back; the
  assistant never claims success it cannot prove. Admin power is unlocked
  per-session, in memory only, and every command is approved first.
- **Calm instrument, living core.** The reactor shows state; panels stay
  quiet; motion is springs that can be interrupted, because the owner may
  grab, reverse, or dismiss anything at any moment.
- **Short spoken answers.** Replies are 1-3 plain sentences, spoken aloud.
  The HUD shows the same text for reading and history.
- **Local when unambiguous.** Everyday commands (volume, mute, lock, open)
  run on a local fast path with no model round trip.

## Assumptions (inferred from the founding brief — correct these freely)

- Single-user, single-machine, Ubuntu/GNOME on X11 for now; Wayland is a
  known gap, not a promise.
- API keys live in `.env` (or `~/.config/darling/.env`); the sudo password is
  never persisted anywhere, by design.
- Distribution is a `.deb` built by Tauri; the Release workflow publishes it
  on tags.
- Open questions: multi-monitor wake coverage, Wayland window control,
  non-Debian packaging, and whether the legacy `.tflite` wake models should
  be dropped.
