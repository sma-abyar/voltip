#!/usr/bin/env bash
# Update fork/release.json's upstream block from an upstream commit.
# Usage: fork/sync-upstream.sh <upstream-sha> [--upstream URL]
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 fork/release_tool.py sync "$@"
