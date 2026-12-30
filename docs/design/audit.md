# Darling interface audit

Audit date: 2026-12-30. Scope is the current `ui/` surface and its existing Tauri
bridge. The implementation retains existing commands and events, with an additive risk field on confirmation events and a `ui_ready` first-paint handshake.

## Product and platform findings

- `PRODUCT.md` still defines Darling as a native Linux assistant, assumes Ubuntu,
  GNOME and X11, and lists non-Debian packaging and Wayland as open questions.
- The repository now configures `deb`, `rpm`, `AppImage`, `nsis`, `msi` and `dmg`
  artifacts, and contains Windows and macOS implementations. The visual brief's
  three-platform promise is ahead of the product document and needs an explicit
  platform support policy.
- The main Tauri window is frameless, starts at 1360×860 and has a 1040×680
  minimum. Its HTML imitates titlebar controls on every host. The 640 px summon
  panel and host-native titlebar behavior cannot be completed with CSS alone.
  A later window-shell phase needs a reviewed Tauri window plan.
- Global shortcuts are registered through Tauri's global-shortcut plugin with
  Ctrl+Alt bindings; registration failures are logged. There is no portal-backed
  Wayland shortcut path or CLI toggle in the current UI/shell. Linux compositor
  behavior needs GNOME Wayland, KDE and X11 testing.
- No Inter font files are currently bundled. The existing CSS uses a system
  stack; no SF Pro or SF Symbols assets were found.
- `AGENTS.md` and the referenced `RTK.md` are absent in this checkout. No
  instructions have been inferred from them.

## Existing surfaces and states

| Surface                 | Current implementation                                                | Important states / gaps                                                                                                                        |
| ----------------------- | --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Main window/title area  | `ui/index.html` topbar, custom minimize/maximize/hide controls        | Online/busy/alert/offline and wake chip; custom chrome does not adapt to native host conventions                                               |
| System panel            | CPU, RAM, disk, network, load, uptime, battery, volume and brightness | Some values can be unavailable; decorative telemetry competes with the primary ask/answer flow                                                 |
| Reactor and dialogue    | Canvas reactor, state label, heard text, streamed reply               | Idle/listening/thinking/speaking/alert/offline; seasonal palettes and animated ticks conflict with the brief's restrained state ring           |
| Activity                | Feed, timers and background-agent strip                               | Empty, tool steps, success/error/cancel, timer and agent updates; feed is visible in a narrow panel and action detail is dense                 |
| Composer                | Bottom anchored text field, microphone, send, spoken-reply toggle and Stop | Empty, typing, disabled, listening, transcribing, busy; stop is exposed while work is active                                                     |
| Approval/question sheet | Shared alertdialog with collapsed details, risk note, countdown and actions | Approval and question modes, queued requests, timeout/close; no gesture can accidentally dismiss a pending authorization                         |
| Settings                | Long scrolling popover with appearance and existing controls          | Existing controls remain; category navigation, shortcut editor, and text zoom are open gaps                                                     |
| AI providers            | Onboarding-style sheet                                                | Setup, scan, local model, key status, add/remove, validation and restart states                                                                |
| Onboarding              | Multi-page overlay                                                    | Welcome/profile/voice/admin and key setup; microphone/permission needs are not presented contextually here                                     |
| Media stage             | Image/video/audio area and external-player action                     | Empty/playing/blocked/closed and platform playback behavior                                                                                    |
| Toasts/notices          | Timed live-region toast                                               | Normal/error; status notices disappear after a short timeout and may include sensitive result text                                             |
| Tray                    | Rust menu: show, listen, stop, update, quit                           | No mute-mic or settings menu item; hidden trays leave access dependent on shortcuts/window                                                     |
| Overlay highlight       | Separate transparent targeting highlight window                       | Briefly labels UI automation targets; separate from the main window redesign                                                                   |

The browser preview rendered the current interface and onboarding accessibility
tree. A fresh post-change screenshot was not captured; native assertions below
are based on source inspection, not a captured Tauri window.

## IPC and event inventory

The UI bridge exposes 35 Tauri commands in `src-tauri/src/lib.rs`: `ask`,
`cancel`, `confirm_reply`, `answer_question`, `stats`, `set_volume`,
`set_brightness`, `reset_conversation`, `get_prefs`, `get_memory`,
`update_memory`, `save_prefs`, `preview_voice`, `unlock_admin`, `lock_admin`,
`voice_start`, `keys_status`, `save_key`, `remove_key`, `local_servers`,
`list_mics`, `list_agents`, `stop_agent`, `save_diagnostics`,
`save_local_model`, `remove_local_model`, `restart_app`, `check_for_updates`,
`open_key_page`, `report_problem`, `seek_keys`, `import_keys`, `open_shown`,
`media_closed`, and `voice_stop`.

The frontend listens to `agent`, `speech`, `notice`, `open_setup`,
`connectivity`, `voice`, `voice_level`, `prefs`, `confirm`, `question`,
`confirm_closed`, `timer`, `agents_updated`, `media`, `media_close`, and
`media_control`. The hero slice must preserve these contracts. Safety decisions
remain in Rust; UI changes may only present and relay them.

## Design plan

### Tokens

| Token         | Initial value | Use                        |
| ------------- | ------------- | -------------------------- |
| `--window`    | `#F2F4F7`     | Quiet light window surface |
| `--surface`   | `#FFFFFF`     | Content and input surface  |
| `--label`     | `#1B1D21`     | Primary text               |
| `--secondary` | `#5F6670`     | Supporting text and icons  |
| `--blue`      | `#1E6EF4`     | Primary action and focus   |
| `--reactor`   | `#00C0E8`     | Reactor only               |

Attention and danger are semantic state tokens rather than base palette colors:
`#C55300` and `#E9152D` in light appearance, with accessible dark variants.

Dark and increased-contrast values will be semantic variants of the same tokens.
Spacing starts at 4/8/12/16/20/24/32 px; controls target 28 px with 20 px as the
minimum. Motion tokens are 120/180/250 ms and must collapse to static/fade
feedback under Reduce Motion. Phase 2 will route all newly touched hero colors,
spacing, radii and motion through `ui/src/tokens.css`; legacy component values
will be migrated by surface in later phases rather than hidden behind a partial
claim that the whole application is tokenized.

### Type

- macOS: `-apple-system` system face.
- Windows and Linux: bundled Inter variable font under SIL OFL 1.1.
- Shared scale: 26/32 large title, 22/26 title, 17/22 section title, 15/20
  subhead, 13/16 body, and 10/13 caption. No decorative monospace labels.

### Layout

Keep the existing composer at the bottom, as requested, with the reactor and
conversation above it. The full-size canvas is Darling's signature and remains
the visual center. Make the response left aligned and readable; keep side
panels calm and opaque on Linux. The shell allows a 720×480 minimum and native host decorations. macOS uses a
native titlebar overlay. A separate 640 px summon surface still needs to be
designed without duplicating approval/event delivery across multiple webviews.

```text
+--------------------------------------------------------------+
| Darling                                           Ready       |
|                                                              |
|                 (full reactor)                               |
|                 Ready                                         |
|  You said: transcript                                         |
|  Darling's answer, left aligned                               |
|                                                              |
| Activity                                                     |
|  Ask Darling…                                      [mic] [Stop]|
+--------------------------------------------------------------+

Approval:  [warning] Plain action title
           Short impact summary            Show details
                                   [Cancel] [Action verb]
```

The approval sheet is a solid raised surface, not stacked translucency. The
title, impact note, details disclosure and action row share one left edge;
Cancel receives initial focus; Return does not approve. The original reactor
artwork and seasonal marks/effects stay intact.

### Principles

- Keep the composer at the bottom and make it the strongest persistent control.
- Preserve the original reactor artwork, seasonal marks and seasonal effects;
  refine their spacing and type around them rather than replacing the artwork.
- Show state in words and shape as well as color; Stop stays visible while work
  is active.
- Keep surfaces opaque on Linux and use host/system fonts where appropriate.
- Maintain the existing Rust safety boundary and event/command contracts.

### Review against the brief

The first design sketch reused the existing dark cyan glow. That was rejected:
it repeats the forbidden sci-fi treatment and looks generic for a “Jarvis”
assistant. The revised surface uses cool neutral paper/graphite, one functional
blue, and a small cyan reactor ring as Darling's signature. It remains distinct
from Apple's branding and avoids copied system symbols.

## Implemented slice and remaining gaps

The first implementation pass adds semantic tokens and bundled Inter, opaque
surfaces, native host decorations, macOS titlebar overlay, bottom composer, full
reactor, Stop control, System/Light/Dark appearance, collapsed approval details,
keyboard focus handling, and backend-supplied approval risk labels. Seasonal
themes and their artwork/effects are retained. Settings categories, shortcut
editing, text zoom, richer onboarding permission states, tray settings/mute,
the summon surface, and complete token migration remain open work.

## Platform validation still required

This environment is Linux. The web preview can validate DOM/CSS states only;
native WKWebView on macOS, WebView2 on Windows, WebKitGTK on Linux, high-DPI
display behavior, screen-reader behavior, Wayland/KDE/X11 placement, native menu
and permission dialogs, and real shortcut conflicts have not been tested.
