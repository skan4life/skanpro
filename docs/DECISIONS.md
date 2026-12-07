# Decision log

One entry per decision that a future session would otherwise have to re-derive.
Newest at the bottom. "Owner" is the person the browser is built for.
Status is one of: accepted, superseded (say by what), open.

## D-001 Engine: the system WebView, through `wry` (accepted, owner's choice, 2026-12-07)
WebView2 on Windows, WKWebView on macOS. The owner picked "option A" from a
card after a plain-language explanation.
Why: it is the only route to full web compatibility (YouTube codecs and DRM,
Google sign-in) with a small download and an engine whose code pages are shared
with the OS. Servo is not ready for daily browsing (0.8, Oct 2026). Bundling
Chromium through CEF costs 150 MB+ and makes us its security patcher.
Consequence: the page itself costs what the engine costs. Our savings come from
everything around it: a native shell, no background services, sleeping tabs and
blocking ads before they load.

## D-002 The shell is drawn natively, not in HTML (accepted, my call)
`winit` + `softbuffer` + `tiny-skia` + `cosmic-text`. The top bar and the dock
are pixels we paint. Rejected: an HTML shell in an extra webview (one more
renderer process, 35 to 60 MB, and the first paint waits for the engine);
GPU toolkits such as egui, iced or gpui (a GPU context costs 40 to 100 MB,
gpui does not cross-compile, Slint has licensing strings).
Consequence: we own a text field, hit-testing and animation. The shell can
paint before the engine has started.

## D-003 Three bands; the dock is a band, not an overlay (accepted, my call)
Top bar, page, dock strip. Native webviews are separate OS surfaces that always
sit above whatever the parent window paints, so nothing we draw can float over
the page. A floating dock would need a second top-level window glued to the
first one and would cover the bottom of every page.
Consequence: hover and bounce effects must fit inside the dock strip, so the
strip keeps headroom above the tiles.

## D-004 Internal pages are HTML on a custom protocol (accepted)
New tab, settings, shield, history and downloads are small static pages served
from memory at `skanpro://localhost/<page>` (WebView2 sees
`https://skanpro.localhost/<page>`). They talk to Rust through
`window.ipc.postMessage`. Privileged messages are honoured only when both the
message source and the tab URL are internal.

## D-005 Shield: adblock-rust in process, uBlock Origin data (accepted, my call)
Engine: Brave's `adblock` crate. Data: uBlock Origin's own lists (loaded with
trusted permission so their scriptlets run), EasyList, EasyPrivacy, Peter Lowe
and ABPVN. Scriptlets and redirect resources are generated from uBlock Origin's
source by `tools/shield-pack`. See RESEARCH.md for measurements.
Network layer: Windows answers `WebResourceRequested` for every request;
macOS compiles the same lists to `WKContentRuleList`.
Page layer: scriptlets at document start in every frame, plus a YouTube bundle
that is always registered and gated by hostname.
Rejected: shipping an MV3 extension inside WebView2 (extension API coverage in
WebView2 is partial, costs an extension process, and does nothing for macOS).

## D-006 GPL-licensed data stays outside the binary (accepted)
uBlock Origin scriptlets and most filter lists are GPL-3.0. They ship as a data
pack (`shield/`) next to the executable, with their licences, and are updated
as data. Nothing from them is compiled into `skanpro.exe`.

## D-007 Windows builds are cross-compiled with the GNU toolchain (accepted)
Target `x86_64-pc-windows-gnu` with mingw-w64 from the Linux container.
`webview2-com-sys` links `WebView2Loader.dll` dynamically on GNU targets, so
that DLL ships beside the executable. The MSVC target would need Microsoft's
SDK, which the container cannot download.

## D-008 macOS builds come from GitHub Actions (open: needs the owner's GitHub)
Linking against AppKit and WebKit needs Apple's SDK, which may only be used on
Apple hardware. A hosted macOS runner is the legitimate way. GitHub is not
connected to the project yet.

## D-009 Custom window frame through winit only (accepted for v1)
Windows: undecorated window with shadow (`with_undecorated_shadow`), our own
caption buttons, `drag_window` and `drag_resize_window`. macOS: transparent
title bar with the native traffic lights. No window-procedure subclassing in
v1, so the Windows 11 snap-layout flyout on the maximize button is missing
(Win+Z and drag-to-edge still work).

## D-010 Fonts are loaded from a short list, not by scanning the system (accepted)
Scanning every installed font costs 100 ms or more at startup. We load the
system UI font plus a fixed list of fallback files (emoji, CJK, Thai, Indic).

## D-011 One thread owns all state; no async runtime (accepted)
Everything lives on the main thread. Engine callbacks post `UserEvent`s through
the event-loop proxy. Background work (list downloads, favicon fetches, filter
compilation) runs on plain threads and reports back the same way. No tokio.
When nothing animates the loop sleeps in `ControlFlow::Wait`: idle CPU is zero.

## D-012 Storage is JSON files (accepted)
Settings, session, history, bookmarks and shield state are small. JSON keeps
the build free of C dependencies (no SQLite), which keeps cross-compiling easy.

## D-013 i18n: flat JSON catalogs (accepted, owner's requirement)
`assets/locales/en.json` is the source of truth, `vi.json` is the default
shipped language. Code, comments and keys are English. Shell and pages share
the catalogs. A key missing in a locale falls back to English.

## D-014 Popups open as normal tabs in v1 (accepted, revisit)
`window.open` and `target=_blank` become new tabs by URL. The opener link is
lost, which breaks sign-in popups that post a message back to the opener.
Fix later by handing WebView2 a pre-created spare webview.

## D-015 No telemetry (accepted, owner's requirement by implication)
Shield keeps a local diagnostics log (hostname only). Nothing leaves the
machine unless the owner exports a report from the Shield page.

## D-016 Linux/X11 exists only to develop and test (accepted)
WebKitGTK behaves closely enough to WKWebView to exercise the shared code in
the cloud container under Xvfb. It is not a deliverable.

## D-017 Address bar v1: inline completion from history, no dropdown (accepted, revisit)
A dropdown would have to be a separate popup window (see D-003). No remote
search suggestions: they would send keystrokes to a third party.

## D-018 Tab sleep ladder (accepted)
Hidden tab: after 30 s ask the engine for low memory, after 5 min suspend it,
after 30 min (or under memory pressure) discard the webview and keep URL,
title and icon. Tabs playing audio are exempt. Restored sessions load lazily.

## D-019 Mini player: native picture-in-picture first (accepted, verify on device)
Try the engine's own PiP. Fall back to moving the tab's webview into a small
always-on-top window.

## D-020 HTTP client for our own requests: `ureq` + native TLS (accepted)
Used for filter-list updates and favicons. Uses the OS trust store and keeps
the binary small.

## D-021 SmartScreen lookups are off (accepted, revisit if the owner asks)
WebView2 is started with `--disable-features=msSmartScreenProtection`.
SmartScreen sends every navigation to a Microsoft service, which costs time
and tells a third party where the user goes. Shield's badware and phishing
lists (uBlock Origin "Badware risks", loaded in M2) cover the same ground
locally. Cost: no cloud reputation check for downloads.

## D-022 Palette: neutral greys and the system accent (accepted, replaces the first palette)
The first palette (warm cream background, orange accent) was dropped before
anything shipped: cream plus a clay or orange accent is one of the most
recognisable looks of machine-generated pages, and the owner's brief says
the UI must not look AI-made. The chrome now uses neutral greys with a trace
of blue, like the window frames of Windows 11 and macOS, and the operating
system's accent colour (its default blue until the per-OS lookup is wired).
The dock and its motion are the one bold element. Tokens: docs/UI.md.

## D-023 Windows frame: keep the native frame and take over the caption (accepted, supersedes D-009)
An undecorated winit window cannot be resized from its left and right
edges once a child webview covers them. Instead the window keeps its
normal styles and a window subclass answers `WM_NCCALCSIZE` (no caption,
resize borders kept, top inset fixed when maximised) and `WM_NCHITTEST`
(`HTCAPTION` over the empty top bar, `HTMAXBUTTON` over our maximise button
so Windows 11 shows snap layouts). macOS keeps its traffic lights with a
transparent title bar; Linux keeps the default decorations.

## D-024 Builds and tests run on GitHub Actions (accepted)
The repository is `skan4life/skanpro` (private). `.github/workflows/build.yml`
builds the MSVC Windows binary and the macOS binary on GitHub's machines,
runs a smoke test with a screenshot and pushes the result to the orphan
branches `dist-windows` and `dist-macos`. Runs are started by hand
(`workflow_dispatch`): macOS minutes are billed at ten times the Linux rate
on private repositories, Windows at twice, so a run is started only when
there is something worth checking. Day-to-day work is compiled and tested in
the Linux container, with `cargo check` for the other two targets.

## D-025 A window that a page opens is a tab, made on the spot (accepted, supersedes D-014)
Sign-in windows (Google, Facebook, banks) are opened with `window.open` and
talk to the page that opened them; a new tab made from the address alone
cannot. All three engines accept a view that the application creates while
the request is still being answered, so that is what happens: the engine
callback builds the view (`Maker::popup` in `web.rs`), parks it under a key,
and the app adopts it into a tab right after its opener, in front only if
the opener is. Size and position asked for by the page are ignored: it is
always a tab, never a floating window.
Refused: a request with no click behind it (Windows: `IsUserInitiated`,
which our own `NewWindowRequested` handler notes before wry asks us;
WebKitGTK refuses these by itself; macOS still to do), anything that is not
http(s) or empty, and more than eight windows waiting at once.
`window.close()` closes the tab. A page cannot close the browser that way:
if it was the last tab, a new tab page takes its place.

## D-026 Shortcuts pressed inside a page (Windows) (accepted)
While a page has the keyboard, key presses go to the engine's process, not
to our window. WebView2's `AcceleratorKeyPressed` reports them before the
page sees them; we take every shortcut in `keys::command_for` except Reload
and DevTools, which the engine does by itself (`Command::engine_does_it`).
Back and Forward are taken too, so that the navigation guard knows the
browser asked. Modifier keys are read with `GetKeyState` inside the handler,
as Microsoft's own sample does. Find, print, zoom and the rest stay with
the engine's built-in accelerators. Keys that pages use are left alone
outside macOS: Ctrl+Y (redo), Ctrl+[ and Ctrl+] (indent in web editors);
History is Ctrl+H and Downloads Ctrl+J there. Alt+F4 is mapped to Quit
because Windows does not close the window while a page has the keyboard.

## D-027 Anyone may navigate to the new tab page (accepted)
The navigation guard keeps web pages away from `skanpro://` pages. The new
tab page is now exempt: the engine's own Back (mouse button, swipe) does
not ask us first, and going back to the new tab page has to work. That page
has nothing a stray navigation could change. Settings and the other
internal pages stay guarded.

## D-028 The frame is taken over by standing in front of winit's window procedure (accepted, refines D-023)
`SetWindowLongPtrW(GWLP_WNDPROC)` plus `CallWindowProcW`, not comctl32's
subclassing (which would need the v6 manifest to be reliable). State is in
a thread-local: one window per thread. winit goes on believing in a title
bar, so every size we set goes through `frame::outer_size`, and a change of
scale is corrected through winit's `inner_size_writer`
(`platform::rescaled_size`) instead of handling `WM_DPICHANGED` ourselves,
which would fight winit. Our maximise button answers `HTMAXBUTTON` so that
Windows 11 offers snap layouts over it; the system then counts it as frame
and winit hears nothing of the pointer there, so those few mouse messages
are passed on as `FrameEvent`s. The top 6 logical pixels resize the window
unless it is maximised.

## D-029 The window is born hidden, placed, painted, then shown (accepted)
`with_visible(false)`, then `platform::place` (whole on one screen; centred
the first time; where it was if that screen still exists), the tabs go into
the dock, `platform::show` (on Windows straight to maximised with
`SW_SHOWMAXIMIZED` when it was), one paint, and only then the first page
view, which takes the engine's start-up with it. Nothing flashes, nothing
jumps, and the chrome is there before the engine is.

## D-030 A page that fills the screen gets the whole window (Windows) (accepted)
WebView2 leaves element fullscreen to the application:
`ContainsFullScreenElementChanged` puts the window into borderless
fullscreen and hides the shell; only the tab in front may ask. Switching
tabs ends it (the page is told with `document.exitFullscreen()`). On macOS
WebKit does all of this itself.

## D-031 `--trace FILE` (accepted)
The app can write what happened and when to a file: start-up phases, page
loads, where the top bar's parts are, how many tabs there are. On Windows
the clock starts when the system created the process, so the time before
`main` counts. It exists to measure start-up honestly and to give the smoke
tests facts to check instead of pixels. Nothing is written unless asked for
and nothing leaves the machine (D-015 stands).

## D-032 The accent colour comes from the system (Windows) (accepted)
`UISettings.GetColorValue`: `AccentDark1` on the light theme and
`AccentLight2` on the dark one, the shades Windows itself uses for accent
coloured controls on each. Read at start and when the theme changes.

## D-033 A key that was already down when the window got the keyboard is not typed (accepted)
winit reports every key that is held at the moment the window receives the
keyboard as a press, marked `is_synthetic` (RESEARCH.md 7). The L of a
Ctrl+L pressed inside a page arrived that way and was typed into the
address bar. The shell handles only presses that are not synthetic: nobody
typed those here. A key that is still held after that auto-repeats with
real presses, which is typing, and is taken.

## D-034 Taking the keyboard never pulls the window to the front (accepted)
The shell takes the keyboard from a page with `SetFocus` on our own window
(wry's `focus_parent`), nothing more. winit's `focus_window` does more than
that on Windows and macOS: when the window is not the one in front it fakes
an Alt key press and calls `SetForegroundWindow`, or activates the app over
whatever the person is using. A page that finishes loading in a background
window must not do that. It is still called on X11 (development only),
where the window manager has to be asked for the keyboard.

## D-035 The first picture waits only for the UI font (Windows) (accepted, refines D-010)
On a machine that had just started, 315 of the 440 ms before the window
showed went into opening fifteen font files (measured on the CI runner;
2 ms once Windows has them in memory). The shell draws with two of them,
Segoe UI regular and semibold. Only those are loaded before the first
picture. The rest (emoji, symbols, Chinese, Japanese, Korean, Thai, Indic)
are looked up on a thread of their own from the first moment and handed
to the shell when they are there (`MoreFonts`, `Shell::add_fonts`): the
text cache is dropped, the dock laid out again, the bands repainted. With
warm files they arrive before the first picture; with cold ones a title in
such a script shows boxes for a moment and then the letters. Bold was
never drawn and is no longer loaded. macOS and Linux still load everything
at the start, until it is measured there.

## D-036 Alt on its own does nothing (Windows) (accepted)
Alt pressed and let go inside a page reached our window as the system
command for "walk the menu bar with the keyboard". The window has no menu
bar, so Windows went into a menu mode nobody could see and swallowed the
next key press (Ctrl+T after it did nothing). The frame answers that
command itself when it comes without a key (Alt or F10 alone). With a key
it goes on to Windows as before: Alt+Space opens the window's own menu.
