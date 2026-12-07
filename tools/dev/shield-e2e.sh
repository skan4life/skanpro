#!/usr/bin/env bash
# Shield inside a real browser engine: builds the data pack if there is
# none, then runs tools/dev/shield-e2e/run.mjs (Chromium through Playwright,
# which must be installed).
set -euo pipefail
cd "$(dirname "$0")/../.."
pack=${SKANPRO_SHIELD_PACK:-target/shield-pack}
[ -f "$pack/resources.json" ] || tools/shield-pack/build.sh "$pack"
cargo build -q -p skanpro-shield --example page-script
exec node tools/dev/shield-e2e/run.mjs target/debug/examples/page-script "$pack"
