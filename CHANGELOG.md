# Changelog

All notable changes to Darling are recorded here. The version itself is
bumped automatically on every commit (see `CLAUDE.md`, "Versioning");
this file collects the human-readable story per release range.

Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Abstract solid-color logo: mark, app-icon tile, mono and lockup variants,
  exported Tauri icons (512/256/128/64/32 + .ico), favicon, HUD brand usage.
- Centered composer pill (Claude-style) replacing the full-width command bar:
  mic left, input center, voice toggle + send button right.
- Git versioning system: `VERSION` file bumped by one step on every commit
  via a committed pre-commit hook (mirrored to Cargo/package/Tauri configs).
- CI (Rust tests + format, HUD type-check/build, version-sync check),
  Release workflow building the `.deb` on tags, Dependabot, CodeQL.
- Repository scaffolding: MIT license, `CONTRIBUTING.md`, `CLAUDE.md`,
  `DESIGN.md`, `PRODUCT.md`, `SECURITY.md`, issue/PR templates.

### Fixed

- Layout: left panel distributes its sections instead of leaving a void;
  settings popover anchors to the gear and surfaces are near-solid;
  authorization sheet and toast clear the composer.
- Motion/performance: mic level ring is a transform (not a paint-heavy
  shadow), reply words fade without blur, slider fill is transform-driven,
  reactor pauses while hidden, slider cancel reverts the value, sheet drag
  needs intent before it engages.
- Accessibility: tertiary text contrast raised to >=4.5:1, slider/dialog
  labels and roles completed, segmented control arrow-key navigation,
  focus-trapped authorization sheet, themed selection/scrollbars.
- Removed unreferenced duplicate wake-word model copies from
  `crates/jarvis-core/src/`.
