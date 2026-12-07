# Progress

The single place that says where the project stands. Update it in the same
change as the work it describes. Newest log entry first.

## Where things are
| Milestone | State |
|-----------|-------|
| M0 Research and project documents | done |
| M1 Shell and browsing (window, top bar, dock, tabs, internal pages, session) | works on Linux and on real Windows (CI run of 22ca91a); macOS glue compiles but has not run; platform passes below still open |
| M2 Shield (network blocking, scriptlets, YouTube, counter, settings, diagnostics) | not started (core proven in a spike) |
| M3 Lightness (tab sleep ladder, alpha presenter, measurements against Edge) | not started |
| M4 Mini player, downloads, history, favicons, fullscreen, settings polish | not started |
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
  pill, shield and menu buttons), the page, the bottom dock with the tabs.
- One child webview per tab. Restored tabs stay asleep (no webview) until
  they are shown.
- Address bar: typing, selection, clipboard, IME, search-or-address
  resolution (Google by default), security mark (lock / warning).
- New tab page (starter tiles, most visited sites once there is history)
  and settings page, served from the binary. Settings apply at once: dock
  size, compact dock, theme, reduced motion, language, search engine,
  restore session.
- Links with `target=_blank` and `window.open` become tabs. Web pages can
  neither navigate to nor open `skanpro://` pages.
- Session and window geometry saved (2 s debounce) and restored.
- Shortcuts (`crates/skanpro/src/keys.rs`): new/close/reopen tab,
  next/previous tab, tab 1-9, focus address, reload, stop, back/forward,
  devtools, settings. History, downloads and mini player are in the table
  but have nothing behind them yet.
- 67 unit and snapshot tests (10 app, 44 core, 13 UI).

## Known issues and debts
Windows (nothing of this has run on real Windows yet):
- The native title bar is still there; the plan is our own frame with
  caption buttons drawn in the top bar (D-023). `caption_buttons()` returns
  false until then.
- Shortcuts do not work while the page has keyboard focus: needs
  WebView2's `AcceleratorKeyPressed`.
- `window.open` without a user gesture is not blocked: needs our own
  `NewWindowRequested` handler that reads `IsUserInitiated` (RESEARCH.md 1).
- The loading indicator starts late (wry reports `ContentLoading`, not
  `NavigationStarting`).
- No exe icon, no manifest (DPI awareness comes from winit), no single
  instance check: two instances would share one profile folder.
- The accent colour is a fixed blue, not the system accent yet.
- Alt-Tab away and back: check that keyboard focus returns to the page
  (`platform::focus_went_to_page`).

macOS (compiles and lints from Linux, never run):
- `javaScriptCanOpenWindowsAutomatically` must be turned off through
  `with_webview_configuration` (it defaults to on).
- Shortcuts while the page has focus need a real menu bar (`muda`).
- Stop uses `window.stop()`; use the native `stopLoading`.
- winit does not report first-responder changes, so the address bar cannot
  tell when the page took the keyboard.

Everywhere:
- Tabs show a letter on a tinted tile; real favicons come in M4.
- The menu button opens Settings; the tab menu and the shield button do
  nothing yet.
- Fullscreen video, downloads, find in page, zoom, printing: not handled.
- Linux (development only) pumps GTK every 5 ms, so it idles at about
  1.5 % CPU. Windows and macOS sleep in `ControlFlow::Wait`.
- A hover sweep across the dock cost about 40 % of one core in the debug
  profile. Measure in release in M3 before optimising.

## Next steps
1. First-start window placement: fit the work area, centre.
2. Windows pass: own frame and caption buttons, accelerator keys, popup
   gesture check, early loading signal, system accent, icon and manifest,
   single instance, menus.
3. M2 Shield.
4. macOS pass, then one macOS CI run (expensive, so batch the fixes).

## Log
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
