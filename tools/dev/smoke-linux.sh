#!/bin/bash
# Build the app and drive it through the things a unit test cannot reach: typing
# an address, shortcuts pressed inside a page, windows that pages open and
# close, the window's place coming back after a restart.
#   tools/dev/smoke-linux.sh
# Prints PASS or FAIL per check and exits with the number of failures. The
# pages it uses are in tools/ci/www (the Windows smoke test uses the same).
# Needs Xvfb, openbox, xdotool, xwininfo, xlogo and python3.
set -u
cd "$(dirname "$0")/../.."
export DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
# What is tested is the code as it is now, never a build left over from before.
cargo build -q -p skanpro || { echo "FAIL  the app builds"; exit 1; }
PORT=8017
SITE="http://127.0.0.1:$PORT"
DATA=$(mktemp -d /tmp/skanpro-smoke.XXXXXX)
TRACE="$DATA/trace.txt"
fails=0

pgrep -x Xvfb >/dev/null || (setsid nohup Xvfb :99 -screen 0 1400x900x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &)
sleep 0.5
pgrep -x openbox >/dev/null || (setsid nohup openbox >/tmp/openbox.log 2>&1 &)
pkill -x skanpro; sleep 0.4
python3 -I -m http.server "$PORT" --bind 127.0.0.1 --directory tools/ci/www >/dev/null 2>&1 &
server=$!
trap 'kill $server 2>/dev/null; pkill -x skanpro; pkill -x xlogo; xdotool keyup l 2>/dev/null' EXIT

start() { (setsid nohup ./target/debug/skanpro --data-dir "$DATA/profile" --trace "$TRACE" "$@" >"$DATA/log.txt" 2>&1 &); }
window() { xdotool search --name "SKANPro" | tail -1; }
title() { xdotool getwindowname "$(window)" 2>/dev/null; }
# The last "tabs" line of the trace: "<count> <active>".
tabs() { awk -F'\t' '$2 == "tabs" { last = $3 " " $5 } END { print last }' "$TRACE"; }
origin() { xwininfo -id "$(window)" | awk '/Absolute upper-left X/ { x = $NF } /Absolute upper-left Y/ { y = $NF } END { print x, y }'; }
size() { xwininfo -id "$(window)" | awk '/Width:/ { w = $NF } /Height:/ { h = $NF } END { print w, h }'; }
# Click a point given in the window's own coordinates.
click() { read -r ox oy < <(origin); xdotool mousemove $((ox + $1)) $((oy + $2)); sleep 0.25; xdotool click 1; sleep 0.25; }
# The pages put their controls 20 px in, 360 x 50, starting 20, 90, 160 and
# 230 px down; the page itself starts under the 44 px top bar.
page_button() { click 200 $((44 + 45 + 70 * $1)); }
# Keys go to whatever the pointer is over (an X11 habit): the empty part of
# the top bar for the browser itself, the page for the page.
over_bar() { read -r ox oy < <(origin); xdotool mousemove $((ox + 170)) $((oy + 22)); sleep 0.2; }
over_page() { read -r ox oy < <(origin); xdotool mousemove $((ox + 600)) $((oy + 400)); sleep 0.2; }
go() { over_bar; xdotool key ctrl+l; sleep 0.3; xdotool type --delay 8 "$1"; xdotool key Return; }
# wait_for SECONDS COMMAND...: until the command succeeds.
wait_for() { local n=$(($1 * 5)); shift; while ((n-- > 0)); do "$@" && return 0; sleep 0.2; done; return 1; }
title_is() { [[ "$(title)" == "$1" ]]; }
tabs_are() { [[ "$(tabs)" == "$1" ]]; }
# No key was taken for typed at the very moment the window got the keyboard.
# (A key still held after that repeats, and those repeats are typing.)
nothing_typed_on_focus() {
    awk -F'\t' '
        $2 == "window-focus" && $3 == "on" { at = $1; if (key != "" && at - key < 20) bad = 1 }
        $2 == "key" && $3 == "shell" { key = $1; if (at != "" && key - at < 20) bad = 1 }
        END { exit bad }' "$TRACE"
}
check() { # check NAME SECONDS COMMAND...
    local name=$1 seconds=$2; shift 2
    if wait_for "$seconds" "$@"; then echo "PASS  $name"; else echo "FAIL  $name   (title: $(title) | tabs: $(tabs))"; fails=$((fails + 1)); fi
}

start --window-size 1000x680
check "the window comes up" 15 grep -qs "window-shown" "$TRACE"
check "the new tab page loads" 15 grep -qs "load-finished.*newtab" "$TRACE"
check "starts at the size asked for" 2 test "$(size)" = "1000 680"

# A key that is already down when the window comes to the front (winit
# reports it as a press) was not typed in it.
(setsid nohup xlogo >/dev/null 2>&1 &)
sleep 0.8
xdotool windowactivate "$(xdotool search --class xlogo | tail -1)"; sleep 0.5
xdotool keydown l; sleep 0.2
xdotool windowactivate "$(window)"; sleep 0.3
xdotool keyup l; pkill -x xlogo; sleep 0.3
check "a key held down while the window comes to the front is not typed into it" 1 nothing_typed_on_focus

go "$SITE/opener.html"
check "an address typed into the bar loads" 10 title_is "Opener - SKANPro"

over_page; xdotool key ctrl+t
check "Ctrl+T inside a page opens a tab" 5 tabs_are "2 1"
# The new tab has the address bar ready; the key belongs there.
over_bar; xdotool key ctrl+w
check "Ctrl+W closes it" 5 tabs_are "1 0"

page_button 0
check "window.open opens a tab next to its page" 8 title_is "Popup - SKANPro"
check "... in front" 2 tabs_are "2 1"
page_button 0
check "window.close() closes that tab; the two pages could talk" 8 title_is "Opener: message ?from=open from the popup: true - SKANPro"
check "... and only that tab" 2 tabs_are "1 0"

page_button 2
check "a window that closes itself comes and goes" 10 title_is "Opener: message ?from=auto&autoclose=1 from the popup: true - SKANPro"
check "... leaving one tab" 5 tabs_are "1 0"

page_button 1
check "an empty window can be written into by its opener" 8 title_is "Filled in - SKANPro"
over_bar; xdotool key ctrl+w
check "... and closed" 5 tabs_are "1 0"

page_button 3
check "a target=_blank link opens a tab" 8 title_is "Popup - SKANPro"
over_bar; xdotool key ctrl+w
check "... which closes" 5 tabs_are "1 0"

go "$SITE/opener.html?nogesture"
check "a window nobody clicked for is refused" 10 title_is "Opener: timer returned null - SKANPro"
check "... and no tab appears" 2 tabs_are "1 0"

# The window's place and size come back.
xdotool windowmove "$(window)" 60 50; xdotool windowsize "$(window)" 900 600
sleep 3
pkill -x skanpro; sleep 1.5
: >"$TRACE"
start
check "restarts" 15 grep -qs "window-shown" "$TRACE"
check "the size comes back" 5 test "$(size)" = "900 600"
check "the place comes back" 5 grep -q '"x":60,"y":50' "$DATA/profile/session.json"
check "the tab comes back" 10 title_is "Opener: timer returned null - SKANPro"

echo "$fails failed. Trace and log are in $DATA"
exit "$fails"
