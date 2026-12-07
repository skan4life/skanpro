#!/usr/bin/env bash
# Mirror the committed tree to the shared project folder so other sessions
# (and the owner's PC, through the folder bridge) can pick it up.
set -euo pipefail
cd "$(dirname "$0")/.."
out=/mnt/project-files/skanpro
mkdir -p "$out/docs"
git archive --format=tar.gz -o "$out/skanpro-src.tar.gz" HEAD
cp CLAUDE.md "$out/docs/CLAUDE.md"
cp docs/*.md "$out/docs/"
cp docs/superpowers/specs/*.md "$out/docs/"
git log -1 --format='%h %s (%ci)' > "$out/SOURCE_VERSION.txt"
ls -la "$out"
