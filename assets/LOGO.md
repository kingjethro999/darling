# Logo construction

Master files (edit these, never the PNGs):

- `logo.svg` — the mark on transparent (disc included).
- `logo-icon.svg` — app-icon tile (near-black rounded field + mark).
  Also copied to `icon.svg` and exported to `src-tauri/icons/`.
- `logo-mono.svg` — single-colour variant for small sizes/diagrams.
- `logo-lockup.svg` — mark + DARLING wordmark, transparent.
- `social-preview.png` — 1200x630 GitHub social image (regenerate with
  the headless-Chrome script used for `readme-hud.png`).
- `logo-christmas.svg` / `logo-icon-christmas.svg` — seasonal Christmas
  variant (midnight pine disc, crimson/evergreen/gold arcs, snow-white bead,
  warm gold core, minimal geometric cap; exported to
  `src-tauri/icons/christmas.png` at 256px for dynamic window/tray switching).
- `logo-newyear.svg` / `logo-icon-newyear.svg` — seasonal New Year variant
  (midnight indigo disc, champagne-gold/silver/ice-blue arcs, starburst diamond;
  exported to `src-tauri/icons/newyear.png` at 256px).
- `logo-valentines.svg` / `logo-icon-valentines.svg` — seasonal Valentine's
  variant (rosewood disc, rose-gold/blush/deep-rose arcs, geometric heart accent;
  exported to `src-tauri/icons/valentines.png` at 256px).
- `logo-halloween.svg` / `logo-icon-halloween.svg` — seasonal Halloween variant
  (nightshade disc, pumpkin-amber/spectral-violet/ember arcs, witch-hat accent;
  exported to `src-tauri/icons/halloween.png` at 256px).

Geometry (512 grid): deep disc r=236 `#0A1620`; three 100-degree arc
segments at r=176, stroke 34, round caps — spans -90..10deg (`#74E2FF`),
30..130deg (`#1B87AC`), 150..250deg (`#74E2FF`); amber bead r=16 `#FFB84D`
at (362,181); core disc r=94 `#74E2FF`; center r=34 `#F2FBFF`.

Rules: solid colors only — no gradients, no opacity, no shadows. Minimum
size 16px (use mono below 32px). Clear space = one bead diameter on all
sides. Don't recolor the bead, don't rotate the gaps, don't add the
reactor's triangle.

## Exporting app icons

ImageMagick's internal SVG renderer drops arc paths, so exports use ffmpeg
(librsvg) at the master's native 512px, then downscale:

```bash
ffmpeg -y -v error -i assets/logo-icon.svg -frames:v 1 src-tauri/icons/icon.png
ffmpeg -y -v error -i assets/logo-icon.svg -vf scale=128:128 -frames:v 1 src-tauri/icons/128x128.png
ffmpeg -y -v error -i assets/logo-icon.svg -vf scale=64:64 -frames:v 1 src-tauri/icons/64x64.png
ffmpeg -y -v error -i assets/logo-icon.svg -vf scale=32:32 -frames:v 1 src-tauri/icons/32x32.png
ffmpeg -y -v error -i assets/logo-icon.svg -vf scale=256:256 -frames:v 1 /tmp/darling-icon-256.png
ffmpeg -y -v error -i assets/logo-icon.svg -vf scale=16:16 -frames:v 1 /tmp/darling-icon-16.png
magick src-tauri/icons/icon.png /tmp/darling-icon-256.png src-tauri/icons/128x128.png \
  src-tauri/icons/64x64.png src-tauri/icons/32x32.png /tmp/darling-icon-16.png \
  src-tauri/icons/icon.ico
cp src-tauri/icons/icon.png "src-tauri/icons/128x128@2x.png"
```
