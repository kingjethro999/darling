#!/usr/bin/env python3
"""Extract curated release notes for a version from CHANGELOG.md."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys

SECTION_RE = re.compile(r"^## \[([^\]]+)\](?: - .*)?$")
REF_LINK_RE = re.compile(r"^\[[^\]]+\]:\s+\S+")


def parse_sections(text: str) -> list[tuple[str, str]]:
    """Return [(label, body)] in document order, stripping trailing link defs."""
    sections: list[tuple[str, list[str]]] = []
    current_label: str | None = None
    current_lines: list[str] = []

    for line in text.splitlines():
        match = SECTION_RE.match(line.strip())
        if match:
            if current_label is not None:
                sections.append((current_label, current_lines))
            current_label = match.group(1).strip()
            current_lines = []
        elif current_label is not None:
            if REF_LINK_RE.match(line.strip()):
                continue
            current_lines.append(line)

    if current_label is not None:
        sections.append((current_label, current_lines))

    return [(label, "\n".join(lines).strip()) for label, lines in sections]


def normalize_version(value: str) -> str:
    cleaned = value.strip()
    if cleaned.startswith("v") and len(cleaned) > 1 and cleaned[1].isdigit():
        return cleaned[1:]
    return cleaned


def extract_notes(text: str, target: str, repo: str) -> str:
    sections = parse_sections(text)
    if not sections:
        raise ValueError("No changelog sections found.")

    want = normalize_version(target)
    labels = [label for label, _ in sections]

    idx: int | None = None
    for i, label in enumerate(labels):
        if label.lower() == want.lower():
            idx = i
            break

    # When a new tag has not been given its own heading yet, publish [Unreleased].
    if idx is None and want.lower() != "unreleased":
        for i, label in enumerate(labels):
            if label.lower() == "unreleased":
                idx = i
                break

    if idx is None:
        raise ValueError(f"Section for '{target}' not found in changelog.")

    label, body = sections[idx]
    if not body:
        raise ValueError(f"Section '[{label}]' is empty.")

    prev_label: str | None = None
    for candidate in labels[idx + 1 :]:
        if candidate.lower() != "unreleased":
            prev_label = candidate
            break

    if prev_label is not None:
        if label.lower() == "unreleased":
            end_ref = "HEAD"
        else:
            end_ref = f"v{label}"
        body = (
            f"{body}\n\n"
            f"**Full Changelog**: https://github.com/{repo}/compare/v{prev_label}...{end_ref}"
        )

    return body + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "version", help="Release tag/version (e.g. v0.33.3 or Unreleased)"
    )
    parser.add_argument(
        "--changelog",
        default="CHANGELOG.md",
        help="Path to CHANGELOG.md (default: CHANGELOG.md)",
    )
    parser.add_argument(
        "--repo",
        default="kingjethro999/darling",
        help="GitHub owner/repo slug for compare links",
    )
    args = parser.parse_args(argv)

    path = Path(args.changelog)
    if not path.is_file():
        print(f"error: changelog not found: {path}", file=sys.stderr)
        return 1

    try:
        notes = extract_notes(path.read_text(encoding="utf-8"), args.version, args.repo)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    sys.stdout.write(notes)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
