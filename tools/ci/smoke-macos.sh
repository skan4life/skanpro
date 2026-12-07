#!/usr/bin/env bash
# Launch the freshly built app on the CI Mac, take screenshots, collect logs.
# Never fails the job: the outcome is read from out/run.log and the pictures.
set -uo pipefail
mkdir -p out
bin=target/release/skanpro
cp "$bin" "out/skanpro-macos-$(uname -m)"

# 1. A fresh profile: the new tab page.
"$bin" --data-dir "$PWD/ci-data" --window-size 1000x680 > out/stdout.log 2>&1 &
pid=$!
sleep 10
screencapture -x out/1-newtab.png || echo "screencapture 1 failed" >> out/run.log
if kill -0 $pid 2>/dev/null; then echo "alive after start" >> out/run.log; else echo "EXITED EARLY" >> out/run.log; fi
echo "rss/vsz (KB) of the app process:" >> out/run.log
ps -o rss=,vsz= -p $pid >> out/run.log 2>&1 || true
kill $pid 2>/dev/null || true
sleep 2

# 2. Second start with an address.
"$bin" --data-dir "$PWD/ci-data" --window-size 1000x680 https://example.com > out/stdout2.log 2>&1 &
pid=$!
sleep 12
screencapture -x out/2-page.png || echo "screencapture 2 failed" >> out/run.log
if kill -0 $pid 2>/dev/null; then echo "alive after second start" >> out/run.log; else echo "EXITED EARLY (2)" >> out/run.log; fi
ps -axo rss=,comm= | grep -i -E "skanpro|WebKit|com.apple.WebKit" >> out/run.log 2>&1 || true
kill $pid 2>/dev/null || true
ls -la ci-data >> out/run.log 2>&1 || true
sw_vers >> out/run.log
exit 0
