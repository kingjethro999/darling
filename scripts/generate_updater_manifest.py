#!/usr/bin/env python3
"""Generate Tauri v2 updater latest.json from built release artifacts and .sig files.

If no .sig files exist in --dir (for example before TAURI_SIGNING_PRIVATE_KEY is set),
exits 0 cleanly without writing an output file.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
from pathlib import Path

PLATFORM_RULES: list[tuple[str, tuple[str, ...]]] = [
    ("linux-x86_64", ("_amd64.AppImage.sig", "_x86_64.AppImage.sig")),
    ("linux-aarch64", ("_aarch64.AppImage.sig", "_arm64.AppImage.sig")),
    ("windows-x86_64", ("_x64-setup.exe.sig", "_x64_en-US.msi.sig")),
    ("windows-aarch64", ("_arm64-setup.exe.sig", "_arm64_en-US.msi.sig")),
    ("darwin-aarch64", ("_aarch64.app.tar.gz.sig", ".app.tar.gz.sig")),
    ("darwin-x86_64", ("_x64.app.tar.gz.sig", "_x86_64.app.tar.gz.sig")),
]


def build_manifest(
    artifacts_dir: Path,
    tag: str,
    repo: str,
    notes: str = "",
    pub_date: str | None = None,
) -> dict | None:
    sig_files = sorted(
        p for p in artifacts_dir.iterdir() if p.is_file() and p.name.endswith(".sig")
    )
    if not sig_files:
        return None

    version = tag.strip().lstrip("v")
    base_url = f"https://github.com/{repo}/releases/download/{tag}"
    platforms: dict[str, dict[str, str]] = {}

    for platform, suffixes in PLATFORM_RULES:
        for suffix in suffixes:
            match = next(
                (
                    p
                    for p in sig_files
                    if p.name.endswith(suffix)
                    and (artifacts_dir / p.name[:-4]).is_file()
                ),
                None,
            )
            if match is not None:
                asset_name = match.name[:-4]
                platforms[platform] = {
                    "url": f"{base_url}/{asset_name}",
                    "signature": match.read_text(encoding="utf-8").strip(),
                }
                break

    if not platforms:
        return None

    date_str = pub_date or dt.datetime.now(dt.timezone.utc).strftime(
        "%Y-%m-%dT%H:%M:%SZ"
    )
    return {
        "version": version,
        "notes": notes,
        "pub_date": date_str,
        "platforms": platforms,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dir",
        required=True,
        type=Path,
        help="Directory with release artifacts and .sig files",
    )
    parser.add_argument("--tag", required=True, help="Release tag, e.g. v0.47.0")
    parser.add_argument(
        "--repo", default="kingjethro999/darling", help="GitHub owner/repo"
    )
    parser.add_argument(
        "--notes-file",
        type=Path,
        default=None,
        help="Optional release notes markdown file",
    )
    parser.add_argument(
        "--out", required=True, type=Path, help="Output latest.json path"
    )
    args = parser.parse_args(argv)

    notes = ""
    if args.notes_file and args.notes_file.is_file():
        notes = args.notes_file.read_text(encoding="utf-8").strip()

    manifest = build_manifest(args.dir, args.tag, args.repo, notes=notes)
    if manifest is None:
        print("No signed updater artifacts found; skipping latest.json generation.")
        return 0

    args.out.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(
        f"Wrote {args.out} with platforms: {', '.join(sorted(manifest['platforms']))}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
