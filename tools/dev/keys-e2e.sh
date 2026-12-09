#!/usr/bin/env bash
# The saved-passwords script of every page (assets/scripts/keys.js, D-110)
# inside a real browser engine: runs tools/dev/keys-e2e/run.mjs (Chromium
# through Playwright, which must be installed). Pictures land in
# target/keys-e2e/. About ten seconds.
set -euo pipefail
cd "$(dirname "$0")/../.."
exec node tools/dev/keys-e2e/run.mjs
