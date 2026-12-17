#!/usr/bin/env python3
"""Darling version bumper — see CLAUDE.md, "Versioning", for the full rules.

Scheme:
  - The VERSION file at the repo root is the single source of truth.
  - Every commit bumps it by one step: patch + 1, carrying when it passes 9.
        0.0.9  -> 0.1.0     (patch range 0-9)
        0.99.9 -> 1.0.0     (minor range 0-99)
    So commit 1 (from 0.0.0) is v0.0.1 and commit 10 is v0.1.0.
  - The bump is mirrored into Cargo.toml ([workspace.package]), Cargo.lock
    (workspace members only), package.json and src-tauri/tauri.conf.json,
    and those files are staged so the bump lands in the triggering commit.
  - Escape hatches: DARLING_NO_BUMP=1, or a merge commit in progress.
  - `--check` verifies every mirrored version equals VERSION (used by CI).
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

MEMBERS = ("jarvis", "jarvis-core")
SYNCED = ("package.json", "src-tauri/tauri.conf.json", "Cargo.toml", "Cargo.lock")


def bump(version: str) -> str:
    """One step of the scheme: patch + 1, carrying patch>9 -> minor, minor>99 -> major."""
    parts = [int(p) for p in version.strip().lstrip("v").split(".")]
    major, minor, patch = (parts + [0, 0, 0])[:3]
    patch += 1
    if patch > 9:
        patch, minor = 0, minor + 1
    if minor > 99:
        minor, major = 0, major + 1
    return f"{major}.{minor}.{patch}"


def _json_version(text: str) -> str | None:
    m = re.search(r'"version"\s*:\s*"([^"]+)"', text)
    return m.group(1) if m else None


def _set_json_version(path: Path, version: str) -> None:
    text = path.read_text()
    new, n = re.subn(
        r'("version"\s*:\s*")[^"]+(")', rf"\g<1>{version}\g<2>", text, count=1
    )
    if n:
        path.write_text(new)


def _cargo_version(text: str) -> str | None:
    in_workspace = False
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("["):
            in_workspace = s == "[workspace.package]"
        elif in_workspace:
            m = re.match(r'version\s*=\s*"([^"]+)"', s)
            if m:
                return m.group(1)
    return None


def _set_cargo_version(path: Path, version: str) -> None:
    lines = path.read_text().splitlines(keepends=True)
    in_workspace = False
    for i, line in enumerate(lines):
        s = line.strip()
        if s.startswith("["):
            in_workspace = s == "[workspace.package]"
        elif in_workspace and re.match(r"version\s*=", s):
            lines[i] = re.sub(r'"[^"]+"', f'"{version}"', line, count=1)
            break
    path.write_text("".join(lines))


def _lock_versions(text: str) -> dict[str, str]:
    found: dict[str, str] = {}
    current: str | None = None
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("[[package]]"):
            current = None
            continue
        m = re.match(r'name\s*=\s*"([^"]+)"', s)
        if m:
            current = m.group(1)
        elif current in MEMBERS:
            m = re.match(r'version\s*=\s*"([^"]+)"', s)
            if m:
                found[current] = m.group(1)
                current = None
    return found


def _set_lock_versions(path: Path, version: str) -> None:
    lines = path.read_text().splitlines(keepends=True)
    current: str | None = None
    for i, line in enumerate(lines):
        s = line.strip()
        if s.startswith("[[package]]"):
            current = None
            continue
        m = re.match(r'name\s*=\s*"([^"]+)"', s)
        if m:
            current = m.group(1)
        elif current in MEMBERS and re.match(r"version\s*=", s):
            lines[i] = re.sub(r'"[^"]+"', f'"{version}"', line, count=1)
            current = None
    path.write_text("".join(lines))


def sync(root: Path, version: str) -> None:
    """Write VERSION and mirror it into every versioned file that exists."""
    (root / "VERSION").write_text(version + "\n")
    pkg = root / "package.json"
    if pkg.exists():
        _set_json_version(pkg, version)
    tauri = root / "src-tauri" / "tauri.conf.json"
    if tauri.exists():
        _set_json_version(tauri, version)
    cargo = root / "Cargo.toml"
    if cargo.exists():
        _set_cargo_version(cargo, version)
    lock = root / "Cargo.lock"
    if lock.exists():
        _set_lock_versions(lock, version)


def check(root: Path) -> int:
    """Exit 1 (with a report) if any mirrored version disagrees with VERSION."""
    version = (root / "VERSION").read_text().strip()
    problems: list[str] = []

    def expect(label: str, found: str | None) -> None:
        if found != version:
            problems.append(f"{label}: {found!r} != VERSION {version!r}")

    pkg = root / "package.json"
    if pkg.exists():
        expect("package.json", _json_version(pkg.read_text()))
    tauri = root / "src-tauri" / "tauri.conf.json"
    if tauri.exists():
        expect("src-tauri/tauri.conf.json", _json_version(tauri.read_text()))
    cargo = root / "Cargo.toml"
    if cargo.exists():
        expect("Cargo.toml [workspace.package]", _cargo_version(cargo.read_text()))
    lock = root / "Cargo.lock"
    if lock.exists():
        for name, found in _lock_versions(lock.read_text()).items():
            expect(f"Cargo.lock {name}", found)
    for problem in problems:
        print(problem)
    return 1 if problems else 0


def repo_root() -> Path:
    try:
        out = subprocess.run(
            ["git", "rev-parse", "--show-toplevel"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
    except Exception:
        out = ""
    return Path(out) if out else Path(__file__).resolve().parent.parent


def stage(root: Path) -> None:
    files = [f for f in ("VERSION",) + SYNCED if (root / f).exists()]
    subprocess.run(["git", "-C", str(root), "add", "--", *files], check=False)


def main(argv: list[str]) -> int:
    root = repo_root()
    if "--check" in argv:
        return check(root)
    if os.environ.get("DARLING_NO_BUMP") == "1":
        return 0
    if (root / ".git" / "MERGE_HEAD").exists():
        return 0
    version_file = root / "VERSION"
    current = version_file.read_text().strip() if version_file.exists() else "0.0.0"
    new = bump(current)
    sync(root, new)
    stage(root)
    print(f"version: {current} -> {new}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
