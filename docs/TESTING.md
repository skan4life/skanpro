# Testing

## Every change
```
cargo test --workspace
cargo clippy --workspace --all-targets
```
Pure logic (settings, i18n, omnibox, tab strip, dock layout, springs,
history, session, shield bookkeeping) is unit-tested in its own crate.

## UI snapshots
`skanpro-ui` renders the whole shell into a pixmap without a window.
`cargo test -p skanpro-ui -- snapshot` writes PNGs to `target/snapshots/`.
Look at them after any change to drawing code: light and dark, the three dock
sizes, compact, many tabs, long titles, Vietnamese text.

## Running the real app in the container (Linux, X11)
```
Xvfb :99 -screen 0 1400x900x24 & export DISPLAY=:99
WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  target/debug/skanpro --data-dir /tmp/skan-data http://127.0.0.1:8000/
import -window root /tmp/shot.png        # screenshot
xdotool mousemove 500 860 click 1        # drive it
```
Most of the public web is not reachable from the container; serve test pages
from a local HTTP server.

## Shield end-to-end
`tools/shield-e2e` starts a local page that imitates YouTube's player data
flow, injects the scriptlets Shield would inject, and checks in headless
Chrome that the ad fields are gone and nothing threw.

## Windows build
```
cargo build --release --target x86_64-pc-windows-gnu
```
Ship `skanpro.exe` together with `WebView2Loader.dll` and the `shield/` pack.
Real-world checks happen on the owner's PC: cold start time, memory against
Edge with the same tabs, YouTube (pre-roll, mid-roll, Shorts, live, embedded),
mini player, Google sign-in, downloads, Vietnamese typing (Telex, Unikey).

## macOS build
Built by GitHub Actions on a macOS runner (universal binary). The workflow
launches the app, takes a screenshot and uploads it with the build.
Nobody on the project owns a Mac, so say so in release notes.
