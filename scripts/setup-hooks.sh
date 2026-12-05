#!/bin/sh
# One-time after cloning: point git at the committed hooks in .githooks/.
# Every commit then bumps VERSION by one step (see CLAUDE.md "Versioning").
set -e
cd "$(git rev-parse --show-toplevel)"
git config core.hooksPath .githooks
chmod +x .githooks/pre-commit scripts/version_bump.py
echo "hooks installed: every commit will bump VERSION (see CLAUDE.md)"
