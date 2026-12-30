# Design sources

Checked 2026-12-30. Apple guidance is rechecked from the current HIG Markdown
pages; values called “Decision” in the supplied redesign brief are project
choices, not Apple requirements.

## Apple Human Interface Guidelines

- [Design principles](https://developer.apple.com/design/human-interface-guidelines/design-principles.md) — purpose, agency, responsibility, familiarity, flexibility, simplicity and craft.
- [Typography](https://developer.apple.com/design/human-interface-guidelines/typography.md) — system text styles and hierarchy. The supplied brief's macOS sizes are treated as its design baseline.
- [Color](https://developer.apple.com/design/human-interface-guidelines/color.md) — semantic, consistent color and light/dark/high-contrast variants.
- [Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility.md) — 200% text scaling target, non-color state cues, and WCAG AA contrast guidance.
- [Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts.md) — use alerts sparingly, state the issue directly, and present useful actions.
- [Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons.md) — clear action labels, press states, and accessible hit areas.
- [Text fields](https://developer.apple.com/design/human-interface-guidelines/text-fields.md) — visible purpose, expected input sizing, logical keyboard flow and context-sensitive validation.

## Platform and assets

- [Tauri v2 window API](https://v2.tauri.app/reference/javascript/api/namespacewindow/) — host window operations and platform-specific effects. The brief's stated effect support boundaries remain project constraints; no transparency effect is being enabled in this phase.
- [Tauri v2 configuration](https://v2.tauri.app/reference/config/) — platform-specific window configuration, native decorations, titlebar styles and traffic-light requirements. Darling keeps native decorations on Windows/Linux and requests macOS's native overlay titlebar without enabling a transparent webview or `macOSPrivateApi`.
- [Inter project and license](https://github.com/rsms/inter) — official Inter source; Inter is distributed under SIL Open Font License 1.1. The bundled file and license will be recorded with the phase that adds the font asset.
- Existing icons stay as original inline SVGs in this phase. No icon package or UI framework is added.

## Local product sources

- `docs/ARCHITECTURE.md` — request flow and safety boundaries.
- `PRODUCT.md` — current product intent and Linux/X11 assumptions; it conflicts with the new cross-platform brief and requires an owner update after the UI review.
- `src-tauri/tauri.conf.json` — actual window dimensions, decorations, CSP and bundle targets.
- `src-tauri/src/lib.rs` and `ui/src/backend.ts` — current command/event bridge and host callbacks.
