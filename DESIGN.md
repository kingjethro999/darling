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

| Token | Value | Role |
| --- | --- | --- |
| `--bg` | `#04070a` | App ground |
| `--surface` | `rgba(12,20,26,.72)` | Panels over the precision grid |
| `--surface-solid` | `#0b1318` | Composer, mic base |
| `--raised` | `rgba(16,27,34,.97)` | Sheets/popovers over other surfaces |
| `--line` / `--line-strong` | `rgba(130,220,255,.11/.26→)` | Hairlines, panel corners |
| `--text` / `--text-2` / `--text-3` | `#e4f3f9` / `#93aab6` / `#7d95a3` | Primary / secondary / tertiary (>=4.5:1 for body text) |
| `--accent` | `#74e2ff` | Darling awake/acting; `--accent-ink #032029` on it |
| `--amber` | `#ffb84d` | Authorization / hot / low states |
| `--red` | `#ff5f66` | Failures, offline |

Rules: one accent hue for state; amber only ever means "needs your decision"
or "hot"; red only failure/offline. No gradient fills — light (glow) is the
only effect beyond flat color. Secondary text is tinted from the accent hue,
never neutral gray.
