#!/bin/bash
# Stand-in C compiler for `cargo check --target aarch64-apple-darwin` on
# Linux: type-checking Rust needs no real objects, only for build scripts
# to succeed. Writes an empty object where one was asked for (cc-rs takes
# this script for an MSVC-style compiler, hence -Fo).
out=""
for arg in "$@"; do
  if [ "$prev" = "-o" ]; then out="$arg"; fi
  case "$arg" in -Fo?*) out="${arg#-Fo}";; -o?*) out="${arg#-o}";; esac
  prev="$arg"
done
[ -n "$out" ] && : > "$out"
exit 0
