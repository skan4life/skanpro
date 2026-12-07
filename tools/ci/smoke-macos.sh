#!/usr/bin/env bash
# Launch the freshly built app on the CI Mac, take a screenshot, collect logs.
set -uo pipefail
mkdir -p out
bin=target/release/skanpro
cp "$bin" out/skanpro-macos-$(uname -m)
"$bin" --data-dir "$PWD/ci-data" https://example.com > out/run.log 2>&1 &
pid=$!
sleep 12
screencapture -x out/screenshot.png || echo "screencapture failed" >> out/run.log
if kill -0 $pid 2>/dev/null; then echo "alive after 12s" >> out/run.log; else echo "EXITED EARLY" >> out/run.log; fi
ps -o rss=,vsz= -p $pid >> out/run.log 2>&1 || true
kill $pid 2>/dev/null || true
sw_vers >> out/run.log
exit 0
