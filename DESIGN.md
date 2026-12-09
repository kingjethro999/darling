# Design system — Darling

The durable visual decisions for the HUD and brand. Source of truth for
values is `ui/src/style.css`; this file explains them so future changes stay
coherent. Machine-readable mirror: `.impeccable/design.json`.

## World

A calm instrument surround around one living core, used by the machine's
owner on a desktop they already inhabit: near-black ground, hairline panels,
and a single cyan accent that means "Darling is awake / acting." Dark because
the HUD sits beside other work for hours and must never fight it; saturated
cyan is reserved for state and action, not decoration.

## Color tokens

| Token                              | Value                             | Role                                                   |
| ---------------------------------- | --------------------------------- | ------------------------------------------------------ |
| `--bg`                             | `#04070a`                         | App ground                                             |
| `--surface`                        | `rgba(12,20,26,.72)`              | Panels over the precision grid                         |
| `--surface-solid`                  | `#0b1318`                         | Composer, mic base                                     |
| `--raised`                         | `rgba(16,27,34,.97)`              | Sheets/popovers over other surfaces                    |
| `--line` / `--line-strong`         | `rgba(130,220,255,.11/.26→)`      | Hairlines, panel corners                               |
| `--text` / `--text-2` / `--text-3` | `#e4f3f9` / `#93aab6` / `#7d95a3` | Primary / secondary / tertiary (>=4.5:1 for body text) |
| `--accent`                         | `#74e2ff`                         | Darling awake/acting; `--accent-ink #032029` on it     |
| `--amber`                          | `#ffb84d`                         | Authorization / hot / low states                       |
| `--red`                            | `#ff5f66`                         | Failures, offline                                      |

Rules: one accent hue for state; amber only ever means "needs your decision"
or "hot"; red only failure/offline. No gradient fills — light (glow) is the
only effect beyond flat color. Secondary text is tinted from the accent hue,
never neutral gray.

## Typography

System stack (`system-ui, -apple-system, 'Segoe UI', Inter, Ubuntu`) with
optical sizing — the platform face ships the tracking tables; don't fight it.
Mono (`JetBrains Mono` fallback chain) only for data: clock, readouts,
numbers — always tabular.

| Role        | Size                | Tracking           | Notes                                                         |
| ----------- | ------------------- | ------------------ | ------------------------------------------------------------- |
| Reply       | 21px / 1.42         | -0.012em           | The voice of the assistant; selectable text                   |
| Sheet title | 19px / 1.3          | -0.015em           | 600-weight headings; onboarding h1 26px at -0.02em            |
| Body        | 14px / 1.45         | 0                  | Panels, feed                                                  |
| Labels      | 10.5-11px uppercase | +0.12em to +0.32em | Eyebrow labels only (never above a heading — see craft floor) |

Headings carry their own weight; there are no kicker elements above them.

## Motion

Behavior over prescribed animation: everything interactive moves on springs
(`ui/src/springs.ts` over `ui/src/spring.ts`), starting from the current
on-screen value and preserving velocity on re-target, so any motion can be
grabbed or reversed mid-flight. CSS `@keyframes` entrances are reserved for
one-shot, non-interactive arrivals (panel load-in, feed items) — never for
surfaces the user can summon or dismiss.

| Surface                   | Damping         | Response  | Notes                                         |
| ------------------------- | --------------- | --------- | --------------------------------------------- |
| Default UI                | 1.0             | 0.35-0.42 | Critically damped, no overshoot               |
| Sheet/popover/toast       | 0.9-0.92        | 0.3-0.38  | Authority without bounce                      |
| Drag release / flick home | 0.82            | 0.32-0.35 | Bounce only when the gesture carried momentum |
| Segmented thumb           | 0.9             | 0.38      | Glides between segments                       |
| Reactor params            | 1.0 (level 0.7) | 0.12-0.9  | Canvas state                                  |

Reduced motion: springs become 160ms opacity cross-fades (no travel, no
scale); the authorization countdown is exempt (it is information). Animating
`width`/`height`/shadow spreads is banned — transform and opacity only.

## Components

- **Panels** — hairline border, corner brackets (top-left + bottom-right =
  the HUD signature), 14px radius, blur material over the faint grid.
- **Composer** — the one input. One floating pill, centered, max-width
  760px: mic (ghost icon, ring scales with voice level), borderless text
  field, voice toggle, circular send button (accent when active, muted
  when the field is empty). Focus ring lives on the pill, not the input.
- **Authorization sheet** — bottom sheet over a dimming scrim; pull down
  (rubber-banded up, velocity-projected release) to deny. Deny is focused
  by default; the 90s countdown drains visibly.
- **Segmented control** — labels over a spring thumb; arrow keys move.
- **Sliders** — 30px hit area, 1:1 pointer tracking, rubber-band past the
  ends, velocity-handed spring home; backend writes coalesced to ~70ms.
- **Feed** — activity log; follows the bottom only when the reader is
  already there. Empty state is centered.
- **Reactor** — canvas state orb; the only continuous animation, paused
  when hidden.

Every control names its action in its label; errors name the problem and
the recovery, in the toast, in the same frame as the feedback.

## Elevation & materials

Declare elevation once per layer. Fixed regions (panels, top bar, command
row) carry a hairline border and translucent blur — content does not scroll
under them, they are the frame. Floating layers (popovers, sheets,
onboarding, toasts) sit over other translucent surfaces, so they go
near-solid (`--raised`) with a deep soft shadow and a 1px top-edge light —
never stacked light-on-light. Bigger surface = deeper shadow + stronger
blur. The modal scrim dims and desaturates the world behind; the settings
popover is non-modal and must never dim.

`prefers-reduced-transparency`: all materials go solid, blur off.
`prefers-contrast: more`: lines strengthen, tertiary text brightens.

## Logo

Geometry (see `assets/LOGO.md` for construction): a deep disc, three
orbiting arc segments (cyan, deep cyan, cyan — 100deg each, 20deg gaps),
one amber satellite bead in the upper-right annulus, a solid cyan core
disc with an off-white center. Solid fills and strokes only — no gradients,
no opacity tricks, no glow. The mark abstracts the reactor so brand and
interface are obviously the same family without copying it.

Files: `assets/logo.svg` (mark on transparent), `assets/logo-icon.svg`
(app-icon tile, also `assets/icon.svg`), `assets/logo-mono.svg`
(single-colour, dark surfaces, small sizes), `assets/logo-lockup.svg`
(mark + wordmark). Exports in `src-tauri/icons/` are generated with the
ffmpeg commands in `assets/LOGO.md` — regenerate, don't hand-tune PNGs.
Minimum size 16px (mono below 32px). Clear space: one bead diameter.
