# Testing

## Every change
```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo clippy -p skanpro --target x86_64-pc-windows-gnu    # Windows glue
tools/dev/check-macos.sh clippy                           # macOS glue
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
  anything else is an address to open.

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
What comes back: the binary, `1-newtab.png` (fresh profile), `2-page.png`
(second start with `https://example.com`: restored session plus one tab),
`run.log` (start-up time, memory per process, WebView2 version, profile
folder listing), `BUILD_INFO.txt`. The smoke scripts never fail the job, so
read `run.log` for "EXITED EARLY".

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
