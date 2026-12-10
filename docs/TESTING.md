# Testing

## Every change
```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo clippy -p skanpro --target x86_64-pc-windows-gnu    # Windows glue
tools/dev/check-macos.sh clippy                           # macOS glue
tools/dev/smoke-linux.sh                                  # the app itself, about a minute
python3 tools/dev/check-ps.py tools/pc/*.ps1 tools/ci/*.ps1   # after a change to a PowerShell script
tools/dev/mini-e2e.sh                                     # after a change to assets/scripts/*.js, 10 s
```
Pure logic (settings, i18n, omnibox, tab strip, dock layout, springs,
history, session, the filter engine's wrapper, Shield's bookkeeping in the
app, who waits for which script, which service workers have been starting
for too long, what two starts of the program say to each other, which
click opens a tab behind, the mini player's rules) is unit-tested in its
own crate: 194 tests today (64 app, 76 core, 38 shield, 16 UI; one more
is ignored).
After a change to anything Shield puts into pages, also run
`tools/dev/shield-e2e.sh` (below).

`tools/dev/mini-e2e.sh` runs the mini player's script
(`assets/scripts/mini.js`) and the page script (`assets/scripts/page.js`)
in a real Chromium (Playwright): 114 checks, about 25 s, no network. It
asks as the browser asks, through the DevTools protocol's
`Runtime.evaluate` with `userGesture: true`, and checks that without it
the engine refuses. A trap it had to step around: Playwright's own
`page.evaluate`, `waitForFunction` and the replies of `exposeBinding` run
as a click would and lend the page user activation for about 5 s, which
once made "refused without a click" read "opened". So the harness waits
for the page over the DevTools protocol without a gesture, and the page's
messages to the browser stay in the page (`window.__said`).

A test that has never failed proves little. When a test is written after
the code, break the code on purpose, once for every claim the test makes,
and see the test fail before trusting it.

The Windows line needs the `x86_64-pc-windows-gnu` target and mingw-w64; it
produces a working `skanpro.exe` with `cargo build`. The macOS line only
type-checks: `tools/dev/fakecc.sh` stands in for the Apple C compiler that a
Linux machine does not have, so nothing is linked.

## UI snapshots
`skanpro-ui` renders the whole shell into a pixmap without a window.
`cargo test -p skanpro-ui -- snapshot` writes PNGs to `target/snapshots/`.
Look at them after any change to drawing code: light and dark, the three dock
sizes, compact, many tabs, long titles, Vietnamese text.

## Running the real app in the container (Linux, X11)
```
tools/dev/run-linux.sh [profile-dir] [addresses...]
```
starts Xvfb (`:99`, 1400x900) and openbox if they are not running, launches
the debug build with `--window-size 1200x760` and writes a screenshot to
`/tmp/skanpro-shot.png`. Drive it with `xdotool` (`DISPLAY=:99`) and take
more screenshots with `import -window root file.png`.

Things to know:
- Most of the public web is not reachable from the container. Serve test
  pages locally: `cd /tmp/www && python3 -I -m http.server 8000 --bind 127.0.0.1`.
- On X11 key presses go to the child window under the pointer, whatever
  has focus. Move the pointer over the top bar before typing into the
  address bar, and over the page before typing into the page.
- After a layout change (a scrollbar appearing, the dock re-flowing) take a
  new screenshot before clicking again; old coordinates miss.
- App flags: `--data-dir <dir>` (profile folder), `--window-size WxH`,
  `--trace <file>` (below), anything else is an address to open.

## The smoke test in the container
```
tools/dev/smoke-linux.sh
```
builds the debug binary (always: a binary left over from before the change
passes everything and proves nothing) and uses it the way a person would
(xdotool under Xvfb): types an address, presses shortcuts inside a page,
lets pages open and close windows, restarts and checks that the window and
the tabs come back. One PASS or FAIL line per check; the exit code is the
number of failures. Run it after any change to `app.rs`, `web.rs` or
`platform/`. It serves the pages in `tools/ci/www` itself (port 8017).

Its last line names the folder with what the run left behind. Every start
of the app writes its trace anew, so the script keeps the trace of each
start before the last as `trace-1.txt`, `trace-2.txt`, ... beside
`trace.txt`: a failure can be read up whichever start it happened in. The
app is started in a folder of its own there (`kept/`), because a machine
like the container has no Downloads folder and the engine then keeps a
file that a page hands over in the folder the app was started in.

The three menus are GTK's here. The script opens them with the pointer (a
click on the button, a right click on a tab), reads what the app says it
put up (`menu` in the trace) and picks lines with the keys. Where a tab is
in the dock it takes from the trace's `dock` line, and waits for the tabs
to have come to rest first (below). Nothing is counted as kept out on
Linux, so the shield's menu says 0 there; the number is checked on
Windows.

On X11 a key goes to the window under the pointer when that window is
inside the one with the keyboard, so there the page gets the keys whenever
the pointer is over it, whatever the app asked for. The script moves the
pointer over the top bar or over the page before it presses a key
(`over_bar`, `over_page`). Windows and macOS do not work like that; who
really has the keyboard is checked on Windows.

Tabs that open behind the page (D-062): `page_click CONTROL BUTTON
[KEY...]` clicks one of a test page's controls with the left (1) or the
middle button (2) while keys are held. The script clicks a link that asks
for a tab with the middle button, another with Ctrl, looks at the order
of the two tabs, clicks with Ctrl and Shift, and with Ctrl on a button
whose script opens a window. After the first tab has opened behind it
counts the views on the screen (`views_shown`: every page's view is a
window of its own inside the browser's, and `xwininfo` says which are
shown): one, the page in front. That check is there because wry leaves
the window around a hidden view on the screen (RESEARCH.md 1); the
browser was black behind a passing "the tab opened behind". Plain links
are not clicked here: WebKitGTK follows them in place.

Two traps, each of which has cost a run:
- `xwininfo -id ""` does not fail. Asked about no window it waits for
  someone to click on one. With the browser gone (a step that closed the
  last tab) the script stood still for ever, and when it was stopped by
  hand that wait stayed behind and took the first click of the next run:
  a check that had nothing wrong with it failed. The script asks through
  `about`, which says nothing when there is no window.
- Never close "the tab in front" blindly at the end of a step that may
  have failed: where no tab had opened, that closes the last tab and the
  browser with it. `close_extra` closes every tab but the first.

## The trace
`--trace <file>` makes the app write one line per event: milliseconds since
the start, a tab, the event. On Windows the clock starts when the system
created the process, elsewhere at `main`.
```
0.0     main
13.2    loop-ready
13.9    window-created
28.1    tabs    1       active  0
42.5    window-shown            (the chrome is painted; the engine has not started)
99.2    view-created    56.7    (how long making the view took; the first one starts the engine)
216.7   load-started    <url>
        load-finished   <url>
        top     {"scale":1.0,"height":44.0,"parts":{"field":[x,y,w,h],"reload":[...],...}}
        fullscreen      on | off
        window-focus    on | off        (the window itself has the keyboard, by the system's account)
        keyboard        shell | page    (who the app gave the keyboard to)
        address         on <n> | off    (the address bar is being edited and holds n characters)
        key     shell | page    text <n> | edit <key> | command <name>
        frame   size-move       on | off        <left top width height of the window>
        frame   syscommand      <code>  <argument>      (Windows: what the system asked of the window)
        beat    blank | timer   <refreshes since the frame before, "-" at the start of a run of motion>  <painting, us>  <a refresh, us>     (a frame of the shell, D-085)
        handed-over                     (this start found SKANPro running, gave it its addresses and left)
        handed  <n>                     (the running one: another start handed over n things to open)
        dock    moving | [[x,y,w,h],...]        (the tabs' tiles have somewhere else to go | have come to rest, one rectangle per tab)
        menu    main | shield | tab <n> <its lines>     (a menu was put up; n is the tab's place in the dock, from 0)
        menu-closed     <line> | -1     (the menu is gone: the line picked, from 0 with the rules counted, or nothing)
        press   Left | Middle | Other   <Ctrl: true | false>    <Shift: true | false>   (a mouse button went down over a page, by the system's word; Windows and Linux)
        tab-back        <index> <ms>    awake | frozen | woken      (a tab came to the front: ms from the key or click to its page drawn, and how its page was then, D-086)
        tab-cpu <index> <percent> | not-yet | unknown       (a page out of sight that may nap: its share of one processor since a look taken while out of sight; not-yet: no such look yet; unknown: the engine cannot say, WebKit always)
        tab-frozen      <index> yes | no        (the engine's answer to freezing a page)
        tab-woken       <index> hover | ctrl    (a napping page woken ahead: the pointer came onto its tile, Ctrl went down)
        tab-live        <index> socket | notify | upload | title | page     (a page that will not nap until it loads another, by page.js: a WebSocket opened, notifications allowed, a body of 256 KB or more sent; or its title changing out of sight)
        tab-slept       <index>         (a tab gave its page back after the setting's time out of sight)
        download-started        <bytes in all, 0 if not said>
        download-done | failed | cancelled | paused | running   <the engine's reason>
```
Shield's lines:
```
        shield-started
        shield-ready    <ms to build>   <lists in it>   <lists missing>
        shield-waited   <ms>            (the first page waited this long for the first engine)
        shield-checked  <lists changed> <lists that failed>     (a look for newer lists is over)
        shield-script   tab | frame     <site>  <bytes> <taken: true | false>
        shield-seen     <classes>       <ids>   <bytes of script sent back>
        shield-slip                     (the YouTube guard saw an advertisement play)
        shield-wait                     (the YouTube guard saw a video still held back five seconds after YouTube's order, D-061)
        blocked <tab>   <count>         (the count beside the shield changed)
        kept-out        blocked | replaced      <address>       (one request of a page that Shield did not let through; Windows only)
        audible <tab>   on | off        (the tab's page began or stopped making sound; Windows only so far)
Windows only, the engine's side of it:
        view    <n>                     (a view was made: the first is 1, and so on)
        sound-from      <site>  yes | refused   (the engine's answer to being told that the site may start sound by itself, D-058)
        nav-start       new | redirect  <address>       <view>  (the tab sets off)
        frame-start     <address>                       (a frame inside the page sets off)
        doc-request     tab | tab-... | frame | ...     <address>       (a document is sent for)
        worker-request  <source kinds>  <context>       let through | kept out  <address>       <referer>       <view>  (the view the engine told)
        shield-script-ready     <ms>    <site>  (the engine confirmed a script, this long after it got it)
        held    tab | window | frame | frame-hop        <site>  (something waits for that confirmation)
        released        <what waited>   ready | late | refused  <ms waited>
        shield-script-late      sent <site> | ran <ms> <site> | failed <ms> <site>      (a script sent after a tab that set off before the engine had answered for it)
        workers-watch   on | failed <why>       (the engine reports about its service workers, or will not)
        workers <the engine's report, JSON>     (DevTools event ServiceWorker.workerVersionUpdated)
        worker-stopped  <ms it had been starting>       <version>       <script>        (a worker that hung)
        worker-stop     done | failed <why>     (the engine's answer to that)
        window-asked    clicked | unasked       behind | in front       <ms since the last press, -1 without one>       (a page asked for a window, and what the browser made of it, D-062)
        engine-failed   browser | render | render-unresponsive | gpu | utility | ...    unexpected | crashed | terminated | out-of-memory | ...  <exit code>     <the engine's word for the process>      (one of the engine's processes failed; one line per view that was told. After `browser` every view is dead and every call to the engine fails with 0x8007139f; the Windows smoke test lists these lines at the end of run.log)
```
In `held` and `released`, `tab` is a journey the browser itself starts
(it sets off when its script is confirmed), `window` a window that a page
opens, `frame` and `frame-hop` a document of a frame inside a page. The
tab's own document on its way is never held (D-051). A script that the
engine has not answered for when a tab sets off for its site is sent
after the tab as well (`shield-script-late`, D-053): `ran` says after how
many milliseconds the engine had run it, in the new document.
`top` is written whenever the top bar's layout changes; the smoke tests
take the buttons' places from it instead of guessing. Use the trace for
start-up numbers: `window-shown` is when the user sees the browser,
`load-finished` when the first page is there. Between `window-created` and
`window-shown` the marks `colours-read`, `shell-ready`, `surface-ready`,
`host-ready`, `laid-out` and `on-screen` say where the time went, and
`more-fonts` says when the fonts for emoji and other scripts arrived
(D-035). Any part of the program can add a line: `trace::note`.

`window-focus`, `keyboard`, `address` and `key` are the keyboard's
journal. A `key` line says a key
reached the browser through the window (`shell`) or was handed over by the
page that has the keyboard (`page`), and what it was taken for. What was
typed is never written, only how many characters.

`dock` is for tests that click a tab. A tile that is still sliding is not
where the trace last said it was, and a click meant for one tab lands on
its neighbour (that made seven checks fail at once before the line said
`moving`). So `dock moving` is written the moment the tiles have somewhere
else to go, in the same breath as the `tabs` line that caused it, and the
rectangles when every tile has arrived (`DockBar::at_rest`): a test waits
for rectangles. A tile that lifts under the pointer does not count as
moving.

In a `menu` line the menu's lines are joined by ` | `, a rule is `-`, and
a line that cannot be picked stands in brackets:
`tab 0: Reload | Duplicate | - | Close tab | (Close other tabs)`.

## Shield
Three layers, from the cheapest up.

1. Unit tests. `skanpro-shield` (34): the catalog, `!#if` sections, the
   engine's three answers on a small list written for the tests, the
   script a site gets and its stamp, updates against a pretend server,
   the diagnostics log. `crates/skanpro/src/shield.rs` (15): the worker
   thread, pausing, counting, which scripts a view keeps, the note for a
   service worker that had to be stopped. `waits.rs` (10) and `workers.rs`
   (11): the two sets of books the Windows code keeps (D-051, D-052).
2. `tools/dev/shield-e2e.sh`: what Shield puts into pages, run in a real
   Chromium (Playwright), 46 checks. It makes the data pack if there is
   none (`target/shield-pack`, needs the network: the real lists), asks
   the example `page-script` what a site gets, injects that before the
   page's own scripts and looks at three pages: `page.html` with a bit of
   everything the filter syntax can ask for (`filters.txt` beside it);
   `youtube.html`, shaped like YouTube's player page, with the real
   lists; and `youtube-wait.html`, which arrives the way YouTube's page
   does (D-061). Its player starts from the head, and the script that
   uBlock's rule against the ordered wait rides on comes behind a script
   that takes its time, so the page's address can say what happens when:
   the order before the rule or after it, no order, a sign that found the
   video not held back, a video that had begun, a video the page has
   left, an order nobody undoes. The rule in that page is the lists' own:
   the first check of the part says whether it still gets in.
   The example alone is handy too:
   `target/debug/examples/page-script --pack target/shield-pack --url <address>`
   prints what that address gets, as JSON.
3. The smoke tests, with the real app. The page `tools/ci/www/shield.html`
   tries everything once and puts the outcome into its title, one field
   per thing (`start=true site=hidden ... sw=blocked`): the scriptlet ran
   before the page's own script, a rule for the site, a general rule, an
   element that arrives late, an empty frame, a frame from another site,
   and requests of every kind (frame, picture, fetch, a script with a
   stand-in, a worker, the service worker, and the service worker again
   0.3 and 1.5 seconds later: `sw2`, `sw3`). The fields after those are
   for reading: `swage` is for how long the service worker had been
   running when the page asked it, `swold` whether the worker was there
   before this visit, `early` what became of four more requests 25, 50,
   100 and 200 ms after the first (a letter each: `b` blocked, `l`
   loaded, `-` no answer), and `startlate` how many milliseconds after the
   page's first script the scriptlet ran (0: before it, -1: not within a
   third of a second). The checks compare field by field, so a field more
   does no harm. The filters the page counts on are
   `tools/ci/shield-user.txt`, copied into the profile as the person's
   own filters. On Linux only the in-page half can be checked (WebKitGTK
   shows the program nothing of what a page loads).

The test sites. `tools/ci/serve.py` serves `tools/ci/www` on 127.0.0.1 and
on 127.0.0.2 to 127.0.0.7, port 8017: seven sites that never leave the
machine. Shield's checks use .2 to .7 (the last two only where workers and
views are looked at), because EasyList itself switches its
general rules off on `localhost` and 127.0.0.1 (a rule of its own, which
once looked like a bug of ours for an afternoon). Names under `.localhost`
lead to the same server (browsers take them for this machine without
asking anybody, `::1` first, so the server listens there too where the
machine has that address), and the lists' exception does not cover them:
`a.shield.localhost`, `b.shield.localhost` and `c.shield.localhost` are
three hosts of one site, for journeys that stay inside a site.
`/go?to=<address>` answers with a redirect, `/routed/data` with a line of
text. Everything is sent with `Cache-Control: no-store`. Given a third
argument, the server writes every request that reaches it to that file
(`served.txt` on Windows): the time by the clock that `Date.now()` reads,
the address it came in on, what was asked for, the status. The test pages
tell three ends of a request apart: `blocked` (Shield's answer, 403),
`failed` (no answer at all) and `loaded`. A request that a page calls
failed and that is not in the server's file never got there, which is the
machine's doing and not the browser's: one run had three of them, with
Shield turned off.

| page | what it is for |
|------|----------------|
| `opener.html`, `popup.html` | windows that pages open, close and talk to; two links that ask for a tab of their own and a plain one, for the clicks that open a tab behind the page (`popup.html?name=X` takes X for its title, so that two of them can be told apart) |
| `fullscreen.html` | a page that fills the screen |
| `scripts.html` | a title in several scripts and an emoji |
| `shield.html` (+ `shield-*`) | everything Shield does, said in the title |
| `shield-opener.html` | the ways to `shield.html` that a page starts: a window (of 127.0.0.3, or of the address given as `?to=`), a link to another site, a link to another host of the same site, a window that is sent on by a redirect, and the same in a window with no tie to the page (`noopener`, which is what a link that asks for a new tab gets) |
| `routed-start.html`, `routed/`, `routed-sw.js` | a site whose service worker serves its pages from a cache by a static route, as Gmail does; entered from another site after a restart. This is where WebView2 has left workers "starting" for ever (WebView2Feedback issue 5764, D-052). The page says how long what it asked for took: `data arrived after 5 ms (page by cache)` in a plain Chromium (tried with `node` and Playwright) |

## A person's own Windows computer
What no test machine shows: real hardware, a real screen, the network of
someone's home, YouTube as it treats a visitor there. The owner offered
his computer for it (2026-12-08). `tools/pc/try-on-pc.ps1` is written for
that and for nothing else:
```
powershell -NoProfile -ExecutionPolicy Bypass -File try-on-pc.ps1 -Program <skanpro.exe> -Out <folder> -Parts <names>
```
- It starts the browser on profiles of its own, never on the person's,
  and signs in to nothing. It sends no key and no click to the screen:
  addresses are handed to the program the way another program hands over
  a link. Its pictures are of the browser's own window, drawn by Windows
  for the script, with nothing else of the screen in them.
- Pages are asked through the engine's debugging port, which the script
  opens for its own starts only, on 127.0.0.1, with the engine muted.
  Nothing in the browser opens that port.
- What it may do to YouTube's question about cookies is written at its
  top: in its own profile it may answer "Reject all"; where the browser
  is to answer, the script presses nothing.
- Its parts (`-Parts`, by name): the computer and its disks; how fast the
  browser starts; the first page of a new profile, with one thing about
  the engine changed per start; YouTube with Shield on and with Shield
  paused; `consent`, the browser answering YouTube's question; `autoplay`,
  whether a video starts that nobody clicked on; `edge`, the same video
  in Microsoft Edge on a guest profile, to weigh the two.
- Four parts follow a start more closely than a question every half
  second can. A line to the page stays open on that port, and a small
  script of the trial's own takes notes inside the page
  (`tools/pc/note-taker.js`, of which the script carries a copy): when
  YouTube's question comes, what is pressed in it and whether a person or
  a script pressed, when the page leaves and comes back, when the video
  starts. The engine tells what the page asks the network for and what
  became of each request. It listens and presses nothing.
  `answer`: the question left to the browser as it ships, `-Times` new
  profiles on each disk. `causes`: one thing about Shield changed at a
  time. `again`: the browser started again on a profile that has its
  answer: as it ships, with the page told that its user touched it, and
  with YouTube written into the profile's preferences as a site where
  sound is often played. `ways`: the same question where the engine's own
  list of sites that may start sound no longer counts (the profile is
  written as one where YouTube was visited 25 times with no sound
  counted, RESEARCH.md 10.5): as it ships, with the page told that its
  user touched it, with YouTube's sound allowed by name in the profile,
  and with YouTube written in as a site where sound is often played.
  Before any of these the script checks its own tools without the
  network (the lines `check:` of the report) and leaves the parts out if
  a tool fails.
- Three more parts are followed the same way. `named`: what naming a
  site to the engine as free to start sound is worth (D-058): a quiet
  tone on example.com that nobody clicked for, the site named or not
  (RESEARCH.md 10.5). `waits`: the video that stands at 0:00 (RESEARCH.md
  4 and 10.6). A counter of the script's own stands between
  `Map.prototype.has`, `Array.prototype.push` and their callers from the
  start of the document and writes down when the two signs of YouTube's
  order come, what the player held at each, when the code of uBlock's
  rule came into the page, how long the player waited with nothing in
  store (read every 20 ms inside the page: the script's own question once
  a second is too coarse on a slow machine) and how often the page calls
  the two functions; the rule's own flag is read from outside at every
  answer. `-Times` starts as the browser ships, then twice as many in
  which the script says a sign once more that came before the rule.
  `held`: the same wait for a build that says the sign itself (D-061).
  Shield knows that the rule has come by somebody else standing at
  `Map.prototype.has`, so here the script puts nothing there and counts
  no signs; it reads the player every 20 ms, and the browser's own notes
  (`shield-wait`) say whether a video stayed held back. Whether Shield
  had to say the sign is read from outside too: where the rule stands in
  front of Shield's listener, the story gives both, "the rule holds: ...
  || behind it: ...", and Shield's `since` is the time it last kept a
  sign that came while nobody else listened (0: the rule was there
  first). Use `waits` on a build without D-061 and `held` on one with
  it: the counter of `waits` would be taken for the rule.
- Everything is written to `<Out>\report.txt`, with pictures and traces
  beside it. A start that was followed has a line `RESULT <name>: ...`
  there, and all that is known of it, in the order it happened, in
  `<name>.story.txt`.
- Addresses are written down without the values of their query and
  without the names of video servers, and the browser's own traces are
  cut the same way once the browser has left: both can tell where on the
  network the computer is. What the engine itself writes down about the
  network in the part `first` (`first-netlog.json`, `first-trace.json`)
  stays on the computer and is never fetched.

The computer has Windows PowerShell 5.1 and nothing newer, so the script
is plain ASCII, uses no `&&` and no `? :`, and names its own folder
itself (`$PSScriptRoot` is empty in the defaults of `param()` there). It
cannot be run in the cloud container. Two things stand in for that:
- `tools/dev/check-ps.py` says what can be said without PowerShell:
  brackets, plain ASCII, names that clash ("Traps" below), and that the
  JavaScript the script carries parses and its note taker is
  `note-taker.js` to the letter. That file is tried against a Chromium
  in the container by `tools/pc/dev/harness.mjs`, which talks to a page
  the way the script does (a page that imitates YouTube's question and a
  rule pressing its button is beside it).
- Before the script goes to anyone's computer it is run on a hosted
  Windows machine, with Windows PowerShell 5.1
  (`.github/workflows/pc-script.yml`, `tools/ci/try-pc-script.ps1`):
  parsed, then run as on such a computer, on the program the last build
  left on `dist-windows`. Nothing is built, so it takes a few minutes:
  ```
  gh api -X POST repos/skan4life/skanpro/actions/workflows/pc-script.yml/dispatches \
    -f ref=main -f 'inputs[parts]=again'
  git fetch --depth 1 origin dist-pc-script
  mkdir -p /tmp/dist/pc-script && git archive FETCH_HEAD | tar -x -C /tmp/dist/pc-script
  ```
  `check.txt` there says how it went, `pc/` holds what the script left.
  The first such run stopped after 14 seconds on the script's own check
  and saved a round on the owner's computer. `inputs[times]` is handed
  on as `-Times`. The run can go on showing "in progress" for minutes
  after its steps are done: the results are on the branch as soon as the
  step "Publish to dist-pc-script" is.
  What that machine cannot show: YouTube asks no question about cookies
  there (a network in the USA), nothing plays sound, everything runs as
  an administrator, and its two threads are slow enough that a page may
  not answer the script for seconds while it loads. Its video server is
  also slower than a home's (a first answer in 30 to 290 ms, against 20
  to 60 ms on the owner's computer), which is why uBlock's rule against
  the wait is in time there more often than not.

A round, from the cloud container: the script and the build go to the
folder `_pctest` inside the project's folder on the computer; a session
on the computer runs the commands, part by part (a command there may run
ten minutes at most), and reports; the reports, stories, pictures and
traces are fetched back and read here, picture by picture. They are
kept in the project files under `pc/round<n>/`, each with the script as
it ran. What the rounds found is in RESEARCH.md 10. Before anything from
the computer is kept, it is looked through for addresses and for the
names of video servers (`rrN---sn-<place>...`: the letters after `sn-`
name the place a server stands in); the script cuts both itself since
commit 3f86ebf, and rounds 6 and 7 came back clean.

## Real Windows and macOS: GitHub Actions
`.github/workflows/build.yml` runs only when asked, because hosted Windows
minutes cost twice and macOS minutes ten times the Linux rate on a private
repository. Batch fixes; do not dispatch for every commit.
```
gh api -X POST repos/skan4life/skanpro/actions/workflows/build.yml/dispatches \
  -f ref=main -f 'inputs[target]=windows'          # or macos, or all
gh api 'repos/skan4life/skanpro/actions/runs?per_page=3' \
  --jq '.workflow_runs[] | "\(.id) \(.status) \(.conclusion) \(.head_sha[0:7])"'
gh api repos/skan4life/skanpro/actions/runs/<id>/jobs \
  --jq '.jobs[] | .name, (.steps[] | "  \(.name): \(.conclusion)")'
```
Each job builds the release binary, runs `tools/ci/smoke-windows.ps1` or
`tools/ci/smoke-macos.sh` and force-pushes the result to an orphan branch:
```
git fetch --depth 1 origin dist-windows
mkdir -p /tmp/dist/windows && git archive FETCH_HEAD | tar -x -C /tmp/dist/windows
```
A run has three jobs: `pack` (Linux) makes Shield's data pack once and
hands it on, `windows` and `macos` build and test. The Windows job first
checks the test script itself (`tools/ci/check-smoke.ps1`).

What comes back from Windows: the program as it ships (`skanpro.exe` with
`shield\` beside it); `run.log` with one PASS or FAIL line per check,
`note:` lines for things that are looked at rather than judged, memory per
process at several moments, the WebView2 version, the start-up lines of
the trace and the times of five starts in a row with the middle one of
each (the number to quote: one start on a shared machine says little); a
trace per start of the app (`trace1.txt` to `trace4.txt`, `again*.txt`,
`routed1.txt` to `routed3.txt`, `start1.txt` to `start5.txt`,
`shield1.txt` to `shield3.txt`, `shield-hop.txt`, `shield-hosts.txt`,
`shield-views.txt`, `menus.txt`, `live.txt`, `live-plain.txt`,
`kept.txt`); what
reached the test server
(`served.txt`); numbered screenshots; the
icons as Windows shows them (`icon-exe.png`, `icon-window-small.png`,
`icon-window-large.png`); `BUILD_INFO.txt`.
The script (`tools/ci/smoke-windows.ps1`, with `tools/ci/native.cs` for
what it needs from Windows) does what the Linux smoke test does and then
the Windows-only part: who has the keyboard after every step (the address
bar or the page, by Windows' account and by the app's), our own frame
(maximise, drag by the top bar, double click, resize from the top and the
bottom edge, minimise, close, how it looks behind another window), a page
filling the screen, Alt+F4, two restarts (same place; maximised), and a
last start for keys that arrive all at once, Alt on its own, a title in
other scripts and the window's own menu. Tabs that open behind the page
(D-062) are clicked as on Linux (`PageClick`, with `MiddleDown` and
`Hold` in `native.cs`), and a plain link as well, with the middle button
and with Ctrl; one check compares the `press` lines of the trace with
the six clicks that were made, button and keys, and `run.log` notes what
the browser made of every window that was asked for (`window-asked`).
Then:
- the program's face: the icon of the exe and the two icons of the window
  (saved as pictures, and recognised by their colours: mostly dark with a
  patch of the hopping tab's yellow), the version details, the manifest,
  and that the exe asks Windows for none of Microsoft's C and C++ runtime
  libraries (`vcruntime140.dll` and its kin are no part of Windows; the
  test machine has them, a person's computer may not: D-055);
- one SKANPro per profile: a second start with one address, with two,
  with none while the browser is minimised, on another profile, and right
  after the browser was closed;
- the routed service worker (the table above), three starts on one
  profile: that the engine reports about its workers, that the page gets
  what it asks for after each restart, and that a worker which had to be
  stopped is in Shield's log;
- Shield on the test sites (section 6 of the script): the very first
  page of a fresh profile, a second visit, the next site, a page reached
  through a redirect, by a link, in a window that a page opened, an
  address the lists would block as a frame; then journeys that
  end somewhere else than they set off for: a tab's first page through a
  redirect, a window that a page opens through a redirect (with a tie to
  its page and without), a new tab sent on by a redirect, the same
  between two hosts of one site, and a link between two hosts of one
  site; a paused site, Shield off, the lists updated over the network,
  and the same after a restart. Three expectations: `$Filtered` (every
  field as it should be); `$FilteredLate`, the same without `start`
  and `blank`, for the pages that can only get their script after they
  have started (D-053); and `$FilteredPage`, the same as the first without
  what the site's service worker asks for, for windows that pages opened
  (the engine never tells their view of a worker's requests: RESEARCH.md
  9.2, D-054). `run.log` notes for each page when its scriptlets ran. A service worker kept from an earlier visit and started again
  less than a second ago has its first request left unjudged (a limit of
  WebView2, RESEARCH.md 9); what it asks for 0.3 s later is judged, and
  the log counts how often the first one passed unseen. A last start,
  `shield-views`, is about workers and views: ten visits in two tabs and
  a window that a page opened. In a tab the worker's requests must be
  kept out, also for a worker that another tab started, with two tabs on
  one site, and after the first tab was closed; in the window that a page
  opened everything else must be. Each visit has a note of the views that
  the engine told about the worker's requests, and of requests told more
  than once (none so far);
- the three menus (section 6b), in a profile of its own with the test
  filters. Each menu is read from two sides: what the app says it put up
  (the trace) and what Windows has on the screen. For the second,
  `native.cs` finds the menu's window among the program's windows (its
  class is `#32768`), asks it for its menu (`MN_GETHMENU`) and has Windows
  name the lines, which of them are greyed, the shortcut at the right of
  each and each line's rectangle. Lines are picked with the pointer, and
  once with the keys. The words are read from `assets/locales/vi.json`
  while the script runs: it is plain ASCII itself. What is checked: the
  lines of each menu and where it stands (under its button, above its
  tab); that a click on a menu's own button closes it and does not open
  it again; that Escape closes a menu also when a page had the keyboard,
  which then goes back to the page; every line of the tab's menu; pausing
  and resuming the site from the shield's menu (the page loads again and
  is left alone or filtered, `settings.json` remembers the pause); the way
  into the settings; and a file that a site offers for keeping (it lands
  in Downloads, and the tab keeps its page's name and count);
- the program as it ships on real sites (section 7): VnExpress, YouTube's
  front page and a video, with pictures and notes for reading. Nothing
  there is judged, because what real sites do changes by the day. For
  these starts the engine's debugging port is open. The program has no
  part in that: the engine is told from outside, by the environment
  variable `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` and by a value named
  `skanpro.exe` under
  `HKLM\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments`,
  which the script writes before the start and takes away when the first
  page is there. The second is what counts on the runner, which starts
  everything as an administrator: an engine started that way takes no word
  from the environment (RESEARCH.md 9.6; run 13 lost all its measurements
  to that). A note after each such start says what the engine's main
  process was started with and which ports it listens on. The script asks
  the video
  page every half second what its player is doing (`AskPage`: one
  `Runtime.evaluate` over the port). The notes say how long after the
  page began the video itself started to play, how often an advertisement
  was showing, the player was waiting for data, YouTube's notice against
  ad blockers stood or the player showed an error, and list the answers
  one by one. The same video is then played in a second profile with
  Shield paused on YouTube (`live-plain`), to compare: YouTube makes
  videos wait for people who block advertisements (RESEARCH.md 4). The
  same port serves two probes of things not built yet: whether the
  engine's own mini video (picture-in-picture) opens and goes on while
  another tab is in front, and whether a video that waits starts on a
  click. A picture is taken after a file was kept (run 13: nothing on
  the screen says so);
- the program as a person keeps and starts it (the last part). Every
  other start names its profile folder and writes a trace; these two are
  the kind a person makes. One from a folder with Vietnamese letters and
  a space in its name, with a file called `portable` beside the program:
  the data must be in `data\` next to it and nowhere else, and Shield
  must find its pack and the person's own filters there (the test page is
  filtered only if it does). One by a double click, with no arguments at
  all: the window comes up, the data is in `%APPDATA%\SKANPro`, and the
  program leaves when its window is closed.
It moves the real pointer and
presses real keys, with the buttons' places taken from the trace. The
smoke scripts never fail the job: read `run.log`, down to its last lines,
where the script lists what went wrong in the script itself (`script
error, line N`). A check that could not run looks just like a check that
failed.
macOS still has the first, simple script (`1-newtab.png`, `2-page.png`).

Traps when changing the Windows script. Each of them has cost a run and a
false alarm about the browser; `tools/ci/check-smoke.ps1`, the first step
of the Windows job, now looks for the first two, parses the script and
compiles `native.cs`, so a slip shows in a minute (in `run.log`), not after
the build.
- PowerShell looks a name up among its aliases before the script's own
  functions. A function called `Type` is never called: `type` is
  `Get-Content`. (That is how the first version of the script failed to
  type a single address, and reported sixteen failures for it.) The same
  goes for `where`, `sleep`, `echo`, `select`, `sort`, `kill`, `start`...
- A bare negative number reaches a function as text: `Drag 450 2 0 -20`
  hands over `"-20"`, and `"-20" * 2` is `"-20-20"`. (The top edge "did
  not resize the window" because nine of the ten steps of the drag never
  ran.) Write `(-20)`, and give the function typed parameters.
- `"$name: ..."` inside a string does not parse; write `"${name}: ..."`.
- An error in the script does not stop it and does not reach `run.log` by
  itself; that is why the script appends `$Error` at the end.
- Whatever a function leaves lying around becomes part of what it returns.
  Take the last thing: `@(Routed "routed1")[-1]`.
- There is no PowerShell in the cloud container (and it must not be
  installed from Microsoft's package source: that was refused). What can
  be done there: read the script again, run `tools/dev/check-ps.py` on
  it, compile `native.cs` with `mcs -target:library`.
- PowerShell does not tell capitals from small letters in the names of
  variables, and a variable set outside every function is the script's:
  `$Notes` (a text) and `$script:notes` (a list) were one variable, and
  the list had overwritten the text before it was used. Nothing
  complains; the script ran to its end "without an error".
- A function sees the variables of whoever called it before it sees the
  script's. A function with a parameter `$touch` hid the script's
  `$Touch` from every function it called. (Both of these in the trial
  script's first version; `check-ps.py` looks for them now.)
- The app keeps its trace file open and writes at its own place in it: a
  line appended by a script is overwritten. To find what a step added,
  count the lines before and read from there after.

- A check that fails says something about the check as well. Run 15's one
  failure ("a named site is refused sound") read like a fault of the
  browser, and three other ways to let YouTube start were got ready
  before anyone measured the permission itself. It works; the check had
  asked a few thousandths of a second too early (D-060). Measure the
  thing itself before rebuilding it. The same goes for a line that says
  all went well: "the video played" was true of 22 starts of which 13
  had waited up to 17 s first. Read the story of a start, not its
  result line.

More of the kind, seen before they cost anything except the last, which
cost run 13 its measurements on real sites:
- `ConvertFrom-Json` hands a list on thing by thing: a list with one
  rectangle in it arrives as four numbers. The `dock` line is read with a
  regular expression for that reason.
- An error that is caught still lands in `$Error`, which the script counts
  at its end. Where an error is expected and said in a note, take it out
  again: `$mark = $Error.Count` before, and after
  `while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }`.
- `New-Item -Force` on a registry key that exists makes it anew, empty.
  Test for the key first.
- A script variable and a function's parameter of the same name are two
  things, but a script block that a function is handed (`WaitFor 5 { ... }`)
  reads the variables of whoever runs it first: do not name anything in a
  check `$seconds`, `$test` or `$until`, which are `WaitFor`'s own.
- The runner starts everything as an administrator. Things behave
  differently for such a program (the engine ignores its environment
  variables, RESEARCH.md 9.6); `run.log` says near its top whether the
  script ran that way.

Only REST works for `gh` here (`gh api`); `gh run`, `gh pr` and GraphQL are
refused.

## Installing, updating, publishing (D-078)
A release is the program with Shield's pack behind it; on Windows it is
`SKANPro-Setup.exe`. The workflow makes it beside the program
(`out/SKANPro-Setup.exe` on `dist-windows`).
```
python3 -I tools/pack/make-setup.py PROGRAM SHIELD_DIR OUT [--pad N]
python3 -I tools/pack/sign-feed.py --new-key FILE      # a test's key; prints its public half
python3 -I tools/pack/sign-feed.py --key FILE --version X.Y.Z --release OUT \
    --url URL --os windows|linux --out latest.json
```
- `tools/dev/update-linux.sh` (under Xvfb, a minute): installs a debug
  build with `--install-to`, serves a newer release (`--pad 64`) and a feed
  signed with a throwaway key on 127.0.0.1:8019, starts the installed
  program with `--update-feed` and `--update-key`, clicks the top bar's
  update button where the trace says it is, checks that the new program
  took over with the same two tabs, then removes it quietly.
- Windows smoke test, section 8: presses Install in the installer's window
  (the page reports where its buttons are, trace `setup-parts`), checks the
  folder, the shortcuts and Installed apps, opens SKANPro from there,
  removes it from its remover (with its data), installs again without a
  window into a folder with Vietnamese letters, is refused while that copy
  runs, updates it by a click and removes it quietly. Pictures 40 to 45.
- The installer's trace lines: `setup-window install|uninstall`,
  `setup-page`, `setup-parts {...}`, `setup-done ok|<why>`,
  `setup-installed`, `setup-removed`. The updater's: `updates-on|off`,
  `update-ready <v>`, `update-latest`, `update-failed <why>`,
  `update-applied <v> shield-swapped|shield-later`, `update-not-applied`,
  and in the new program `waited-for-old <ms>`, `updated <from> <to>`.
  With `--trace FILE` the new program writes `FILE-after-update`
  (before the extension).
- Publishing a release (the key is in the project's files, never in a
  repository; once others use SKANPro, only with the owner's go-ahead):
  ```
  tools/pack/publish-release.sh 0.4.0 SKANPro-Setup.exe KEY_FILE docs/releases/v0.4.0.md
  ```
  It refuses a version that is not the one built into the program, and in
  one commit to `skan4life/skanpro-releases` puts `releases/X.Y.Z/`
  (SKANPro-Setup.exe, NOTES.md), the signed `latest.json` and the README's
  download link; then it reads the file back from raw.githubusercontent.com.
  (GitHub's "releases" are refused to this environment.)

## Extensions (D-079)
Windows only (the engines of the Mac and Linux do not run them).
- `python3 -I tools/dev/make-test-extensions.py` (needs `cryptography`)
  makes the packages with keys thrown away afterwards, so the ids change
  each time (`--unit`: only the unit tests' packages):
  `crates/skanpro/src/ext/testdata/` for the unit tests (one of them signed
  with a 1024-bit key, as old extensions are), and
  the test store `tools/ci/www/store/` (`crx/<id>.crx` = 1.0,
  `crx/<id>-1.1.crx`, which also asks for downloads, the update service's
  answers `update/<id>.xml` and `update/<id>-1.1.xml`, and `id.txt`).
  `tools/ci/serve.py` makes up the store's pages
  (`/store/detail/NAME/ID`). The test extension has a window
  (`popup.html`: it writes what it found, the tab it sees and its saved
  data, into `window.__skanproTestResult`, which the smoke test reads
  through the debugging port), an options page, a service worker that
  counts installs and updates, and content scripts that mark every page
  they run in (in the extension's world and in the page's own).
- The program takes a store on this machine only when told:
  `--extension-store http://127.0.0.1:PORT/store/`.
- Windows smoke test, section 9: adds the test extension from the test
  store (the offer in the top bar, the question, "Add"), checks its
  content script on a web page and not on ours, opens its window from the
  puzzle panel (its size, the tab it sees with two tabs at one address,
  its saved data), closes it with Escape and with a press on the page,
  turns it off and on from the extensions page, updates it to 1.1 (it
  waits for a yes; its saved data stays), adds Dark Reader and Google
  Translate from the Chrome Web Store and Dark Reader from Edge Add-ons,
  removes the last one (its folder goes; the page it names for its
  removal, read from the engine's preferences, opens in a SKANPro tab and
  not in a window of the engine's), starts again (the engine's list and
  SKANPro's agree: `again 0 unknown 0 gone 0`, the engine's own two left
  alone as `other`), and notes page loads (a test page and vnexpress.net)
  and memory with none and with three extensions. Pictures 50 to 60.
- Trace lines: `ext-engine N again A unknown U gone G other O` (the start),
  `ext-stray ID <class 'title'> closed, opened in a tab|left, no address known|none`
  (after a removal),
  `ext-pill offer|busy(...)|done|retry|none`, `ext-panel open {face,rows,parts}`,
  `ext-pressed`, `ext-fetched ID VER`, `ext-added ID VER`, `ext-add-failed`,
  `ext-failed`, `ext-enabled ID true|false`, `ext-removed ID`,
  `ext-update-found`, `ext-update-waits ID VER`, `ext-updated ID VER`,
  `ext-update-failed`, `ext-again ID`, and for an extension's window
  `ext-popup open|shown W H|size W H|loaded|closed WHY|no size|failed`.
  The top bar's `top` line names the parts `extensions` (the puzzle) and
  `addextension` (the offer).
- The person's own (D-180): unit tests in `ext::own` (folders, zips, a
  .crx, the key and the id) and `pages-e2e.sh` (developer mode on the
  extensions page, pictures `extensions-dev-light.png`, `-failed`,
  `-dark`). In the Windows smoke test, after the Edge removal: developer
  mode on (kept in settings.json), "Load unpacked" through the system's
  real folder dialog (`native.cs` writes the path into its name box and
  presses OK by Windows messages; the log's `note: the folder dialog:`
  says what it did), from `ci-own\Dự án của tôi` (Vietnamese letters and
  spaces), its content script in a page, Reload with the script changed
  and the version not (`ext-updated ID 1.0`, the old copy gone), a .zip
  made with Compress-Archive through the other button, a folder with no
  manifest (the box's words), both removed (their copies go, the person's
  folder and file stay), developer mode off; the new card brought into
  sight and lit. Pictures 58a to 58e. Trace:
  `ext-own-asked folder|file`, `ext-own-picked PATH|-`,
  `ext-own ID VER SOURCE`, `ext-own-failed SOURCE WHY`, `ext-own-reload ID`.

## The new tab page's picture (D-081)
- `--wallpaper-feed http://127.0.0.1:PORT/wallpaper/feed` puts a feed on
  this machine in place of Bing's (only a loopback address is taken).
  `tools/ci/serve.py` answers it like Bing does, with the picture at
  `/wallpaper/th?id=..._1920x1080.jpg` (`tools/ci/www/wallpaper.jpg`, a
  landscape the pages tests drew, 57 834 bytes).
- `tools/dev/pages-e2e.sh`: the picture on the new tab page (light and
  dark, the credit only for Bing's, the same picture not loaded twice when
  the page is booted again, gone when turned off), the settings rows
  (the file dialog first for "Your picture", the page's JPEG handed to the
  app, a picture chosen before taken again without asking, the day's
  credit), and no such choice in an incognito window. Pictures
  `newtab-wallpaper*.png`, `settings-wallpaper-*.png`.
- `tools/dev/smoke-linux.sh` and the Windows smoke test (before section 7,
  picture `26i-newtab-picture`): fetched once chosen, drawn by the new tab
  page at 1920 px, drawn at once after a restart without asking the feed
  again; on Windows also one's own picture left in the profile.
- Trace lines: `wallpaper-on daily uhd|1080`, `wallpaper-daily DAY BYTES`,
  `wallpaper-same`, `wallpaper-failed WHY`, `wallpaper-shown daily|own|theme
  BYTES`, `wallpaper-none own|theme`, `wallpaper-chosen BYTES`,
  `wallpaper-refused WHY`, and the page's `wallpaper-drawn WIDTH` (0: it
  could not).
- The pictures are served at `/wallpaper/<32 hex digits>`, without an
  extension; the type comes from the bytes (D-082).

## Themes from the Chrome Web Store (D-082)
- `tools/dev/make-test-extensions.py --theme` makes the test theme (a
  frame picture but no frame colour, a 1200 x 360 picture for the new tab
  page at the bottom, white words on the frame, dark ones on a light blue
  toolbar) twice: `crates/skanpro/src/ext/testdata/theme.crx` for the unit
  tests (id "theme" in `ids.json`) and `tools/ci/www/store/crx/<id>.crx`
  with `tools/ci/www/store/theme-id.txt` for the test store. Without
  `--theme` every test package is made anew.
- Unit tests: `ext::theme` (colours, the frame from its picture, the HSL
  shift, placement words, refused pictures), `ext::tests::a_theme_is_staged…`,
  `wallpaper::tests::a_themes_picture_is_kept…`, the settings
  (`a_store_theme_is_kept…`) and `skanpro-ui` (contrast, the bars' and
  the dock's colours). Snapshots `store-*.png` (night, blue, pink, black
  and white): look at them.
- `tools/dev/pages-e2e.sh`: the theme's picture placed and not stretched,
  the plates under the names on a dark and on a light theme
  (`newtab-theme*.png`), the settings row without a theme, with one
  (named, "Remove theme", "The theme's" chosen for the new tab page, no
  theme colour marked; `settings-store-theme.png`), with one that has no
  picture, without the store, and in incognito.
- The Windows smoke test, at the end of section 9 (port 9337 and 9338):
  the test store's theme offered on its page, the panel's face `theme`
  with three lines, `theme-on ID #E8F0FE #1A73E8 picture`, the package's
  folder gone and the picture kept, the top bar's colour read off the
  screen at its empty stretch and the dock's just left of the first tab,
  the new tab page's picture at `50% 100%` on the theme's ground, the
  theme still on after a restart, then "Remove theme" in the settings:
  `theme-off`, the top bar's own colour back, the picture gone. Pictures
  `61-theme-ask` to `65-theme-removed`.
- Trace lines: `theme-on ID TOOLBAR FRAME picture|plain`, `theme-refused
  ID WHY`, `theme-off`; the extensions panel's `ext-panel open` line says
  face `theme` when it asks about one.

## Frames on the screen's refresh (D-085), YouTube's codec (D-084)

- The Windows smoke test's section 10 starts the app four times in fresh
  profiles with four test tabs (`--window-size 1000x660`), twice as it
  ships and twice with `--frame-timer` (the timer before D-085), in the
  order blank, timer, timer, blank, and sweeps the pointer along the dock
  and back for 5 s. From the `beat` lines written during the sweep it
  notes, per start: frames, how they were paced, how many came one
  refresh after the one before (on time), in the same refresh (never
  seen), two or more after (a refresh showed the old frame again), and
  the painting time (median and 95th percentile). Two checks: the frames
  of the starts as shipped are all paced by the screen's refresh, and
  they are on time at least as often as the timer's (2 points of slack).
  On a hosted machine there is no real screen: what it measures is the
  pacing against the compositor's beat, not what a monitor shows.
- Section 7 asks the YouTube video's page and a test page which codecs
  they are told of (`MediaSource.isTypeSupported` for AV1, VP9, H.264),
  asks the engine on the test page whether this machine's graphics card
  decodes AV1 (`decodingInfo` powerEfficient), and reads the codec
  YouTube sent from its Stats for nerds; checks that the test page is
  told of AV1, that YouTube is told of AV1 only where the graphics card
  decodes it, and that its video then came in another codec.
- In Chromium, the same in seconds: `tools/dev/mini-e2e.sh` (section "the
  video codec YouTube is offered").

## Tabs that nap (D-086)

- The Windows smoke test opens the same ten tabs three times in fresh
  profiles (`--window-size 900x620`): a test page in front; a page whose
  worker works 30 ms in every 100, on three sites; a quiet page; Wikipedia
  and VnExpress; a chat (`www/chat.html`, a WebSocket that the test server
  feeds every second); a timer that counts in its title (`www/timer.html`);
  a page that sends ten pieces of 300 KB over 20 s (`www/upload.html`,
  POST `/upload`). Once with `--freeze-after 3600` (as good as no naps), once
  as shipped, once with `--nap-quiet` (quiet pages nap too: for measuring,
  and for the rules that keep the chat, the timer and the upload awake,
  which only matter there). Each time three samples of the engine's memory
  (working set and committed) and processor time over 10 s with nine tabs
  out of sight, the same switches (Ctrl+3; the pointer on tile 3 and a
  click; Ctrl held, Tab; Ctrl+2; half a minute; Ctrl+5; Ctrl+1) with their
  `tab-back` times, the pages' `tab-cpu` shares and what napped, woke and
  was kept awake. The checks: the busy tab naps within seconds and the
  quiet one does not; the pointer and Ctrl wake the tab that is then shown;
  a napping tab brought back with no warning (Ctrl+5: Ctrl+2's tab was
  woken by the Ctrl of Ctrl+3, as the first tab's neighbour, and is still
  awake) is not loaded again and goes on; with every page napping, the
  chat, the timer and the upload stay awake and do what they do.
- The timer's count: Chromium wakes the timers of a page out of sight at
  most once a second for its first minute out of sight, then once a minute
  (intensive wake-up throttling, RESEARCH 13.6), and skips some in that
  minute too (61 and 50 in about 100 s in runs 39 and 40), so a timer out
  of sight is behind in any Chromium browser. The round with no naps reads
  the timer as well, and with every page napping it must count at least
  half as much; one that napped after five seconds would count about five.
- In the round as shipped, the pages out of sight must be judged: at most
  ten `tab-cpu ... not-yet` answers (run 40 had 82, a fault since fixed).
- Downloads in parts (D-087, not shipped) were measured in runs 38 and 39
  by a section 11 that is gone since; to measure them again, take
  `tools/ci/serve.py`'s `/big` and the section from commit a29b86d.
- On Linux (`tools/dev/smoke-linux.sh`): with `--nap-quiet` a tab out of
  sight is asked to nap once (WebKitGTK refuses), the upload page and the
  timer are kept awake.

## Video downloads (D-120 to D-122)

- `cargo test -p skanpro-media`: manifests (HLS master and media
  playlists, DASH MPD with templates, lists and base URLs), the offers
  they make, refusing DRM and encrypted HLS, MPEG-TS and ADTS to MP4,
  joining a picture track and a sound track into one MP4 untouched.
- `cargo test -p skanpro video`: the app's side. `video/served.rs` starts
  a small HTTP server on 127.0.0.1 and downloads from it end to end: HLS
  in fMP4 with its own sound, DASH, MPEG-TS, a plain MP4 with and without
  ranges, a pause and going on, encrypted HLS refused, a 403 that fails
  and keeps what came, the page sent as the referrer. These tests make
  their streams with `ffmpeg` and check the result with `ffprobe`; with
  neither on `PATH` they say so and pass without checking.
- `node tools/dev/mini-e2e/run.mjs`: the switch "pop out when you switch
  tabs" on a video (D-172: above the mini player's button, in YouTube's
  row before the settings wheel on a page made like YouTube's player; the
  press stays out of the page and carries the key, which a function the
  page puts in the engine's place never sees, D-173; pictures in
  `target/mini-e2e/`), the button on a video (under the mini
  player's button, none on short or silent looping videos, none on
  YouTube, the setting turns it off, a press posts `video/get`) and
  `assets/scripts/grab.js` on a test page (video tags, `<source>`, meta
  tags, URLs in scripts, an MPD written in the page, the user agent; the
  page is left as it was).
- The panel's pictures: `cargo test -p skanpro-ui snapshot` writes
  `video-{light,dark}-{bar,looking,coming,offers,protected}.png`.
- Windows smoke test (`tools/ci/smoke-windows.ps1`, the section after the
  downloads): `www/video.html` plays `www/video/master.m3u8` (HLS fMP4,
  320x180 and 160x90 with a separate sound group, 3 s, made with ffmpeg).
  Checks: the judge saw the playlist (`video-seen ... hls`), the button
  shows, a click lists 180p, 90p and sound alone (`video-found`,
  `video-panel`), picking the first row saves
  `Downloads\SKANPro video test (180p).mp4` with `ftyp`, `moov`, `avc1`
  and `mp4a` in it and leaves no `.skanpro` work folder. Shots 26v (the
  panel) and 26w (the downloads page).
- Trace lines: `video-seen`, `video-look`, `video-scanned`,
  `video-cookies` (how many, never their values), `video-found`,
  `video-panel`, `video-picked`, `video-started`, `video-failed`,
  `video-declined`.
- Linux and macOS have no panel windows, so the button and the panel are
  hidden there; the download itself is the same code everywhere.

## The new tab page's search box, icons and eyes (D-130 to D-132)
- `tools/dev/pages-e2e.sh`: the box keeps the caret when pressed, says
  each change to the app (`newtab.query`), shows the rows under it (as
  wide, over the tiles), arrow keys, Enter on a row or on the text, a
  click on a row, a late answer dropped, Esc, ×, a key anywhere on the
  page, the hand-over from the address bar (`__skanproTake`, also when
  the page was there already). The eyes: they look at the pointer, blink
  when pressed, stretch when pulled, sunglasses, dizzy, smile; drowsy
  after 45 s and asleep after 2 minutes on a clock of the test's own;
  still with less motion and with `eyes_lively` off; perched at the top
  with a picture, at the calmer side of a busy one (`BUSY_PICTURE`),
  in the middle on a narrow page, home again without it, the box never
  moved. Pictures `newtab-suggest.png`, `newtab-eyes-*.png`,
  `newtab-perch-*.png`.
- `tools/dev/smoke-linux.sh` and the Windows smoke test (section 4):
  `tools/ci/www/icons.html` names a 180 px apple-touch-icon; the trace
  says `site-icon 64x64`. Windows: a new tab hands the keyboard to the box
  (`newtab-keys`), what is typed lands there (`newtab-typed`), letters
  right behind Ctrl+T reach it too; in the live part a search typed there
  gets the search engine's rows (`newtab-suggestions`, and the page asked
  through its debugging port); with a theme the eyes perch at the top.
- Trace lines: `newtab-keys N` (characters carried over from the address
  bar), `newtab-typed N`, `newtab-suggestions N ROWS`, `newtab-go`,
  `newtab-pick I`, `site-icon-look NAMED PICKED manifest|-`,
  `site-icon WxH|none`. Counts only: never what was typed.

## The eyes' faces and the living logos (D-150 to D-152)
- `cargo test -p skanpro-core mascot`: words with and without marks, a
  marked word only with its own marks, addresses, the last thing said
  wins, negation, swearing after a mood, typed faces and emoji, mashing,
  questions and shouting, plain searches with none, every listed word
  finds its own mood, combining marks, and the time it takes.
- `tools/dev/pages-e2e.sh`: a typed mood shows after the pause and goes
  with the word (`__skanproSuggest` with `mood`), a picture of each of the
  20 faces (`face-<mood>.png`); on a clock of the test's own: awake at a
  minute, drowsy at 3, asleep at 5, the pointer and typing do not wake
  them (one eye peeks), a press does (startled), 5 minutes in the
  background comes back asleep; hugged, swirled (dizzy), tickled (laugh);
  pressed often: cross, angry, then the patch on the side pressed most,
  ducking presses, the patch off after 40 s; the day's hats (Tết by
  Vietnam's calendar, 2030 included); the settings page builds its three
  logos, the corner one looks and blinks, About's motto and story, happy
  at "up to date"; `eyes_feelings` row with its dot, greyed with
  `eyes_lively` off; the feedback corner's logo alive, following the words,
  excited while sending, sad on failure, loving it once sent (D-153). Lid checks take the most open of a few looks: awake
  eyes blink at random.
- `node tools/dev/eyes-cost.mjs [pages folder]`: frames and script time
  still, with the pointer moving, during and after a face; give it an
  older `assets/pages` (from `git archive`) to compare (RESEARCH 20.2).
## Measuring memory on Windows (RESEARCH 11)

Both are `build.yml` targets, dispatched by hand like the smoke test, and
each takes about 20 minutes on a hosted machine (no GPU, 8 GB).

- `target=measure` (`tools/ci/measure-memory.ps1`): SKANPro of the last
  preview build beside Edge, Chrome and Servo, just opened, five tabs, a
  YouTube page. Results on the branch `dist-measure`.
- `target=youtube` (`tools/ci/measure-youtube.ps1`, run under PowerShell
  7: `Invoke-RestMethod -NoProxy` does not exist in 5.1): one video
  playing in SKANPro as built from the dispatched commit, in the engine
  alone (`cargo build --release --example bare`), in the engine with our
  page script, extensions and a request filter (`bare --extensions
  --script page.js --filter`), and in Edge, at the same viewport. Per
  browser and round: three samples (processes by kind, private working
  set, the page's own metrics, the video's size, quality, frames and
  dropped frames), the regions of our process and of the video's renderer
  by kind (`tools/ci/regions.cs`: private, mapped, image; committed, in
  the working set, private), the engine's own memory account and a
  picture. Results on the branch `dist-youtube`: `youtube.log` (the
  tables at its end), `youtube.csv`, `<browser>-<round>-dump.jsonl.gz`.
  Each browser gets its own DevTools port on 127.0.0.1: SKANPro through
  the environment and the engine's policy key (removed once it started),
  the others by their arguments.
- Reading an account: `python3 -I tools/dev/memory-dump.py [--depth N]
  [--process renderer] [--min MB] FILE.jsonl.gz...` prints each process's
  private footprint and the engine's allocators (V8, PartitionAlloc,
  Skia, the GPU, ...), the pieces of one process merged.
- Fetch a file: `gh api 'repos/skan4life/skanpro/contents/youtube.log?ref=dist-youtube'
  -H 'Accept: application/vnd.github.raw'`; list the branch with
  `gh api repos/skan4life/skanpro/git/trees/dist-youtube`.
- Numbers to compare are medians of samples, never one sample: a
  renderer playing a video moves by 5 to 10 MB as it buffers, and the
  first sample of a round is often 70 MB higher.
- From D-084 on the video plays at 1080p (`-Quality hd1080`, the
  player's own `setPlaybackQualityRange`, asked again before the samples
  since YouTube may fall back after an advertisement; `-Quality auto`
  leaves it to YouTube, as in 11.2), and each sample also says the
  processor time each kind of process took in the 10 s before it (percent
  of one core; the machine's cores are in the log's head) and the codec
  YouTube sent (its Stats for nerds). `bare` plays what YouTube picks for
  the engine as it is (AV1 where the engine plays it); `parts` and
  `skanpro` carry the page script, so they show D-084.

## Measuring how fast pages come (RESEARCH 19.2)

- `target=load` (`tools/ci/measure-load.ps1`, PowerShell 7, about 20
  minutes): SKANPro built from the dispatched commit beside the engine
  alone (`bare`, with or without asking the program about every request:
  `filter`, `pagefilter`, `parts`) and Edge, each from a fresh profile and
  its own DevTools port. Back and the back/forward cache (with the
  engine's reasons when it is not used), every site of `-Sites` in four
  rounds (first visit, twice warm, after the cache is emptied), YouTube
  and GitHub six times each from another site, and a pinned page of the
  site in front by its address beside the page's own link (D-200).
  Memory of each browser's processes once the visits are done.
- Inputs: `browsers` (a comma list; a name may repeat, so `skanpro,
  skanpro+x,skanpro,skanpro+x` interleaves two setups on the same
  machine), `extra` (engine switches for the names that end in `+x`, e.g.
  `--enable-features=BackForwardCache`).
- Results on `dist-load--<branch>`: `load.log` (tables at its end),
  `load.csv` (a row per load), SKANPro's trace. Numbers to compare are
  medians; a single load on the runner varies by 100 ms and more.

## SKANPro's own menus and Google Lens (D-089)
- Unit tests: `menus` (what each menu holds, a page's menu with SKANPro's
  lines first, the mini player line standing for the engine's "Picture
  in picture" under both of its names, the trace's outline without the
  page's words), `lens` (the form the browser posts, byte for byte, and
  its address; sizes, `data:` addresses, the cut out of a picture of the
  page), `pages` (no page of ours sends a form). Snapshots
  `menu-light*.png` and `menu-dark-hidpi*.png` (the menu up and in the
  middle of its spring), `menu-video-*.png` (a video's menu with "Tải
  video" and its icon): look at them.
- Since D-091 no page of SKANPro's sends the picture (the browser posts
  it: WebView2 `NavigateWithWebResourceRequest`), so pages-e2e has no Lens
  part any more; only Windows shows the post and Google's answer.
- The Windows smoke test, section 6b: the main and tab menus drawn over
  the page where the trace's `menu-parts` say, picked with the mouse and
  with the keys; then `www/menu.html` (a picture that is a link, a word, a
  video) in a profile of its own: a page's menu where it was clicked, with
  the keyboard and given back, Escape, another right click in its stead,
  the link into a tab behind, Lens for the picture (from its address)
  and for the video's frame (cut out of a picture of the page), Google's
  answer not an error, Back in Lens's tab not posting again, Copy, a
  search for the word, one mini player line in a video's menu (not the
  engine's beside ours), the mini player for the video and back, "Tải
  video" in the video's menu opening the video panel, which looks at the
  page (`video-look`, `video-found`; D-120). The main menu has "Tải
  video" after the mini player where the window has panels over the page.
  Pictures `29b-page-menu`, `29c-lens` (Google's answer on the test
  machine), `29d-page-menu-mini`, `29e-page-menu-video`. (`Told KIND` reads trace lines without
  their kind: `Lines` keeps it, which run 42's first page-menu checks
  forgot.)
- Trace lines: `menu NAME OUTLINE` (a page's: `open-link-tab`,
  `open-link-incognito`, `lens`, `search-text`, `download-video`,
  `MiniPlayer`, `more`, `up`
  and the engine's names, `(...)` for a line that cannot be picked, `-`
  for a rule), `menu-parts {rowN: [x,y,w,h]}`, `menu-closed ROW|-1`,
  `page-menu-done COMMAND|-`, `keyboard menu`, `page-menu-target KIND
  link SCHEME source SCHEME (has-source|no-source|source-unknown)` (what
  the engine said the menu is about: schemes only), and for Lens `lens
  asked image|frame`, `lens not-fetched`, `lens captured BYTES`, `lens
  ready TYPE BYTES`, `lens sent TYPE BYTES` (handed to the engine with
  its tab's view), `lens-failed WHY`, `post-failed WHY`; with `--trace`
  only, `doc-response METHOD STATUS DEST URL LOCATION` for every form a
  document sent and every document answer that was not a plain one
  (redirects, errors).
- The mini player's window is found as the engine's window that stays on
  top (`[Native]::OnTop`): its title is in the engine's language since
  D-088.

## A page's size (D-090)
- Unit tests: `zoom` in skanpro-core (Chromium's steps, sites by host,
  the bookkeeping of what the engine says against what was put, a size
  taken to the next page of a site, other tabs of the site, settings,
  forgetting, the file), `keys` (Ctrl+plus, Ctrl+minus, Ctrl+0, the
  keypad's too), settings (the default normalised). Snapshot test
  `snapshot_zoom` (the size in the address field: placement, press,
  wheel, gone while typing, gone at the default): look at
  `topbar-zoom-out-light.png` and `topbar-zoom-in-dark-2x.png`.
- pages-e2e: the settings page's "Cỡ trang" select, the switch, the list
  of sites with their own size and "Quên" (`settings-zoom.png`,
  `settings-zoom-sites.png`).
- The Windows smoke test, its own profile (`ci-data-zoom`), on
  `www/zoom.html`, which says in its title how big the engine shows it
  (devicePixelRatio times 100, so the page's own word, not the app's):
  Ctrl and the wheel over the page (110 %, said to be the person's, the
  size in the address bar, picture `26h-zoom-in-the-bar`), the wheel over
  that size (125, back to 110), another page of the site and a reload
  keep it (notes say what the engine reported meanwhile), another site at
  100 with nothing in the bar, back to the first site at 110, a press on
  the size (100, the address bar not taking the keyboard), Ctrl+plus
  twice in the page, Ctrl+0, Ctrl+0 after the size was taken to another
  page (the view's own size is the site's then), Ctrl+minus (90), the
  file written; then a second start with a default of 125 % in the
  settings: the site at 90 from its first picture on (`zoom-view`, no 100
  in between), another site at 125 with nothing in the bar, Ctrl+0
  leaving it there (picture `26i-zoom-default-125`).
- Trace lines: `zoom TAB PERCENT person|engine` (the engine's word),
  `zoom-put TAB PERCENT` (a size SKANPro put), `zoom-view TAB PERCENT`
  (a new view's size before its first page, when not 100), `zoom-asked
  in|out|reset PERCENT` (the keys while the address bar has them, the
  size in the bar), `zoom-forgot`.

## The top bar on the page's colour (D-092)
- Unit tests: `page_colour` in the app (only `#rrggbb` from a page),
  settings (`top_follows_page` on for a file from before). Snapshot test
  `snapshot_top_follows_page`: the ground between the controls is the
  page's colour (white, YouTube's dark, green under the dark theme), the
  pill swells under the pointer around its middle and settles back after,
  a press opens it past its wide size for a moment, and with no colour the
  ground is the theme's again. Look at `topbar-band-white.png`,
  `topbar-band-youtube-dark.png`, `topbar-band-green-on-dark.png`,
  `topbar-swell-midway.png`, `topbar-swell.png` and
  `topbar-focused-on-page.png` (drawn over a page whose first 64 px have
  the header's colour).
- `tools/dev/mini-e2e.sh`, "top colour": a header's colour, white with no
  colours, #121212 for a page that asks for a dark scheme, the body under
  a see-through header, below a 4 px accent line, nothing for a picture
  or a gradient, two of three points agreeing; said once, not again for a
  scroll that changes nothing, again for a sticky header that changes on
  scrolling and back, and for a class switched on the root.
- The Windows smoke test, at the end of the zoom part, on `www/band.html`
  (a green header; a press on the page switches its dark mode): the bar's
  ground green (`band TAB #1e6b52`, picture `26j-top-follows-page`), dark
  after the press (`26k-top-follows-dark`), neither on the new tab page.
  The store theme part reads the bar on `long.html` before the theme and
  again after "Remove theme", once the page has said its colour.
- Trace line: `band TAB COLOUR|-` when the colour of the tab in front
  changes (`-`: none, the theme's).
## Saved passwords (D-110 to D-112)
- Unit tests: `vault` (sealing and opening, which sign-ins a page is
  offered by site, what to ask after a sign-in, merging what comes in,
  CSV out and in), `csv`, `sqlite` (tables, overflow pages, the `-wal`),
  `import` (Chromium's `v10` and `v20`, Firefox's NSS key and logins, the
  profiles found, counts without opening), `passwords` in the app (where a
  field lands on the screen at any zoom, the fill script carries its words
  as strings only), `settings`, `menus`, `pages` (every string of the
  passwords page translated). Snapshots `passwords-{light,dark}-{pick,
  pressed,save}.png`: the list under a field, a row pressed, the bubble.
- `tools/dev/keys-e2e.sh`: `assets/scripts/keys.js` in Chromium over test
  pages (a plain form, a two-step sign-in, a sign-up form, a React-like
  page with no form and a button that is a div, a page that asks again
  after a wrong password, a sign-in in a frame): what it says and when, that it fills only
  the page of the site it was given, never a frame, and fires the events
  sites listen to; a site SKANPro keeps sign-ins for quiets the engine's
  own list on its name fields, and only those; after a fill the list stays
  away until the field is pressed again. 40 checks.
- `tools/dev/pages-e2e.sh`: the passwords page (list, search, show with
  the app's answer, edit, add, delete with undo, never saved sites,
  passkeys, import from browsers and from a file, no Hello, incognito, a
  file that will not open) and its part of the settings. Pictures
  `passwords-*.png`, `settings-passwords.png`.
- The Windows smoke test, section 11, in a profile of its own
  (`ci-data-passwords`): `www/login.html` signed in with the mouse and the
  keyboard, the bubble's Save pressed where the trace's `pw-box` says, the
  vault and its key on the disk, the key opened by DPAPI with SKANPro's
  words and not without them (`native.cs` `Unseal`), a restart, the list
  under the name field and its row pressed (both fields filled, the page
  keeps the keyboard), `skanpro://passwords` asked through the engine's
  debugging port (one row, no password in the page), the eye pressed: the
  Hello answer, and on a machine without Hello the page's notice. Last,
  the password made for the run is looked for in every `out\*.txt` and
  `out\*.log`. Pictures `pw-1-offer` to `pw-5-page-hello`.
- Trace lines (counts and places only): `pw-vault N|unreadable`,
  `pw-kept N|no-key|failed`, `pw-list N`, `pw-box {parts}`, `pw-sent
  new|changed|known|asked-again`, `pw-offer save|update`, `pw-answer
  save|later|never|away`, `pw-filled`, `pw-page ...`, `pw-hello
  asked|yes|no|unavailable`, `pw-browsers N`, `pw-import ...`, `pw-export
  true|false`, `pw-passkey-removed true|false`, `pw-known` (a page was
  told SKANPro keeps sign-ins for its site).
- On the owner's PC only: Windows Hello's prompt, his real Edge and Chrome
  profiles, a real site's sign-in. Never with his own passwords on the
  screen: a throwaway site account, with his approval.

## Bringing in another browser at every start (D-113)
- Unit tests: `import` (the bookmarks bar of Chromium and Firefox in its
  order, folders and other addresses left out; pages since a moment;
  `whole` only when every file was read; the profile used last is the
  one offered; the files' stamp changes with them), `import::follow`
  (the bar becomes pins, a link taken off is unpinned, a pin taken out
  here stays out), `vault` (`following_a_browser_brings_what_is_new_and_
  follows_removals_there_only`: new, changed there, taken out there at the
  second whole look, taken out here and not brought back, the person's
  own untouched, another source starts afresh), `settings`.
- `tools/dev/pages-e2e.sh`: the page "Nhập dữ liệu trình duyệt"
  (bookmarks counted and ticked, a tick that has nothing is off, the
  bookmarks flag sent), the follow row (off, the profile used last
  chosen, the switch sends its id, the badge on the followed profile,
  the last look's words, another profile chosen, off sends nothing), the
  settings' part "Nhập dữ liệu" (in the list at the side, the link to the
  import page, the switch sent). Pictures `passwords-import-dark.png`,
  `passwords-follow-dark.png`, `settings-import.png`.
- The Windows smoke test, section 11b: the runner has no browser data, so
  `tools/ci/fake-browser.py` makes an Edge profile in
  `%LOCALAPPDATA%\Microsoft\Edge\User Data` (Chromium's when Edge's own
  is there): the key sealed by DPAPI for the runner's account
  (`native.cs` `Seal`), two passwords in `v10` AES-256-GCM, two links and
  a folder on the bar, two pages. A new profile (`ci-data-follow`): 6 s
  with nothing asked or brought, then the switch in settings' part
  "Nhập dữ liệu" pressed: `follow-look` with 2 sign-ins, the pages and 2
  pins, `follow_from` written, `pins.json`, the vault and `follow.json`
  with no password. Then that profile is changed (a
  password changed, a sign-in taken out, a link off the bar, one on, a
  page) and SKANPro started again: one look by itself, nothing in front
  of the page, then the second look 10 s later takes the sign-in out;
  the passwords page (one row, the switch on, the profile chosen), the
  switch pressed off: what came stays. Last, the three passwords are
  looked for in every `out\*.txt` and `out\*.log`. Pictures
  `follow-1-settings`, `follow-2-page`.
- Trace lines (counts only): `follow-look <browser> added N
  updated N removed N waiting N locked N failed N whole true|false visits
  N pinned N unpinned N`, `follow-look same|gone`, `follow-off`,
  `follow-page <browser>` (chosen on the page), `pw-import ... pinned N`.
- On the owner's PC: his own Edge profile with his approval (the switch,
  what came, a bookmark added in Edge then SKANPro brought to the front
  after 2 minutes).

## Pinned shortcuts in the top bar (D-093, D-160, D-161)
- Unit tests: `pins` in the core (only web pages, at most 100, toggling,
  icons taken from the page, an incognito window changes nothing, a
  broken file set aside), the settings (`pins_shown` on by default, and on
  again where an old file said `pins_always: false`), the keys (Ctrl+D,
  Ctrl+Shift+B, both the page's first), the menus (the main menu's two
  lines, a pin's menu, the "»" menu with no title in the trace).
- Snapshot tests `snapshot_pins`, `the_address_bar_pushes_the_pins_aside_and_keeps_the_newest`,
  `pins_come_out_for_the_pointer_and_open_what_they_pin`,
  `the_pin_in_the_address_bar_pins_the_page`: out at rest, right against
  the address pill, the newest nearest it (inside out); a press on the
  address pill makes it wide and pushes them aside, never under it, the
  oldest folding behind "»" first, and back where they were after; with
  the switch off nothing at rest, out after the pointer rests in the bar
  (not at once) and back a moment after it leaves; a press / middle press
  / right press giving `PinOpen` / `PinOpen { middle }` / `PinMenu` (a
  press while typing lets the address go); the star with no pointer on
  the pill, still there while the pill is pressed, gone once something
  else is typed. Look at `topbar-pins-rest-*.png`,
  `topbar-pins-typing-*.png`, `topbar-pins-pushed.png`,
  `topbar-pins-hover-*.png` (the pill shows the pin's title and site),
  `topbar-pins-more.png` (a narrow window, the "»" chip),
  `topbar-pin-button.png`, `topbar-pin-focused.png` and `topbar-pinned.png`.
- `tools/dev/pages-e2e.sh`: the settings page lists the pins with their
  icons and sites, "Bỏ ghim" posts `pins.remove` with the address, the
  switch posts `pins_shown`, the shortcut list has Ctrl+D, and with
  nothing pinned it says how to pin.
- `tools/dev/mini-e2e.sh`, "page keys": Ctrl+D and Ctrl+Shift+B said to the
  browser, Ctrl+Shift+D, Ctrl+B and Ctrl+Shift+K not, and not a key the
  page uses itself (a listener the page puts on the window after ours).
- The Windows smoke test, after the band part: the star (`pin`) in the
  address bar with the pointer away; Ctrl+D in `long.html` (`pin added 0
  1`), its chip beside the address bar and staying there, a second pin
  (`zoom.html`) nearer the address bar than the first (picture
  `26l-pinned`); a press on the address bar makes it wide and keeps every
  chip left of it and right of the buttons, the newest first among those
  that still fit (in its 900 px window none do), the star still in it
  (`26m-pins-pushed`), back where they were once it lets go; a press
  on a chip opens `long.html` in the tab in front; Ctrl+Shift+B puts them
  away (`pins-always off`), the pointer on the bar's empty stretch (the
  caption) calls them out (`26n-pins-called`), they go when it leaves,
  Ctrl+Shift+B brings them back for good; `pins.json` written; Ctrl+D
  takes both pins away again. The main menu's lines include "Ghim trang
  này" and "Luôn hiện lối tắt đã ghim".
- Trace lines: `pin added|removed AT COUNT`, `pin full|refused -1 COUNT`,
  `pin-open AT here|behind` (`more here` from the "»" menu),
  `pins-always on|off` (the setting is `pins_shown`; the trace kept its
  name); the chips are `pin0`, `pin1`... and `pinmore` in the `top`
  line's parts while they are out, the star is `pin`.

## Dragging tabs in the dock (D-162)
- Unit tests in `dockbar`: `a_tab_dragged_back_and_forth_lands_every_time`
  (six drags, each lands where it is let go, the tiles at rest after),
  `picking_up_the_tab_in_front_moves_it_nowhere`,
  `a_dragged_tile_stays_under_the_pointer_while_the_pill_moves`,
  `the_dock_does_not_tuck_away_from_under_a_press`.
- The Windows smoke test, after the pins part: four tabs, the first
  picked up, then taken to the third place and back three times with the system's own
  mouse (`dock-drag start|drop AT` six times, each drop where it was let
  go, picture `26o-dock-drag-held` while held), after every drop the
  `dock` line at rest and unchanged while the pointer moves over the page;
  a drag to the last place; a tab let go far above the dock, over the
  page, goes back and stays.
- Trace lines: `dock-drag start|drop AT` (the tab's place, after the
  drop), `dock-held [...]` (while a tab is held and the others have come
  to rest: every tile in the tabs' order, the held one `null`; the smoke
  test aims at a place by it, since the tab in front folds into a tile
  when picked up and the pill closes up, and lets go half a place past
  the middle of the tile it is to take the place of), `press-lost Left|Right|Middle` (the system said the button was up
  for 150 ms while the shell still held its press: the release went to
  another window; the app ended the press itself), `dock-tuck held WHY`
  (a page asked the dock away while a tab was held: not done).

## The feedback corner (D-190 to D-192)

- The app's side: `cargo test -p skanpro feedback` (pictures made again,
  EXIF gone, the form). It writes `tools/feedback/sample.form` (ignored by
  git); then `node tools/feedback/test.mjs` reads it as the relay does.
- The relay: `node tools/feedback/test.mjs` (stand-ins for KV, GitHub and
  the rate limiter; no network).
- The page: `tools/dev/pages-e2e.sh`, pictures `feedback-*.png`.
- The real app: `--feedback-to URL` sends to another address in place of
  `feedback.skanmine.com`. `tools/ci/serve.py` stands in for the relay at
  `POST /feedback` and says what the last form held at
  `GET /feedback/last` (lengths, picture kinds and sizes, never the
  words). Both smoke tests use it; Windows also notes what the real relay's
  `/v1/ping` answers (`ready` is false if the token stopped working).
- The trace: `feedback shot WxH`, `feedback added <type> <bytes>`,
  `feedback refused <why>`, `feedback sending <pictures> <bytes>
  system|-`, `feedback sent <pictures> delivered|queued`,
  `feedback failed <why>`. Never the words.
- The deployed relay (his Cloudflare, Worker `skanpro-feedback`): this
  container cannot reach Cloudflare-hosted sites; redeploy through the
  Cloudflare connector and compare the uploaded script's sha256 with the
  file's.

## Windows build by hand
```
cargo build --release -p skanpro --target x86_64-pc-windows-gnu
```
Ship `skanpro.exe` together with `WebView2Loader.dll` and the `shield/` pack.
(The CI build uses the MSVC toolchain and needs no extra DLL.)
Real-world checks happen on the owner's PC: cold start time, memory against
Edge with the same tabs, YouTube (pre-roll, mid-roll, Shorts, live, embedded),
mini player, Google sign-in, downloads, Vietnamese typing (Telex, Unikey).

## macOS build
Built by GitHub Actions on a macOS runner. Nobody on the project owns a Mac,
so the CI screenshots are the only evidence; say so in release notes.
