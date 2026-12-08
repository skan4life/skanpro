#!/usr/bin/env bash
# SKANPro's own pages inside a real browser engine: runs
# tools/dev/pages-e2e/run.mjs (Chromium through Playwright, which must be
# installed). Pictures land in target/pages-e2e/. About ten seconds.
set -euo pipefail
cd "$(dirname "$0")/../.."
exec node tools/dev/pages-e2e/run.mjs
