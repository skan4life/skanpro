# Testing

## Every change
```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo clippy -p skanpro --target x86_64-pc-windows-gnu    # Windows glue
tools/dev/check-macos.sh clippy                           # macOS glue
tools/dev/smoke-linux.sh                                  # the app itself, about a minute
```
Pure logic (settings, i18n, omnibox, tab strip, dock layout, springs,
history, session, shield bookkeeping) is unit-tested in its own crate.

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

On X11 a key goes to the window under the pointer when that window is
inside the one with the keyboard, so there the page gets the keys whenever
the pointer is over it, whatever the app asked for. The script moves the
pointer over the top bar or over the page before it presses a key
(`over_bar`, `over_page`). Windows and macOS do not work like that; who
really has the keyboard is checked on Windows.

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
```
`top` is written whenever the top bar's layout changes; the smoke tests
take the buttons' places from it instead of guessing. Use the trace for
start-up numbers: `window-shown` is when the user sees the browser,
`load-finished` when the first page is there. Between `window-created` and
`window-shown` the marks `colours-read`, `shell-ready`, `surface-ready`,
`host-ready`, `laid-out` and `on-screen` say where the time went, and
`more-fonts` says when the fonts for emoji and other scripts arrived
(D-035). Any part of the program can add a line: `trace::note`.

The last four kinds are the keyboard's journal. A `key` line says a key
reached the browser through the window (`shell`) or was handed over by the
page that has the keyboard (`page`), and what it was taken for. What was
typed is never written, only how many characters.

## Shield end-to-end
Not in the repository yet (it moves in with M2). The research spike in the
cloud container, `/home/claude/research/spike` (`gen-resources.mjs`, `e2e/`),
starts a local page that imitates YouTube's player data flow, injects the
scriptlets Shield would inject, and checks in headless Chrome that the ad
fields are gone and nothing threw. RESEARCH.md sections 3 and 4 describe it
well enough to rebuild if the container is gone.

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
What comes back from Windows: the binary; `run.log` with one PASS or FAIL
line per check, `note:` lines for things that are looked at rather than
judged, memory per process at three moments, the WebView2 version, the
start-up lines of the trace and the times of five starts in a row with the
middle one of each (the number to quote: one start on a shared machine
says little); `trace1.txt` to `trace4.txt`, `start1.txt` to `start5.txt`;
numbered
screenshots (`01-newtab.png` ... `14-window-menu.png`); `BUILD_INFO.txt`.
The script (`tools/ci/smoke-windows.ps1`, with `tools/ci/native.cs` for
what it needs from Windows) does what the Linux smoke test does and then
the Windows-only part: who has the keyboard after every step (the address
bar or the page, by Windows' account and by the app's), our own frame
(maximise, drag by the top bar, double click, resize from the top and the
bottom edge, minimise, close, how it looks behind another window), a page
filling the screen, Alt+F4, two restarts (same place; maximised), and a
last start for keys that arrive all at once, Alt on its own, a title in
other scripts and the window's own menu. It moves the real pointer and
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

Only REST works for `gh` here (`gh api`); `gh run`, `gh pr` and GraphQL are
refused.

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
