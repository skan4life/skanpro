#!/bin/bash
# Run the debug build under a virtual display and take a screenshot:
#   tools/dev/run-linux.sh [profile-dir] [addresses...]
# Starts Xvfb (:99) and openbox when they are not running. The screenshot
# goes to /tmp/skanpro-shot.png. Under X11 a key press goes to the part of
# the window the pointer is over, so move the pointer onto the top bar
# (xdotool mousemove 500 99) before typing into the address bar.
export DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
pgrep -x Xvfb >/dev/null || (setsid nohup Xvfb :99 -screen 0 1400x900x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &)
sleep 0.5
pgrep -x openbox >/dev/null || (setsid nohup openbox >/tmp/openbox.log 2>&1 &)
pkill -x skanpro; sleep 0.4
profile="${1:-/tmp/skanpro-profile}"; shift
cd "$(dirname "$0")/../.."
(setsid nohup ./target/debug/skanpro --data-dir "$profile" --window-size 1200x760 "$@" >/tmp/skanpro.log 2>&1 &)
sleep "${WAIT:-4}"
import -window root /tmp/skanpro-shot.png
grep -v libEGL /tmp/skanpro.log || true
