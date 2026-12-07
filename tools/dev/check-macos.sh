#!/bin/bash
# Type-check the macOS build from Linux: `tools/dev/check-macos.sh [check|clippy]`.
# No linking and no Apple SDK are needed for that; the one C file a
# dependency compiles is replaced by an empty object (fakecc.sh).
# Needs: rustup target add aarch64-apple-darwin
set -e
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../.."
CC_aarch64_apple_darwin="$here/fakecc.sh" AR_aarch64_apple_darwin=ar \
  cargo "${1:-check}" -p skanpro --target aarch64-apple-darwin "${@:2}"
