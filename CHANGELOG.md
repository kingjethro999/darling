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

