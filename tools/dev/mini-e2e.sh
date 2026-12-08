#!/usr/bin/env bash
# The mini player's script inside a real browser engine: runs
# tools/dev/mini-e2e/run.mjs (Chromium through Playwright, which must be
# installed). About ten seconds.
set -euo pipefail
cd "$(dirname "$0")/../.."
exec node tools/dev/mini-e2e/run.mjs
