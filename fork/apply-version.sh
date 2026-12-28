#!/usr/bin/env bash
# Stamp the fork version (fork/release.json) onto a build checkout and print
# the VITE_VOLTIP_FORK_* lines for the About pane. Run it in a temporary
# checkout only; the tracked package.json versions stay upstream's.
# Usage: fork/apply-version.sh [dir]
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 fork/release_tool.py apply "${1:-.}"
