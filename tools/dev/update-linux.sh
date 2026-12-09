#!/bin/bash
# The installer and the updater (D-078), on Linux, end to end: a release is
# made of the program as it is built now, installed into a folder without a
# window, started; a newer release (the same program with 64 bytes more, so
# that the swap can be seen) is announced by a feed signed with a key of the
# test's own; the update button comes, is clicked, and the browser comes
# back from the new program with its tabs. Then the folder is removed.
#   tools/dev/update-linux.sh
# Prints PASS or FAIL per check and exits with the number of failures.
# Needs what tools/dev/smoke-linux.sh needs.
set -u
cd "$(dirname "$0")/../.."
export DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
cargo build -q -p skanpro || { echo "FAIL  the app builds"; exit 1; }
[ -f target/shield-pack/resources.json ] || tools/shield-pack/build.sh target/shield-pack >/dev/null || { echo "FAIL  Shield's data pack builds"; exit 1; }
PORT=8019
WORK=$(mktemp -d /tmp/skanpro-update.XXXXXX)
DIR="$WORK/installed/SKANPro"
TRACE="$WORK/trace.txt"
AFTER="$WORK/trace-after-update.txt"
fails=0

pgrep -x Xvfb >/dev/null || (setsid nohup Xvfb :99 -screen 0 1400x900x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &)
sleep 0.5
pgrep -x openbox >/dev/null || (setsid nohup openbox >/tmp/openbox.log 2>&1 &)
pkill -x skanpro; sleep 0.4

wait_for() { # wait_for SECONDS COMMAND...
    local until=$((SECONDS + $1)); shift
    until "$@" 2>/dev/null; do [ $SECONDS -ge $until ] && return 1; sleep 0.25; done
}
check() { # check NAME SECONDS COMMAND...
    local name=$1 seconds=$2; shift 2
    if wait_for "$seconds" "$@"; then echo "PASS  $name"; else echo "FAIL  $name"; fails=$((fails + 1)); fi
}
traced() { grep -qP "$2" "$1"; }

# The releases: the one installed, and the newer one the feed names.
mkdir -p "$WORK/www"
python3 -I tools/pack/make-setup.py target/debug/skanpro target/shield-pack "$WORK/SKANPro-Setup" >/dev/null
python3 -I tools/pack/make-setup.py target/debug/skanpro target/shield-pack "$WORK/www/SKANPro-Setup" --pad 64 >/dev/null
KEY=$(python3 -I tools/pack/sign-feed.py --new-key "$WORK/test.key")
python3 -I tools/pack/sign-feed.py --key "$WORK/test.key" --version 99.0.0 --release "$WORK/www/SKANPro-Setup" \
    --url "http://127.0.0.1:$PORT/SKANPro-Setup" --os linux --out "$WORK/www/latest.json" >/dev/null
python3 -I tools/ci/serve.py "$PORT" "$WORK/www" "$WORK/served.txt" >/dev/null 2>&1 &
server=$!
trap 'kill $server 2>/dev/null; pkill -x skanpro' EXIT

# ----- installing -----
chmod +x "$WORK/SKANPro-Setup"
"$WORK/SKANPro-Setup" --install-to "$DIR" --trace "$WORK/setup.txt"
check "the release installs into the folder given, without a window" 1 test -x "$DIR/skanpro" -a -f "$DIR/shield/resources.json" -a -f "$DIR/portable" -a -d "$DIR/data"
check "... with the program as it was built" 1 cmp -s target/debug/skanpro "$DIR/skanpro"
"$WORK/SKANPro-Setup" --install-to "relative/SKANPro" 2>/dev/null
check "... and refuses a folder that is not a whole path" 1 test ! -e relative

# ----- the update -----
(cd "$WORK" && setsid nohup "$DIR/skanpro" --update-feed "http://127.0.0.1:$PORT/latest.json" --update-key "$KEY" --trace "$TRACE" \
    --no-updates --window-size 1000x680 "http://127.0.0.1:$PORT/latest.json" "http://127.0.0.1:$PORT/" >"$WORK/log.txt" 2>&1 &)
check "the installed program keeps its profile beside it" 20 test -f "$DIR/data/session.json" -o -d "$DIR/data/webview"
check "a newer release is found, fetched, checked and made ready" 40 traced "$TRACE" '\tupdate-ready\t99\.0\.0$'
check "... from the test's feed and nowhere else" 1 traced "$WORK/served.txt" 'GET /SKANPro-Setup\t200'
check "... and the update button comes into the top bar" 5 traced "$TRACE" '\ttop\t.*"update":\['
button=$(awk -F'\t' '$2 == "top" { last = $3 } END { print last }' "$TRACE" | python3 -I -c 'import json, sys
top = json.load(sys.stdin)
x, y, w, h = top["parts"]["update"]
print(round((x + w / 2) * top["scale"]), round((y + h / 2) * top["scale"]))')
window=$(xdotool search --name "SKANPro" | tail -1)
read -r ox oy < <(xwininfo -id "$window" | awk '/Absolute upper-left X/ { x = $NF } /Absolute upper-left Y/ { y = $NF } END { print x, y }')
read -r bx by <<<"$button"
xdotool mousemove $((ox + bx)) $((oy + by)); sleep 0.3; xdotool click 1
check "a click on it puts the new program in place" 10 traced "$TRACE" '\tupdate-applied\t99\.0\.0\t'
check "... the browser closes and the new program starts after it" 30 traced "$AFTER" '\twaited-for-old\t'
check "... which finishes the update" 10 traced "$AFTER" '\tupdated\t'
check "... and opens the same two tabs again" 20 traced "$AFTER" '\ttabs\t2\t'
check "the program in the folder is the new one" 1 test "$(stat -c %s "$DIR/skanpro")" -eq $(($(stat -c %s target/debug/skanpro) + 64))
# (The new program, given the test's feed too, may be fetching 99.0.0 again.)
check "... and nothing of the old one is left" 5 bash -c "! ls '$DIR/update' 2>/dev/null | grep -qE '^(old-|pending\$)'"
echo "      (trace of the update: $(grep -P '\t(update|waited|updated)' "$TRACE" "$AFTER" | cut -f2- | tr '\n' ';'))"

# ----- removing -----
pkill -x skanpro; sleep 1.5
"$DIR/skanpro" --uninstall --quiet --remove-data --trace "$WORK/uninstall.txt"
check "removing takes the program, the pack and, when asked, the data" 15 test ! -e "$DIR"

echo "$fails failed (work folder: $WORK)"
exit "$fails"
