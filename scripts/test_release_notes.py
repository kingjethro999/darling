#!/usr/bin/env python3
"""Unit tests for scripts/release_notes.py."""

from __future__ import annotations

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release_notes  # noqa: E402

SAMPLE = """# Changelog

## [Unreleased]

### Added

- Brand new feature.

## [0.33.3] - 2026-12-17

### Fixed

- Fixed a bug.

## [0.0.1] - 2026-12-05

### Added

- Initial import.

[Unreleased]: https://github.com/kingjethro999/darling/compare/v0.33.3...HEAD
[0.33.3]: https://github.com/kingjethro999/darling/compare/v0.0.1...v0.33.3
[0.0.1]: https://github.com/kingjethro999/darling/releases/tag/v0.0.1
"""


class ReleaseNotesTests(unittest.TestCase):
    def test_exact_version_and_compare_link(self) -> None:
        out = release_notes.extract_notes(SAMPLE, "0.33.3", "kingjethro999/darling")
        self.assertIn("- Fixed a bug.", out)
        self.assertIn(
            "**Full Changelog**: https://github.com/kingjethro999/darling/compare/v0.0.1...v0.33.3",
            out,
        )
        self.assertNotIn("[0.33.3]:", out)

    def test_v_prefix_accepted(self) -> None:
        out = release_notes.extract_notes(SAMPLE, "v0.33.3", "kingjethro999/darling")
        self.assertIn("- Fixed a bug.", out)

    def test_unreleased_fallback_for_new_tag(self) -> None:
        out = release_notes.extract_notes(SAMPLE, "v0.42.8", "kingjethro999/darling")
        self.assertIn("- Brand new feature.", out)
        self.assertIn("compare/v0.33.3...HEAD", out)

    def test_first_release_has_no_compare_link(self) -> None:
        out = release_notes.extract_notes(SAMPLE, "v0.0.1", "kingjethro999/darling")
        self.assertIn("- Initial import.", out)
        self.assertNotIn("Full Changelog", out)

    def test_missing_or_empty_errors(self) -> None:
        with self.assertRaises(ValueError):
            release_notes.extract_notes("# Changelog\n", "v1.0.0", "o/r")
        with self.assertRaises(ValueError):
            release_notes.extract_notes(
                "# Changelog\n\n## [Unreleased]\n\n", "Unreleased", "o/r"
            )
        with self.assertRaises(ValueError):
            release_notes.extract_notes(
                "# Changelog\n\n## [0.1.0] - 2026-01-01\n\n- Hi\n", "v0.2.0", "o/r"
            )

    def test_cli_nonzero_on_missing_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            code = release_notes.main(
                ["v0.1.0", "--changelog", str(Path(tmp) / "nope.md")]
            )
            self.assertNotEqual(code, 0)


if __name__ == "__main__":
    unittest.main()
