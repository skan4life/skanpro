# Progress

The single place that says where the project stands. Update it in the same
change as the work it describes. Newest log entry first.

## Where things are
| Milestone | State |
|-----------|-------|
| M0 Research and project documents | done |
| M1 Shell and browsing (window, top bar, dock, tabs, internal pages, session) | works on Linux and on real Windows, where a smoke test of some 60 checks uses it like a person (TESTING.md); macOS glue compiles but has never run |
| M2 Shield (network blocking, scriptlets, YouTube, counter, settings, diagnostics) | not started (core proven in a spike) |
| M3 Lightness (tab sleep ladder, alpha presenter, measurements against Edge) | not started |
| M4 Mini player, downloads, history, favicons, settings polish | not started |
| M5 Packaging and the two deliverables | not started |

## Waiting on the owner
Nothing blocks the work right now.
- Later: where Shield data updates are hosted, and code signing (unsigned
  builds trigger SmartScreen and Gatekeeper warnings).
- Real YouTube, Google sign-in and Vietnamese typing (Telex, Unikey) can only
  be checked on the owner's PC, once there is a Windows build worth trying.

## Where the code lives
- GitHub: `skan4life/skanpro` (private), branch `main`. Build results are on
  the orphan branches `dist-windows` and `dist-macos` (TESTING.md).
- Working copy: cloud container, `/home/claude/skanpro` (lost after 30 days
  of inactivity; clone from GitHub again).
- Mirror for other sessions: `/mnt/project-files/skanpro/` (source tarball,
  docs and deliverables; `tools/sync.sh`).
- Owner's PC: `E:\Tạo Web SKANPro` (source and builds are copied there).

## What the app does today (M1)
- Window with three bands: top bar (back, forward, reload/stop, address
  pill, shield and menu buttons, and on Windows our own minimise, maximise
  and close), the page, the bottom dock with the tabs.
- Windows: no title bar. The frame is ours (D-023, D-028): the empty part
  of the top bar moves the window, a double click there maximises, the top
  edge resizes, the maximise button brings up Windows 11's snap layouts.
  The window is placed whole on a screen, centred the first time, where it
  was after that (also maximised), and is painted before it is shown.
- One child webview per tab. Restored tabs stay asleep (no webview) until
  they are shown.
- Address bar: typing, selection, clipboard, IME, search-or-address
  resolution (Google by default), security mark (lock / warning).
- The keyboard is either in the address bar or in the page, and the app
  knows which: a new tab starts in the address bar, a click in the page or
  Enter or Esc hands it to the page, Ctrl+L takes it back, a letter typed
  on the new tab page lands in the address bar.
- New tab page (starter tiles, most visited sites once there is history)
  and settings page, served from the binary. Settings apply at once: dock
  size, compact dock, theme, reduced motion, language, search engine,
  restore session.
- Links with `target=_blank` and `window.open` become tabs, with their
  opener (D-025); a window nobody clicked for is refused. `window.close()`
  closes the tab. Web pages can neither navigate to nor open `skanpro://`
  pages.
- A page can fill the screen (video fullscreen); Esc gives the window back.
- Session and window geometry saved (2 s debounce) and restored.
- Shortcuts (`crates/skanpro/src/keys.rs`), also while a page has the
  keyboard: new/close/reopen tab, next/previous tab, tab 1-9, focus
  address, reload, stop, back/forward, devtools, settings. History,
  downloads and mini player are in the table but have nothing behind them
  yet.
- The accent colour is the system's (D-032).
- `--trace FILE` (D-031) for start-up numbers and for the smoke tests.
- 72 unit and snapshot tests (14 app, 44 core, 14 UI), a Linux smoke test
  (23 checks) and the Windows one on CI.

## Measured on real Windows
GitHub's hosted runner: Windows Server 2025, 4 virtual cores, no GPU,
WebView2 158. Times are milliseconds since Windows created the process,
one start each (the runner is a shared machine and single starts differ by
a factor of two; the smoke test now times five starts in a row, quote the
middle one from the next run on). See RESEARCH.md 8 for the breakdown.

| | first start of a fresh machine | later starts |
|---|---|---|
| window on screen, chrome painted | 140 (438 before D-035) | 82 to 164 |
| first page view made (the engine starts here) | 2003 | 557 to 1129 |
| first page loaded | 2142 (new tab page) | 687 (example.com) |

Memory with one small page: `skanpro.exe` 8 MB private (32 MB working
set); the six WebView2 processes 91 to 95 MB private together. Edge on the
same machine has not been measured yet (M3).

## Known issues and debts
Windows:
- No exe icon, no manifest (DPI awareness comes from winit), no single
  instance check: two instances would share one profile folder.
- The menu button opens Settings; the tab menu and the shield button do
  nothing yet.
- The caption buttons do not dim while another window is in front.
- Alt+Space opens the window's own menu; Esc closes it but, as on any
  window, Windows stays in its menu mode until the next key press, which
  is lost. A title bar shows that by a highlighted icon; ours shows
  nothing. (Chromium draws that menu itself with `TrackPopupMenu`.)
- Corners are square and there is no Mica on the CI machine (it renders
  without a GPU); look at both on the owner's PC.
- Shortcuts while devtools or a `<select>` popup has the keyboard: not
  checked.
- The page view is made on the UI thread and that takes 0.5 s (2 s on a
  cold machine), during which the chrome is painted but does not animate.

macOS (compiles and lints from Linux, never run):
- `javaScriptCanOpenWindowsAutomatically` must be turned off through
  `with_webview_configuration` (it defaults to on).
- Shortcuts while the page has focus need a real menu bar (`muda`).
- Stop uses `window.stop()`; use the native `stopLoading`.
- winit does not report first-responder changes, so the address bar cannot
  tell when the page took the keyboard.
- Taking the keyboard for the address bar relies on wry's `focus_parent`
  alone since D-034; check that it is enough.
- All system fonts are still loaded before the first picture (D-035 is
  Windows only so far).

Everywhere:
- Tabs show a letter on a tinted tile; real favicons come in M4.
- Downloads, find in page, zoom, printing: not handled.
- Middle click and Ctrl+click do not open a background tab yet.
- Linux (development only) pumps GTK every 5 ms, so it idles at about
  1.5 % CPU. Windows and macOS sleep in `ControlFlow::Wait`.
- A hover sweep across the dock cost about 40 % of one core in the debug
  profile. Measure in release in M3 before optimising.
- The code is not rustfmt-formatted (lines up to 150); do not run
  `cargo fmt` without a `rustfmt.toml` and a commit of its own.

## Next steps
1. Windows leftovers: exe icon and manifest, single instance, the three
   menus (main, tab, shield).
2. M2 Shield.
3. macOS pass, then one macOS CI run (ten times the price of Linux
   minutes, so batch the fixes).
4. M3: tab sleep ladder, Edge on the same runner for comparison, Mica.

## Log
### 2026-12-07 (fifth session)
- Four runs on real Windows so far. The last three showed 16, 1 and 1
  failures, and all 18 were the test script's own: a function hidden by
  an alias, a bare `-20` passed as text, an edge dragged into Windows'
  own snap zone (TESTING.md, "Traps"). The script now lists its own
  errors, and a first CI step checks it before the build.
- Real bugs found by using the browser on Windows, and fixed: Ctrl+L
  inside a page typed an "l" into the address bar (D-033); Alt alone
  inside a page swallowed the next key press (D-036); taking the keyboard
  for the address bar could pull a background window to the front (D-034).
- Start-up: the trace says where the time goes. On a cold machine 315 of
  438 ms were font files; the first picture now waits only for the UI
  font and the window is up after 140 ms there (D-035).
- Verified on Windows for the first time: our frame (maximise with snap
  layouts, move, double click, resize, minimise, close, restore of place
  and of the maximised state), the keyboard hand-over between address bar
  and page, windows opened by pages and the refusal of unasked ones,
  fullscreen, Alt+F4, keys that arrive in one burst, titles in other
  scripts, the window menu on Alt+Space.

### 2026-12-07 (fourth session)
- Windows pass (D-025 to D-032): our own frame, shortcuts inside pages,
  windows that pages open, window placement, fullscreen, the trace, the
  system accent colour. Smoke tests for Linux and Windows.

### 2026-12-07 (third session)
- First run of the real app on real Windows (GitHub runner, Windows Server
  2025, WebView2 158): it starts, shows the Vietnamese new tab page, loads
  example.com on the second start and restores the session. Window ready
  after 954 ms on a cold VM (includes starting WebView2). Memory with the
  new tab page only: `skanpro.exe` 31 MB working set / 7 MB private; the
  six WebView2 processes together 87 MB private. Seen in the screenshots:
  the first window was placed half off a 1024x768 screen (no placement
  logic yet), and an inactive new tab page is a magnifier tile that reads
  like a button.
- Finished the M1 application: `crates/skanpro` (event loop, tab host,
  internal pages, keys, platform glue, presenter) on top of `skanpro-ui`.
- Dropped the cream and orange palette for neutral greys and the system
  accent (D-022): cream with a clay accent is the most common look of
  generated pages, which the owner explicitly does not want.
- Internal pages: `skanpro://localhost/<page>`; the WebView2 spelling
  `https://skanpro.localhost/` is trusted on Windows only.
- Navigation guard rewritten (`web::Shared::may_navigate`) after finding
  that frame navigations consumed the old one-shot permission.
- Found and fixed: second webview on Linux panicked on a duplicate custom
  protocol; typing on the new tab page replaced the previous character;
  the address bar lost focus at start on Linux.
- CI now runs on request only, per system (D-024).

### 2026-12-07 (second session)
- Owner connected GitHub and created the private repository.
- CI builds and smoke-tests on hosted Windows and macOS runners; the window
  spike ran on both.
- `skanpro-core` written with tests: settings, i18n, omnibox, tab strip,
  dock layout, springs, history, session.

### 2026-12-07 (first session)
- Owner chose the system WebView engine (D-001) and sent the six-point brief
  (SPEC.md).
- Researched wry, WebView2, WKWebView, adblock-rust, uBlock Origin's YouTube
  rules. Proved the ad-blocking core in a spike: uBO lists + generated uBO
  scriptlets through adblock-rust remove ad payloads from YouTube-shaped
  responses in real Chromium (RESEARCH.md sections 3 and 4).
- Wrote SPEC, the design document, DECISIONS, RESEARCH, UI, TESTING.
- Created the Cargo workspace (four crates) and a first window + child
  webview spike to prove the toolchain for Linux and Windows.
