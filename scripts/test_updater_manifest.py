#!/usr/bin/env python3
"""Unit tests for generate_updater_manifest.py."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import generate_updater_manifest as gum


class TestUpdaterManifest(unittest.TestCase):
    def test_no_sigs_returns_none(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            (d / "Darling_0.47.0_amd64.deb").write_bytes(b"deb")
            self.assertIsNone(gum.build_manifest(d, "v0.47.0", "owner/repo"))

    def test_full_multi_platform_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            files = {
                "Darling_0.47.0_amd64.AppImage": "sig-linux-x64",
                "Darling_0.47.0_aarch64.AppImage": "sig-linux-arm64",
                "Darling_0.47.0_x64-setup.exe": "sig-win-x64",
                "Darling_0.47.0_aarch64.app.tar.gz": "sig-mac-arm64",
            }
            for name, sig in files.items():
                (d / name).write_bytes(b"bin")
                (d / f"{name}.sig").write_text(f"{sig}\n", encoding="utf-8")

            m = gum.build_manifest(
                d,
                "v0.47.0",
                "kingjethro999/darling",
                notes="Bug fixes",
                pub_date="2026-12-26T12:00:00Z",
            )
            assert m is not None
            self.assertEqual(m["version"], "0.47.0")
            self.assertEqual(m["notes"], "Bug fixes")
            self.assertEqual(m["pub_date"], "2026-12-26T12:00:00Z")
            self.assertEqual(
                set(m["platforms"].keys()),
                {"linux-x86_64", "linux-aarch64", "windows-x86_64", "darwin-aarch64"},
            )
            self.assertEqual(
                m["platforms"]["linux-aarch64"]["url"],
                "https://github.com/kingjethro999/darling/releases/download/v0.47.0/Darling_0.47.0_aarch64.AppImage",
            )
            self.assertEqual(
                m["platforms"]["windows-x86_64"]["signature"], "sig-win-x64"
            )

    def test_partial_platform_ignores_orphan_sig(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            (d / "Darling_0.47.0_amd64.AppImage").write_bytes(b"bin")
            (d / "Darling_0.47.0_amd64.AppImage.sig").write_text(
                "sig-ok", encoding="utf-8"
            )
            (d / "Darling_0.47.0_x64-setup.exe.sig").write_text(
                "sig-orphan", encoding="utf-8"
            )

            out = d / "latest.json"
            rc = gum.main(
                [
                    "--dir",
                    str(d),
                    "--tag",
                    "v0.47.0",
                    "--repo",
                    "o/r",
                    "--out",
                    str(out),
                ]
            )
            self.assertEqual(rc, 0)
            data = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(list(data["platforms"].keys()), ["linux-x86_64"])


if __name__ == "__main__":
    unittest.main()
