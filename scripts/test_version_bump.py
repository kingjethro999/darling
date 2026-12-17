#!/usr/bin/env python3
"""Unit tests for scripts/version_bump.py — run: python3 scripts/test_version_bump.py"""

import importlib.util
import tempfile
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "version_bump", Path(__file__).with_name("version_bump.py")
)
vb = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(vb)


class BumpTests(unittest.TestCase):
    def test_carry_rules(self):
        cases = {
            "0.0.0": "0.0.1",
            "0.0.1": "0.0.2",
            "0.0.9": "0.1.0",
            "0.1.9": "0.2.0",
            "0.9.9": "0.10.0",
            "0.99.0": "0.99.1",
            "0.99.9": "1.0.0",
            "1.99.9": "2.0.0",
            "0.15.6": "0.15.7",
        }
        for given, want in cases.items():
            self.assertEqual(vb.bump(given), want, given)

    def test_sync_and_check(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "src-tauri").mkdir()
            (root / "package.json").write_text('{\n  "version": "9.9.9"\n}\n')
            (root / "src-tauri" / "tauri.conf.json").write_text(
                '{\n  "version": "9.9.9"\n}\n'
            )
            (root / "Cargo.toml").write_text('[workspace.package]\nversion = "9.9.9"\n')
            (root / "Cargo.lock").write_text(
                '[[package]]\nname = "jarvis"\nversion = "9.9.9"\n\n'
                '[[package]]\nname = "serde"\nversion = "1.0.0"\n'
            )
            vb.sync(root, "0.1.0")
            self.assertEqual((root / "VERSION").read_text().strip(), "0.1.0")
            self.assertEqual(vb.check(root), 0)
            # Non-workspace packages keep their own versions.
            self.assertIn(
                'name = "serde"\nversion = "1.0.0"', (root / "Cargo.lock").read_text()
            )


if __name__ == "__main__":
    unittest.main()
