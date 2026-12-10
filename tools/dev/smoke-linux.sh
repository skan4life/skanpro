#!/bin/bash
# Build the app and drive it through the things a unit test cannot reach: typing
# an address, shortcuts pressed inside a page, windows that pages open and
# close, the window's place coming back after a restart, what Shield does
# inside pages.
#   tools/dev/smoke-linux.sh
# Prints PASS or FAIL per check and exits with the number of failures. The
# pages it uses are in tools/ci/www (the Windows smoke test uses the same).
# Needs Xvfb, openbox, xdotool, xwininfo, xlogo and python3, and Shield's data
# pack in target/shield-pack (built here if it is missing; that needs node,
# git and the network).
set -u
cd "$(dirname "$0")/../.."
export DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
# What is tested is the code as it is now, never a build left over from before.
cargo build -q -p skanpro || { echo "FAIL  the app builds"; exit 1; }
[ -f target/shield-pack/resources.json ] || tools/shield-pack/build.sh target/shield-pack >/dev/null || { echo "FAIL  Shield's data pack builds"; exit 1; }
PORT=8017
SITE="http://127.0.0.1:$PORT"
# More sites for Shield, which the lists do not treat specially.
SITE2="http://127.0.0.2:$PORT"
SITE3="http://127.0.0.3:$PORT"
DATA=$(mktemp -d /tmp/skanpro-smoke.XXXXXX)
TRACE="$DATA/trace.txt"
APP="$PWD/target/debug/skanpro"
# Where the app is started, and where downloads go (the settings name it as
# the folder for downloads, below).
KEPT="$DATA/kept"
mkdir -p "$KEPT"
fails=0
kept=0

pgrep -x Xvfb >/dev/null || (setsid nohup Xvfb :99 -screen 0 1400x900x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &)
sleep 0.5
pgrep -x openbox >/dev/null || (setsid nohup openbox >/tmp/openbox.log 2>&1 &)
pkill -x skanpro; sleep 0.4
python3 -I tools/ci/serve.py "$PORT" tools/ci/www >/dev/null 2>&1 &
server=$!
# The filters the Shield checks rely on, as the person's own filters.
mkdir -p "$DATA/profile/shield" && cp tools/ci/shield-user.txt "$DATA/profile/shield/user.txt"
trap 'kill $server 2>/dev/null; pkill -x skanpro; pkill -x xlogo; xdotool keyup l keyup ctrl keyup shift 2>/dev/null' EXIT

# Never with the network: the lists are the ones in the data pack.
start() { (cd "$KEPT" && setsid nohup "$APP" --data-dir "$DATA/profile" --trace "$TRACE" --no-updates "$@" >"$DATA/log.txt" 2>&1 &); }
# Each start writes its trace anew: the one before is kept beside it, numbered,
# so that a failure can be read up afterwards whichever start it happened in.
restart() { pkill -x skanpro; sleep 1.5; kept=$((kept + 1)); cp "$TRACE" "$DATA/trace-$kept.txt"; : >"$TRACE"; start "$@"; }
# Change the saved settings while the app is not running: setting VALUE (JSON).
# (The file is only there once a setting has been changed; what it leaves
# out has its default.)
setting() { python3 -I -c 'import json, os, sys
path = sys.argv[1]
settings = json.load(open(path)) if os.path.exists(path) else {}
node = settings
keys = sys.argv[2].split(".")
for key in keys[:-1]:
    node = node.setdefault(key, {})
node[keys[-1]] = json.loads(sys.argv[3])
json.dump(settings, open(path, "w"))' "$DATA/profile/settings.json" "$1" "$2"; }
window() { xdotool search --name "SKANPro" | tail -1; }
title() { xdotool getwindowname "$(window)" 2>/dev/null; }
# The last "tabs" line of the trace: "<count> <active>".
tabs() { awk -F'\t' '$2 == "tabs" { last = $3 " " $5 } END { print last }' "$TRACE"; }
# What X says about the browser's window: about [OPTION]. Nothing when the
# browser is gone. (Asked about no window at all, xwininfo waits for a click
# on one: the test then stands still for ever, and stopped by hand it leaves
# that wait behind, which takes the first click of the next run.)
about() { local id; id=$(window); [ -n "$id" ] && xwininfo "$@" -id "$id"; }
origin() { about | awk '/Absolute upper-left X/ { x = $NF } /Absolute upper-left Y/ { y = $NF } END { print x, y }'; }
size() { about | awk '/Width:/ { w = $NF } /Height:/ { h = $NF } END { print w, h }'; }
# Click a point given in the window's own coordinates.
click() { read -r ox oy < <(origin); xdotool mousemove $((ox + $1)) $((oy + $2)); sleep 0.25; xdotool click 1; sleep 0.25; }
# The pages put their controls 20 px in, 360 x 50, the first 20 px down and
# one every 70 px from there; the page itself starts under the 38 px top bar.
page_button() { click 200 $((38 + 45 + 70 * $1)); }
# page_click CONTROL BUTTON [KEY...]: one of those controls, clicked with that
# button of the mouse (1 the left, 2 the middle one) while the keys are held.
page_click() {
    local control=$1 button=$2 key; shift 2
    read -r ox oy < <(origin); xdotool mousemove $((ox + 200)) $((oy + 38 + 45 + 70 * control)); sleep 0.25
    for key in "$@"; do xdotool keydown "$key"; done; sleep 0.1
    xdotool click "$button"; sleep 0.1
    for key in "$@"; do xdotool keyup "$key"; done; sleep 0.25
}
# Keys go to whatever the pointer is over (an X11 habit): the empty part of
# the top bar for the browser itself, the page for the page.
over_bar() { read -r ox oy < <(origin); xdotool mousemove $((ox + 170)) $((oy + 22)); sleep 0.2; }
over_page() { read -r ox oy < <(origin); xdotool mousemove $((ox + 600)) $((oy + 400)); sleep 0.2; }
go() { over_bar; xdotool key ctrl+l; sleep 0.3; xdotool type --delay 8 "$1"; xdotool key Return; }
# wait_for SECONDS COMMAND...: until the command succeeds.
wait_for() { local n=$(($1 * 5)); shift; while ((n-- > 0)); do "$@" && return 0; sleep 0.2; done; return 1; }
# Close every tab but the first, the last one first. (Never the only tab:
# closing that closes the browser.)
close_extra() {
    local n=8
    while [[ "$(tabs)" != "1 "* ]] && ((n-- > 0)); do over_bar; xdotool key ctrl+9; sleep 0.3; xdotool key ctrl+w; sleep 0.5; done
}
title_is() { [[ "$(title)" == "$1" ]]; }
# How many pages are on the screen. (Every page's view is a window of its own
# inside the browser's; the ones of the tabs behind are not shown.)
views_shown() {
    local id n=0
    for id in $(about -children | awk '$1 ~ /^0x/ { print $1 }'); do
        xwininfo -id "$id" | grep -q "Map State: IsViewable" && n=$((n + 1))
    done
    echo "$n"
}
one_view_shown() { [ "$(views_shown)" = 1 ]; }
title_begins() { [[ "$(title)" == "$1"* ]]; }
# What shield.html found (it says so in its title), as far as given.
shield_is() { [[ "$(title)" == "Shield: $1"* ]]; }
tabs_are() { [[ "$(tabs)" == "$1" ]]; }
# No key was taken for typed at the very moment the window got the keyboard.
# (A key still held after that repeats, and those repeats are typing.)
nothing_typed_on_focus() {
    awk -F'\t' '
        $2 == "window-focus" && $3 == "on" { at = $1; if (key != "" && at - key < 20) bad = 1 }
        $2 == "key" && $3 == "shell" { key = $1; if (at != "" && key - at < 20) bad = 1 }
        END { exit bad }' "$TRACE"
}
# The middle of a part of the top bar ("menu", "shield", ...), as last drawn.
part() { python3 -I -c 'import json, sys
last = None
for line in open(sys.argv[1], encoding="utf-8"):
    fields = line.rstrip("\n").split("\t")
    if len(fields) > 2 and fields[1] == "top":
        last = fields[2]
x, y, w, h = json.loads(last)["parts"][sys.argv[2]]
print(int(x + w / 2), int(y + h / 2))' "$TRACE" "$1"; }
# The middle of a tab in the dock, counted from 0, once the tabs have come to
# rest: the app says "moving" from the moment they have somewhere else to go,
# and where they are when they have arrived.
tab_at() { python3 -I -c 'import json, sys, time
want, until = int(sys.argv[2]), time.time() + 8
while True:
    last = None
    for line in open(sys.argv[1], encoding="utf-8"):
        fields = line.rstrip("\n").split("\t")
        if len(fields) > 2 and fields[1] == "dock":
            last = fields[2]
    try:
        tiles = json.loads(last) if last and last != "moving" else []
    except ValueError:  # a line the app is still writing
        tiles = []
    if len(tiles) > want:
        x, y, w, h = tiles[want]
        print(int(x + w / 2), int(y + h / 2))
        break
    if time.time() > until:
        sys.exit("tab %d never came to rest in the dock (last said: %s)" % (want, last))
    time.sleep(0.1)' "$TRACE" "$1"; }
# The last menu the app put up, "<which>: <its lines>", and how many it has
# closed so far.
menu() { awk -F'\t' '$2 == "menu" { last = $3 ": " $4 } END { print last }' "$TRACE"; }
menu_is() { [[ "$(menu)" == "$1" ]]; }
menu_like() { [[ "$(menu)" =~ $1 ]]; }
closed() { grep -cP '\tmenu-closed\t' "$TRACE"; }
# open_menu BUTTON X Y: click there (1 the left button, 3 the right one).
open_menu() {
    [ $# -eq 3 ] || { echo "FAIL  (there was no place to click for a menu)"; fails=$((fails + 1)); return; }
    read -r ox oy < <(origin); xdotool mousemove $((ox + $2)) $((oy + $3)); sleep 0.3; xdotool click "$1"; sleep 0.6
}
# pick KEYS...: press them in the menu that is up, and wait until it is gone.
pick() { local before; before=$(closed); xdotool key --delay 120 "$@"; wait_for 4 bash -c "[ \$(grep -cP '\tmenu-closed\t' '$TRACE') -gt $before ]"; sleep 0.3; }
check() { # check NAME SECONDS COMMAND...
    local name=$1 seconds=$2; shift 2
    if wait_for "$seconds" "$@"; then echo "PASS  $name"; else echo "FAIL  $name   (title: $(title) | tabs: $(tabs))"; fails=$((fails + 1)); fi
}

# Downloads go to a folder of the test's own, chosen as a person chooses
# one in the settings (this machine has no Downloads folder of its own).
setting downloads.folder "\"$KEPT\""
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

# An address that turns out to be a file to keep, not a page: the engine
# keeps the file and stays where it was. So does the tab, under its name.
finished=$(grep -c "load-finished" "$TRACE")
go "$SITE/download"
check "an address that is a file to keep ends without a new page" 8 bash -c "[ \$(grep -c load-finished '$TRACE') -gt $finished ]"
check "... the file is kept, in the folder chosen for downloads" 5 test -s "$KEPT/skanpro-download-test.txt"
check "... and the browser follows it from start to end" 5 bash -c "grep -qP '\tdownload-started\t' '$TRACE' && grep -qP '\tdownload-done\t' '$TRACE'"
check "... and the tab still shows the page it was on, under its name" 3 title_is "Opener - SKANPro"

# The mini player (D-063): this engine has no window for it, and says so.
over_bar; xdotool key alt+p
check "Alt+P asks the page for the mini player, and this engine answers that it has none" 5 grep -qsP '\tmini\t0\topen\tunsupported$' "$TRACE"

over_page; xdotool key ctrl+t
check "Ctrl+T inside a page opens a tab" 5 tabs_are "2 1"
# (The new tab's search box has the keyboard, D-130; the key goes to the bar.)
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

# Tabs opened behind the page: the middle button, or Ctrl with a click.
# Shift with either brings the tab to the front. (Here only with links that
# ask for a tab of their own. WebKitGTK follows a plain link in place
# whichever button clicked it and leaves the rest to the application; the
# Windows smoke test clicks plain links as well.)
page_click 3 2
check "a link clicked with the middle button opens its tab behind the page" 8 tabs_are "2 0"
check "... which stays in front" 2 title_begins "Opener"
check "... with nothing put over it" 3 one_view_shown
page_click 5 1 ctrl
check "Ctrl with a click opens the next one behind as well" 8 tabs_are "3 0"
over_bar; xdotool key ctrl+2
check "... in the order they were clicked: the first beside the page" 5 title_is "Popup - SKANPro"
over_bar; xdotool key ctrl+3
check "... then the second" 5 title_is "Other - SKANPro"
close_extra
check "(both closed)" 5 tabs_are "1 0"
page_click 3 1 ctrl shift
check "Shift with them brings the tab to the front" 8 tabs_are "2 1"
close_extra
check "(closed)" 5 tabs_are "1 0"
page_click 0 1 ctrl
check "a window that a script opens for a click with Ctrl goes behind too" 8 tabs_are "2 0"
check "... and the two pages can talk all the same" 8 title_is "Opener: message ?from=open from the popup: true - SKANPro"
close_extra
check "(closed)" 5 tabs_are "1 0"

# A page that starts sound when it opens, the way a video site starts its
# video. On Windows the browser lets YouTube do that (web.rs, SOUND_SITES);
# this engine has one answer for every site, and it stays no.
go "$SITE/sound.html"
check "a page nobody clicked on may not start sound" 10 title_is "Sound on 127.0.0.1: refused, later refused - SKANPro"

go "$SITE/opener.html?nogesture"
check "a window nobody clicked for is refused" 10 title_is "Opener: timer returned null - SKANPro"
check "... and no tab appears" 2 tabs_are "1 0"

# The window's place and size come back.
xdotool windowmove "$(window)" 60 50; xdotool windowsize "$(window)" 900 600
sleep 3
restart
check "restarts" 15 grep -qs "window-shown" "$TRACE"
check "the size comes back" 5 test "$(size)" = "900 600"
check "the place comes back" 5 grep -q '"x":60,"y":50' "$DATA/profile/session.json"
# The tabs of the last time do not come back by themselves (D-140): one new
# tab, and the one before waits behind Ctrl+Shift+T.
check "the tab of the last time stays closed" 10 tabs_are "1 0"
sleep 1; over_bar; xdotool key ctrl+shift+t
check "... and Ctrl+Shift+T brings it back" 10 title_is "Opener: timer returned null - SKANPro"
# What follows counts on the tabs of each start being there at the next,
# as a person who turned "Reopen my tabs at startup" on has them.
setting reopen_tabs true

# ----- Shield, as far as it goes on Linux: what it does inside pages. -----
# (WebKitGTK does not show us what a page loads, so nothing is kept from
# loading here; the Windows smoke test checks that.)
FILTERED="start=true site=hidden generic=hidden late=hidden plain=shown blank=true frame=start/hidden"
UNTOUCHED="start=false site=shown generic=shown late=shown plain=shown blank=false frame=late/shown"
restart "$SITE2/shield.html"
check "Shield has its engine, from the lists that came with the program" 20 grep -qsP "shield-ready\t[\d.]+\t\d\d+\t0$" "$TRACE"
check "a site's first page is filtered: scriptlet before the page's own script, rules for the site, general rules, an empty frame, a frame from another site" 20 shield_is "$FILTERED"
go "$SITE3/shield.html"
check "... and so is the next site in the same tab" 20 shield_is "$FILTERED"
# By a link in a page, to a site this tab has not been to. (The page's
# other way, a window of its own, is only checked on Windows: WebKitGTK
# gives a page and the windows it opens one set of scripts and one channel
# to the app between them, and loads the new window before it has heard
# of a script for it.)
go "$SITE2/shield-opener.html"
check "the page with the ways to shield.html loads" 10 title_is "Shield opener - SKANPro"
page_button 1
check "... and a page reached by a link" 20 shield_is "$FILTERED"
# One site with several hosts: names that end in .localhost are this
# machine, and the lists' exception for local addresses does not cover them.
SITEA="http://a.shield.localhost:$PORT"
go "$SITEA/shield.html"
check "a page on a named host is filtered" 20 shield_is "$FILTERED"
# A cookie box of a kind the consent engine knows: answered "accept all" by
# itself (D-143), with only that box's rule brought into the page.
if [ -f target/shield-pack/consent/engine.js ]; then
  go "$SITE2/consent.html"
  check "a cookie box is answered with 'accept all' by itself" 10 title_is "Consent: accepted - SKANPro"
  check "... by the rule of that box alone" 3 grep -qsP "\tconsent-engine\t1\t\d+$" "$TRACE"
else
  echo "note: the data pack in target/shield-pack has no consent/ (it is older than D-143): tools/shield-pack/build.sh target/shield-pack"
fi
go "$SITEA/shield-opener.html"
check "the page with the ways to shield.html loads there" 10 title_is "Shield opener - SKANPro"
page_button 2
check "... and a page reached by a link to another host of the same site" 20 shield_is "$FILTERED"
go "$SITE/shield.html"
check "the lists' own exception holds: no general rules on a local address, and none of our test rules either" 20 shield_is "start=false site=shown generic=shown late=shown plain=shown blank=false frame=start/hidden"

# WebKitGTK does not say whether it is the tab or a frame in it that sets
# off somewhere, so what a paused site means for frames (none of a paused
# page's frames are touched; the paused site as a frame elsewhere is) is
# only right on Windows. Here the frame is not looked at.
setting shield.allowlist '["127.0.0.2"]'
restart "$SITE2/shield.html"
check "a paused site is left alone" 20 shield_is "${UNTOUCHED% frame=*}"
go "$SITE3/shield.html"
check "... while other sites are filtered" 20 shield_is "${FILTERED% frame=*}"

# ----- the three menus -----
# (GTK shows them here; what is in them and what they do is the same code
# on every system.)
# The tabs of the starts before are still there: the page being looked at
# is the last of them.
read -r count page < <(tabs)
open_menu 1 $(part menu)
check "the menu button puts up the main menu, with nothing to reopen yet" 3 menu_is "main: Thẻ mới | Cửa sổ ẩn danh mới | (Mở lại thẻ vừa đóng) | - | Lịch sử | Tải xuống | Ghim trang này | Luôn hiện lối tắt đã ghim | Mật khẩu | - | (Video thu nhỏ) | - | SKANFkinAD (chặn quảng cáo) | Quản lý tác vụ | Cài đặt | Gửi góp ý | - | Thoát SKANPro"
pick Down Return
check "... and its first line opens a tab" 5 tabs_are "$((count + 1)) $count"
open_menu 3 $(tab_at "$page")
check "a right click on a tab puts up that tab's menu" 3 menu_is "tab $page: Tải lại | Nhân đôi thẻ | - | Đóng thẻ | Đóng các thẻ khác"
check "... without switching to it" 1 tabs_are "$((count + 1)) $count"
pick Up Return
check "... and its last line closes the other tabs" 5 tabs_are "1 0"
check "... leaving the tab that was clicked" 5 shield_is "${FILTERED% frame=*}"
open_menu 3 $(tab_at 0)
check "a lone tab has no others to close" 3 menu_is "tab 0: Tải lại | Nhân đôi thẻ | - | Đóng thẻ | (Đóng các thẻ khác)"
pick Down Down Return
check "Duplicate opens the same page in a tab beside it, in front" 5 tabs_are "2 1"
check "... filtered like the first" 20 shield_is "${FILTERED% frame=*}"
open_menu 3 $(tab_at 1)
check "(the second tab's menu)" 3 menu_like '^tab 1: '
pick Down Down Down Return
check "Close tab closes the tab that was clicked" 5 tabs_are "1 0"
open_menu 1 $(part menu)
check "now the main menu can reopen a tab" 3 menu_is "main: Thẻ mới | Cửa sổ ẩn danh mới | Mở lại thẻ vừa đóng | - | Lịch sử | Tải xuống | Ghim trang này | Luôn hiện lối tắt đã ghim | Mật khẩu | - | (Video thu nhỏ) | - | SKANFkinAD (chặn quảng cáo) | Quản lý tác vụ | Cài đặt | Gửi góp ý | - | Thoát SKANPro"
pick Down Down Down Return
check "... and does" 5 tabs_are "2 1"
over_bar; xdotool key ctrl+w
check "(closed again)" 5 tabs_are "1 0"
open_menu 1 $(part shield)
# (How many: nothing is counted here, where the engine does not let Shield
# keep requests out; on Windows the count is checked against the top bar's.)
check "the shield's menu says how much it kept out and offers to pause the site" 3 menu_like '^shield: \(Đã chặn [0-9]+ trên trang này\) \| Tạm tắt SKANFkinAD trên trang này \| - \| Mở SKANFkinAD$'
pick Down Return
check "... which leaves the page alone at once" 20 shield_is "${UNTOUCHED% frame=*}"
open_menu 1 $(part shield)
check "on a paused site the menu offers the way back, and no count" 3 menu_is "shield: Bật lại SKANFkinAD cho trang này | - | Mở SKANFkinAD"
pick Down Return
check "... which filters the page again" 20 shield_is "${FILTERED% frame=*}"
open_menu 1 $(part shield)
pick Up Return
check "Open Shield opens the settings in a tab" 8 title_is "Cài đặt - SKANPro"
check "... in front" 2 tabs_are "2 1"
open_menu 1 $(part shield)
check "on one of the browser's own pages the shield's menu has only the way in" 3 menu_is "shield: Mở SKANFkinAD"
pick Escape
check "Escape closes a menu and nothing happens" 2 tabs_are "2 1"
over_bar; xdotool key ctrl+w
check "(the settings closed)" 5 tabs_are "1 0"

setting shield.allowlist '[]'
setting shield.enabled false
restart "$SITE2/shield.html"
check "with Shield turned off nothing is touched" 20 shield_is "$UNTOUCHED"
check "... and no engine is built" 1 bash -c "! grep -qs shield-ready '$TRACE'"

# A tab out of sight naps after a few seconds (D-086; here 2), if its page
# keeps the processor busy: the engine is asked to freeze it. WebKitGTK
# cannot say which process serves which page, so here quiet pages are let
# nap too (--nap-quiet), and it has no way to freeze one, and says so; the
# app asks again only a minute later, and nothing else happens to the page.
# Coming back to the tab is timed.
restart --freeze-after 2 --nap-quiet "$SITE/long.html"
check "(a page in a tab)" 15 title_is "Long - SKANPro"
read -r count front < <(tabs)
over_bar; xdotool key ctrl+t
check "(another tab in front of it)" 5 tabs_are "$((count + 1)) $count"
check "a tab out of sight is asked to nap" 8 grep -qP "\ttab-frozen\t$front\tno\$" "$TRACE"
sleep 4
check "... once: the engine that cannot is not asked again at once" 1 bash -c "[ \$(grep -cP '\ttab-frozen\t' '$TRACE') -eq 1 ]"
xdotool key "ctrl+$((front + 1))"
check "coming back to it is timed, from the press to its page drawn" 5 grep -qP "\ttab-back\t$front\t[0-9]+\tawake\$" "$TRACE"
# Pages that would stop doing what the person counts on stay awake: one
# that sends a file in pieces says so as it sends, and one that counts in
# its title is seen to, once it has been out of sight a few seconds.
go "$SITE/upload.html"
check "a page sending a file in pieces is kept awake" 10 grep -qP "\ttab-live\t$front\tupload\$" "$TRACE"
check "... and sends them all" 30 title_is "Upload 10 - SKANPro"
xdotool key "ctrl+$((count + 1))"
go "$SITE/timer.html"
check "(a timer in the other tab)" 10 title_begins "Timer "
xdotool key "ctrl+$((front + 1))"
check "a timer counting in its title out of sight is kept awake" 10 grep -qP "\ttab-live\t$count\ttitle\$" "$TRACE"

# The new tab page's picture (D-081): the day's, from a feed on this
# computer that stands in for Bing's. It is asked for once chosen; after a
# restart the kept one shows at once, and the feed is not asked again so
# soon (every six hours).
setting wallpaper '"daily"'
setting reopen_tabs false
restart --wallpaper-feed "$SITE/wallpaper/feed"
check "the day's picture is fetched once it is chosen" 15 grep -qP '\twallpaper-daily\t20261208\t57834$' "$TRACE"
check "... and the new tab page draws it" 10 grep -qP '\twallpaper-drawn\t1920$' "$TRACE"
restart --wallpaper-feed "$SITE/wallpaper/feed"
check "after a restart the kept picture is drawn at once" 15 grep -qP '\twallpaper-drawn\t1920$' "$TRACE"
sleep 5
check "... and the feed is not asked again so soon" 1 bash -c "! grep -qP '\twallpaper-(daily|same|failed)\t' '$TRACE'"
# A site's big icon, for its tile on the new tab page (D-131): the page
# names a 180 px apple-touch-icon, kept at 64 px.
go "http://localhost:$PORT/icons.html"
check "a site's big icon is fetched and kept, 64 px square" 10 grep -qP '\tsite-icon\t64x64$' "$TRACE"
setting wallpaper '"off"'

# A pinned shortcut of the site in front presses the page's own link to it
# (D-200): www/spa.html changes pages itself, as YouTube does, and counts
# in its title the times its document was loaded. Without such a link the
# address is loaded as before.
press_pin0() { over_bar; sleep 0.8; local at; at=$(part pin0) || return; read -r px py <<<"$at"; click "$px" "$py"; }
go "$SITE/spa.html"
check "(a site that changes pages itself)" 10 title_begins "SPA: home"
over_page; xdotool key ctrl+d
check "(pinned)" 3 grep -qsP '\tpin\tadded\t0\t1$' "$TRACE"
go "$SITE/spa.html?p=two"
check "(its second page)" 10 title_begins "SPA: two"
spa_loads=$(title | sed -n 's/.*(loads \([0-9]*\)).*/\1/p'); finished=$(grep -c load-finished "$TRACE")
press_pin0
check "a pin of the site in front presses the page's own link to it" 5 grep -qsP '\tpin-link\ttaken$' "$TRACE"
check "... and the site shows the pinned page without loading its document again" 5 title_begins "SPA: home (loads $spa_loads)"
check "... nor does the app load it after all" 5 bash -c "grep -qsP '\tpin-link\tshown$' '$TRACE' && [ \$(grep -c load-finished '$TRACE') -eq $finished ]"
go "$SITE/bf-b.html"
check "(a page of the same site with no link to the pinned one)" 10 title_begins "Back and forward: B"
press_pin0
check "a pin whose page has no link to it loads its address, as before" 10 bash -c "grep -qsP '\tpin-link\tnone$' '$TRACE' && grep -qsP '\tload-finished\t$SITE/spa.html$' '$TRACE'"
over_page; xdotool key ctrl+d
check "(unpinned)" 3 grep -qsP '\tpin\tremoved\t0\t0$' "$TRACE"

# A page the engine kept whole on the way back (WebKitGTK keeps such
# pages by itself; WebView2's cache stays off, D-097) asks its site for
# nothing and runs nothing again:
# page.js says so, and what the app knew of the page comes back with it
# (D-096). Here that is a count of nothing: this engine shows us no
# request to keep out, the Windows smoke test checks the count.
go "$SITE2/bf-kept.html"
check "(a page to come back to)" 10 title_begins "Kept: shown - "
go "$SITE2/bf-b.html"
check "(the next page)" 10 title_begins "Back and forward: B"
sleep 0.5; read -r bx by < <(part back); click "$bx" "$by"
check "Back shows the page before as it was left, kept by the engine" 10 title_begins "Kept: shown (kept)"
check "... and the app gives it back what it knew of it" 5 grep -qsP '\tpage-kept\t0\t0$' "$TRACE"

# The feedback corner (D-190): Alt+Shift+I over a page opens it in a tab;
# what is typed goes into its box, Ctrl+Enter sends it to serve.py's
# stand-in for the relay, which says what it held. (This engine gives no
# picture of the page, so none is offered here; the Windows run takes one.)
restart --feedback-to "$SITE/feedback"
check "(started for the feedback corner)" 15 grep -qs "load-finished.*newtab" "$TRACE"
go "$SITE/opener.html"
check "(a page to give feedback on)" 10 title_is "Opener - SKANPro"
over_bar; xdotool key alt+shift+i
check "Alt+Shift+I opens the feedback corner in a tab" 10 title_is "Góp ý - SKANPro"
check "... in front of the page" 2 tabs_are "2 1"
sleep 1; over_page
words="Smoke feedback $RANDOM"
xdotool type --delay 12 "$words"; sleep 0.3; xdotool key ctrl+Return
check "what is typed there goes, with Ctrl+Enter" 15 grep -qP '\tfeedback\tsent\t0\tdelivered$' "$TRACE"
check "... and the relay got the words and the line about the system" 3 bash -c "curl -s --noproxy '*' '$SITE/feedback/last' | python3 -I -c 'import json, sys; d = json.load(sys.stdin); sys.exit(not (d[\"words\"] == ${#words} and d[\"system\"] and d[\"pictures\"] == [] and d[\"agent\"] == \"feedback\"))'"
check "... and never into the trace" 1 bash -c "! grep -qF '$words' '$TRACE'"
over_bar; xdotool key ctrl+w
check "(the corner closed)" 5 tabs_are "1 0"

echo "$fails failed. Trace and log are in $DATA"
exit "$fails"
