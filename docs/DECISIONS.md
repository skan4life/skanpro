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

## D-037 Shield's lists: thirteen in six groups (accepted)
`skanpro-shield/src/catalog.rs` is the whole list. On by default: ads
(uBlock filters, unbreak, quick fixes, EasyList, Peter Lowe's hosts),
privacy (uBlock privacy, EasyPrivacy), malware (uBlock badware) and
Vietnamese sites (ABPVN). Off by default, one switch each on the settings
page: cookie notices and annoyances. Nine lists are in use by default, and
no list is chosen one by one: a person decides about kinds of things, not
about file names.
Only uBlock Origin's own lists are trusted, which is what lets a list use
the scriptlets that rewrite what a page receives (the YouTube rules need
them). Any other list that tries is ignored for that rule.
Each list has several addresses, tried in turn (uBlock Origin publishes its
lists on four hosts). The copies come from uBlock Origin's own mirror of
other people's lists where it has one: those are the copies uBlock Origin
itself ships and has checked.

## D-038 The data pack beside the program (accepted, carries out D-006)
`tools/shield-pack/build.sh` makes a folder with `resources.json` (uBlock
Origin's scriptlets and stand-in resources, generated from `gorhill/uBlock`
at the release named in `tools/shield-pack/UBLOCK_REF`, 1.77.4 today) and
`lists/` (today's copy of every list in the catalog). It ships beside the
exe as `shield\` (in the app bundle on macOS: `Resources/shield`), so the
first start of a fresh install blocks at once, without a download. The
program finds it with `shield::find_pack` (`SKANPRO_SHIELD_PACK` names
another folder, for development).
All of it is other people's work under GPLv3 or CC BY-SA. It is data the
program reads, never part of the binary, and the pack's `README.txt` names
every source and licence.
The pack is made once per CI run on a Linux machine (job `pack`, the
cheapest minutes) and handed to the Windows and macOS builds.
The release of uBlock Origin is pinned because its scriptlets are code that
runs inside every page: a new release is taken on purpose, after
`tools/dev/shield-e2e.sh` has passed with it, not whenever a build happens
to run. The lists are not pinned: they are data that must be fresh.

## D-039 `!#if` sections of the lists are resolved by us (accepted)
uBlock Origin's lists carry sections for one browser family or one
capability (`!#if env_firefox`, `!#if !cap_html_filtering`). The filter
engine does not know these lines and would apply every section, Firefox's
included. `skanpro-shield/src/preprocess.rs` resolves them before the
engine sees the text, by uBlock Origin's own rules (left to right, no
precedence, a condition nobody understands keeps its section). On Windows
the lists are read as Chromium would read them, on macOS and Linux as
WebKit (`Target::current`).

## D-040 The engine is built from the lists at every start, on a thread of its own (accepted)
No compiled engine is kept on disk. Building from text takes 0.1 s in the
container and 0.28 to 0.41 s on the CI's Windows machine for the nine
default lists, on Shield's own thread, while the window comes up. A cache
would save that thread a third of a second nobody waits for and would add a
file that has to be thrown away whenever a list, a setting, the pack or the
engine's version changes.
What the main thread needs is an answer on the spot (WebView2 asks about
every request there), so it holds the finished engine and never builds
one. The very first page is the one case where a request can come before
the engine: it waits for it, but never beyond two seconds after the start
(`FIRST_WAIT`); after that the page loads unfiltered rather than late.
The adblock crate's `single-thread` feature is off, which is what lets the
engine be built on one thread and used on another.

## D-041 Keeping the lists fresh (accepted)
`skanpro-shield/src/update.rs`, driven by Shield's thread in the app. The
first look is 30 s after the start, so that it does not compete with the
pages being restored. Each list has its own rhythm: the quick fixes every
6 hours, most lists daily, annoyances every two days, the hosts file every
four. A server that says "unchanged" (the tag from last time is sent along)
costs a few hundred bytes. What arrives is looked at before it replaces the
stored copy: an error page from a hotel's network must not become the
filter list. A new engine is built only when something changed.
When an advertisement gets through on YouTube (the guard notes a "slip"),
the quick fixes are fetched out of turn, at most once in ten minutes.
`--no-updates` keeps the program from fetching anything: tests must not
depend on the network, and measurements must not have a download in them.
Still open: where SKANPro's own copy of the lists would be hosted if the
public mirrors ever refuse us (PROGRESS.md, "Waiting on the owner").

## D-042 Inside pages: one script per site, registered with the view (accepted)
What Shield does inside a page (scriptlets, hiding elements, the YouTube
guard) is one script per site: `assets/shield/content.js` with the site's
host, its settings and its scriptlets filled in (`skanpro-shield/src/page.rs`).
It is registered with the view to run before anything of the page's own.
Registering is the only way to be first: a script sent after a page has
begun arrives when the page's own scripts have already run, and the
YouTube rules work by changing what those scripts are about to find.
The web engine runs every registered script in every document of the view,
whatever its site. So each script starts with a gate: it compares the
document's host with its own and ends at once elsewhere (measured: about a
thousandth of a second per document). And each view keeps at most eight,
the site of its page and of the frames used last (`MAX_SCRIPTS`).
A site's script is told from another by a stamp that weighs its scriptlets
without their order. The filter engine hands a site's scriptlets over in a
different order on every call; with the text itself as the mark, YouTube's
97 KB script was registered again on every page of YouTube.

## D-043 What is judged, and against what (accepted)
- The tab's own document is never judged: where the tab goes is the
  person's choice, whatever a list says about that address. (A typed
  address that the lists would block as a frame still loads.)
- Everything a page loads is judged against the tab's page, frames'
  documents included (a blocked frame stays empty).
- A worker belongs to a site, not to a tab. Its requests are judged by
  where they say they come from (`Referer`); without one, as the site
  talking to itself. They are added to no tab's count, and since the web
  engine tells every view about them, the same address within a quarter
  of a second counts once (`SAME_REQUEST`).
- Blocked means an answer of 403 made on the spot, or, where the lists
  name one, a harmless stand-in (an empty script, a transparent pixel):
  some pages break or complain without it.

## D-044 Pausing Shield on a site (accepted)
The settings hold a list of paused sites (`shield.allowlist`; a site is its
host in lower case, without `www.`). On a paused site nothing of Shield's
runs inside its pages and nothing its pages load is judged, frames from
elsewhere included: a paused site is a site as its makers meant it. A
frame of a paused site inside another site's page is still that other
site's business. The shield in the top bar shows whether Shield is at work
on the page in front; on the browser's own pages, which have nothing to
block, it shows whether Shield is on at all.
The switch for it is on the settings page today (a site can be un-paused
there). Pausing the site in front belongs in the shield's own menu, which
does not exist yet.

## D-045 Shield writes down what went wrong, on this computer only (accepted)
`<profile>/shield/log.jsonl`, one line per event: an advertisement that
got through on YouTube, a list that could not be fetched or was refused, a
script of ours that failed inside a page. Of a page only the host is
noted, never the address. Nothing is sent anywhere. The settings page shows
the last forty entries and can clear them. Pages are strangers: what a
page reports is cut short and limited to twenty notes a minute.
The owner asked for a blocker that "collects its own errors"; this is that,
kept where only they can read it.

## D-046 A document waits for its script (Windows) (accepted)
WebView2 takes a script asynchronously: a script handed over while a
journey starts may miss that journey's document. The first run of Shield
on real Windows showed it: the first page of every tab was not filtered,
and neither were frames whose site the tab met for the first time
(RESEARCH.md 9). Two ways in, one rule: no document starts while a script
for it is unconfirmed.
- Journeys the browser starts (a tab's first page, an address typed or
  chosen): the script is handed over first, and the journey begins when
  the engine has confirmed it (`web::View::load`). A view is therefore
  made without an address and sent on its way afterwards, on every system.
- Journeys pages start (links, redirects, frames): the document's request
  is held back with a deferral until the confirmation is there
  (`platform/windows`, `hold`).
Nothing waits longer than 250 ms (`SCRIPT_WAIT`): a page that loads late
is better than a page that does not load. The trace says how long the
engine took (`shield-script-ready`), what waited (`held`) and why it was
let go (`released ... ready` or `late`), and the Windows smoke test fails
if anything was let go late.
Not covered: a document that a service worker serves without any request
(nothing to hold), and the first document after a site was paused (taking
a script back is not confirmed by the engine either).

## D-047 A window that a page opens: script first, requests watched after (Windows) (accepted, refines D-025)
WebView2's own rule for `NewWindow`: what should run in the new window's
first document must be in place, and confirmed, before the window is
handed to the engine; what listens to its requests must be set up after,
or it is never called. So `Maker::popup` hands the script for the address
over and waits for the confirmation right there (a nested message loop,
`platform::await_scripts`, bounded by the same 250 ms), and the request
watching is attached when the window gets its tab (`TabHost::adopt`).
Between the two the window's very first requests may pass unjudged.
On Linux the engine shares one set of scripts between a page and the
windows it opens, and starts the new window's journey before anything can
be handed over, so the first page of such a window is not filtered there.
Linux is a development system; the check for it is Windows only.

## D-048 The icon: the dock with one tab hopping out of it (accepted)
A dark graphite plate, the dock as a strip of glass with small tabs at
rest, and one tab in a warm yellow (#FFC629), out of its place and in
the air: the bottom dock is what sets the browser apart, and
the hop is its character (UI.md, "bouncy"). No letter, no globe, no
gradient orb.
`tools/icon/make.py` draws it from a few rectangles, so there is no master
file to lose. Every size from 16 to 256 px is drawn for itself on whole
pixels (the smallest by hand-set numbers, with three tabs instead of four),
because a taskbar shows the 16, 24 and 32 px ones and a scaled-down large
picture is a blur there.

## D-049 What the exe tells Windows about itself (accepted)
`crates/skanpro/build.rs` compiles into the exe (Windows builds only, with
the `winresource` crate): the icon (resource 1, which the window also
uses), version details (name, description, version from Cargo; no company
and no copyright line, which would put a person's name into every copy),
and a manifest (`crates/skanpro/windows/skanpro.manifest`): per-monitor
DPI v2, Windows 10 and 11, the current look of system controls, UTF-8 for
the older text interfaces, long paths, the segment heap, and no elevated
rights. Without a manifest a program gets Windows' defaults for old
programs: the old look of system controls (menus, tooltips), the legacy
code page, and DPI awareness only if it asks for it in code, as winit did
for us until now.
The segment heap is there to pack the program's small allocations tighter;
it stays only if the memory numbers of the next Windows run say so.

## D-050 One SKANPro per profile (Windows) (accepted)
A link clicked in another program starts `skanpro.exe <address>`. That must
become a tab in the browser that is already open, not a second browser on
the same profile (two would overwrite each other's session and settings).
- The profile's name (`instance::name`: FNV-1a of the folder's canonical
  path, the same in every version of the program) is taken as a mutex.
  Whoever creates it is the one SKANPro of that profile.
- That one listens on a message-only window bearing the same name. A later
  start finds it, hands over what it was asked to open (`WM_COPYDATA`,
  marked and size-limited; the receiver trusts nothing about it and puts
  every entry through the same door as text typed into the address bar),
  and leaves. It never gets as far as starting the web engine.
- The start that the person has just caused is the one Windows allows to
  put a window in front, so it is the later start that restores and raises
  the browser's window, whose handle it gets as the answer. (The other way
  round, the running browser would have to fake a key press to be let
  through, which is what winit does and what D-034 keeps us away from.)
- With nothing to open, a second start only brings the window forward.
- A browser that is closing stops listening first; a start that comes then
  waits until the profile is free. If the running one does not answer
  within five seconds the new start becomes a browser of its own: two
  browsers are better than none.
macOS keeps an app to one copy by itself and tells it what to open; that
is not listened to yet. On Linux (development) every start is its own.
Not done yet: registering SKANPro as a handler for links (that belongs to
packaging), and with it a guard against options smuggled in through a
link (`--` before the address, as Chromium's `--single-argument`).

## D-051 The tab's own document never waits (Windows) (accepted, refines D-046)
D-046 held back every document whose script the engine had not confirmed.
For frames that works. For the tab's own document it cannot: while a tab
is on its way, Chromium keeps back everything its DevTools machinery
would tell the page's process, and the confirmation of a script with it
(RESEARCH.md 9). The second run on Windows showed what that cost: such a
document waited the full 250 ms, was let go "late", and the script was
still not there.
- The tab's own document is never held, whoever started the journey. (It
  was never judged either, D-043.)
- Journeys the browser starts still hand the script over first and begin
  when it is confirmed (`web::View::load`): that is before the journey,
  so the confirmation arrives. Measured on the CI runner (run
  47980775634): 7 to 15 ms in a view that has shown a page, 33 to 50 ms
  for the first page after a start, when the engine's process for the
  page is still coming up, about 1 ms for a window that a page opens.
- A frame's document is still held with a deferral (`hold`): a frame on
  its way does not silence the tab.
- Who waits is kept per site (`crate::waits`): a document or a journey
  waits for the scripts of its own site and for no others.
For the journeys that pages start, and for redirects, nothing can be had
before the document starts. D-053 says what is done instead.

## D-052 A watch on service workers that hang while starting (Windows) (accepted)
WebView2 has a fault that an application triggers by listening to what
pages load (WebView2Feedback issue 5764): after a restart of the browser,
a service worker that serves its pages from its cache by fixed routes, as
Gmail's does, can stay "starting" for ever, and the page waits for ever
for what it asked. The test pages `routed-*` reproduce it on the CI
runner every time: the engine reports the worker as `starting` four times
within 4 ms and never as running.
- One view listens to the engine's reports about service workers
  (DevTools protocol, `ServiceWorker.workerVersionUpdated`). The oldest
  view does; when it closes, or the engine refuses through it, the next
  one takes over (`platform/windows/workers.rs`).
- `crate::workers` keeps the books: an installed worker with routes that
  has been starting for a second and a half (`FIRST`; a healthy start
  from the disk takes 4 to 36 ms) is stopped
  (`ServiceWorker.stopWorker`). The engine then starts it afresh, in a
  few milliseconds, for what was waiting, and the page gets its data.
- After a stop the next start may take ten seconds (`AGAIN`): what a page
  waits for outlives one stop of its worker and fails at the second. A
  worker stopped three times is left alone.
- Workers without routes are left alone: no hang is known of them, and
  the engine gives up on such a start by itself after a minute.
- Every stop is noted in Shield's log, for the person to see (kind
  `worker`, with the script's address and how long it had been starting).
Measured on the CI runner: with a limit of three seconds the page got its
data after 2974 and 2985 ms instead of never (run 47973912632); with the
second and a half that it has now, after 1467 and 1472 ms (run
47980775634).
Not tried: Chromium switches that might avoid the hang. A switch chosen
by guessing would be a second unknown on top of the first.

## D-053 A script sent after the tab, for pages whose site is learnt on the way (Windows) (accepted)
The script of a site is registered when a tab sets off for it. Two kinds
of journey tell the browser where they end only when they are under way:
those that a page starts (a link, a script) and those that a redirect
turns. A script handed over then is taken by the engine but passed on to
the page's process only when the journey is over (RESEARCH.md 9). If the
engine starts the new page in a process part of its own, that part is
given every script as it is made, and nothing is lost. If it starts the
page where the page before it was, the document begins without the
script. Run 47973912632 had three such pages, unfiltered.
- `assets/shield/content.js` marks a document it has acted in
  (`CSS.registerProperty('--skanpro-shield')`, which can be done once per
  document and which a page cannot undo), and does nothing a second time.
- A view keeps the scripts it has handed over until the engine answers
  for them (`ViewState::unanswered`). When the tab sets off, or is turned
  by a redirect, every unanswered script of the site it is heading to is
  sent after it with `ExecuteScript`: the engine keeps that back like
  everything else and runs it in the new document as soon as the journey
  is over.
Measured (run 47980775634): those three pages are filtered, with the
scriptlets running 28 to 45 ms after the page's first script instead of
before it, and an empty frame made in that moment has none. The smoke
test holds such pages to `$FilteredLate` and notes the delay of each.
Where a page still gets its scriptlets a moment late:
- the first page of a view of ours when a redirect sends it to another
  host (an address from the command line or from another program, a tab
  restored from the last session);
- the first visit, inside one view, to another host of the site it is on;
- a window that a page opens, when a redirect keeps it inside the site it
  set off for.
Not late, measured in the same run: a journey of ours to a host named
from the start; a journey to another site in a view that has shown a page;
an address typed into a new tab, redirect or not (the new tab page is a
page of ours, so the web page starts afresh); a window that a page opens
for another site.
Considered and not done:
- Holding the document back until the script is confirmed: the
  confirmation cannot come while the tab is on its way (D-051).
- Giving the journey up at the redirect and starting it again for the
  address the redirect named: the engine may already have asked for that
  address while we answer (the SDK says so of `NavigationStarting`), and
  an address that works once (a sign-in link from a mail) would be used
  up by the request that is thrown away.
- Asking the engine to start every page afresh (`RenderDocument` for all
  frames): tried once through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`,
  with no sign that the switch reached the engine and no change in what
  the page saw. Not pursued: it would run the engine in a way its maker
  does not ship it, on every page of every site.
Next step, not done yet: let every view of ours show a page of the
browser's own before its first web page, as a new tab already does, so
that the first web page always starts afresh. Measured cost on the CI
runner: about 20 ms for that page, and up to 45 ms for the fresh start
when the web page answers at once (on a real site the network takes
longer than that anyway). It needs the first address kept until that page
has arrived and the page taken out of the tab's history afterwards
(DevTools `Page.resetNavigationHistory`, which refuses by itself when it
would not be safe). It belongs with "open in a new tab", which is what
makes fresh views with redirects common.

## D-054 Every view asks for what workers fetch; a window that a page opened is not told (Windows) (accepted, refines D-043)
A site's service worker fetches behind its pages, and on some sites it
fetches what the pages themselves ask for (YouTube's does, for scripts and
styles of the site). Shield judges those requests too. The engine's makers
advise asking for them on one view per profile, because "any" view that
asks "may" be told (RESEARCH.md 9.2). D-043 took that to mean that every
view is told; it is not so.
- Tried as advised, one view asking for all (run 47980775634): what a
  worker fetched was kept out for pages in that view only. In a second tab
  and in a window that a page opened it passed untouched. Taken back.
- Every view asks (`guard` in `platform/windows/mod.rs`). Measured (run
  47985837391, ten visits): the engine tells exactly one view of each
  request, the view that holds the page which set the worker to work,
  also for a worker that another view started, with two tabs on one site,
  and after the first tab was closed. No request was told twice.
- The guard against counting a request twice stays (`SAME_REQUEST` in
  `shield.rs`), though nothing has needed it so far: the engine's makers
  say that several views may be told, and the engine on a person's
  computer renews itself without asking us. It costs one hash for each
  request that is kept out, and it touches the count only, never what is
  kept out.
Known limit: a view made for a window that a page opened is told nothing
of workers, whatever it asks for, also after the person has sent it to
another site. In such a tab (a link that asks for a new tab, a pop-up) what
the site's service worker fetches is not judged. Everything else is: the
page's own requests, its frames', its own workers', what is hidden and the
scriptlets, which is what carries YouTube. The first request of a worker
that the engine has just started again from the disk also passes unseen
now and then, in any view.
Considered and not done:
- Keeping such a window out of the engine's hands and opening its address
  in a view of ours: the window would lose its tie to the page that opened
  it (a sign-in window reports back to its page that way), and what a form
  sends into a new window would be lost. At the moment of asking nothing
  says whether the tie is wanted.
- A second way of filtering for workers alone (DevTools `Fetch` on the
  workers' own targets): a good deal of code beside the first way, for
  what is left over.
- Adding what is kept out for a worker to the count of the tab that was
  told: possible now that the view told is known to be the page's. Not
  done; the total has it.
The smoke test judges ten visits (the part "workers and views"): in a tab
the worker's requests must be kept out, in a window that a page opened
everything else must be (`$FilteredPage`), and each visit's note says
which view was told, so a later engine that tells those windows too will
show there.

## D-055 The Windows program carries its C runtime (accepted)
Found while packing the first preview for the owner: the exe asked Windows
for `VCRUNTIME140.dll` and `VCRUNTIME140_1.dll`, which are no part of
Windows (RESEARCH.md 8). On a computer where no other program has brought
them the browser would not start, and the message Windows shows says
nothing a person can act on. No test could see it: the test machine has
them.
- `.cargo/config.toml` builds for Windows (MSVC) with
  `-C target-feature=+crt-static`: the C runtime is linked into the exe.
- The other way, the crate `static_vcruntime` (only the two libraries
  above are linked in, the Universal CRT stays Windows' own), makes a
  smaller exe and costs a build dependency and a build script. Not taken:
  one line of configuration does it.
- Not shipping the libraries beside the exe either: two more files that
  must not be lost, for a program that is handed over as a folder.
- The smoke test reads the exe and fails if it names one of Microsoft's
  runtime libraries (`vcruntime*`, `msvcp*`, `concrt*`, `vcomp*`).

## D-056 The three menus are the system's own, behind one small door (accepted)
The main menu, a tab's menu and the shield's menu (UI.md). What stands in
them and what each line does is ours and the same everywhere
(`menus.rs`, tested by itself); putting a menu on the screen and saying
which line was picked is the system's part, one function per system
(`platform::popup_menu`), which returns when the menu has closed.
- Windows: `CreatePopupMenu` and `TrackPopupMenu` with `TPM_RETURNCMD`,
  after `SetForegroundWindow` (a menu closes when its window stops being
  the one in front, and one that never was would stay for ever). Microsoft's
  own WebView2 sample shows its menus this way.
- Linux (development only): a GTK menu, with GTK's loop turned by hand
  until it is gone.
- macOS: not written. `has_menus()` says so, and there the menu button
  still opens the settings. To do in the macOS pass, together with the
  menu bar that shortcuts need there.
- Not `muda`, which the design document named. Read in its source
  (0.17.1): on Windows it makes the same two calls and nothing more, hangs
  a menu by its top left corner only (two of ours hang by another corner,
  and placing them otherwise needs the menu's size beforehand), reports
  the pick through a channel of its own, and brings a menu bar,
  accelerator tables, icons and check marks that three small menus do not
  need. About sixty lines of our own instead of a dependency. On macOS it
  may still be the shortest way to the menu bar: decide there.
- Not menus drawn by us over the page: every tab's page is a window of
  its own on top of ours, so a menu of ours would need a window of its
  own too, with the keyboard, the screen's edges and the way menus close
  all to be done again. The system has done them.
- A menu is asked for when the button comes up, as a click is, not when
  it goes down: the same press cannot then pick a line by accident.
- A click on a menu's own button closes the menu, as any click beside a
  menu does, and Windows then hands that click on to the window, which
  would open the menu again at once. So after a menu has closed, a click
  on its button that waits in the queue is taken out (`swallow_click`).
- A tab's menu does not switch to the tab. "Close other tabs" does: the
  tab that is left is the one in front.
- Pausing a site from the shield's menu loads its pages again at once.
Debts, known and left:
- While a menu is up the shell stands still (a spinner stops turning):
  the system's menu loop runs inside our event handler, and winit keeps
  our events back until it returns. Pages go on loading; the engine's
  callbacks are served by the menu's loop.
- Windows draws these menus light also when the system is dark.
- What only a real Windows can answer is in the smoke test from run 14
  on: whether the keys reach a menu that was opened while a page had the
  keyboard, and whether the swallowed click works as described.

A tab's journey that ends on no new page, found on the way: an address
that turns out to be a file to keep (also a jump inside the page, a
journey given up) ends with `load-finished` for the page the tab was on,
without a `load-started`. The tab used to show the new address at once
and forget its name and its count, and never got them back (run 13's
picture of the download). Now the tab remembers what it left when it sets
off (`Tab::set_off`), takes the new page's when one starts
(`page_started`), and keeps its own when the journey ends without one
(`journey_ended`); no visit is written to the history for such a journey.

## D-057 YouTube's question about cookies is answered with yes (the owner's choice)
In Europe YouTube asks people who are not signed in about cookies before
it plays ("Before you continue to YouTube": Reject all, Accept all). On
the owner's computer the question stood over every first video.
- The owner chose, on 2026-12-08, among three: let the person press once
  (what I recommended), accept by itself, reject by itself. His choice:
  **accept by itself**. What he was told: no click is needed, and the
  browser then agrees to Google's cookies for personal advertisements and
  suggestions in the person's name.
- A correction made the same day: the card he chose on called this "as it
  is now". It was not. Builds up to e32205d press nothing (the lists
  against cookie notices are off by default, and the question stood for 30
  s untouched in the second trial on his computer). He was told so, and
  that the choice is being built.
- How: with the rules uBlock Origin keeps for this question (in "uBlock
  filters - Cookie Notices": they press the button, on `www.`, `m.` and
  `consent.youtube.com`). A list can now be used **in part**: its rules
  for what is inside a page, where every site the rule names is one of the
  part's sites or below one (`preprocess::part`, `catalog::PARTS`). What
  the list says about other sites, about every site and about requests is
  left out. The part has a switch of its own, **"YouTube's cookie
  question", on by default** (my call: what is agreed to in a person's
  name must be visible and must be undoable).
- Not rules of our own: YouTube changes its buttons, and uBlock's
  maintainers follow; their rules arrive with the list's updates.
- Not the cookie itself, written by us: uBlock's list holds such a rule,
  switched off by its authors; a cookie's value ages.
- The switch "Cookie notices" stays off by default: what to do about the
  cookie questions of other sites the owner has not decided. When it is
  on, the whole list is in use, YouTube's rules among them; its hint says
  so. (So turning "YouTube's cookie question" off while "Cookie notices"
  is on changes nothing. Two switches that each mean what they say would
  need "a list without a part"; not built until someone needs it.)
- Known limits. uBlock's rule looks for the button for 12 s from the
  page's start and then gives up: a question that comes later stays. It
  came 2 to 4 s after the page's start on the owner's computer. And one of
  five automatic answers there left YouTube on "Saving your choice" (the
  answer was saved, the page did not load again): not understood yet, see
  PROGRESS.md.
- Measured on the owner's computer (trial rounds 3 and 4, results in the
  project files under `pc/`): the button is pressed as soon as it is
  there, YouTube keeps the answer (its cookie `SOCS` begins `CAI`) and
  loads the page again.

## D-058 YouTube may start its video by itself; other sites wait for a click (Windows)
Found through D-057: after the automatic answer YouTube loads its page
again, and the video then stood at 0:00 with the big Play button. The same
when the browser was started a second time straight into a video
("play() failed because the user didn't interact with the document
first").
- Why (RESEARCH.md 10): the engine lets a page start sound only after a
  click or a key in it. Its exceptions are sites where it has seen people
  play things, and a list of well-known video sites that comes with it,
  YouTube among them. That list is read by a background job some time
  after the engine starts, and a page that arrives before then is not
  excepted: on the owner's computer the list was there for some starts and
  not for others. The click that Shield makes on YouTube's question is no
  click of a person, so the page that loads afterwards has none either.
- So the browser names YouTube to the engine itself: the engine's own
  switch for one site (`SetPermissionState`, kind autoplay, state allow;
  "Media autoplay: allow" in Edge's settings) for `www.`, `m.` and
  `music.youtube.com` (`web::SOUND_SITES`), told once per start when the
  first view is made, before its first page sets off. The engine keeps it
  in the profile.
- Not the engine's switch for every site
  (`--autoplay-policy=no-user-gesture-required`, which is also what wry
  sets when nobody says otherwise): one line, and it worked in the trial.
  But then every page may play aloud the moment it opens. Players on news
  sites try exactly that and only fall back to silence when refused; no
  browser people know lets them.
- Not a click made up for the page through the debugging protocol: it
  would open more than sound (windows, the clipboard, fullscreen).
- macOS and Linux: WebKit, as wry sets it up, has one answer for every
  site (`with_autoplay`), and it stays no: a video on YouTube waits for a
  click there when its page was not reached by one. To be looked at in
  the macOS pass.
- `--sound-from <site>` names one more site, for the smoke test: a page
  of its own stands in for YouTube. The test asks both ways, on Windows:
  the same page plays on the named site and is refused on another. That
  the engine's switch does what its documentation says has no other proof
  than this test and the trial on a person's computer; their first
  answers are in PROGRESS.md.
- Debt: a site taken off the list later stays allowed in profiles that
  were told. Then it has to be told "default" once.

## D-059 Every journey the browser starts goes through one door; the browser's own pages are not the web
Two faults of the shield's menu, found by run 14 on Windows.
- "Turn Shield back on for this site" loaded the page again, unfiltered
  from its start: the reload went straight to the engine, while the
  site's script was only on its way there (D-046: a script runs in the
  documents that start after the engine has it). Now a reload is a
  journey like a new address: `View::set_off` hands the site's script to
  the engine first and reloads when the engine has it. Whatever the
  browser itself starts next (back and forward, when they come) has to go
  the same way.
- On one of the browser's own pages the shield's menu offered to pause
  "the site". On Windows the engine spells these pages
  `https://skanpro.localhost/...`, and `omnibox::is_web` only looked at
  the `https`. It now says no to them (there, and only for `https`: that
  is the one spelling the engine uses). The history stopped remembering
  them by the same test.

## D-060 D-058 stands: the engine's permission does let YouTube start; the check that said otherwise was wrong
Run 15's one failing check said that a page on a site named to the engine
was refused sound all the same. That was read as "the permission does
nothing", and three other ways were got ready to be measured: telling the
video's document at its start that its user touched it; writing YouTube
into the profile as a site where sound is often played; writing YouTube's
sound into the profile as allowed by name.
- Measured before anything was changed (RESEARCH.md 10.5): the permission
  works. A named site may start sound from a few thousandths of a second
  after its document began. On real YouTube, with the engine's own list of
  well-known sites out of the game, the video started by itself in 9 of 9
  starts on the hosted machine. On the owner's computer playback began by
  itself in all 25 followed starts of round 5, where rounds 3 and 4,
  before the permission, had the video standing at 0:00.
- The failing check asked with the document's very first script, in a tab
  that had just come from another site: the one moment the permission
  does not cover. The check now asks twice, with the first script and a
  quarter of a second later, judges the second (a video site's player
  asks later still) and writes down what the first got.
- So nothing of the product changes; D-058 is as it was built.
- Not built, and why not. A touch told to the document through the
  debugging protocol: it opens more than sound (D-058). Media engagement
  or an exception for sound written into the profile's `Preferences`: the
  engine's own file in the engine's own format, written behind its back
  while it is not running, for something its permission already does. A
  module for the second was begun test-first and thrown away unmerged
  when the measurement made it needless.
- Debt: a site whose player asks for sound with the first script of its
  document is refused once when its tab came from another site. YouTube's
  does not ask that early. If one of the named sites ever does, loading
  the page again gets past it, and so would any click.
- Kept from this: a failing check is measured against the thing itself
  before the thing is rebuilt (TESTING.md, "Traps").

## D-061 Shield says YouTube's order to wait once more when the rule against it comes late
On the owner's computer a video stood at 0:00 for 9 to 17 s in 13 of 22
starts (RESEARCH.md 10.4). The cause, measured on the real site
(RESEARCH.md 4, "The rule against the wait"): where its advertisements
are not shown, YouTube tells the player to hold the video back. uBlock
Origin's rule against that takes two things the player does while it
handles the order for its signs, and at a sign has the video loaded again
in a way that is not held back. But the rule's code is written into a
script near the end of YouTube's page (number 29 of 42) and the player
starts from the head: where the video server answers faster than the page
is read to that script, the signs have come before the rule listens.
Nothing hears them, and the video stands for the whole time. On the
owner's computer the rule lost that race in 17 of 18 starts, by about a
tenth of a second (RESEARCH.md 10.6).
- Shield's watch on YouTube (`assets/shield/content.js`, part 5) now
  listens from the start of the page for one of the two signs: the player
  asking a map whether it holds `onSnackbarMessage`
  (`Map.prototype.has`). A sign that comes while nobody else listens is
  kept for as long as the video is held back, by what the rule itself
  goes by (the player waits for data, has none in store, no picture yet),
  looked at every 50 ms, for 20 s at most and for the same video only. As
  soon as somebody else listens it is said once more: `has` is asked for
  that name on a map of Shield's own. What follows is the rule's own
  doing, as if it had heard the player.
- Why this way. The rule is uBlock's and changes with the lists: Shield
  repeats nothing of it, no mark and no reload of its own, and where the
  rule is in time Shield does nothing at all. The sign is said once for a
  sign that came, and only of a video that has been held back at every
  look since: said at any other moment, the rule would have a video
  loaded again that was about to play. A sign that found the video not
  held back is dropped, as the rule would have dropped it.
- Tried before it was built: the trial script did the same in pages of
  its own profiles. Hosted machine: 2 of 2 starts where the signs had come
  first were rescued. The owner's computer (round 6): as the browser
  ships, 6 of 6 starts waited 12.5 to 17.1 s; with the sign said once
  more, 11 of 11 starts where the signs had come first had video in store
  after 0.9 to 2.1 s. The build that carries it is yet to be tried there.
- What it costs: one more function between `Map.prototype.has` and its
  callers on YouTube's pages. The watch page calls `has` about 20,000
  times in its first 12 s and such a step costs about 30 ns: well under a
  millisecond. The other sign (`Array.prototype.push`, up to 590,000 calls
  in that time) is left alone; both signs came together in every start
  counted.
- Told when it does not help: every sign starts one look five seconds
  later. A video still held back then is reported to the app
  (`shield.slip` with `youtube-wait`), which notes it in Shield's log
  (kind `wait`, "A video was held back at its start on YouTube") and
  fetches the quick fixes out of turn, as for an advertisement that got
  through (D-041): the rule may have changed.
- Not built, and why not. Loading the video again ourselves: that is the
  rule's work, with marks that are the lists' to change. Going by the
  player's state alone, without a sign: every video waits for data with
  nothing in store for a moment, and each would be loaded twice. Holding
  back the player's first request until the page is read: slows every
  start to cure some. Writing the rule's code into an earlier script, or
  changing the page's HTML: a copy of uBlock's rule to keep in step by
  hand.
- Debt. It hangs on two names of uBlock's rule (`Map.prototype.has`,
  `onSnackbarMessage`). If the rule comes to listen elsewhere, Shield
  says its sign to nobody, the video waits as before and the log says so.
  The race itself is uBlock's to mend (its rule could listen from an
  earlier script); telling them is the owner's to decide.
- Tested: `tools/dev/shield-e2e.sh`, part 3, a page that arrives the way
  YouTube's does, with the real lists (TESTING.md, "Shield").
- Tried since, in the build itself (run 16, commit ef328fd; RESEARCH.md
  10.6). The owner's computer, round 7: 12 of 12 starts had video in
  store after 0.9 to 2.7 s; in 9 of them the order had come before the
  rule and Shield said it once more. The build before it, started between
  them, waited 16.8 and 4.4 s in 2 of 3 starts. Hosted: 9 of 9 after 0.8
  to 3.0 s.

## D-062 A tab opens behind its page when the click asks for it, by the system's word about the click (accepted)
A link clicked with the middle button, or with Ctrl held, opens in a tab
behind the page that is in front; Shift with either brings that tab to
the front. Where such tabs go is Chromium's own rule
(`TabStripModelOrderController::DetermineInsertionIndex`): a tab that
opens in front stands right beside its page; one that opens behind
stands after the last of the tabs in a row that came of that page, what
those opened themselves included, so several links opened one after the
other stand in the order they were clicked. A tab from elsewhere ends
the row.
- How the browser knows which click it was. The engines do not say:
  WebView2 tells of a window that is asked for without the button or the
  keys, and wry hands on only the address of what WebKitGTK tells
  (RESEARCH.md 9.8). So the browser goes by the last mouse button that
  the system reported going down over a page, and the keys held at that
  moment: Windows tells the window around a view (`WM_PARENTNOTIFY`),
  GTK tells the view's widget. A press not older than three seconds
  decides alone: behind for the middle button or the left one with Ctrl
  (Command on the Mac), unless Shift is held; any other button asks for
  nothing. Where no button went down (a link followed from the keyboard)
  the keys held when the window is asked for decide: Ctrl without Shift
  opens behind. The rule is one function, `skanpro_core::clicks`.
- Never by the page's word. A page that could say "this was a click with
  the middle button" could put the window it opens for any click behind
  the page that was in front, which is how advertisements hide
  themselves (a pop-under). No script of ours takes part and the click
  is never held back or cancelled inside the page, so no click can go
  dead either: where the system's word is missing, the tab opens in
  front, as every tab did before.
- The engine's own window is kept for these tabs (D-025). What the
  engine does for a new window stays as it is: the Referer, a form's
  data, the tie between the two pages when a script opened the window.
  Only where the tab stands and whether it takes the screen is decided
  here (`TabStrip::open_from`, `WebEvent::Popup` and `NewWindow` carry
  `behind`). A tab behind loads where it is; the page in front keeps the
  screen and the keyboard.
- Rejected. A script in every page that cancels the click and asks the
  browser for a tab, which is what hosts of WebView2 are advised to do
  on Microsoft's feedback board (RESEARCH.md 9.8): every page pays for
  it, a page can forge the request, and when the script and the system
  disagree a click does nothing. The
  raw input that winit already asks Windows for: it tells of every
  button of the mouse wherever the pointer is, with no word on what is
  under it. It is written into the trace beside the other for one run
  (`raw-button`), to see what a real machine says, and goes again.
- Limits. A plain link (one that does not ask for a tab of its own):
  WebView2 is said to ask for a window when it is clicked with Ctrl or
  with the middle button (RESEARCH.md 9.8), so on Windows it would open
  behind like the others; run 17 checks that. WebKitGTK and WebKit on
  the Mac follow it in place whichever button clicked it: there the
  link opens in the same tab, as before. On Linux the keys
  held without a click are not looked up (Ctrl+Enter on a link opens in
  front). On the Mac nothing of this is built: every tab a page asks for
  opens in front. And a tab that opens this way is a window that a page
  opened, so D-054's limit holds for it on Windows: what its site's
  service worker fetches is not judged there.
- Not part of this, each a step of its own: a tab made from the address
  alone for a plain link, which Shield then watches whole (with the
  first-page cure of D-053); a line "open in a new tab" in a link's
  menu (WebView2's own menu says "Open link in new window"; what that
  does in this browser has not been tried); the Mac.
- Not yet seen on real Windows: whether Windows tells our window of a
  button that goes down in the engine's window, which belongs to another
  process. Run 17 says; its checks click with the middle button, with
  Ctrl and with Ctrl and Shift, on links that ask for a tab, on a plain
  link and on a button whose script opens a window.
- Tested: `skanpro_core::clicks` and `tabs` (twelve unit tests); the
  Linux smoke test (the middle button, Ctrl, the order of two tabs
  behind, Shift, a script's window with Ctrl and the two pages talking
  all the same, and that nothing lies over the page in front: TESTING.md);
  the Windows smoke test has the same and the plain link.
- Tried since, on real Windows (run 17, 48064389256, commit c40bbc2):
  202 of 202 checks pass, the eighteen for these tabs among them.
  Windows does tell our window: every one of the thirteen clicks made
  over a page in that start is a `press` line, and the six of this part
  have the right button and keys (the middle button; the left with Ctrl;
  with Ctrl and Shift). The engine asked for the window 73 to 90 ms
  after the button went down. A plain link clicked with the middle
  button or with Ctrl is asked for as a window too, and opens behind
  with the page staying where it was. The raw input is no other way:
  of the 25 clicks over pages in the run's traces not one has a line of
  it; its lines come where the browser's own bar, frame and dock are
  clicked (RESEARCH.md 9.8). It is out of the trace again.

## D-063 The mini player: the engine's own window, asked for by the browser as a click would ask (accepted)
The owner's sixth point: "thu nhỏ video có thể qua tab khác mà vẫn xem
video được" (shrink the video, go to another tab, and go on watching).
R9: a video can be popped into a small player that stays above
everything and keeps playing while other tabs are used.
- What the person gets. While a video plays with sound in the tab in
  front, going to another tab (a click in the dock, Ctrl+Tab, a new
  tab, a link that opens in front) puts the video into a small window of
  its own at the bottom right of the screen, above every other window;
  it can be moved and made larger. Coming back to that tab puts the
  video back into its page. A switch in the settings ("Tự thu nhỏ video
  khi chuyển thẻ") turns that off; it is on from the start, because that
  is the owner's own picture of the feature and because nothing has to
  be found or learnt for it. Opera does the same, on from the start,
  since its version 83; Chrome does it since 134 for sites that ask for
  it and since 142, behind a flag, for any site (RESEARCH.md 9.9).
- By hand: Alt+P, or the line "Video thu nhỏ" in the main menu, puts the
  video of the tab in front into that window, or brings it back (the
  line then says "Đưa video về trang"). A window opened by hand stays
  when the person comes back to its tab.
- One window at a time: the engine has one. A video that goes there by
  itself never takes the place of one the person put there, nor of one
  that still plays with sound; it does take the place of one that went
  there by itself and has gone quiet (paused, or at its end). Asked by
  hand, the video in front always gets the window.
- The window is the engine's own picture-in-picture, as D-019 planned:
  in WebView2 it plays on while the tab is hidden (RESEARCH.md 10.2, run
  17). The fallback D-019 named, the tab's own view moved into a window
  of ours, is not built: nothing needs it where the engine has a window.
- How the browser asks. The engine opens that window for a page only
  right after a click in the page; otherwise it refuses
  (`NotAllowedError`). The browser asks through the engine's DevTools
  protocol, `Runtime.evaluate` with `userGesture: true`, which is how the
  engine's own tools act for a person: on Windows
  `ICoreWebView2::CallDevToolsProtocolMethod`, as for the service
  workers (D-052). Measured in a real Chromium: refused without it,
  opened with it (RESEARCH.md 9.9). A page gains nothing it did not
  have: only the browser can ask that way, and it asks only when the
  person switches tabs or asks by hand.
- Which video. One small script, `assets/mini.js`, run in the page at
  that moment and nowhere else: among the videos of the page and of
  frames of the same site, one that plays (not paused, not at its end,
  with data) and sounds (not muted, volume above nought) comes first,
  then the largest on the screen. A video with no picture is passed
  over; so is, for the automatic way, any that does not play with sound
  or that shows a live stream (a camera, a call: `srcObject`), which a
  call site would not want floated. A page that forbids the window for a
  video (`disablePictureInPicture`) is obeyed. The script answers with
  one word: opened, closed, already, none, forbidden, unsupported, or
  refused with the engine's reason.
- When to ask, and what the answers change, is one piece of logic
  without any engine in it (`skanpro_core::mini`): what a change of the
  tab in front asks for, what Alt+P asks for, and how answers, the
  page's word and closed or reloaded tabs change what is known of the
  window. Whether a tab plays sound is the engine's word
  (`IsDocumentPlayingAudio`), never the page's. A video that went into
  the window by itself while its tab came back to the front in the
  meantime is brought back at once.
- The page tells when its video goes into the window or leaves it by
  other ways (the window's own buttons, a button of the page): the
  script every page gets listens for `enterpictureinpicture` and
  `leavepictureinpicture` (both reach a listener on the window; measured
  in Chromium) and says so to the browser. Like everything a page says
  that is a hint. It changes only what is known of that one tab, and a
  tab that is not in front cannot claim the window: a page can open it
  only after a click in it, which is to say in front.
- Linux (WebKitGTK, for development only) has no picture-in-picture:
  the line is greyed there and the switch hidden. The Mac: later
  (WebKit has its own way, without a gesture).
- Not yet, each a step of its own:
  - a video inside a frame from another site (a YouTube player on a news
    site): the script cannot reach into it; the protocol could, through
    a session for that frame;
  - the window's button that leads back to the tab, where WebView2 shows
    one: Chromium asks the engine to bring the tab forward and WebView2
    has no tab to bring, so the video plays on in a hidden tab. To be
    seen on a real machine first; then, perhaps, the browser brings
    forward a tab whose page says its video left the window still
    playing;
  - minimising the browser's window does not float the video, only
    leaving its tab does;
  - the dock does not show which tab plays sound or has the window;
  - asked by hand on a page with no video, nothing happens and nothing
    says so.
- Tested: `skanpro_core::mini` (unit tests), `assets/mini.js` in a real
  Chromium (`tools/dev/mini-e2e.sh`), the menus and the settings in the
  unit tests and the smoke tests, and the whole on real Windows in the
  smoke test (TESTING.md).

## D-064 The dock floats over the page in a window of its own; the address pill is small until typed in; three suggestions (accepted, owner's feedback on preview 2)
The owner, 2026-12-08, on the second preview: the dark bands of the top
bar and of the dock "block a lot"; only the pieces themselves should have
a frame; the address bar should be smaller and grow when clicked; the
address bar should suggest like other browsers, at most three rows;
tabs should be dragged to reorder and should have their sites' icons.
- The pages are child windows of the main window, and nothing the main
  window paints shows above them. So on Windows the dock lives in one
  more child window, stacked above the pages and layered
  (`WS_EX_LAYERED` + `UpdateLayeredWindow` with per-pixel alpha,
  `platform/windows/overlay.rs`): the page shows around the pill, its
  edges are smooth, it casts a shadow, and a click on a see-through pixel
  goes on to the page. The window comes from winit (`with_parent_window`),
  so its pointer events arrive like the main window's, under its own id,
  and the app moves them by the window's place before the shell hears of
  them. The page now reaches the bottom of the window. Layered child
  windows need the manifest's Windows 8+ entry, which the exe has.
- The suggestions under the address bar need the same thing (they hang
  over the page), so they get a second such window, and they exist only
  where the dock floats. Linux (development only) keeps the strip under
  the page and has no suggestion rows: it has no such window yet.
- Top bar 38 px (was 44), buttons 30, pill 28 high. The pill is at most
  400 px wide at rest and springs to 720 while typing; the buttons stay
  where they are.
- Suggestions (`skanpro_core::suggest`): at most three rows; up to two
  pages from history first (address starts with the text, then title or
  address contains it; most visited first), then the search engine's
  suggestions (Google's `suggestqueries` endpoint; DuckDuckGo and Bing
  have theirs; Cốc Cốc none), and until those arrive, the typed text as a
  search. The engine is asked only for what looks like a search (not an
  address, not a browser page, at most 120 characters), from one thread,
  only for the latest text after a 90 ms pause, with a 3 s limit; an
  answer for text that is no longer in the bar is dropped. Arrow keys walk
  the rows, Enter or a click picks.
- Dragging the active tab folds its chip into a plain tile while it is
  carried; it unfolds where it lands. (Dragging to reorder existed; the
  owner did not see it, the chip made it look like something else.)
- Site icons: WebView2's `FaviconChanged` and `GetFavicon` (PNG), decoded
  and kept at most 64 px; none on Linux yet (the letter stays).
- Still to see on real Windows: that a layered child window shows above
  WebView2's window (both are composed by the system; expected), that its
  clicks reach the dock, and how the shadow looks over real pages. The
  owner was asked whether the dock should also slide away while reading.

## D-065 SKANFkinAD: the shield's name, and a panel of its own over the page (accepted, owner's feedback on preview 2)

- The owner asked for the name "SKANFkinAD" (his spelling) and for "a nice,
  bouncy interface, like an attached extension". Every visible string says
  SKANFkinAD; code keeps the name Shield.
- Where the dock floats (Windows, D-064), the shield button opens a panel in
  a third layered window under the button, right edges aligned: the count
  for the page and in total, a switch for the site, and two lines (settings,
  error log). It springs open from 82 % (`Spring::bouncy`), the knob slides;
  with reduced motion it simply appears. A press outside, on the button
  again, a change of tab or the window losing focus closes it. Where the
  dock does not float the old menu stays.
- Trace: `panel open {json}` with the parts' rectangles, `panel closed`,
  `panel-picked <part>`; the Windows smoke test drives it by those.

## D-066 What SKANPro costs, shown by tab; hidden tabs ask for less (accepted)

- The owner: Windows' Task Manager shows only "WebView2 Manager"; he wants
  each part's RAM and CPU, and less RAM.
- `skanpro://localhost/tasks` (Shift+Esc as in Chrome and Edge; the main
  menu): SKANPro's own process and each of the engine's, with the tabs it
  serves. WebView2's `GetProcessExtendedInfos` (runtime 114+) names the
  processes and their frames; each frame is followed up its parents to the
  main frame, whose id a view reports (`ICoreWebView2_20::FrameId`), so a
  frame of another site counts for its tab. Memory is the private working
  set (`K32GetProcessMemoryInfo`, what Task Manager calls "Memory"), CPU the
  share of all processors between two looks two seconds apart
  (`GetProcessTimes`). Linux shows SKANPro's own process from `/proc`;
  macOS says it cannot tell yet.
- A view out of sight asks the engine for a low memory target
  (`ICoreWebView2_19::MemoryUsageTargetLevel`), back to normal when shown.
- Tab sleep is on (setting existed, did nothing): a tab out of sight longer
  than `discard_after_minutes` (30 by default) loses its view, unless it
  plays sound or its video is in the mini player; it loads again when
  shown. The settings page shows the switch now.

## D-067 YouTube's "Experiencing interruptions?" notice is kept out of sight (accepted)

- The owner: the notice ("Bạn đang gặp sự cố gây gián đoạn?") on every new
  video. It comes with YouTube's order to hold the video back where its
  advertisements are not shown (D-061); the order itself is undone.
- At the order's sign (`onSnackbarMessage`, which Shield already listens
  for), Shield adds a style sheet that hides YouTube's toasts
  (`tp-yt-paper-toast`, `yt-notification-action-renderer` and the newer
  snackbar elements) for 15 s; a click or a key ends it early, so a toast
  the person asked for still shows. Nothing shows even for a moment, which
  a rule that hides after the fact cannot promise. Trace: `shield-quiet`.
- Tested on the e2e page that plays the order; on real YouTube it still
  has to be seen on the owner's PC (the hosted runner in the USA is not
  given the order).
- About ads stitched into the video (SSAI): no blocker can cut those out
  by address, they come with the video. What Shield has against them: the
  lists' rules that take the ad markers out of the player's data (updated
  every 6 hours), and the YouTube guard (content.js), which mutes an ad the
  player marks as playing (`ad-showing`), winds it to its end, presses
  skip and tells the app, which then fetches newer lists. Whether YouTube
  serves stitched ads to the owner has not been seen yet.

## D-068 YouTube's dislike count comes back from Return YouTube Dislike (accepted, owner asked)

- `returnyoutubedislikeapi.com/votes?videoId=<id>`: the only source of the
  count since YouTube hid it. It receives the video's id and nothing else
  (no cookie, no account); answers are kept for the session. Asked only
  for pages of youtube.com and only for a valid 11-character id; written
  into the dislike button by page.js. Switch "YouTube dislikes" in the
  settings, on by default as the owner asked.

## D-069 The interruptions notice is judged toast by toast (accepted, replaces D-067's 15 s quiet)

- The owner still saw "Experiencing interruptions?" in preview 3. D-067 hid
  every toast for 15 s from the order and gave them back at the first
  click or key, so a notice that stood longer, or a click while it stood,
  showed it (RESEARCH.md 4, "The notice").
- Now each of YouTube's toast boxes (`snackbar-container`,
  `tp-yt-paper-toast`) is watched once found, and a toast is judged when it
  opens or changes its words, before it is drawn. It is the notice, and
  stays out of sight until YouTube takes it down or puts other words in
  the box, when (a) its words say so in English or Vietnamese, at any time,
  or (b) it is the first toast within 60 s of the order with no click or
  key in the 1.5 s before it, in any language. A toast that follows a click
  or a key shows. While the notice is awaited, toasts are hidden until
  judged, so none shows for a moment.
- Words are matched only where they were seen (his screenshots and his own
  words); other languages rely on (b), so a toast of YouTube's own that no
  one asked for, in the minute after an order, could be hidden in their
  place. Trace: `shield-quiet`, once per notice.

## D-070 The floating dock steps aside while the person types or reads on (accepted, owner chose)

- The owner (2026-12-08, 22:05 Berlin): the always-visible dock (D-064)
  covers chat inputs (ChatGPT's) and other things at the bottom of pages.
  Decision card, 22:24: "Tự ẩn khi gõ hoặc cuộn" (recommended). Rejected:
  a strip kept free for the dock (the page ends above it), keeping it as is.
- The dock slides down below the window's edge (no overshoot) and leaves a
  slim handle (64 x 5 px, 9 px above the edge) when the page in front says
  the person scrolls down (40 px in one run), types into a field, or a
  field in the bottom 120 px takes the keyboard (ChatGPT's box focuses
  itself). It comes back (with a little bounce) on a scroll up, a change
  of tab, or a new page loading. The pointer at the bottom edge (page.js,
  bottom 4 px) or on the handle (the dock's own window, 160 x 22 px around
  it, painted at alpha 2/255 so that it answers the pointer) brings it up
  for a look: it goes down again 1.6 s later, or 0.7 s after the pointer
  leaves it. Never over the new tab page or a page in fullscreen.
- page.js says one word per run of scrolling (a pause of 1.2 s or a turn
  starts a new run), one per 2 s of typing; scrolling boxes smaller than
  40 % of the window do not count. Pages are strangers: a page that says
  so without cause only moves the dock. Trace: `dock<TAB>tucked|shown|peek<TAB>why`.

## D-071 The mini player has a button on the video; going there by itself on a change of tab is off (accepted, owner asked)

- The owner: the video popping out by itself when he goes to another tab
  is annoying, and when he wants it, it does not always open; he asked for
  a button right on the video.
- page.js puts a glass button at the right edge of a video the pointer is
  over (Firefox's place for its toggle), for videos at least 240 x 135 px
  and 30 s long (or live), not ones that forbid the window. Its words
  ("Thu nhỏ video" / "Đưa video về trang") come from the locale; it lives
  in a closed shadow root at the end of the document, stops its presses
  from reaching the page, and opens the engine's window with the person's
  own click (`requestPictureInPicture`).
- The switch for the automatic way is renamed `mini_on_tab_switch` and is
  off by default; a settings file with the old `auto_mini_player` (on)
  does not keep it. Alt+P and the menu line stay.

## D-072 The new tab page pins nothing and its logo looks where the pointer is (accepted, owner asked)

- The owner: the page pinned YouTube for no reason and had no logo ("nhìn
  phèn"). The four starter sites are gone: the tiles are the 8 most
  visited sites (two rows of four), and a fresh profile shows a line
  saying that they will come.
- His logo sits above a search box. On this page the logo is two layers
  (`tools/icon/make.py`): the glasses with the lenses filled in where the
  pupils were (a Laplace fill from the pupils' edge, which leaves no seam
  on the glass), and the pupils, clipped to the lenses, which a small
  spring moves up to 36 x 26 units (of 1024) toward the pointer. A press
  on the logo blinks it. Nothing moves with less motion asked for (the
  system's or SKANPro's own setting), and nothing runs while the eyes are
  still. This is the one thing on the page that moves of its own accord.
- The search box is the address bar's stand-in, as in Chrome: a press
  puts the caret in the address bar (`page.focus_address`); a key pressed
  anywhere on the page already went there.
- A tile can be taken off (x on hover or focus); a note offers Undo for 6 s.
  Taken-off sites stay off when visited again and are kept in the history
  file, which is now `{visits, hidden}` (the old bare list is still read).
- Tiles show the site's icon when SKANPro has seen one (WebView2's favicon,
  scaled to 64 px and kept as PNG in `site-icons.json`, the 96 most
  recently seen hosts); otherwise the host's first letter in its tint.

## D-073 Downloads are SKANPro's own: a button, a panel, a page, a folder (accepted, owner asked)

- The owner (preview 3): a download showed nothing like other browsers do,
  no way to see it going or to choose where it goes; he wants animations
  and the feeling of pressing on each part.
- Windows: SKANPro takes WebView2's `DownloadStarting` (`SetHandled(true)`,
  so Edge's own flyout never shows) and sets the file's place: the folder
  in the settings (`downloads.folder`, empty = the system's Downloads
  folder, which is also used when the chosen one has gone), a name made
  safe (no folders, no `<>:"/\|?*`, no device names such as CON) and made
  unique (`name (2).ext`). "Ask where to save each file" opens the
  system's save dialog on a thread of its own, holding the engine's
  deferral meanwhile. Progress comes from `BytesReceivedChanged` (at most
  every 150 ms per file) and `StateChanged`; pause, resume and cancel go
  to the download operation. The engine's reasons for a failure are put
  in nine words (network, disk full, denied, ...).
- macOS and Linux: wry's start and end handlers, so the place and the end
  are known but not the progress, and there is no pause; there is no
  folder dialog yet there, so "Change…" and "ask where" are not shown.
- The list is `downloads.json` in the profile (300 newest). A download
  still going when SKANPro closes is kept as stopped ("Bị dừng khi đóng
  SKANPro"). An incognito window keeps none.
- The top bar gets a downloads button with the first download of a
  window, left of the shield: a ring of the overall progress (an arc that
  turns when the size is unknown), the arrow falling in when one starts, a
  check for 1.6 s when one ends. Its panel (the shield panel's place and
  spring) shows the 5 newest with their own buttons, then the folder and
  "All downloads". Ctrl+J and the menu open the page.
- The page (`skanpro://downloads`): grouped by day, searchable, a press on
  a finished file opens it, "Show in folder", pause, resume, cancel,
  "Try again" (resumes when the engine still can, else downloads the
  address again in a tab behind that closes once the download has
  started), taken off the list one by one or all (the files stay). The app
  sends the list again at most every 0.4 s; rows change in place, so a
  press or the pointer is never lost to an update. A file that has just
  come gives a little hop; one taken off slides away first.
- Files moved or deleted since are looked for on a thread of its own (a
  disk asleep can take seconds to answer) when the panel opens, and when
  the page opens or comes back into sight; they are struck through, say
  so, and offer "Try again".
- Clearing browsing data (settings, Privacy; Ctrl+Shift+Delete): history,
  cookies and site data, cached files, the download list, over the last
  hour, day, week, four weeks or all time. The engine's part goes through
  `ClearBrowsingDataInTimeRange` (WebView2) or `WKWebsiteDataStore
  removeDataOfTypes:modifiedSince:` (macOS); on Linux only all time is
  offered by the engine. The page hears when it is done, or that it could
  not be.

## D-074 An incognito window is a SKANPro of its own that leaves nothing behind (accepted, owner asked)

- The owner: there was no incognito. Ctrl+Shift+N (Chrome's and Edge's
  key) and the menu start `skanpro --incognito --data-dir <profile>`: a
  second process, never joined to the running browser, with the engine's
  data in a fresh folder in the system's temporary folder
  (`SKANPro-incognito-<pid>-<n>`) and the engine in its private mode
  (`with_incognito`). When the window closes the folder is deleted (20
  tries in 5 s while the engine lets go of its files); folders left by a
  crash or a power cut are swept, once older than 10 minutes, the next
  time SKANPro starts.
- It writes nothing: no history, no session, no site icons, no download
  list, no settings (it borrows the person's, in the dark look, and a
  change lasts as long as the window). Shield fetches no lists there and
  uses the pack beside the program. The title says "SKANPro (Ẩn danh)";
  the new tab page puts sunglasses on the logo and says what is kept
  (downloaded files) and who can still see where one goes.
- Why a process of its own rather than a second profile in the same one:
  the engine's private mode and its data folder belong to the engine's
  environment, and a separate process keeps the person's windows, profile
  and session out of reach; closing the window is the end of it.

## D-075 The owner keeps WebView2; RAM is cut only where nothing gets worse (accepted, owner decided)

- The measurement (run 48172337969, `dist-measure`; RESEARCH.md 11) and
  the report put three ways before the owner: keep WebView2 and cut RAM
  further, add Servo for simple pages, or write an engine of our own. On
  2026-12-08 (23:55 Berlin) he answered: keep the engine, and cut RAM only
  where the quality of everything stays at its best; otherwise leave it as
  it is.
- What that allows: freezing a tab left alone for some minutes (WebView2
  `TrySuspend`: the page is not reloaded, it resumes when shown), never a
  tab with sound or one in the mini player, with the time to come back to
  a frozen tab measured and the freezing dropped if it shows; cutting
  SKANPro's own share on YouTube (Shield, our scripts), never the player's
  resolution, buffer or the GPU, with dropped frames measured beside RAM
  after each step. The 30-minute sleep of tabs (which reloads them) stays
  as it is and is not made sooner.

## D-076 Mended before preview 4, found while writing its checks

- `page.js` keeps each of its parts in a function of its own. A `var` is
  the whole script's: the dislike count's `button` overwrote the mini
  player's, which then threw on every move of the pointer, so the button
  on the video never came on YouTube, the one site it is most wanted on.
  The mini e2e test now opens a page at a YouTube address.
- Tabs of the history and downloads pages are called by the pages' names
  in the person's language ("Lịch sử", "Tải xuống"), not by the word in
  their address; a test goes through every page of ours. Vietnamese uses
  one name for downloads everywhere: "Tải xuống" (it was also "Tệp tải
  về" in the menu and the shortcuts list).
- Downloads go to the system's Downloads folder as the system names it
  (Windows: the known folder, which the person may have moved to another
  drive; `%USERPROFILE%\Downloads` is then not it), and the folder is
  made when it is not there, as Chrome does; where it cannot be made, the
  file goes where the engine meant it to. Found by the Linux smoke test:
  on a machine without a Downloads folder every download failed.
- The dock's steps aside are traced as `dock-tuck` (`tucked`, `shown`,
  `peek`, with why), not as `dock`: the tests read the last `dock` line as
  where the tabs are (correction to D-070).

## D-077 Only a busy tab out of sight is frozen (accepted, replaces D-075's freezing of every tab out of sight)

- Run 24 measured D-075 as first built (RESEARCH.md 11.1): coming back to
  a frozen tab takes 35 to 48 ms against 22 to 30 ms, which no one sees,
  but quiet pages out of sight cost next to nothing, so freezing them
  saved nothing, while it stops what they do in the background (a chat
  page waiting for messages, a page that keeps its numbers up to date).
  The owner's condition (D-075): only where nothing gets worse.
- Now, as Chrome does: a tab out of sight and silent for 5 minutes is
  frozen only when its page keeps the processor busy, at least 2 % of one
  processor since the last look. While a tab out of sight could still be
  frozen, the app measures the engine's processes every 30 s
  (`GetProcessExtendedInfos`, the task manager's source); a page's share
  is its renderer process's, and a process that also serves a page in
  sight says nothing (never frozen). A tab that plays sound, is in the
  mini player or still loads is not frozen; the engine itself refuses a
  page that is in a call or holds a Web Lock.
- The time out of sight counts from when a tab fell silent or left the
  mini player. This makes the 30-minute sleep start later for such a tab,
  never sooner. With "Cho thẻ nền ngủ" off, nothing is frozen either.
- WebKit (macOS, Linux) cannot say which process serves which page, and
  has no freezing: nothing is frozen there.
- Trace: `tab-cpu <index> <percent>` for each tab judged, `tab-frozen
  <index> yes|no`. Checks: unit test of the shares; Windows smoke (a page
  whose worker works 30 ms in every 100 is frozen, a quiet page on another
  site is not, the frozen one comes back without loading and goes on);
  Linux smoke (nothing is frozen).

## D-078 SKANPro installs itself where the person picks, and updates itself with one click (accepted, owner asked)

- The owner (2026-12-09 00:47 to 00:49 Berlin): when he makes a new
  version, every SKANPro shows that an update is there; one click on the
  update icon installs it, with no GitHub page, no new tab, nothing done by
  hand, and no new exe or zip each time. Preview 4 also installs into the
  drive and folder the person chooses (his ask 13 after preview 3), with
  all of SKANPro's data there.
- One file is both the installer and the update: SKANPro-Setup.exe is the
  program with Shield's data pack behind it (a gzipped tar, its length in
  8 bytes, the mark `SKANPAK1`; `pack.rs`, `tools/pack/make-setup.py`).
  Started, a program that carries a pack is the installer; installed, the
  program carries none. Nothing to unpack first, no second program.
- The installer (`setup.rs`): a window of SKANPro's own (the engine with a
  throwaway profile, page `skanpro://localhost/setup`) with the drives, the
  free space on each, a folder picker and a desktop shortcut tick. The
  system's drive offers the person's own programs folder
  (`%LOCALAPPDATA%\Programs\SKANPro`, no administrator needed), any other
  drive `X:\SKANPro`; a folder picked gets a `SKANPro` folder of its own
  inside it, unless it is one. It writes the program beside its place and
  moves it in, unpacks the pack whole or not at all, writes `portable`
  (D-020's marker: the data stays beside the program) and `data\`, adds
  Start menu and desktop shortcuts and an entry in Installed apps (HKCU,
  with its uninstall commands, no publisher). Installing again over a
  SKANPro keeps its data; over a SKANPro that runs, it is refused.
  `--install-to FOLDER [--no-desktop-shortcut]` does the same without a
  window (exit code 1 on failure, 2 for a program without a pack).
- Removing (`--uninstall`, what Installed apps runs; `--quiet
  [--remove-data]` without a window): a copy in the temporary folder waits
  for the program to end, removes only what installing put there (and the
  data when asked), the folder only if it is then empty, and finally its
  own folder, which must be one it made in the temporary folder (a test
  calling the remover in-process once took `target\` with it).
- Updates (`update.rs`): 20 s after a start and every 6 hours a thread
  reads a feed, `{"payload": "<json>", "signature": "<Ed25519, hex>"}`, at
  `https://github.com/skan4life/skanpro-releases/releases/latest/download/latest.json`.
  The payload names `for: "skanpro-update"`, a version and, for each
  system, the release's address, size and SHA-256. A signature that does
  not match the key compiled into the program, a version not newer, a size
  or digest that differs: nothing is installed (traced `update-failed`).
  The release is fetched in the background to `update\release.part`,
  checked, unpacked into `update\next`; then the top bar shows "Cập nhật".
  One click: the running program is renamed aside (Windows lets a running
  exe be renamed, not deleted), the new one moved in, Shield's pack
  swapped, and the new program started with the same arguments and
  `--after-update --wait-for PID`; the browser closes as on a normal quit,
  so the session is saved. The new program waits for the old one and for
  the engine to let go of the profile, finishes (removes what was set
  aside), and opens every tab again, whatever "restore tabs" says. Any
  step that fails puts everything back as it was.
- Updates are on for a SKANPro that keeps its data beside itself
  (`portable`: an installed one, or a folder like the previews' zips,
  which can be written to by definition) and off for an incognito window,
  with `--no-updates`, and for a program that keeps its data in the
  person's own folder (a developer's build started bare). A feed given
  with `--update-feed` turns them on for tests; `--update-key` (a test's
  key) is taken only with a feed on this machine (127.0.0.1), and so are
  plain http release addresses.
- Hosting: releases go to the public repository `skan4life/skanpro-releases`
  (created by the owner 2026-12-09 00:59 Berlin): installers and feeds
  only, the code stays private. GitHub serves its release files without
  limits we would reach, and the container can publish there; his
  Cloudflare account cannot be written to from here (memory notes).
- The signing key (made 2026-12-09) lives only in the project's files
  (`keys/`), never in a repository; its public half is in `update.rs`. A
  lost key means no more updates without a new installer. Once SKANPro has
  users other than the owner, a release is published only with his
  go-ahead.
- Not on macOS yet: there is no installer and no update there (the
  update's swap and restart are Windows and Linux only).
- Checks: unit tests (pack, feed, signature, versions, install, removal);
  `tools/dev/update-linux.sh` (install, update by a click, two tabs back,
  quiet removal, under Xvfb); `tools/dev/pages-e2e.sh` (the installer's
  three faces, the update row in settings); the Windows smoke test
  (section 8: Install pressed in the window, shortcuts, Installed apps,
  Open, removal from the remover, quiet install into a folder with
  Vietnamese letters, refusal over a running copy, update by a click, quiet
  removal).
- Changed before the first release (2026-12-09): the program looks every
  hour, not every six, so that a new version shows in every SKANPro the
  day it is published, as the owner asked. Run 26 found the remover's copy
  left in the temporary folder: the command that removes it ran in that
  very folder (a program's current folder cannot be removed); it now runs
  in the Windows folder.
- Hosting changed before the first release (2026-12-09): this environment
  may push to `skan4life/skanpro-releases` but is refused GitHub's
  releases ("not permitted for this session type"). A release is now a
  folder of that repository, `releases/X.Y.Z/` (SKANPro-Setup.exe and
  NOTES.md), the feed is `latest.json` at its top, and both are read from
  GitHub's file server:
  `https://raw.githubusercontent.com/skan4life/skanpro-releases/main/latest.json`
  (it keeps an answer up to 5 minutes). The README carries the download
  link. `tools/pack/publish-release.sh` does it all in one commit. Each
  release adds about 11 MB to the repository; old ones can be taken out of
  its history when it grows past a few hundred MB.

## D-079 Extensions from the Chrome Web Store and Edge Add-ons, run by the engine (accepted, owner asked)

- The owner, after preview 2 (2026-12-08 15:02 Berlin): extensions from
  the Chrome Web Store and Edge Add-ons. After preview 3 (22:05, his ask
  8): from the Chrome Web Store preferably, and many extensions must not
  make the browser lag.
- The engine runs them. WebView2 has extensions when the environment is
  made with `AreBrowserExtensionsEnabled`, and its profile
  (`ICoreWebView2Profile7`) adds an unpacked folder, lists what it has,
  turns one on or off and removes one. It has no store, no toolbar button
  and no extension window: those are SKANPro's. Each extension runs in
  the engine's own processes, its content scripts only on the pages it
  names, so SKANPro adds nothing to a page beyond what the extension
  itself costs. Windows only: WKWebView and WebKitGTK do not run Chrome's
  extensions, so there is no button, offer or page there. Never in an
  incognito window. An engine too old to list them (the start's call
  fails) hides everything about them.
- Adding: on an extension's page in a store
  (`chromewebstore.google.com/detail/...`, the old
  `chrome.google.com/webstore/detail/...`,
  `microsoftedge.microsoft.com/addons/detail/...`) the top bar shows a pill
  "Thêm vào SKANPro". A worker thread fetches the package from the
  address the store's own browser uses (Chrome:
  `clients2.google.com/service/update2/crx`, with the engine's version as
  `prodversion`; Edge: `edge.microsoft.com/extensionwebstorebase/v1/crx`),
  shows how far it is in the pill, checks it (`crx.rs`: CRX version 3,
  the developer's RSA SHA-256 signature, and the id made from the
  developer's key must be the one asked for; the store's own signature is
  passed over; 1024 to 8192 bits, since extensions made before about 2013,
  Google Translate among them, have 1024-bit keys), unpacks it
  (`unzip.rs`: no name that leaves the folder or
  that Windows would read as a device, sizes and CRC checked, 1 GB and
  50,000 files at most, 512 MB per package) into
  `extensions/<id>/<version>/` of the profile with the developer's key
  written into the manifest (so the id stays the store's, which its
  update checks and its saved data need), and leaves out top-level names
  starting with `_` but `_locales` (the store's `_metadata`; the engine
  refuses them). Then a panel under the button asks the person, with
  the extension's icon, name and what it may do in plain words (`ext.perm.*`:
  every site, some sites, history, tabs, downloads, clipboard, and so on).
  Only after "Thêm" is it given to the engine. The pill says "Đã thêm"
  or "Thử lại" afterwards.
- The puzzle button in the top bar opens a panel with each extension (its
  icon, and its window when it has one) and a link to the extensions page
  (`skanpro://localhost/extensions`): a card per extension with its
  switch, its version, what it may do, its options page, a link to its
  page in the store and remove (a second press, to be sure). A card says
  when an extension asks for things the engine does not give it (a button
  without a window, native messaging, a side panel, menus, the debugger,
  keyboard commands, pages it replaces, developer tools pages): it works
  in part.
- An extension's window (its "popup") is a child view under the puzzle
  button, in the same environment. It is sized as Chrome sizes it, by its
  content, between 25 x 25 and 800 x 600: `assets/scripts/popup.js` runs
  first in it and says how big the page wants to be; if it says nothing,
  the size is measured, and after 1.5 s it is shown at 360 x 480. It is
  shown, and given the keyboard, only once its page is there: shown at
  once at the size it had last time, it lost the keyboard when its page
  arrived and closed by itself (run 29). It closes on Escape, when its
  page closes itself, and when it loses the keyboard. WebView2 gives every view a tab of its own, all of them
  "active": an extension's window asking for the tab in front would find
  itself or a stray one. `popup.js` answers `chrome.tabs.query` (active,
  current window) and `tabs.getCurrent` with the tab the person sees in
  SKANPro (same address, the one shown last), and leaves its own tab out
  of every answer.
- SKANPro's list (`extensions/extensions.json`) and the engine's (in its
  profile) are made to agree at every start: what the engine lost is added
  again from its folder, what SKANPro put there and no longer knows of (it
  has a folder of SKANPro's) is removed, on and off are as the engine
  says. The engine lists two of its own even in a new profile (ids
  `mhjfbmdgcfjbbpaeojofohoefgiehjai`, its PDF viewer, and
  `dgiklkfkllikcanfonkcabmbdfmgleag`): those are left alone (traced
  `ext-engine N again A unknown U gone G other O`). Folders no longer used
  are removed later, away from the main thread.
- Pages an extension opens: one opened from the extension's worker
  (Dark Reader's help page when it is added) comes as a window that a
  page asks for, and SKANPro gives it a tab in front, as Chrome does. The
  page an extension names for its removal (`chrome.runtime.setUninstallURL`)
  has no page to come from: the engine opens it in a window of its own,
  outside SKANPro, which took the keyboard (run 29). SKANPro reads that
  page's address from the engine's preferences before it removes the
  extension (`extensions.settings.<id>.uninstall_url`), watches for 8 s
  for a new window of the engine's process, closes it and opens the page
  in a tab. When the preferences do not have it yet (the engine writes
  them some seconds after a change), the engine's window stays.
- Newer versions: 3 minutes after a start and every 5 hours (as Chrome),
  the worker asks each store's update service. A newer version is fetched
  and checked like the first, then added over the old one, so the
  extension keeps what it saved. One that asks for more than the old one
  waits on the extensions page until the person says yes.
- Our own pages are out of every extension's reach (D-080).
- Checks: unit tests (store addresses, CRX, unzip, manifest and what it
  asks for, the list); `tools/dev/pages-e2e.sh` (the extensions page);
  the UI snapshots (button, panel, pill, question); the Windows smoke
  test (section 9: a test store on 127.0.0.1 with `--extension-store`,
  then the real Chrome Web Store and Edge Add-ons, page loads and memory
  with none and with three extensions).

## D-080 The browser's own pages are `skanpro://localhost/` on Windows too (accepted, my call)

- On Windows wry served our pages (new tab, settings, history, downloads,
  tasks, extensions) at `https://skanpro.localhost/`. An extension whose
  content scripts run on every http and https page would have run in them
  too, next to the privileged messages they send SKANPro. And any
  program on the computer can serve a `*.localhost` address.
- The engine's environment now registers the scheme `skanpro` itself
  (`CoreWebView2CustomSchemeRegistration`: treated as secure, with a host,
  so pages are `skanpro://localhost/...` as on the Mac and Linux), and the
  platform answers its requests from `pages.rs`. Extensions may ask for
  scripts only on http, https and file pages, so none reaches ours.
- Sessions saved before 0.4.1 hold the old spelling: it is read as the new
  one when a session is loaded (`omnibox::current_spelling`) and is never
  taken as ours anywhere else.
- The installer's window keeps wry's `https://skanpro.localhost/setup`: its
  throwaway profile has no extensions.

## D-081 Themes: a colour of one's own, and a picture behind the new tab page (accepted, owner asked)

- The owner's ask 12 (2026-12-08): "Themes: users pick their own or link to
  some API". Two things, both in Settings, Appearance:
- **Theme colour** (was "accent colour"). The system's own, eight of ours,
  or any other. A colour the person chose now also tints the top bar, the
  dock and SKANPro's own pages (`Theme::tint`: the bars take 12 to 15 % of
  it, the pills and tiles a little), in light and in dark; the system's
  accent tints nothing, as before. One setting, not a second one for "tint
  or not": a person who picks a colour wants to see it.
- **New tab background**: none (the default), Bing's picture of the day, or
  a picture of one's own.
  - Bing: the feed Edge's own page and many wallpaper programs read
    (`https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=1&mkt=...`;
    the picture is `https://www.bing.com{urlbase}_1920x1080.jpg`, or `_UHD`
    on a screen bigger than that). It has no Vietnamese market: `vi-VN`
    answers with the "rest of the world" picture, captioned in English
    (seen 2026-12-09). Off until chosen, because it asks Microsoft's
    server every six hours (half an hour after a failure) and the hint
    says so. The picture and its caption are kept in `<profile>/wallpaper/`
    and shown at once after a restart. The caption is shown in the bottom
    right corner as the credit, as a link only to Bing's own pages.
  - One's own: picked with the settings page's file input (the system's
    file dialog, on every platform, where SKANPro has no dialog of its own
    on Linux and macOS). The page shrinks it to the screen (at most 3840 ×
    2160, never larger than the file) and turns it the way the camera held
    it, as a JPEG: a phone's 24-megapixel photo would otherwise cost the
    new tab page about 100 MB to show. It goes to the app over the page's
    messages, which take up to 16 MB from our own pages only (16 KB from
    any other page, as before), and stays on the computer.
- The picture is served to our pages at `/wallpaper/<token>.jpg` with a new
  128-bit token per picture, which only our pages learn (boot data). A web
  page cannot tell whether there is one. The page draws it once decoded,
  under a light veil at the top and bottom; the words on it turn white. In
  an incognito window there is no picture and no such choice: its page
  says what it is.
- Chrome Web Store themes come next (the store's "Add to SKANPro" for a
  theme), as their own decision.
- Checks: unit tests (Bing's answer, addresses that leave Bing refused, a
  credit link only to Bing, the served address, the page's JPEG, what is
  kept), `tools/dev/pages-e2e.sh` (the picture on the new tab page, light
  and dark; the settings rows; the file dialog first for "Your picture";
  incognito), `tools/dev/smoke-linux.sh` (a feed on this computer with
  `--wallpaper-feed`: fetched once chosen, drawn at 1920 px, kept over a
  restart without asking again), and the Windows smoke test.

## D-082 Themes from the Chrome Web Store: their colours and their picture, never the package (accepted, owner asked)

- The second half of the owner's ask 12 ("users pick their own or link to
  some API"): the Chrome Web Store has the themes people know, made for a
  browser's frame, toolbar and new tab page, and free. A theme is added
  the way an extension is (D-079): on its page in the store the top bar
  offers "Add to SKANPro"; the package is fetched and its signatures
  checked; then the panel asks "Use theme “NAME”?" and says what changes
  (the colours of the top bar and the dock, SKANPro's own pages, and the
  new tab page's picture if it has one) and where to undo it. On the
  theme's page in the store, once it is in use, the offer reads "In use"
  and opens the settings.
- The engine is never given a theme: WebView2 draws no frame (SKANPro
  draws its own), so Chrome's way of applying one does not exist there.
  SKANPro reads the package's `manifest.json` itself (`ext/theme.rs`) and
  keeps only colours and the new tab page's picture with where it goes
  (`StoreTheme` in the settings, the picture in
  `<profile>/wallpaper/theme`). The package's folder goes once the picture
  is kept. Nothing of a theme runs.
- Read as Chrome reads them: colours as `[r, g, b]` or `[r, g, b, a]` (an
  alpha of 0 or 1 as a whole number, or 0.0 to 1.0); a see-through colour
  is laid on white. Pictures as a path or as `{"100_percent", "200_percent"}`
  (a picture only for dense screens is drawn at half its size).
  - The frame (behind the dock here): `colors.frame`, else the average of
    the top 120 px of `theme_frame` (what shows of it behind Chrome's
    tabs), else `tints.frame` applied to Chrome's own frame colour
    (#DEE1E6) as Chrome's HSL shift does it, else #DEE1E6.
  - The toolbar (the top bar here): `colors.toolbar`, else the average of
    `theme_toolbar`, else white.
  - Words: `toolbar_text`, `bookmark_text` or `tab_text` on the top bar,
    `tab_background_text` on the dock, `omnibox_*` for the address field,
    `ntp_background` and `ntp_text` for the new tab page.
  - Pictures decoded with the `image` crate (JPEG, PNG, WebP, GIF, BMP; at
    most 16 MB and 8192 px a side); anything else is not taken.
- Every word stays readable whatever the theme says: a theme's text colour
  is kept only where it reads at 4.5:1 (WCAG) on its ground, else black or
  white, whichever reads; whether a bar counts as dark follows its words.
  The dock has a theme of its own (`Theme.dock`) on the frame colour, so
  its pill, tiles and hover read there; the address field takes the
  theme's omnibox colours only where they read. SKANPro's pages take
  D-081's tint from the livelier of the frame and toolbar colours; the
  new tab page stands on the theme's `ntp_background` with its `ntp_text`.
  Checked in snapshots with four themes (night, blue with white words,
  pink, black and white).
- The new tab page's picture is placed as Chrome places a theme's: at its
  own size, where `ntp_background_alignment` says (centre by default; the
  words in any order and case), tiled as `ntp_background_repeat` says, on
  the theme's ground, with no veil. The sites' names and the line at the
  bottom then sit on small plates in the theme's own colours (as Chrome
  puts a "title pill" under them with a theme), readable on any picture
  and on the ground alike.
- Pictures are served to our pages at `/wallpaper/<token>` without an
  extension now (D-081 said `.jpg`): the type is read from the bytes,
  since a theme's picture is often a PNG.
- One look at a time, as in Chrome: using a store theme clears the theme
  colour and, if it has a picture, chooses "The theme's" for the new tab
  page; choosing a theme colour (the system's too) removes the store
  theme. Settings,
  Appearance, has a row "Theme from the Chrome Web Store": the theme in
  use with "Remove theme", or a line on how to get one and "Find themes"
  (the store's themes page). "The theme's" is a choice for the new tab
  page only while the theme has a picture; choosing another picture keeps
  the theme's colours. Our pages may set the store theme only to nothing:
  colours come from a checked package only.
- An incognito window ignores the theme (it has its own dark look, as in
  Chrome), and its settings have no such row.
- Checks: unit tests (a package read into colours and a placement, the
  frame from its picture, the tint's HSL shift, alignment words, pictures
  refused when missing, too big, outside the package or not pictures,
  contrast, the settings kept sane, the picture kept and the package
  gone), snapshots `store-*.png`, `tools/dev/pages-e2e.sh` (the picture
  placed, the plates, the settings row in its three states) and the
  Windows smoke test (the test store's theme: offered, asked, colours on
  the screen, the picture placed, kept over a restart, removed).

## D-083 What SKANPro keeps of its own pictures: only what shows (accepted, owner asked)

- The owner's condition for any cut on YouTube (2026-12-08): everything
  keeps its best quality, "otherwise leave it as it is". Measured first
  (RESEARCH 11.2, run 48249759713): on a playing video SKANPro's renderer
  is the engine's alone and Edge's (after a collection 287.8, 291.0 and
  284.9 MB), the video plays at the same quality with no frame dropped,
  and SKANPro and its engine together use less than Edge (365.1 against
  372.8 MB). What SKANPro adds is its own process, 20.2 MB against
  3.7 to 7.5 for a bare host of the same engine, plus about 3 MB in the
  engine's main process. Of the 20 MB: Shield's lists (about 9.5 MB
  live; cutting them would block less, so they stay) and a 2.5 MB picture
  of the whole window, which on the owner's maximised full-HD window
  (1920 x 1032) is about 7.6 MB (megabytes of 1024 x 1024 bytes, as Task
  Manager and the measurements count them).
- That picture is softbuffer's surface: one bitmap the size of the
  window. Where the dock floats in a window of its own (Windows, D-064),
  the shell draws only the top bar into the main window; the rest of the
  bitmap held one flat colour that the page covers. The surface is now
  the top bar alone (1920 x 38 pixels: 0.3 MB), and the colour that shows
  before a page covers the window is painted by the system
  (`platform::fill_below`, a brush on the window's own drawing context,
  after each full present). Where the dock keeps a strip (Linux, macOS)
  nothing changes.
- The pictures of what is not shown go: the panel under the top bar
  (SKANFkinAD, downloads, extensions) keeps no picture while closed, and
  the suggestions under the address bar none while there are none; each
  floating window (`Overlay`) lets its copy go when hidden. A picture is
  made again when it shows (a fraction of a millisecond). The system keeps
  its own copy of what a layered window shows, so nothing flickers.
  0.5 to 1 MB each at 100 % on a full-HD screen, more on denser ones.
- Not done, and why: Shield's lists stay whole (they are what blocks);
  the engine's own processes are the engine's (equal to Edge's, and
  WebView2 offers no knob that does not cost quality); the dock's own
  window keeps its picture, since it is always shown and animates.
- Checks: snapshot tests (a closed panel and an empty list of suggestions
  keep no picture), the Windows smoke test, and the YouTube measurement
  again (`build.yml` target `youtube`).

## D-084 YouTube gets the codec the graphics card decodes (accepted, my call; the owner asked for less processor and memory at full quality)

- 2026-12-09 the owner pasted a plan ("a single YouTube tab consumes over
  400MB", "zero-delay (120-240Hz), minimal-RAM/CPU ... maximum rendering
  quality") and asked for something new rather than the plan as written
  (RESEARCH 12 weighs each point of it). The tab's memory is the engine's
  (RESEARCH 11.2). What is SKANPro's to change is what the engine is asked
  to do: on his PC (GTX 1650 and UHD 630, neither decodes AV1) YouTube
  sends AV1, as it does wherever the browser says it plays AV1, and the
  processor decodes it (dav1d, in the page's renderer): processor time,
  heat, battery, the decoded frames in the renderer's memory, and at
  1080p60 dropped frames (RESEARCH 12.2).
- `assets/scripts/page.js`, on YouTube's hosts only (youtube.com,
  youtube-nocookie.com, youtubekids.com and their subdomains): asks
  `navigator.mediaCapabilities.decodingInfo` once about AV1 at 1080p30.
  Unless the answer is `supported` and `powerEfficient` (a decoder in the
  graphics card), `MediaSource.isTypeSupported`,
  `ManagedMediaSource.isTypeSupported`,
  `HTMLMediaElement.prototype.canPlayType` and `decodingInfo` itself say
  no to AV1 on that page; until the answer comes (milliseconds) AV1 is
  hidden. YouTube then sends VP9, or H.264 for a video that has no VP9,
  which graphics cards of the last ten years decode.
- Quality: the same resolutions (VP9 up to 4K; H.264 up to 1080p for the
  few videos without VP9). 8K is usually AV1 only: without an AV1 decoder
  it stuttered anyway. Cost: for the same picture VP9 needs a higher
  bitrate than AV1, so a few MB more of video is buffered ahead; the
  decoded frames move from the renderer to the graphics card.
- Other sites are told the truth, and where the graphics card decodes AV1
  (most cards from late 2020 on) YouTube keeps it. No setting: there is
  nothing to choose between.
- Checks: `tools/dev/mini-e2e` (Chromium: what YouTube's hosts and other
  sites are told); the Windows smoke test, section 7 (what YouTube's page
  and a test page are told, the machine's own answer about AV1, the codec
  YouTube sent as its Stats for nerds say); the YouTube measurement, now
  at 1080p with processor time per kind of process (RESEARCH 12.4).
- Measured the same day (RESEARCH 12.4): on GitHub's hosted runner (two
  cores, no graphics card) YouTube sent VP9 to every browser, Edge too,
  although the engine plays AV1 there. So "as it does wherever the
  browser says it plays AV1" above is too strong: YouTube's choice also
  weighs the machine, and D-084 changes nothing where YouTube would not
  send AV1 anyway. What it sends to the owner's PC is not measured; his
  Stats for nerds will say. Not covered: YouTube players embedded in
  other sites (`page.js` runs in top-level frames only) are told the
  truth, AV1 too.

## D-085 The shell's frames begin on the screen's refresh (accepted, my call; the owner asked for 120 to 240 Hz with no delay)

- Before: `about_to_wait` drew when `now >= next_frame` and set
  `next_frame = now + frame`, `frame` from the monitor's rate kept between
  50 and 165 Hz. A timer drifts against the screen: each wake comes a
  little late, so the frames' phase slides through the refresh, and now
  and then two frames fall in one refresh (one is never shown) or none
  does (the last one is shown twice): a hitch in the motion. Above 165 Hz
  the shell ran slower than the screen.
- Now: `platform::refresh()` gives a moment the screen refreshed and how
  often it does. On Windows from `DwmGetCompositionTimingInfo(NULL)`
  (`qpcVBlank`, `qpcRefreshPeriod`, the period checked against
  `rateRefresh` as Chromium does in `ui/gl/vsync_provider_win.cc`); None
  elsewhere. A frame stands for the first refresh after now
  (`next_blank`), the next one begins `AFTER_BLANK` (0.5 ms) after that
  refresh, which leaves nearly the whole refresh for painting, and `dt` is
  the time between the refreshes two frames stand for: motion moves by
  whole refreshes, also when the main thread was busy. 50 to 500 Hz.
- The compositor's timing is the main screen's (no window may be named
  since Windows 8.1): where the window's screen refreshes at another rate
  (more than 2 % apart), the timer at that screen's rate, as before. A
  move to another screen reads its rate again (`WindowEvent::Moved`).
- Nothing changes at rest: no wake-ups while nothing moves. Linux and
  macOS keep the timer (now up to 500 Hz too).
- `--frame-timer` keeps the old pacing, for measuring. While tracing, a
  `beat` line a frame: the pacing, how many refreshes after the frame
  before it it was handed over ("-" at the start of a run of motion), the
  painting time and the refresh, in microseconds.
- Checks: a unit test of `next_blank`; the Windows smoke test, section 10:
  the pointer swept along the dock, each way twice, frames on time, never
  seen and repeated, painting time (RESEARCH 12.4).

## D-086 A busy tab out of sight naps after 5 seconds, and wakes before it is wanted (accepted, my call; the owner asked for tabs asleep within 5 or 1 s that come back with no lag; replaces D-077's 5 minutes)

- The owner (2026-12-09 11:35 Berlin): a tab out of sight should sleep
  within 5 or 1 seconds, yet a switch back should find it as if it never
  slept, with no lag and nothing loaded again. 11:58: if it cannot be
  done, leave it rather than get it wrong.
- Of the two ways a page can sleep, only one fits: giving it back (the
  sleep after 30 minutes, D-066; the page loads again when shown, which
  is a reload) or freezing it (`TrySuspend`: it keeps everything, runs no
  script, and wakes as it was). No other browser freezes a tab within
  seconds, nor wakes one before it is shown (RESEARCH 13.1).
- Now: a tab 5 s out of sight (`FREEZE_AFTER`) naps if its page keeps
  the processor busy, 2 % of one processor or more (`BUSY_SHARE`),
  measured between a look at the engine's processes taken once it was
  out of sight and one at least 1 s later (`Busy::share`, D-077's
  measure). A quiet page is looked at again every 30 s (`QUIET_LOOK`),
  one not measured yet after 2 s (`LOOK_SOON`). The processes are looked
  at only when a tab goes out of sight or one may nap: nothing runs on a
  timer while no tab is out of sight.
- Quiet pages stay awake. Run 38 let them nap too (RESEARCH 13.5): the
  working set fell by about 75 MB, the committed memory by 12 MB, within
  what two starts differ by; what a frozen page gives is mostly paged
  out, not given back, and quiet pages out of sight cost next to no
  processor time awake. Freezing them would stop what they do out of
  sight for nothing. `--nap-quiet` lets them nap, for measuring.
- Never a nap: a tab that plays sound or is in the mini player, or was
  in the last 5 minutes (`USED_LATELY`); a page that loads; SKANPro's
  own pages; a page that keeps working for the person out of sight, until
  it loads another page. page.js says so when the page opens a WebSocket
  (`socket`: a chat, a live score), when it may show notifications and
  goes out of sight (`notify`), when it sends 256 KB or more in one
  request (`upload`, XHR); the app sees it when the title changes after
  3 s out of sight (`title`: an unread count, a timer). The engine itself
  refuses a page in a call, holding a Web Lock or using a device; such a
  page is asked again after a minute (`NAP_AGAIN`).
- Waking ahead: the pointer coming onto a napping tab's tile in the dock
  wakes it (`hover`); Ctrl going down on its own wakes the tabs on either
  side of the one in front, which Ctrl+Tab and Ctrl+Shift+Tab bring
  (`ctrl`). The engine resumes a page in milliseconds; a hand takes a
  hundred or more to click or to press Tab. A tab woken for nothing naps
  again after 30 s (`WOKEN_STAYS`). Woken out of sight, its memory target
  is set low again (D-066).
- A napping tab brought to the front with no warning (Ctrl and the
  number of a tab further away, the tab in front closed with the mouse)
  is woken by the engine as it is shown, and keeps its page.
- The engine was asked whether it sees a page's WebSockets
  (`WebResourceRequested`, `COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET`):
  WebView2 158 never reported one in run 38, so that code is gone and
  page.js's word is what counts.
- Unchanged: the 30-minute sleep, and its switch "Cho thẻ nền ngủ" (off:
  nothing naps either); WebKit (macOS, Linux) cannot freeze a page, so
  nothing naps there.
- Trace: `tab-cpu`, `tab-frozen`, `tab-woken <index> hover|ctrl`,
  `tab-live <index> socket|notify|upload|title|page`, `tab-back <index>
  <ms> awake|frozen|woken`. Checks: unit tests (`naps.rs`, `tasks.rs`);
  the Linux smoke test (the guards for an upload and a timer); the
  Windows smoke test, "Tabs that nap" (TESTING.md): ten tabs, three
  rounds (no naps, as built, every page), memory and processor time, a
  busy page naps, a quiet one does not, the pointer and Ctrl wake ahead,
  a napping tab comes back without loading, a chat, a timer and an
  upload out of sight go on.
- Measured (run 39, a29b86d, RESEARCH 13.5): with three busy pages among
  nine tabs out of sight, the engine's processor time over 10 s went from
  7.8 to 8.3 s with no naps to 0.02 to 0.19 s as built; the working set
  from 258 to 261 MB to 227 to 229 MB, the committed memory from 488 to
  491 MB to 481 to 482 MB. Coming back took 44 to 58 ms when woken
  ahead and 41 ms from a nap with no warning, against 33 to 41 ms awake
  (34 to 41 ms with no naps at all); no page loaded again, and the busy
  page went on where it was. Out of sight the chat heard every message,
  the upload's ten pieces all arrived, and the timer never napped.
- A timer out of sight is behind after a minute in any case: Chromium
  wakes the timers of a page out of sight once a minute after its first
  minute out of sight (intensive wake-up throttling, RESEARCH 13.6), on
  by default in its browsers and in WebView2 as measured here. It is also
  part of why a quiet page out of sight costs next to nothing awake.
- Run 40 (fce54c5) found a fault: once the pages out of sight came up
  for judging at their own times, half a second apart, each look at the
  engine's processes became where every page's time started, so no page's
  time was ever a second long: all were found "not yet" every 2 s for
  good, a busy page woken and left again never napped again, and the app
  looked at the processes several times a second. Now each process keeps
  its looks of the last minute (`Busy::KEPT`), and a page's share runs
  from the first look since it went out of sight; quiet pages are looked
  at again together, on one 30-second beat (`Naps::quiet`), so one look
  serves them all. A smoke check counts the "not yet" answers. Run 41
  (19a46b7): none, 23 judgements, and the busy tabs napped again after
  every switch; released as 0.4.6.

## D-087 Big downloads stay in one piece: Chromium's downloads in parts are not turned on (rejected after measuring, my call; the owner asked for downloads that use the whole line, and to leave what cannot be done right)

- Tried: `--enable-features=ParallelDownloading` in the engine's switches
  (RESEARCH 13.3). A big file from a server that allows it comes over
  three connections at once, each fetching a part, when more than 2 s
  are left at the speed so far. Chromium turns it on only on Android.
- Measured on the test machine (runs 38 and 39, RESEARCH 13.5): where the
  server holds each connection to 8 MB/s, 160 MB came in 7.5 s in parts
  against 20.1 s in one piece. Where one connection already gets all the
  speed there is, parts were slower: 400 MB in 4.19 and 5.00 s against
  3.93 and 3.07 s.
- Why slower, from Chromium's source (`BaseFile`): a file written with a
  hole loses its running hash, and when it is done the engine reads the
  whole file back to compute it; a file in one piece is hashed as it
  comes. And Windows fills a file with zeros up to where a write lands
  past what was written. Both grow with the file: on a fast line, or onto
  a slow disk, a big file in parts comes later.
- So parts are faster only where the server holds back each connection,
  and slower where one connection fills the line, and SKANPro cannot know
  beforehand which it is. The owner (11:58 Berlin): "Nếu không làm được thì
  thôi chứ đừng cố r sai nhé". Not turned on: downloads are as in 0.4.5.
  The measuring section is in the Windows smoke test of commit a29b86d.

## D-088 The engine speaks SKANPro's language, not Windows' (accepted, my call; the owner asked why the browser is English though he set it to Vietnamese)

- Until now the engine was given Windows' display language (`system_language`,
  as wry does). On the owner's PC Windows is English, so the engine's own
  words were English while SKANPro's were Vietnamese: the right-click menu
  ("Back, Refresh, Save as, Print, More tools, Inspect"), the dialogs of
  pages, the print and save dialogs, the PDF viewer.
- Now the environment's `Language` is the tag for SKANPro's language
  (`i18n::engine_tag`: `vi` gives `vi-VN`, `en` gives `en-US`). WebView2
  applies it to its menus and dialogs, and also to the `Accept-Language`
  header sites receive (Microsoft's reference for
  `ICoreWebView2EnvironmentOptions::Language`). So a site that has a
  Vietnamese version shows it. The settings row says so in its hint.
- The language is fixed when the engine starts: a change in settings
  reaches the engine's dialogs at the next start. SKANPro's own words, and
  its own right-click menu (D-089), change at once.

## D-089 SKANPro draws its menus itself, a page's right-click menu too, with Google Lens in it (accepted, my call; the owner asked for a right-click menu of SKANPro's own, in Vietnamese, that bounces, and for search by image)

- His asks 1 and 12 of 2026-12-09 (16:04 Berlin): a right-click menu of
  SKANPro's own with the pressable, bouncy feel he calls SKANPro's mark;
  "search by image" with Google Lens on pictures and videos, in that menu.
- All of SKANPro's menus (the main one, a tab's, the shield's, a page's)
  are drawn by the shell (`skanpro-ui` `PopMenu`) in the layered window
  over the page that the panels use (D-064). A menu springs out of the
  point or the button that opened it, a row dips under the press and
  blinks when it is picked, a submenu takes the menu's place with a line
  back at its top. Up, Down, Enter and Escape work as in a system menu:
  the menu has the keyboard while it is up, and the page gets it back if
  it had it (before the engine runs what was picked, so Paste lands at
  the page's caret). Where the shell has no window over the page (the
  dock does not float), the system's menus stay, and pages keep the
  engine's own menu.
- A page's menu: the engine's request (WebView2 `ContextMenuRequested`)
  is taken, with a deferral. SKANPro's lines for what was clicked come
  first: the link into a tab behind (or into a private window), the
  picture or the frame a video shows into Google Lens, the mini player
  for a video, the selected words into a search with the search engine
  of the settings. Then the engine's own lines, in its words (D-088) and
  its order, its submenus opening in place. A picked line of the
  engine's goes back to it by its number (`SelectedCommandId`): Copy,
  Save image as, Inspect stay the engine's own. Every request gets a
  number, so a menu that ends late never answers a newer one. Left out:
  the engine's "Open link in new window" (our line opens a tab). Its
  "Picture in picture" is SKANPro's "Mini player" line instead, and does
  the engine's command, which takes the video that was clicked.
- Google Lens takes the picture's bytes (Google had Firefox drop the
  upload by address: Mozilla bug 2056669). The picture is fetched again
  from its address (http or https, without the page's cookies, 10 s, at
  most 20 MB) or read from its `data:` address; otherwise it is cut out
  of a picture of the page where the page says the picture or video is,
  or the whole view. It goes no bigger than 1600 px on its longest side
  (JPEG at 90, PNG where it has see-through parts), as Chrome's own menu
  sends it: a POST of the form field `encoded_image` to
  `lens.google.com/v3/upload?ep=ccm&re=df&s=4&hl=..&st=..&vpw=..&vph=..`.
- The form is in a page of SKANPro's own at an address nobody else is
  told (`skanpro://localhost/lens/<token>`), served once, in a tab beside
  the page, in front. Its script sends the form while the page is still
  being read, so the form's page takes its place in the tab's history:
  Back never comes to it (checked in Chromium by pages-e2e). Asked again,
  it sends nothing and makes way for a new tab page. Its policy lets a
  form go to google.com only. Chromium holds the redirects of a form's
  answer to `form-action` too, and Lens's answer may be one into
  google.com: a policy naming lens.google.com alone stopped such an
  answer (seen in pages-e2e before the first Windows run).
- Privacy: the trace says of a page's menu only what kinds of lines it
  had and the engine's names for its own (`copy`, `saveImageAs`), never
  the page's link, words or picture. A picture goes to Google only when
  the person picks the line.

## D-090 A page's size: Ctrl and the wheel or the keys, shown in the address bar, kept for each site, a default in the settings (accepted, my call; the owner asked to see somewhere that a page is zoomed, to set it back, and a setting for it)

- His ask 2 of 2026-12-09 (16:04 Berlin): "phóng trang thu to nhỏ, ví dụ
  nhấn ctrl + chuột giữa thu nhỏ các thứ thì hiện trên chỗ nào để thấy có
  gì chỉnh lại, với thêm trong setting luôn!"
- As in Chrome: Ctrl+wheel over a page, Ctrl+plus and Ctrl+minus step
  through Chromium's sizes (25 to 500 %); Ctrl+0 goes back to the
  default. A size the person makes is kept for the page's host (the port
  left out, as Chrome does; SKANPro's own pages are kept as
  `skanpro://<page>`), in every tab of that site at once and at the next
  start, in `zoom.json` beside the settings (at most 500 sites; written 2 s
  after the last change, and at shut). A private window reads the sizes
  and keeps none. A file page or `about:` page keeps its size while it is
  shown, reloads too.
- While a page is not at the default size, the address field shows it at
  its right end: a small accent capsule with a magnifier (plus or minus)
  and "110%". It pops in with a bounce, bounces again on every change,
  shrinks away at the default, and is not there while the person types.
  Pressed, the page goes back to the default (and the site's size is
  forgotten); the wheel over it steps the size, as Ctrl and the wheel do
  over the page.
- Settings, Appearance: "Cỡ trang" (the default size, 50 to 300 %, the
  sizes Chrome offers), "Nhớ cỡ của từng trang web" (on; off: a size
  lasts while its page is shown) and the sites that have a size of their
  own, each with "Quên".
- How it is done with WebView2 (RESEARCH 16): a size the program puts
  (`ZoomFactor`) becomes the view's own; the engine keeps it from page to
  page and goes back to it under its own Ctrl+0. A size the person makes
  with Ctrl and the wheel or the keys lasts for that page only and is
  dropped at the next one. So: when a tab sets off for a page that keeps
  the size (the same site, or the same page again), the person's size is
  made the view's own first (it changes nothing on the screen); every new
  page gets its site's size as it starts loading; a new view gets it
  before its first page. The engine's word on a size is the person's when
  Ctrl is held then or a zoom key was just pressed in the page, and the
  echo of a size SKANPro put is known as such (a queue of the sizes put).
  Ctrl+0 in a page is the page's first (a web app may use it, as for
  Ctrl+K); when the page leaves it alone the browser sets the default
  itself, since the engine's own Ctrl+0 goes back to the view's size.
- Not done: Chrome's zoom bubble with its own + and − (the capsule and
  the wheel over it do that work); a size per tab rather than per site
  (the switch gives that).

## D-091 Google Lens gets the picture from the browser itself, as Chrome's own menu sends it (accepted, my call; amends D-089)

- Windows run 42 (48347256161, at 1b346d2): the picture went, and Google
  answered with its "403. That's an error. We're sorry, but you do not
  have access to this page." page, for a picture and for a video's frame
  alike. The form was posted by SKANPro's own page
  (`skanpro://localhost/lens/<token>`), so Google heard from the origin
  `skanpro://localhost`, as a form one site sends to another. Chrome's own
  menu does not send it that way: the browser posts the form itself, no
  page behind it (`CoreTabHelper::PostContentToURL`, `OpenURLParams` with
  `post_data`).
- So SKANPro does the same: the picture goes as the one part of a
  `multipart/form-data` form (`encoded_image`, named and typed) that the
  browser posts as the first page of a new tab beside the page, in front
  (WebView2 `NavigateWithWebResourceRequest`). No page of SKANPro's holds
  the picture or sends anything; the tab's history starts at Lens's
  answer, so Back never sends the picture again.
- The address names no other browser's menu: Chrome's entry point
  (`ep=ccm`) and its `re`/`s` values were Chrome's to send, and SKANPro
  has no word with Google about its own. Left: `hl` (the answer's
  language), `st` (when the search began) and `vpw`/`vph` (how big the
  answer is shown).
- Whether Google answers this from the Windows test machine (a cloud
  address) is for the next run to say; the trace now says what came back
  for a form or a document that was not a plain answer (`doc-response`).
  If Google still refuses there, the owner's own PC decides.
- Also from run 42: the WebView2 runtime (158) names its picture-in-picture
  line `pictureInPciture`, so the engine's line stood beside SKANPro's
  "Mini player" in a video's menu. Both spellings are known now.

## D-092 The top bar has no strip of its own: its ground is the page's colour, its controls float in glass like the dock's, the address pill swells and bounces (accepted, my call; ask 5 of 2026-12-09: "làm kiểu giống thanh dockbar á, nhưng mà phải làm sao cho mượt mà và tốt nhé, bỏ cái thanh khung giữ đi")

- What the owner wants gone is the frame strip: a band of the theme's grey
  across the window, with a hairline under it, that holds the controls.
  The page cannot run under the bar (the engine's view starts below it,
  and the bar is drawn by SKANPro, not by the page), so the bar does the
  next best thing: its ground takes the colour at the top of the page in
  front, and the line where bar and page meet goes. On a page with a white
  header the window looks white up to its edge; on YouTube in the dark,
  dark. The controls float on that ground in glass pills made like the
  dock's (the theme's ground under a translucent body, a bright upper lip,
  a hairline rim and a soft shadow): back, forward and reload in one;
  video, downloads, extensions, SKANFkinAD and the menu in another, whose
  left edge follows a spring when a button comes or goes. The caption
  buttons sit on the ground itself in dark or light ink, whichever reads on
  it.
- The colour comes from page.js (top frame only): what is drawn 6 px down
  (below a thin accent line, which many sites put at the very top) at a
  quarter, a half and three quarters of the width, from the computed
  background of the element there or the nearest ancestor with a solid one
  (alpha >= 0.95), into shadow roots; two of three that agree make the
  colour. A picture, a gradient, a video, a canvas or an SVG there gives
  none, and the bar keeps the theme's. Nothing solid up to the root is the
  canvas: white, or Chromium's dark canvas (#121212, measured) where the
  page asks for a dark colour scheme. Looked at again after load, a
  scroll (at most every 200 ms), a resize, a click (350 ms later), back in
  sight, back from the back-forward cache, a change of the system's colour
  scheme or of the classes on the page's root or body (dark mode
  switches), and said only when it changes. Each look waits for the frame
  after it was asked for, so it reads a layout the engine has already
  made: on a 20,000-element page a look took 1 ms (median, Chromium); read
  at once after a change it forced a layout and took 12 ms.
- Any page can send anything, so the app takes only `#rrggbb`, keeps it per
  tab with the site it came from, and uses it only while the tab still
  shows that site (a new site shows the theme's ground until it says its
  own, never the last site's). SKANPro's own pages keep the theme's
  ground; so does a theme from the store, whose colours are the point of
  it. The change fades over about 150 ms; with reduce motion it is
  immediate.
- The address pill is a little taller (30 px) and swells under the pointer
  (14 px wider, 3 px taller, raised by a deeper shadow) on a bouncy
  spring, and settles back when the pointer leaves. Pressed, it opens wide
  on a spring that overshoots about 8 % and settles, so it feels pushed
  open rather than slid.
- A setting, on by default: "Thanh trên lấy màu của trang"
  (`top_follows_page`), in Appearance, with its info dot. Off: the ground
  is always the theme's colour (the pills stay).
- Not done: the glass does not change with the ground (light pills on a
  dark page, as the dock does over a dark page), and the theme-color meta
  tag is not used: it is written for phones' browser bars and may name
  another colour than the header the person sees; what is drawn is the
  better witness.

## D-100 The settings page made again: one column, a search, a small SKANPro that changes as you choose (accepted, my call; the owner asked for settings that are "sáng tạo mà đẹp, mà có cảm giác", ask 8 of 2026-12-09)

- Layout: a side list of the parts (Appearance, Browsing, Video,
  SKANFkinAD, Privacy, Downloads, Performance, Shortcuts, About) beside one
  centred column of groups; under 860 px the list becomes a row of icons
  over the column. A search field stays at the top while the parts go by
  under it: it hides every row that does not match, the words of the
  setting and of its explanation, without Vietnamese marks ("giam chuyen
  dong" finds "Giảm chuyển động"), and says so when nothing matches.
- The one memorable thing: at the top of Appearance a small SKANPro window
  (top bar, the new tab page with the owner's logo, the dock with four
  tabs) that takes the theme, the colour, the new tab picture, the dock's
  size and compactness as they are chosen. Its tabs can be pressed. The
  rest stays quiet: rows of name, info dot and control.
- Choices with more than three options (search engine, language, sleep
  after, clear-from) open a menu of ours in the page's look instead of the
  system's drop-down, which on Windows ignored the theme. Keys work as in
  a list box (arrows, Home, End, Enter or Space, Esc). The real `select`
  stays in the page for the value and for screen readers.
- Pressable everywhere (the owner's standing rule of 2026-12-09): a row
  that toggles a switch squashes its knob while held; buttons, segments,
  swatches and the menu's options scale down on press and spring back;
  "Reduce motion" stills all of it.
- Rows that other threads add keep working: `data-info`, a `.name`, and
  the control; nothing else is needed.

## D-101 Every setting has an info dot that says what on and off do (accepted, my call; ask 15 of 2026-12-09: "ở mỗi setting nhớ để chấm thang hay cái gì đó gọn tiện dễ nhìn, để giải thích tắt bật có tác dụng gì")

- A small round "i" after each setting's name. Pressed (not hovered: a
  hover bubble jumps out while the pointer only passes), it opens a bubble
  with what the setting is (`<key>.hint`, when there is one) and two
  lines, "Bật" with what on does (`<key>.on`) and "Tắt" with what off does
  (`<key>.off`); the line that is true now is ringed. A choice of several
  says what each choice does (`<key>.<choice>.info`). A second press, Esc
  or a press elsewhere closes it; it follows the page when it scrolls.
- The dot is a `span` with `role="button"`, not a `button`: inside a
  `label` the first labelable element becomes the label's control, and a
  press on the row would open the bubble instead of turning the switch.
- The same dot, drawn natively, stands after every setting in
  SKANFkinAD's panel (D-102); there the words open in a box under the row.
- Every switch on the page has its `.on` and `.off` words in both
  languages; `pages::every_switch_of_the_shield_has_a_row_in_settings`
  checks that each group of lists has its row, its dot and its words.
- Rows that other work still writes the old way (a name and a `.hint`
  side by side) are taken into the new look when the page boots: the name
  gets the dot and the hint moves behind it. A hint written as one
  sentence with "Bật: ..." and "Tắt: ..." in it (either first) gives the
  two cases, ringed as above (`splitHint` in pages.js,
  `i18n::split_on_off` for the panel). So a new setting needs no work
  beyond its row and its hint to have its dot.

## D-102 SKANFkinAD's settings and its log live in its panel (accepted, my call; ask 7 of 2026-12-09: "cứ mỗi lần nhấn cài đặt là vô trang cài đặt của web rất phiền")

- The panel under the shield button keeps its first face (the count, the
  switch for this site). Its two lines now turn the panel, with a short
  slide, to:
  - Settings: blocking on everywhere, the extra protection on YouTube, the
    seven groups of filter lists, and the lists' freshness with a button
    that fetches newer ones now ("Kiểm tra 12 phút trước"; while fetching
    the button waits; a failure says so). Each with its info dot (D-101).
    Its last line, "Mở trong trang Cài đặt", opens the page for what the
    panel leaves out (the sites it is paused on).
  - Log: the switch that keeps the log, the twelve newest lines in words
    ("Quảng cáo lọt qua trên YouTube (youtube.com)", "5 phút trước"), and
    "Xoá nhật ký".
  A back arrow returns to the first face; the panel always opens on it.
- The two inner faces are 320 px wide (the first stays 280). When the
  window is short the panel stops above the dock and its middle scrolls
  with the wheel under a fixed header and foot.
- A switch in the panel changes the setting exactly as the page does (the
  same `change_setting` and group code), so an open settings page shows
  the change at once. While blocking is off only its own switch shows, as
  on the page. Any other switch of Shield's settings that has words
  (`settings.shield.<field>`) shows after the YouTube one by itself, so
  one added by other work (answering cookie boxes) is not missed.
- When the lists were last checked is read from Shield's state file once
  and kept until news or other settings (`Runtime::checked`): the panel
  asks for it on every refresh of the chrome.
- Trace: `panel open {...}` now also says `view`, `explain`, `switches`
  (`[id, on]` by place, the parts `switch(i)` and `info(i)`) and
  `refresh`. The Windows smoke test walks the faces, a dot, the log's
  switch off and on (settings.json follows), and the page's line.

## D-103 Two behaviours become settings: the dock stepping aside, the mini player's button (accepted, my call; ask 15: "cái nào setting được thì cứ để trong phần setting nhé")

- "Dock tự ẩn khi gõ hoặc cuộn" (`dock_tuck`, on): D-070's tuck while
  typing or scrolling down. Off, the dock stays where it is, as the owner
  first chose on 2026-12-08 15:44; turning it off shows a tucked dock at
  once. Only where the dock floats (Windows).
- "Nút thu nhỏ trên video" (`mini_button`, on): D-071's button over a
  playing video. A page asks once whether to show it (`mini.button`), and
  a change reaches every open page at once.
- Both default on, so nothing changes for anyone until they choose; an
  older settings file keeps both on (test
  `a_file_from_before_the_two_new_switches_keeps_both_on`).
- Not made settings, after looking: things that are fixed by the owner's
  own choices (the dock at the bottom, Google first, Vietnamese first) or
  that only a test needs.

## D-120 Video downloads: the qualities the site really has, fetched as the page fetches them, joined into one file untouched (owner's ask 14 of 2026-12-09; how it is built is my call)

- Asked: a small download button on pages with a video, like Cốc Cốc but
  better; pressing it shows the qualities the video really comes in, up
  to 4K and the original, never a lowered one; research how sites send
  video, since many will not let it be taken simply.
- How a video is found (RESEARCH 15): three ways together. (1) The
  addresses the engine sees the page and its frames fetch (WebView2's
  `WebResourceRequested`, which Shield already judges): `.m3u8`, `.mpd`,
  and video files fetched as media (`skanpro_media::classify`, which
  looks only at the host and the end of the path), each told once per
  page (`WebEvent::Media`). (2) When the person asks, `grab.js` in the
  page: its `<video>` elements (size, length, playing, DRM), what the
  page fetched (`performance` entries), what it says of its video
  (`og:video`, schema.org), and playlists or whole manifests written into
  its scripts. It changes nothing in the page and its answer is not
  trusted (bounds in `Scan::parse`; the tab's own address counts, not the
  page's say). (3) The engine's cookies for those addresses
  (`ICoreWebView2CookieManager::GetCookies`), the page as the referrer and
  the engine's user agent, so that a server sees what the page's own
  player would send. Never anything the page could not fetch itself.
- Qualities: an HLS master playlist gives each variant with its own sound
  group; DASH gives each picture representation with the best sound (the
  longest period of a multi-period manifest, as an ad break is short); a
  single playlist or a file gives itself. Same size and frame rate twice:
  the one every system plays (H.264, then AV1, VP9, HEVC). Shown largest
  first, at most eight, then the sound alone (`.m4a`). The largest is
  marked "Gốc" (original).
- Downloading (`video/job.rs`): pieces four at a time (what players do
  and servers are used to) into a hidden folder beside where the file
  goes (`.<name>.skanpro`); each piece is written beside itself first, so
  a piece cut short is never taken for a whole one. A plain file is
  fetched in 8 MB parts, four at a time, where the server sends parts,
  in one go where it does not. Pause keeps what came; going on, or
  "Retry" after a failure, fetches only what is missing. Cancel and
  removing a failed one from the list delete the hidden folder.
- Joining (`skanpro-media`): SKANPro's own MP4 reader and writer, no
  ffmpeg (nothing to license, nothing re-encoded): fragmented MP4 (HLS
  fMP4, DASH), MPEG-TS (H.264 and AAC moved into MP4 boxes), HLS packed
  audio (ADTS with its ID3 timestamp), become one non-fragmented MP4 with
  its index at the front, picture and sound placed by their own
  timestamps (edit list, DASH presentation time offset). A TS of codecs it
  does not know is kept as `.ts`. Checked with ffprobe: every picture and
  every frame of sound there, in sync within a frame, decoding cleanly.
- Where it shows: a button in the top bar (a screen with an arrow, it pops
  in) while the page in front has played a video or fetched one; its
  panel ("Tải video") pops open under it like the downloads panel, says
  it is looking, then lists the rows one after another; a press on a row
  gives under the finger and downloads it. The download joins the
  downloads list like the engine's (key above `video::KEY_BASE`), with
  pause, resume, cancel and retry everywhere (also where the engine's own
  cannot pause). The integration thread's new right-click menu adds
  "Tải video" (`Pick::DownloadVideo` → `App::video_button`).
- The file is named after the page's title and the quality:
  `Title (1080p).mp4`, in the downloads folder, numbered if taken; where
  the person asked to be asked (`downloads.ask`), the system's Save box
  asks first.
- Not yet elsewhere: macOS and Linux have no windows over the page for
  panels (`Overlay`), so the button and the button on videos do not show
  there; cookies are asked of WebView2 only.

## D-121 What is never downloaded: YouTube (owner's choice), DRM and encrypted video (my call)

- YouTube: the owner picked "Không tải YouTube" on a decision card
  (2026-12-09 17:08 Berlin) over "Vẫn tải YouTube như Cốc Cốc". What he
  was shown: YouTube's terms forbid downloading unless YouTube offers it;
  the Hanseatisches OLG Hamburg (5 U 54/23, 21 November 2024) held that
  YouTube's "rolling cipher" is an effective technical measure (§ 95a
  UrhG) and that offering software made to get around it is unlawful; he
  publishes SKANPro from Germany. So on youtube.com, m.youtube.com,
  music.youtube.com, youtube-nocookie.com and googlevideo.com nothing is
  looked for: the button is not shown, the button on videos is not shown,
  and the panel (from the menu) says "SKANPro không tải video YouTube".
  A YouTube player embedded in another site is not downloaded either.
- DRM, never: a page whose video holds media keys (EME), a DASH
  representation with `ContentProtection`, HLS with `SAMPLE-AES` or
  FairPlay, an MP4 whose samples are encrypted (`encv`, `enca`, `tenc`).
  The panel says the video is protected and why nothing can be done.
- HLS encrypted with AES-128 is a key the site hands any player, but
  given the court's low bar for an "effective" measure it is treated the
  same: not downloaded.
- Live broadcasts are not recorded (no end to download); the panel says
  to try again once the recording is offered.

## D-122 A download button on the video itself, under the mini player's, on by default with a setting (my call, after the owner's standing rule that everything that can be a setting is one)

- page.js puts a second glass pill ("Tải video") at the video's right
  edge while the pointer is on it, under the mini player's button (that
  one keeps its place in the middle), or in the middle when it is alone.
  It bounces in and gives under a press like the mini player's, and
  keeps still for reduced motion. A press asks the browser to look
  (`{t:'video', a:'get'}`), only for the tab in front.
- Not on: small videos (under 240 by 135 on the screen), under 3 s, DRM
  videos, silent background loops without controls (part of the page's
  look), YouTube (D-121).
- Setting `downloads.video_button` ("Nút tải trên video", on): off leaves
  only the top bar's button. Open pages hear of a change at once
  (`__skanproVideoButton`).

## D-093 Pinned shortcuts wait out of sight in the top bar and pop out when the pointer comes; a pin on the address pill pins the page (accepted, my call; ask 6 of 2026-12-09: "phần ghim lối tắt nhanh á! ... bạn bỏ lên phần thanh khung nhập địa chỉ á, kiểu nó sẽ ẩn đi, khi đưa chuột vô nó sẽ hiện lên lại ... phải có cảm giác bấm cho người dùng!")

- SKANPro had no bookmarks; Chrome's Ctrl+Shift+B shows its bookmarks
  bar. The owner wants those shortcuts in the top bar, hidden, coming back
  when the pointer comes. So the pins live in the stretch between the
  navigation pill and the address pill, which D-092 left empty: at rest
  nothing is there; when the pointer has rested in the bar 90 ms (one that
  only passes through on its way to the page calls nothing) they pop out
  one after another, 28 ms apart (the last no later than 220 ms), in a
  glass pill like the dock's, each chip a bouncy spring that overshoots a
  little; 450 ms after the pointer leaves the bar they go back. Typing in
  the address pill, which opens wide over that stretch, keeps them away.
- A chip is the site's icon (kept with the pin, refreshed whenever the page
  shows its icon), or the first letter of the site on a tile of its colour
  as the dock draws one. Under the pointer it lights up and the address
  pill shows the pin's title and site in place of the address, so a chip
  needs no label. A press opens it in the tab in front; the middle button,
  or Ctrl held, opens it in a new tab behind, as a link opens; the right
  button gives its menu (open in a new tab, in an incognito window,
  unpin). What does not fit waits behind a last "»" chip whose menu lists
  the rest (14, then a line to the settings page).
- Pinning: Ctrl+D (Chrome's), the main menu's "Ghim trang này", or the pin
  at the right end of the address pill, which shows while the pointer is
  on the pill and stays, filled, on a page that is pinned; pressing it
  again takes the pin away. A new pin brings the pins out for 1.8 s and
  the pin bounces, so the person sees where it went. Ctrl+Shift+B (and the
  main menu's ticked line, and a switch in the settings, "Luôn hiện lối
  tắt đã ghim", `pins_always`, off) keeps them out all the time, as a
  bookmarks bar.
- Only web pages (http and https with a host, addresses up to 4 KB) are
  pinned, at most 100, in `pins.json` (written 1 s after a change, and at
  close). An incognito window shows the person's pins and changes nothing.
  The settings page lists them (icon, title, site) with "Bỏ ghim" for each.
  The trace says where and how many (`pin added 0 1`), never a page's
  address or title; the "»" menu's lines are traced as `pin`.
- Ctrl+D and Ctrl+Shift+B are keys the page has first: a web mail's Ctrl+D
  deletes, an editor's duplicates a line. page.js says the press to the
  browser only once the press has been through all of the page's own
  listeners (it asks a moment later whether the page took it): before,
  page.js's listener on the window ran before any the page put on the
  window later, so a page could not keep Ctrl+K either.
- On Windows the empty stretch of the bar is the window's caption (it drags
  the window), so the shell never heard the pointer there: the frame now
  reports every move over it, and while the chips are out the frame's map
  makes them part of the window's content, so they take presses.
- Not done: dragging chips to reorder them, folders, importing bookmarks
  from other browsers (the passwords thread's import could feed
  `pins.json` later).

## D-094 A key the page has first is never the engine's as well (accepted, my call; found in Windows run 43)

- Ctrl+0 is the page's first, then SKANPro's (D-090). WebView2 also acts
  on Ctrl+0 by itself as a browser key: it went back to the size SKANPro
  had last put on the view (a site's 110 %), and said so 1.4 ms after
  SKANPro had put the default 100 %, as if the person had chosen 110 %;
  the address bar then showed a size the page was not at.
- For every key the page has first (Ctrl+K, Ctrl+E, Ctrl+0, Ctrl+D,
  Ctrl+Shift+B) the accelerator hook now sets
  `IsBrowserAcceleratorKeyEnabled` to false on that press: the engine does
  nothing of its own with it and the page still gets it (WebView2
  documents exactly that; `Handled` would have kept it from the page).

## D-095 Google Lens: when the engine names no picture, the page is asked for its address (accepted, my call; found in Windows run 43; amends D-091)

- Runtime 158 says no source address for a plain `<img>` in a link
  (`HasSourceUri` false), so the picture was cut out of a picture of the
  page: Lens got what the screen shows, not the picture. The page is
  already asked where the picture is (to cut it out); its answer now also
  names an `<img>`'s `currentSrc`. A web address there (at most 8 KB) is
  fetched as the engine's would be, without cookies; only when that fails
  is the picture cut out of the page. The trace says `lens named-by-page`.
- Also from run 43: Lens's upload answers 303 and the tab goes on to
  Google's page of results, so the upload address never starts loading as
  a page; the Windows check now counts Lens's answers to the posts. On
  the hosted runner Google answered that page with its "unusual traffic"
  check (429), which no browser can help.

## D-130 The new tab page's search box works where it is (accepted, owner asked; replaces D-072's stand-in box)

- The owner (2026-12-09 16:04 Berlin, ask 10): "cái phần nhập địa chỉ nhấn
  vô không được, nhấn vô là nó tự động lên thanh địa chỉ ở trên". The box
  was the address bar's stand-in (D-072): a press or a key moved the caret
  to the top bar.
- Now it is a real field (`#q`, a combobox): what is typed stays in it,
  and the window answers each change (`newtab.query`) with the rows the
  address bar would show for it (`suggest::visits` + the search engine's
  suggestions, at most three), drawn in a card right under the box
  (`__skanproSuggest`). Arrow keys walk the rows, Enter goes to the row
  picked or to what is typed (`newtab.pick`, `newtab.go`, both resolved by
  the window as the address bar would), Esc closes the rows, then empties
  the box; × clears it. A key pressed anywhere on the page goes on in the
  box, after what it holds. A late answer for older text is dropped.
- The keyboard on a new tab: it goes to the address bar first, as before,
  so that nothing typed is lost while the page loads; once the page says
  it is there (`page.hello`, or `newtab.ready` from a page that was there
  already) the window hands it to the box with whatever was typed into the
  bar meanwhile (`__skanproTake`: after what the box held when the tab came
  to the front, before any key that reached the page first). Only within
  1.5 s of the tab coming to the front (`HAND_OVER_WITHIN`), and not once
  the person has chosen the bar (Ctrl+L, Ctrl+K, a press on it:
  `take_keyboard` forgets the hand-over). Measured: 95 to 170 ms on Linux
  (debug build), 17 ms for a page that was there.
- The window takes the keyboard from the page left behind before it makes
  the new tab's view (`show_active`): on the Windows runner that takes 82
  to 94 ms, during which the window does nothing else, and letters typed
  then went to the page left behind (run 53: Ctrl+T inside a new tab page
  and "xyz" right after it ended in the old tab's box). Now they wait in
  the new tab's address bar and go over to its box.
- Typed text never reaches the trace: `newtab-typed`, `newtab-keys` and
  `newtab-suggestions` carry counts only.
- Ctrl+K and Ctrl+E on the page still go to the address bar (page.js
  `pagekey`), as in Chrome.

## D-131 Site tiles use the site's big icon (accepted, owner asked)

- The owner (ask 10): "logo các web nó không được full hd á, nó cứ mờ mờ á".
  WebView2's favicon (`GetFavicon`) is the tab's: 16 or 32 px, drawn at
  64 px on a tile it is blurred.
- Now page.js names the page's icons once it is parsed and again once it
  has loaded (`icon`: `link rel` icon / apple-touch-icon(-precomposed) /
  fluid-icon, at most 24, and the manifest's address). The window picks
  at most three (`site_icons::pick`: 96 px or more, smallest first; then
  64 to 95, biggest first; then sizes not given; maskable ones last; no
  SVG, `mask-icon`, data: or script addresses), then the manifest's icons,
  then `/apple-touch-icon.png`, five requests at most, on a thread of its
  own (`bigicon.rs`, ureq, 8 s, 512 KB per picture, 64 KB per manifest).
  A picture at least 48 px on its short side is scaled to fit 64 px,
  centred on a square, and kept as PNG beside the favicon in
  `site-icons.json` (`big`, at most 48 KB each). One with a single colour
  is refused. Looked for again after 30 days, after 3 days when none was
  found; never in an incognito window.
- The fetch reaches no further than the page could: an icon on another
  host than the page's is fetched only from an address on the internet
  (`reaches_inside` for named ones, the resolver `Outside` for names, also
  after a redirect), never from this machine or the local network, which
  Chromium guards pages from since Chrome 142 (Local Network Access, a
  permission prompt; RESEARCH 17.1). A page's own host may be anything (it
  can fetch from it itself), and so may the system's proxy.
- The tiles take the big one; the history page and the suggestion rows
  keep the favicon (`small_data_url`), which is what fits 16 px.
- SVG is left out: the `image` crate draws no vectors, and a renderer
  (resvg) would add a dependency for the few sites that offer nothing
  else. Measured on Linux: a 180 px apple-touch-icon from the local test
  server became a 64 x 64 tile icon 4 ms after it was looked for.
- Setting `sharp_site_icons` (on): off, nothing is fetched and the tiles
  show the favicon.

## D-132 The eyes go up out of the picture's way and react (accepted, owner asked)

- The owner (ask 11): "Tôi muốn con mắt khi người chơi đổi chủ đề mất thì nó
  sẽ lên phía trên á, chỗ nào cho phù hợp. xong có tương tác với nó nữa, ví
  dụ lấy mắt kính hay gì đó nhiều lên, nó phải ứng các thứ".
- Where they sit: with a picture behind the new tab page (a theme's, the
  day's, one's own) the logo leaves its place above the search box for a
  perch at the top of the page, 112 px wide, 16 px down, with a soft
  shadow: in the middle, or at a fifth from the left or right edge where
  the picture is clearly calmer (brightness edges counted on a small copy
  of the picture as it is shown, `calmest`; the middle wins unless it is
  more than 1.35 times as busy as the calmer side; only the middle below
  640 px). It hops there with a
  spring and comes home when the picture goes. Its place above the box
  keeps its room, so the box never moves.
- What they do (all springs, nothing runs while they are still): look at
  the pointer, and at the caret while typing; blink every 2.6 to 6.8 s,
  sometimes twice; blink when pressed; stretch like rubber when pulled
  (30 px at most) and spring back with a wobble; get dizzy after four
  presses in 1.4 s; put sunglasses on or off at a double click (on by
  default in an incognito window); smile when a search goes or a tile
  comes back; look at a tile taken off; droop after 45 s with nothing done
  and fall asleep after 2 minutes; lids a little lower at night (23 to 5
  h); wide awake when woken. Pupils and lids are clipped to the lenses.
- Less motion (the system's or SKANPro's) or setting `eyes_lively` off:
  they stay still where they rest, even if that comes while they move;
  the sunglasses still go on at a double click, at once.

## D-133 The new tab page's shortcuts can be turned off (accepted, owner asked)

- The owner (2026-12-09 18:16 Berlin): "mấy cái lối tắt ở trang chủ á, có
  thể cho ẩn đi cũng dc nhé! có setting cho sạch".
- Setting `newtab_shortcuts` (on, as before). Off: the window sends no
  sites to the page and the page shows neither tiles nor the line saying
  they will come; the eyes and the search box stay where they were.

## D-110 SKANPro keeps the passwords itself, sealed with a key Windows keeps; it offers them under the field and asks to save after a sign-in (accepted, my call; the owner asked for passwords, keys and security keys, "làm kĩ", smooth, premium, simple and never in the way)

- Where they live: `passwords.vault` in the profile, the whole list sealed
  with AES-256-GCM (`SKPV1` + a fresh 12-byte nonce each write, written
  atomically). The 32-byte key is in `passwords.key`, sealed by Windows'
  DPAPI for the person's account with SKANPro's own extra words
  ("SKANPro saved passwords (D-110)"), so another account on the PC, a
  copy of the disk or another program that does not know the words gets
  nothing. macOS: the key is in the keychain; Linux: a file only the
  person may read. The key is made at the first save, not before.
- Not WebView2's own password saving (`IsPasswordAutosaveEnabled`, off
  by default in the engine and left off): its prompt is the engine's,
  in the engine's look, its list cannot be read, imported into or shown on
  a page of ours, and it asks nothing of Windows Hello. Two savers would
  ask twice. `IsGeneralAutofillEnabled` (addresses, form words) is left as
  the engine has it.
- On the page: `assets/scripts/keys.js` runs in the top frame of http(s)
  pages only. It finds the sign-in fields (a password field, and the name
  field before it or a lone name step of a two-step sign-in), says where
  the field is, and when a form is sent says the name and the password
  once. The app trusts nothing of it: the site is the engine's own address
  of the page, never what the page says; a frame never gets a list or a
  fill; a fill goes only to a page whose `location.origin` is the site the
  password was saved for (checked again in the page, with the setter of
  the value the script took before the page could change it).
- In the shell: the list of saved sign-ins hangs under the field (above it
  when there is no room), drawn by SKANPro in its own window over the page
  (`skanpro-ui` `keybox.rs`, as the panels), up to 4 rows and "Manage
  passwords"; a press fills both fields and gives the page the keyboard
  back. After a sign-in that worked (the password field is gone 1.5 s or
  4 s later; asked again means it failed, and nothing is offered) a bubble
  under the top bar asks "Save password for {site}?" with Save, Later and
  Never; a changed password asks "Update". A press into the page counts as
  Later. Where SKANPro draws no window over the page (macOS and Linux so
  far) there is no list and no bubble: the page still works.
- The engine keeps what was typed into a form's fields and offers it in a
  list of its own under the field (general autofill, on by default). On a
  name field that list stood over SKANPro's, and a press there filled the
  name alone (Windows run 51). So once a page with a sign-in form is read
  (`pw.here`), a page of a site SKANPro keeps sign-ins for is told so
  (`known`), and its name fields get `autocomplete="off"`, which Chromium
  honours for that list (keys.js keeps what the field said before and
  goes by that). Other fields, and every site SKANPro keeps nothing for,
  keep the engine's list; general autofill as a whole stays on.
- Run 58 found two more on Windows, both fixed: the list stood half open
  and empty when nothing moved on the screen (it is put up by a page's
  word between two frames, and the shell asked for no more frames; now
  `Shell::settling` keeps them coming), and after a fill the keyboard
  going back to the page put the list up again (keys.js now leaves the
  filled field quiet until it is pressed, the down arrow, or emptied).
- Filling asks nothing: a person who signs in ten times a day must not be
  asked ten times. Showing, copying or exporting a password, and removing
  a passkey, ask Windows Hello first (D-112).
- Incognito windows fill from the home profile's passwords but never save
  or change anything, and their passwords page says so.
- Nothing of it in a trace or a log: the trace has counts and places only
  (`pw-sent new`, `pw-kept 3`, `pw-box {...}`). The Windows smoke test
  signs in with a password made for the run and looks for it in every
  trace and log at the end (section 11).
- Two settings, both on: "Offer to save passwords" and "Fill in saved
  passwords" (Settings, Passwords), and a row that opens the page.
- The page: `skanpro://passwords`, also in the main menu and the list's
  "Manage passwords": search, each sign-in with its site's icon, show (with
  Hello), copy name or password, edit, delete with undo, "never saved"
  sites, Windows' passkeys, import (D-111) and export to a CSV file.

## D-111 No Google sync; passwords and history come in from the browsers on the PC, or from a file (accepted, my call; the owner asked for Google account sync or import from other browsers)

- Google's sync cannot be had: since 15 March 2021 Google lets only
  Chrome sign in to its sync and other private APIs (Chromium blog,
  RESEARCH 18.1). Any browser that did so would be breaking Google's terms,
  and the keys for it are Chrome's. So SKANPro brings in what is on the PC
  instead, and the page says in one line why there is no Google sign-in.
- From the browsers on this PC, one profile at a time and only on a press:
  Edge, Chrome, Cốc Cốc, Brave, Opera, Vivaldi (`Login Data`, `Login Data
  For Account`, `History`, the key in `Local State` opened with DPAPI) and
  Firefox (`logins.json` with `key4.db`'s key, `places.sqlite`). Read by
  SKANPro's own small SQLite reader (`skanpro-core/src/sqlite.rs`,
  read-only, every number checked) and NSS's ciphers in Rust, on a thread
  of their own. The page first shows what each has (counts only); a press
  brings in that profile's passwords and visited pages. A sign-in already
  here stays unless the one coming in is newer.
- Chrome 127 and later seal their passwords with a key bound to Chrome
  itself ("app-bound encryption", `v20`): no other program may open it,
  and getting round it would mean doing what password stealers do. SKANPro
  counts those passwords as locked and shows how to save them to a file in
  Chrome (chrome://password-manager/settings, or passwords.google.com for
  what is in the Google account), then bring the file in. Each password
  is judged by its own mark, so a browser that still seals with the DPAPI
  key (`v10`) comes in directly, and one that starts binding its key as
  Chrome does is counted as locked the same way. A Firefox profile with a
  primary password is shown as locked too.
- From a file: Chrome's, Edge's, Firefox's, Google Password Manager's and
  most password managers' CSV (url or origin, username, password, note),
  up to 8 MB, read in the page and handed to the app. Nothing leaves the
  PC either way.
- SKANPro has no bookmarks yet, so none come in; history does, so the
  sites one uses show in the suggestions and on the new tab page at once.

## D-112 Showing a password asks Windows Hello; without Hello it is not shown; passkeys stay Windows' own (accepted, my call)

- Show, copy and export a password, and remove a passkey, ask Windows
  Hello (PIN, face or finger) over SKANPro's window
  (`IUserConsentVerifierInterop::RequestVerificationForWindowAsync`); a
  yes holds for 2 minutes. A shown password goes from the page after 30 s
  or when the page is hidden.
- Where Hello is not set up, nothing is shown: the page says so and has a
  button to Windows' sign-in settings (`ms-settings:signinoptions`). Asking
  for the Windows password instead was weighed and dropped: anyone at an
  unlocked PC would have a way in with one more prompt, while a PIN takes
  a minute to set up once.
- On macOS and Linux SKANPro does not ask the system yet (no prompt
  there); the same gate takes Touch ID once the macOS build is worked on.
- Passkeys and security keys: sites ask for them through WebAuthn, which
  WebView2 hands to Windows (Windows Hello, a phone, a USB or NFC key), as
  in Edge. Windows keeps the passkeys, not SKANPro. The passwords page
  lists the passkeys saved on this PC and can remove one (Windows 11 22H2
  and later, `WebAuthNGetPlatformCredentialList` /
  `WebAuthNDeletePlatformCredential`, looked up at run time so the program
  still starts on older Windows); making one is the site's and Windows'
  business.

## D-140 Closing SKANPro ends everything, and the tabs of the last time wait behind "Reopen closed tab" (the owner's ask 17 of 2026-12-09; how, my call)

- His words: "nếu tắt thì tắt hết luôn, tại sao mấy tab tôi mở, khi đóng
  trình duyệt bật lên lại thì nó hiện lại? load rất lâu, nếu tắt thì tắt
  hết không chạy ngầm làm chậm máy!"
- The tabs: a start no longer brings back the tabs of the last time. They
  go onto the stack of closed tabs (the one in front last), so Ctrl+Shift+T
  and the menu's "Reopen closed tab" bring them back one by one. The switch
  "Reopen my tabs at startup" (`reopen_tabs`, off) brings the old way back.
  It is a new name: every saved settings file holds `restore_session: true`
  (the default until 0.4.6), and a rename leaves that behind, so his
  setting moves too without a migration step. A start after an update
  still brings the tabs back (the person did not close anything).
- The engine: WebView2's browser process outlives the last view for a
  while, winding down. Closing now hides the window, writes what is open,
  closes the views and waits (at most 5 s, the window's messages pumped)
  until that process (`ICoreWebView2::BrowserProcessId`) has ended; only
  then does SKANPro's own process end. Nothing of SKANPro is left running.
- A start also waits for the engine of a SKANPro before it (D-144).

## D-141 YouTube's dislike count goes beside the dislike button in sight, and comes back by itself (ask 16; my call)

- His words: "bị lỗi hiện dislike hình như bật youtube lâu, càng lâu càng
  lag, và lỗi không hiện dislike!"
- Why it stopped showing: YouTube keeps the pages it has shown in the
  document, hidden (the watch page of the video before, a short seen on
  the way), each with a dislike button of its own. The count was written
  into the first dislike button in the document: once a short had been
  seen, that was the hidden short's, and the count never showed again
  until a reload. It was also written only once per answer, so when
  YouTube made its buttons anew the count was gone, and the class names it
  copied were the ones YouTube used before 2025.
- Now (`assets/scripts/page.js`): the button in sight, of the video shown
  (`ytd-watch-flexy[video-id]`), with today's class names; the count of
  the video before is cleared at once on the next one; every 1.5 s while
  the page is in sight the count is put back where YouTube took it away,
  and a question without an answer is asked again after 8 s, twice at
  most. The thread that asks the service is started again if it ever
  ended (`dislikes.rs`). The page says when the count is shown
  (`dislikes-shown` in the journal).
- The lag over hours: the page-side checks were measured as noise
  (content.js's watch, the dislike part); what grew with time was the
  history written on the app thread after every title change (D-142).

## D-142 Files are written on a thread of their own (ask 16 and 18; my call)

- His words for 16: "bị lỗi hiện dislike hình như bật youtube lâu, càng
  lâu càng lag, và lỗi không hiện dislike!"
- What grows with use: the history (up to 5000 pages, about 850 KB of
  JSON) was written again two seconds after every title change, on the
  thread that draws the window and hands the engine its requests, with a
  flush to disk each time (`write_atomic`). Measured here: 1.8 ms median,
  4.4 ms at most, on Linux; on Windows the flush and the virus scanner
  make it more, and YouTube changes its title with every video.
- Now the app thread only makes the bytes (`to_save()`); a writer thread
  (`skanpro_core::writer`) writes them, the newest version of a file
  replacing an older one still waiting, and closing waits until all is
  written. Shield's count goes the same way. The Windows smoke test fills
  a profile with a full history and reports both parts (`save-handed`,
  `file-written`).

## D-143 Cookie boxes are answered "accept all", by DuckDuckGo's autoconsent, brought into a page only when it shows a box's mark (ask 9: the owner's choice; how, my call)

- His words: "vẫn còn bắt chấp nhận cookie rất khó chịu!" His choice on a
  decision card (2026-12-09 16:15 Berlin): "Tự bấm Chấp nhận tất cả", on
  every site, on by default. Not taken: answering "reject" (my
  recommendation), leaving the boxes. Kept visible and undoable: the
  switch "Answer cookie boxes: Accept all" (`shield.accept_cookies`, on)
  whose hint says that SKANPro agrees in his name to tracking and
  personalised ads.
- What answers: DuckDuckGo's autoconsent 18.22.0 (MPL-2.0), which knows
  about 1,800 kinds of box (1,811 with a way to accept) and what to press
  in each; it is what DuckDuckGo's browsers ship, including the one on
  WebView2. It goes into Shield's data pack (`consent/`, made by
  `tools/shield-pack/consent.mjs` from the npm package, checksum pinned in
  `AUTOCONSENT_REF`), never into the program. uBlock's cookie lists only
  hide boxes, which is not what he chose; they stay as they are (off).
- Measured in Chromium (Playwright) before choosing how: the engine with
  all its rules in every page cost 10 to 16 ms before the page could start
  and up to 3 s of the page's thread in 12 s on a page that keeps
  changing (one look for 916 kinds of box: 34 ms on 2,000 elements, 355
  ms on 10,000). Not acceptable in every page.
- So it comes in only where a box is: Shield's own page script already
  tells the app every id and class the page uses (for the lists' general
  rules). A box's rule must find certain ids or classes; the app keeps
  them in a map and looks the page's names up there (nothing more in the
  page). When one matches, or the site has rules of its own (their address
  patterns, tried only when a word of them is in the host), the app runs
  the engine in the page with just those rules (210 KB, about 1 ms of
  script). On the test page the box was answered 50 ms after.
- Covered: 779 of the 910 rules for every site (the others look only at
  attributes, text or script and would need the engine in every page),
  889 rules for single sites, and the engine's own rules for OneTrust,
  Cookiebot, consentmanager, TrustArc, Evidon, Klaro and Uniconsent. Not
  covered yet: boxes that live in a frame of their own (Sourcepoint's,
  TrustArc's frame); a page where Shield is paused or off.
- The engine says what it did (`consent.found`, `consent.done`): that goes
  into the journal and Shield's log only.

## D-144 Task Manager shows SKANPro, not "WebView2 Manager", by never joining an engine that is winding down (ask 13; my call)

- His words: "sao trong task manager mấy ứng dụng hay trình duyệt kia hiện
  mà của tôi hiện webview vậy? sửa nhé!" His screenshot: "WebView2 Manager
  (11)" with WebView2's icon, apart from SKANPro.
- Task Manager groups a process under the program that started it.
  WebView2 starts one browser process per profile folder and every
  program that uses that folder joins it. A SKANPro started while the one
  before is still winding down joins that one's browser process, whose
  parent has ended: Task Manager then shows the engine as a group of its
  own, "WebView2 Manager" (the same was reported for other programs on
  WebView2, e.g. FAForever's client, PR 413).
- So: closing waits for the engine to end (D-140), and a start waits until
  the profile's `EBWebView\lockfile` can be removed (the engine of the
  SKANPro before has let go), at most 5 s, traced as `engine-left-over`.
  The engine's main process then always has this SKANPro as its parent;
  the Windows smoke test checks the parent and takes a picture of Task
  Manager.

## D-145 A page a server refuses for its piled-up cookies is mended by itself: the fewest cookies dropped, sign-ins kept where they can be (ask 4; my call)

- His words (ask 4): data piles up, pages lag and break, and he wants never
  to have to clear it. What really breaks a page over months is this
  (RESEARCH 19): the engine keeps up to 180 cookies of up to 4 KB for each
  site and sends all of them with every request, while servers refuse a
  Cookie line longer than about 8 KB (nginx's default; Apache 8190 bytes):
  "400 Bad Request: Request Header Or Cookie Too Large", or 431 (RFC 6585).
  The page stays broken until that site's cookies go, which every other
  browser leaves to the person ("clear your cookies").
- What SKANPro does: when the engine reports that a page came back 400 or
  431 (`ICoreWebView2NavigationCompletedEventArgs2::HttpStatusCode`), the
  cookies it sends with that page are looked at
  (`ICoreWebView2CookieManager::GetCookies`). A Cookie line of 4 KB or less
  is not why the page was refused: nothing happens. Nor does anything
  happen for a 400 whose page (its title and first 600 characters) says
  nothing of cookies or headers while the line is under 8000 bytes: a
  page refused for another reason (a bad address, say, on Google, whose
  sign-in cookies are not all `HttpOnly`) must not cost a sign-in. 431,
  or a page that says "Request Header Or Cookie Too Large" (nginx), "Size
  of a request header field exceeds server limit" (Apache), "The size of
  the request headers is too long" (IIS), or a line past 8000 bytes, is
  enough (Google's own answer to too many cookies says only "malformed or
  illegal request"). Otherwise the cookies
  the site's scripts set (not `HttpOnly`: measurement and test cookies,
  which are what grows) go, biggest first, until the line is 4 KB or less,
  and the page loads again. Sign-ins usually live in `HttpOnly` cookies,
  which stay. If the server refuses the page again within a minute, all of
  that page's cookies go (he may have to sign in to that one site again)
  and the page loads again. After that the site is left alone for an hour.
  Logic: `skanpro_core::cookie_fix` (tested); the engine's part:
  `platform/windows/cookies.rs`; the app's: `app/cookies.rs`. Traced as
  `refused` and `cookie-fix`.
- A setting, on: "Mend pages refused for too many cookies"
  (`fix_big_cookies`), under Privacy, "Looked after by itself", with a hint
  that says a sign-in may go. (The owner: everything that can be a setting
  is one, with what on and off do.)
- Only on Windows: WebKitGTK and WKWebView do not tell wry how the server
  answered, so there nothing is reported refused.
- Tested: `tools/ci/serve.py` `/cookies/signin` signs in with an
  `HttpOnly` cookie and piles up 14 cookies of 700 bytes from the page's
  script; `/cookies/fat` answers as nginx does. The Windows smoke test
  checks that the page loads by itself, signed in, with the line at 4 KB
  or less.

## D-146 The history forgets nothing: pages that fall out of the 5000 at hand go into an archive that is only added to (ask 4; my call)

- Found while answering ask 4: the history kept 5000 pages and silently
  forgot the stalest tenth whenever it went over. A person who watches
  YouTube reaches 5000 pages in weeks, so SKANPro was clearing his history
  for him, which he asked it never to do.
- Now the 5000 at hand stay as they were (address-bar completion, the new
  tab page's tiles and the history page's first pages read only them, so
  nothing there gets slower), and what falls out is added, a JSON line per
  page, oldest first, to `history-archive.jsonl` beside `history.json`, by
  the writer thread (D-142), which adds before it writes the history
  without those pages. The archive is never rewritten except when the
  person removes a page or clears a time ("Clear browsing data" reaches it
  too, and what waits for the writer is written first so that nothing
  cleared comes back).
- The history page reads the archive only when its search or "More" goes
  past the pages at hand, on a thread of its own (`app/archive.rs`): an
  archive of 100 000 pages is about 18 MB, read in 14.5 ms and searched in
  0.05 to 12 ms (no match at all: the whole file); 300 000 pages, 55 MB:
  43 ms and up to 35 ms (`examples/history_cost.rs`, release build, this
  container). A page that is both at hand and in the archive shows once,
  with its newest visit.
- Tested: `history::archive` unit tests; the Windows smoke test's live
  section seeds 5000 pages, so the real sites push 501 into the archive,
  and the history page's search finds one of them ("number 3").

## D-147 Once everything is written, SKANPro's process ends itself, and a watchdog ends it if a step of the end hangs (ask 17; my call)

- Windows run 52 (48349077456, d21290e): twice of four closes, SKANPro's
  own process was still there long after its window had closed, though
  its engine had ended (392 ms) and its files were written: 8 s and more
  after our close button (the check gave up), and over 30 s after an
  update's click, so the new program waited 30 s for it and could not
  remove the old program file. A process left running after close is
  exactly what the owner asked never to happen.
- Where it hangs is not yet known, so each step of the end is traced
  (`ending` shut / loop-exiting / loop-ended / done), and `ending::watch`,
  started the moment the last file is on disk, ends the process 4 s later
  if it has not ended (traced `ending forced <the last step reached>`). The
  last step itself ends the process outright (`TerminateProcess` on
  Windows; an ordinary exit elsewhere), past anything a library might
  still wait for as a process unwinds: by then nothing is left unwritten
  (the trace file is written line by line, unbuffered).
- Found by those traces (Windows run 55, 48358435062, 283e28a): in 5 of
  8 ends the last step reached was `shut`, and the watchdog ended the
  process 4 s later; in another the loop ended 2.4 s after `shut`. Our
  close button, the window menu and keys act in `about_to_wait`, which
  winit calls just before it waits for the next message: the loop was
  told to end there, then waited (nothing was left to send it one), and
  only checked afterwards. Now `about_to_wait` stops at once when the loop
  is ending and tells it not to wait (`ControlFlow::Poll`), so the loop
  ends right away; nothing more of it runs after the last files are
  written. The watchdog stays for what is not yet known.

## D-148 Sourcepoint's cookie box, which lives in a frame of its own, is answered in that frame (ask 9: the owner's choice; how, my call)

- D-143 left a gap: Sourcepoint, the box of many big sites (most German
  news sites among them), draws its question in a frame of its own site
  (`cdn.privacy-mgmt.com`, or a name the site lends it) inside the page.
  The page itself shows none of the marks the app looks for, and the
  engine was only ever run in the page itself, so these boxes stayed.
- autoconsent's own rule "Sourcepoint-frame" knows that frame by its
  address alone: `/index.html` with a `message_id`, `requestUUID` or
  `consentUUID`, or `ccpa-notice.sp-prod.net` with a `message_id`.
  `consent::is_message_frame` asks the same of a frame's address, and only
  such a frame gets the engine, run in it once its document is there
  (WebView2's `FrameCreated`, then the frame's `DOMContentLoaded` and
  `ExecuteScript`). It carries none of the pack's rules: the engine's own
  rule presses "accept all" (`.sp_choice_type_11`) there. Every other
  frame costs nothing more than before.
- Not Sourcepoint's settings ("privacy manager", `/privacy-manager/...`,
  `ccpa-pm...`): a person opens those to choose for themselves, and
  pressing "accept all" there would undo what they came to do. The rule
  itself would press it.
- The switch `shield.accept_cookies` covers this too, and nothing runs
  where Shield is off or the page is paused.
- A frame cannot reach the app, so it says nothing of what it pressed: the
  trace has `consent-frame <host> <size>` when the engine is sent and
  `frame-script ran|failed <ms>`, the log nothing.
- Tried in Chromium (Playwright) on `tools/ci/www/consent-frame.html`, a
  frame of another address served as Sourcepoint's message by
  `tools/ci/serve.py`: "accept all" pressed, not "reject" or "settings",
  370 ms after the page, the engine set up in the frame in 32 ms; without
  it the box stays. The Windows smoke test does the same in SKANPro, and
  checks that with the switch off the box stays. Windows only for now (the
  frames of a page are not reachable in wry on Linux and macOS).

## D-113 Bring in another browser at every start, as Edge does; the bookmarks bar becomes pins (accepted, my call; the owner asked for sync "khi đăng nhập tài khoản gg hay edge", and for SKANPro to copy from Edge or Chrome by itself "như mấy trình duyệt kia", showing Edge's "Nhập dữ liệu trình duyệt" page)

- What Edge does: its import page reads the other browser's files on the
  PC (as D-111 does), and "Nhập dữ liệu duyệt web mỗi lần khởi chạy" does
  it again at every start. Its "Đăng nhập bằng Google" button in the Chrome
  dialog is, most likely, Google's Data Portability API (my reading, not
  said by Microsoft): an archive of Chrome's bookmarks, history and
  autofill made by Google for a signed-in person. That API has no scope
  for passwords, is open only to people in the EEA, Switzerland and the
  UK, its Chrome scopes are "restricted" (an app for everyone needs
  Google's verification and a yearly security assessment), and an app in
  "Testing" serves at most 100 listed people, each warned that it is not
  verified and asked again after 7 days (RESEARCH 18.6). So SKANPro does
  not build it now: everything it could bring, the files on the PC
  already give, without an account and without anything leaving the PC.
  It can be added later if the owner makes a Google Cloud project for it.
- The import page is now "Nhập dữ liệu trình duyệt", like Edge's: each
  browser profile with what it has (passwords, bookmarks on its bar,
  pages), ticks for passwords, bookmarks and history, and the profile
  used last first. The bookmarks bar's links become pinned shortcuts
  (D-093), in its order; folders on the bar are left out (a pin is one
  page); http(s) only; never more than pins allow.
- "Nhập mỗi lần khởi động" (`passwords.follow`, off by default): once
  switched on, SKANPro looks at the chosen profile (or the one used
  last) 3 s after the start, every 30 minutes, and when its window comes
  back after 2 minutes or more, on a thread of its own. The size and time of the profile's files
  are kept (`follow.json`): when nothing changed nothing is read. Pages
  come in from the last one brought on; new links on the bar are pinned,
  links taken off the bar are unpinned, a pin the person took out stays
  out.
- Passwords follow the other browser, without ever touching what is the
  person's own here: a new sign-in there comes in; a changed password
  there changes here if it was not changed here since; a sign-in taken
  out there goes here only when every file was read whole and it was
  missing at two looks in a row (the second 10 s after the first, reading
  the files again, so a file caught half written cannot take anything
  out); one taken out here is remembered and not brought back unless
  changed there later; a sign-in saved or edited here is the person's.
  Which sign-ins came from where is kept inside the sealed vault, not in
  a file of its own. Switching it off forgets that, and what came stays.
- SKANPro never asks by itself. A bubble offering it once after a start
  was built and taken out the same night: the owner wants it in settings
  and nothing more ("để trong setting có phần nhập dữ liệu từ edge hoặc
  chrom qua nhé, đừng có spam người dùng thấy phiền"). Settings have a
  part of their own for it, "Nhập dữ liệu", in the list at the side:
  "Nhập từ Edge, Chrome và trình duyệt khác" opens the import page, and
  the switch "Nhập dữ liệu mỗi lần khởi động" turns following on (the
  profile used last, chosen at the first look). The same switch, with
  the choice of profile, is on the import page.
- Not a sync between computers: that needs a place both can reach. Asked,
  the owner said he needs none (he keeps neither OneDrive nor Google
  Drive, 2026-12-10). What is here follows one profile on this PC, one
  way.

## D-150 The eyes feel what is typed: the mood is read in Rust, in the answer the box already gets (accepted, owner asked; how, my call)

- The owner (2026-12-09 23:40 Berlin): "khi gõ gì đó sẽ có hiệu ứng dễ
  thương, hoặc tức giận, đáng ghét, vui vẻ, buồn, khóc... thêm nhiều lên",
  "viết bằng rust và cực kì nhẹ không tốn gì hết", "vì có mỗi 2 con mắt
  nên biểu cảm đồ mới khó, làm sao biểu hiện tốt nhất".
- Where: `skanpro_core::mascot::mood_of(text) -> Option<Mood>`. The new
  tab page already sends every change of its box (`newtab.query`) and the
  app already answers with its rows (`__skanproSuggest`); the mood goes in
  that same answer (`mood`), so it costs no message of its own and the
  text never leaves the computer for it. About 15 µs a text (release
  build; a test keeps it under a bound). Nothing runs for it when nothing
  is typed.
- 20 moods: happy, laugh, love, cute, shy, wink, excited, yummy, proud,
  surprised, scared, nervous, sad, cry, annoyed, angry, curious, confused,
  sleepy, dizzy. A lexicon of about 530 Vietnamese and English words and
  phrases and about 150 typed faces and emoji (`:)`, `T_T`, `^^`, `>:(`,
  `😂`...). Other browsers' names make the eyes annoyed, "skanpro" proud.
- How a word is matched: typed without marks it matches every marked form
  ("yeu" is "yêu"); typed with marks it must be those marks ("bún" is not
  "bùn"); a short marked word (3 letters or fewer) only with its own marks
  unless listed with `~`, and `=` keeps a word exact ("cơm"). Letters held
  down count once ("yeuuuu"). Marks typed as separate characters count as
  bare letters. Addresses (a dot, a slash, `@`) have no mood. A negation
  before turns it around ("không vui" is sad), a swear word after only
  makes it stronger ("vui vl" stays happy). The last thing said wins; on a
  tie, the longer. Beyond words: "hahaha"/"kkk" laugh, "huhu" cry, letters
  struck at random dizzy, "!!" surprised, "??" confused, a lone question
  curious, SHOUTING surprised.
- On the page a face shows once the typing has paused 320 ms and goes 120
  ms after the word does, so faces do not flicker letter by letter; each
  holds about 3 s (crying 4.4 s).
- Two eyes have to say it all, so each face is built from parts that read
  at a glance (UI.md): lids (height, a tilt inward or outward, the lower
  lid's smile), brows that only show when they have something to say, the
  pupils' size and shape (heart, star, spiral, ✕), blush, tears, and small
  marks around (the anger mark, a sweat drop, hearts, sparkles, "!", "?",
  "z"). Sunglasses for proud.
- Setting `eyes_feelings` (on), under `eyes_lively`, with an info dot: off,
  the eyes still look and blink but take no mood from typing. Off with
  `eyes_lively` off too; the row is greyed then.
- Not taken: matching in the page (the owner asked for Rust, and the page
  would carry the lexicon); a model of any kind (no AI, and none is
  needed for words and faces).

## D-151 Every logo on our pages has the living eyes; they sleep after 5 minutes and wake only when pressed; pressed too often, a pirate's patch (accepted, owner asked; how, my call)

- The owner: "mấy cái chỗ nào có logo thì cho nó cự động giống như tab
  mới á"; "mở tab mới mà không nhập gì để lâu tầm 5p thì nó sẽ ngủ quay
  lại đánh nó mới thức còn không thì không thức"; "đánh nhìu quá thì nó
  sẽ bị đui mắt, đui một bên mang bịt mắt cướp biển"; "thêm nhiều cái vô
  tấu hài vô".
- `assets/pages/eyes.js` (served at `/eyes.js`) builds the logo in layers
  from the two pictures the new tab page used (glasses, pupils) for every
  `svg[data-logo]` of a page: the new tab page's (188 px), the settings
  page's corner and its About row and live preview (small ones get no
  marks around), the installer's header. One shared frame loop, run only
  while something moves; slow marks (z, drool, sweat) at about 30 frames
  a second; nothing while the page is out of sight; nothing moves at all
  with less motion or `eyes_lively` off (they rest as drawn).
- Sleep replaces D-132's: drowsy after 3 minutes with nothing done (lids
  half down, slow blinks), asleep after 5 (shut, a few "z"s for 30 s, then
  one still "z"). Asleep, the pointer and typing only make them stir (a
  "z", one eye peeks for a second while typing); a press wakes them,
  startled, then a grumpy look, then awake. A tab left in the background 5
  minutes comes back asleep. Lids a little lower at night (23 to 5 h).
- Pressed: each press winces the lens pressed ("><"); hurt adds up and
  eases one press every 2.5 s. Four presses in 1.4 s: dizzy. Hurt 6: a
  cross "ouch"; 9: angry (brows down, the anger mark); 12: the eye pressed
  most sees ✕ and a pirate's patch drops onto it for 40 s, with a strap;
  it lifts for a peek near the end. Patched, they have learned: they duck
  each press; five more and they are knocked out for a moment.
- Comedy, hidden for those who find it: held still 0.9 s it is hugged and
  blushes; two quick turns round it, dizzy; rubbed back and forth, it
  laughs; the pointer resting on it 3 s, shy; a double click, sunglasses;
  pulled, it stretches and springs back; the Konami code on the new tab
  page, proud with sunglasses; hats on Christmas (24 to 26 Dec), the new
  year (31 Dec, 1 Jan) and Tết (eve to the fourth day). Elsewhere the
  logos answer the page: a settings search with nothing found, confused;
  looking for an update nervous, up to date happy, an update ready
  excited, failed sad; the installer nervous while it works, excited when
  done, sad if it failed; sad on the uninstall page and crying while and
  after it goes.
- `eyes_lively` now says it covers every logo and the sleep (words in
  en and vi).

## D-152 The About text says what SKANPro stands on: as light as it can be, never at the cost of quality (accepted, owner asked)

- The owner: About should say SKANPro is optimised as far as it goes and
  keeps the best quality, both together; confident, logical, pleasant.
- The About row: the living logo, the name and version, a one-line motto
  ("Tối ưu đến tận cùng, chất lượng ở mức cao nhất.") and a short
  paragraph (`settings.about.story`): built on one principle, as light as
  possible without trading quality away; its frame in Rust and nothing
  running in the background, so the computer's strength goes to the page
  being looked at, shown whole at the best quality the computer allows;
  "tối ưu không phải để bớt đi, mà để làm tốt hơn". Nothing in it that
  SKANPro does not do (it makes no claim about speed against others).

## D-160 The pin button is a star, always in the address pill, and stays there while the pill is wide (accepted, my call; the owner, 2026-12-09: "cái phần ghim tab sửa là thành ngôi sao, nhưng mà tại sao chỉ khi đưa chuột vô thanh địa chỉ mới hiện? hãy để nó hiện kể cả khi không đưa chuột")

- The pin of D-093 is drawn as a five-pointed star (`Icon::Star`,
  `Icon::StarFilled`): outlined on a page that is not pinned, filled in
  the accent on one that is. The pill's preview of a pin under the
  pointer uses the same star, filled.
- It shows on every page that can be pinned, with the pointer anywhere,
  not only while the pointer is on the pill. The resting address keeps
  room for it at both ends, so the centred address does not move when it
  comes or goes.
- Pressed, the address pill opens wide (D-090's swell) and the star stays
  at its right end: it still speaks of the page. Once something else is
  typed there it goes (the star is about the page, not about what is
  typed), and comes back when the pill lets go.

## D-161 Pinned shortcuts are always shown, right beside the address pill, from the inside out (accepted, my call; amends D-093; the owner, 2026-12-09: "khi tôi nhấn vô thanh địa chỉ thì phần ghim mất luôn, tôi hiểu là phóng to thì nó mất, nhưng để mấy cái mới vô trong đi, từ trong ra ngoài!")

- My reading: he wants the pins in sight without hunting for them, and
  when the address pill grows he accepts that some go, but the newest
  should stay, nearest the address. So:
- Shown by default. The switch is now `pins_shown`, on; the old
  `pins_always` (off by default in 0.4.7) is not read, so every profile
  gets the new default once. Ctrl+Shift+B, the main menu's ticked line and
  the settings switch still turn it off: then D-093's hidden pins that
  come out for the pointer are back.
- The glass pill sits right beside the address pill (10 px of bar between) and
  grows from there towards the navigation buttons: the newest pin next to
  the address, older ones further out. A new pin pops in at the inside;
  the chips come out one after another from the inside out.
- When the address pill grows (pressed), it pushes the shelf out with it
  every frame, never over it. What no longer fits between the navigation
  buttons and the address folds, oldest first, behind a last "»" chip on
  the outer end, whose menu lists them newest first. When the pill lets
  go they come back where they were, with the same springs.
- A press on a pin while the address is being edited lets the address go
  first (as a click on the page does), then opens the pin.
- The pins' pill is the window's own ground for Windows (not caption):
  presses on it reach the shell.

## D-162 A tab dragged in the dock can never stay stuck to the pointer (accepted, my call; the owner, 2026-12-09: "cái dockbar khi kéo qua kéo lại tầm 2 lần là nó không nảy nữa sửa đi ... xong còn dính vô chuột nữa!")

- Under Xvfb six drags back and forth all landed (xdotool): what sticks
  is in the Windows path. Five ways a press could outlive its release, a
  tile its press, or a tile go where it was not let go, were found and
  closed:
  - The release can go to another window: the floating dock is a layered
    window that never takes the focus (D-064), and Windows gives the
    mouse's capture only to the foreground thread's windows (SetCapture,
    RESEARCH 21.1), so a drag started while SKANPro was not the
    foreground window lost its release over the page or the desktop.
    While the shell holds a press, the app now asks the system whether
    that button is still down (`GetAsyncKeyState`, the physical button,
    with the left-handed swap): up for 150 ms, the release is taken as
    lost and the press ends where the pointer last was (trace
    `press-lost <button>`). 150 ms leaves room for the real release
    message, which comes a millisecond or two after the button state.
  - A page asking the dock away (D-070: scrolling, typing) tucked it
    mid-drag, which dropped the press but not the lifted tile. The dock
    is not tucked while a tab is held (trace `dock-tuck held <why>`); the
    retuck waits until a moment after it is let go.
  - The dragged tile had its own spring towards the pointer, and the pill
    re-centres while tiles change places: the tile drifted from under the
    pointer and the places were judged against widths still animating.
    The tile is now held exactly under the pointer every frame, and places
    are judged against where tiles are going, not where they are.
  - The tile's centre was clamped to the pill, so the last place could
    never be reached (the clamped centre equals the last tile's centre).
    The place is now judged by the pointer, unclamped.
  - Picked up, the tab in front folds into a tile and the pill closes up
    around it (about 40 px). Its place was judged against the pill where
    it was on its way, so a quick pull moved the tab a place it was not
    over (Windows run 83: one to the right on a 16 px pull). The place is
    now judged against where the pill is going; the tile is still drawn
    under the pointer.
- The feel the owner asks for (pressable, bouncy): a picked-up tile lifts
  with a little jump and a soft shadow under it; let go, it settles into
  its place with a landing bounce. Reduce-motion keeps neither jump.
- The app says `dock-drag start|drop <place>`; the Windows smoke test
  drags a tab back and forth six times with the system's own mouse and
  checks each landing and that nothing moves after.

## D-170 Ctrl+H and the menu's History line open a small history panel beside the top bar, not a tab (owner's ask, 2026-12-09 batch 2; how, my call)

- His words: Ctrl+J opened a new tab and he wants it "nhỏ kế bên giống
  edge" (small, beside, like Edge's flyout), "kể cả mấy cái nào được thì
  làm vậy", and it must go away by itself on a press elsewhere, no X.
  Edge does this for downloads (Ctrl+J, since 2021) and for history
  (Ctrl+H, the history hub); RESEARCH 22.1.
- Drawn natively like the downloads panel (D-073) and SKANFkinAD's
  (D-102), in the window over the page, not a web view: it opens in the
  frame the key was pressed in, costs no process, and has the shell's own
  pop and squeeze. Only one panel is open at a time.
- What it holds: a search box (focused, so typing goes straight in), the
  pages of the history grouped by day (today, yesterday, weekday names for
  the last week, then dates) with the site's icon or its letter on the
  site's tint, the title, the site and the time; up to 80 rows, scrolled
  with the wheel; the last line "Open the History page" opens the full
  page in a tab. A row opens its page in this tab and closes the panel;
  with the middle button or Ctrl it opens behind and the panel stays (as
  a link would, D-062). Hovering a row turns its time into an x that
  removes it (also from the history page if it is open). Up and Down walk
  the rows, Enter opens the one marked or the first found, Escape empties
  the box, then closes.
- Search ignores Vietnamese marks and case (`history::fold`):
  "viet nam" finds "Việt Nam". The page's own search gets the same.
- Days are the computer's local days: the system's offset from UTC
  (`platform::utc_offset`, GetLocalTime against GetSystemTime on Windows,
  `localtime_r` elsewhere) with `skanpro_core::clock`, no time zone
  tables shipped.
- A row for the page already in front loads it again. The tab showed the
  address instead of its name for good (Windows run 48436220732): sending
  a tab somewhere puts its name aside (`Tab::set_off`), and WebView2 does
  not say a page's name again when it has not changed. `page_started` now
  gives the name back when the page that starts is at the address the tab
  was on (also Enter in the address field on the same address).
- It goes away on a press anywhere outside it, on Escape, on a tab
  change and when the window loses focus; the keyboard goes back to the
  page (the panel took it, so that a press in the page takes it back and
  so closes it). Where the dock does not float (macOS, Linux today) there
  is no panel window: the key opens the page in a tab as before.

## D-171 Ctrl+J opens the downloads panel; the panel scrolls past six rows

- Ctrl+J and the menu's Downloads line open the panel the downloads
  button already had (D-073), the button showing from then on, with the
  keyboard (Escape closes it). Before, they opened the downloads page in a
  tab, as Chrome does.
- The panel showed the five newest downloads and left the rest to the
  page; it now shows six at a time and scrolls the others (up to 50), with
  a thin bar while scrolled, and its height stays put while it is open.

## D-172 A switch on the video for "pop out when you switch tabs" (owner's ask, 2026-12-09 batch 2)

- His words: a switch for the video shrinking when he leaves the tab,
  "thiết kế ui sao cho đẹp", in the controls under each video (his
  picture: YouTube's row of buttons) "hoặc chỗ nào tương tự", and it must
  remember the last choice. The setting existed (`mini_on_tab_switch`,
  off since D-071); now it can be flipped where the video is.
- On YouTube the switch goes into the player's own row
  (`#movie_player .ytp-settings-button`'s parent), right before the
  settings wheel, as tall as YouTube's buttons and in their flow. It is
  SKANPro's switch, as on its own pages: a track that turns the accent
  colour when on, a knob with the mini player's picture that springs
  across and stretches under the finger; words above it while the pointer
  is on it, and for a moment after a press: "Tự thu nhỏ khi chuyển thẻ ·
  Bật/Tắt". Put back at the next pointer move if YouTube rebuilds its row.
- Elsewhere (no row of buttons that can be known): a glass button above
  the mini player's button at the video's right edge (D-071), with the
  same switch inside; its words open on hover. The mini player's button
  keeps its place at the middle, the download button (D-120) stays under
  it.
- The switch shows where the mini player's button does: the setting
  "Mini player button on videos" (D-100) turns both off; its info dot now
  says so, and the row of the setting itself has a hint where the switch
  is. A press changes the setting for every video at once and is kept
  (settings.json), every open page's switch follows, and so does the
  settings page.
- A press inside the player must not reach it: YouTube plays and pauses
  on a press anywhere in its player. The switch stops its own pointer,
  mouse, click and Space/Enter events.
- Found on the way: the glass buttons' words had a line of 1 inside a box
  that cuts what stands outside it, so a Vietnamese mark stacked above a
  letter was cut ("chuyển" read "chuyên"; the mini player's "Đưa video về
  trang" had lost its grave since D-071). The words now have a 20 px line.

## D-173 The switch's message carries a key the page never sees, and goes by the engine's own function

- `mini.auto` is the first message from a web page that changes a kept
  setting, so a page must not be able to send it. The press itself is
  safe (the switch lives in closed shadow roots, and a click a script
  makes up is not `isTrusted`), but any page can post a message.
- page.js is given a key made anew at each start (128 bits from the
  system's random source, `wallpaper::token`) among its labels; the app
  takes `mini.auto` only with that key, from a web page, from the tab in
  front, where there is a mini player, and answers the tab with the true
  state either way (so a refused press flips back). Trace: `mini-auto
  on|off`, or `mini-auto refused key|place`.
- wry's `window.ipc.postMessage` calls `window.chrome.webview.postMessage`
  (WebKit: `window.webkit.messageHandlers.ipc.postMessage`) by name at
  each call (wry 0.58, `webview2/mod.rs`), so a page could put its own
  function there and read what passes. page.js takes the engine's
  function bound, before any script of the page runs, and sends this one
  message by it, built by string concatenation (no `JSON.stringify` a
  page could replace). No function the page can reach holds the key in
  its source (`Function.prototype.toString` shows only a function's own
  body; the script is strict, so `caller` is closed).

## D-180 The person's own extensions: "Load unpacked", a .crx or .zip file, and Reload, in developer mode (accepted, owner asked; how, my call)

- The owner (2026-12-09, batch 2): the extensions page cannot add an
  extension he made himself, as other browsers can. Chrome and Edge do it
  with "Developer mode" and "Load unpacked"; SKANPro now does the same.
- A switch, "Chế độ nhà phát triển cho tiện ích" (`ext_developer`, off by
  default, as in Chrome and Edge), at the top of the extensions page and
  in Settings (Browsing), with its info dot. On, the page opens a bar (it
  springs open, its buttons pop in) with "Nạp thư mục tiện ích" and "Thêm
  từ tệp .crx/.zip", and every card shows its id (a press copies it) and,
  for one of the person's own, where it was loaded from (a press shows it
  in Explorer). Off, the buttons go; what was loaded keeps running.
- The system's own dialogs (IFileOpenDialog, the folder one with
  `FOS_PICKFOLDERS`, the file one filtered to `*.crx;*.zip`), on a thread
  of their own as the downloads' are, starting where the last one was
  loaded from, else in Downloads. No command line flag: Chrome 137 took
  `--load-extension` out of its own builds because malware used it to
  slip extensions in (RESEARCH 23), and a switch a page or another program
  cannot reach is the safer door.
- WebView2 does not copy the folder it is given, and drops an extension
  whose files change (RESEARCH 23). So the folder is copied, on the
  extensions worker (never the main thread), into the profile's
  `extensions/<id>/<version>/` (or `<version>.N` when that is there, so a
  copy in use is never written over), leaving out `.git`, `.svn`, `.hg`
  and the top-level names starting with `_` that the engine refuses
  (`_locales` kept), with the store's limits (50,000 files, 512 MB a
  file). The person's folder is only read. A project whose extension is
  one folder down (a folder with one folder in it that has the manifest)
  is found there.
- The id: Chrome makes an unpacked extension's id from its path, but the
  engine here sees the copy's path, which changes with every Reload. So
  SKANPro gives the copy a `key` in its manifest, made from where the
  person's folder is (an RSA-2048 public key whose numbers come from
  SHA-256 of the lowercased path; only its bytes matter, Chromium never
  checks it as a key), and the id comes from that key as Chrome makes
  every id. The same folder always gets the same id, so what the
  extension saved survives a Reload and a restart. A manifest with a
  `key` of its own (a developer who wants Chrome's id) keeps it.
- A .crx is checked as one from a store (its signature, and its id from
  its key); a .zip is unpacked with the store's checks, from its top or
  from the one folder in it, and gets a key made from where the file is.
- Reload, on the card of one of the person's own: copied again from where
  it came from, given to the engine under the same id (the engine keeps
  the later one), its version the same or not. The copy it replaced goes
  with the other unused folders. The panel does not pop up for one added
  on the page; the page says it in a toast ("Đã thêm", "Đã tải lại"),
  brings its card into sight (a new one is last, often below the fold:
  run 71's picture showed the toast with no card in view) and lights it
  once, a ring that springs out of it and fades (none with less motion).
- What goes wrong is said in words in a box on the page that shakes once,
  with the detail underneath, "Thử lại" and a close button: not there,
  not an extension, no manifest.json, a manifest that does not read (the
  reason from the manifest reader), Manifest V2 (the engine refuses it
  without saying why; SKANPro looks at the manifest), a copy that fails,
  a package that does not check out. Traced: `ext-own-asked`,
  `ext-own-picked`, `ext-own`, `ext-own-failed`, `ext-own-reload`.
- Registry: an extension of the person's own has `store: own` and its
  `source`; no store page, no update checks. Removing it removes SKANPro's
  copy only.
- Checks: unit tests (`ext::own`: copy and key, the id following the
  folder, a key of its own winning, the key read as RSA-2048, one folder
  down, zips both ways, a .crx checked, plain reasons; the worker;
  the reasons in both languages; the setting); `tools/dev/pages-e2e.sh`
  (switch, dot, bar, buttons, card, busy, toast, failure box, off again;
  pictures `extensions-dev-*.png`); the Windows smoke test, section 9:
  developer mode, "Load unpacked" through the real dialog (the path
  written into it by Windows messages) from a folder whose name has
  Vietnamese letters and spaces, its script in a page, Reload with the
  script changed and the version not, a .zip, a folder that is no
  extension, both removed and the person's folder still there.

## D-190 Feedback goes to a private repository of the owner's, through a small relay on his Cloudflare that holds the token (the owner's choice; how, my call)

- His ask (2026-12-09): "Thêm một mục góc í cho trình duyệt, có thể gửi
  ảnh, và nhắn. nó sẽ gửi về github hay chỗ nào đó!"
- SKANPro and its source are public, so no token or other secret can ship
  in it. Three ways were put to him on a card: issues on the public
  repository, GitHub's prefilled "new issue" page (the person needs an
  account and the pictures go public), or a private repository of his
  behind a relay. He chose "Kho riêng, chỉ anh xem" (23:49 Berlin): the
  pictures may show what is on a person's screen, and a sender needs no
  GitHub account.
- The relay is `tools/feedback/worker.js`, a Cloudflare Worker on his
  account at `feedback.skanmine.com` (his second card, 00:18 Berlin; the
  connector deployed it). It takes a multipart form (a `meta` JSON part
  and up to four `image` parts as data: addresses), commits the pictures
  to `skan4life/skanpro-feedback` under `images/YYYY-MM/`, and makes an
  issue labelled "góp ý" that shows them. Mentions in the text are broken
  (`@` + zero-width space), so nobody on GitHub is called by a sender.
- He gave it the token himself on its `/setup` page: a fine-grained token
  for that one repository, Issues and Contents read and write, made from
  a link that fills GitHub's form in. The page keeps a token only if
  GitHub says it is skan4life's, it opens the repository, and it can make
  the label. The token never passed through a chat, the app or a repo.
- Limits there: 10 MB a form, 5000 characters, 4 pictures of 2 MB, 3
  forms a minute from one address (the rate limit binding, keyed by a
  hash of the address), 200 a day. Without a token, or while GitHub does
  not answer, a form waits in KV (30 days) and a cron every 30 minutes
  sends it on; a form GitHub refuses (422) is dropped, not kept for ever.
- It stays inside the free plan's CPU time: it never parses more than the
  small `meta` JSON and never decodes a picture (only its base64 tail is
  looked at for its size); the app makes the pictures ready.
- Tests: `node tools/feedback/test.mjs` (15, with stand-ins for KV,
  GitHub and the limiter; it also reads the form the app's own test
  writes, `tools/feedback/sample.form`, so both sides agree).

## D-191 The corner is a page of ours; pictures are made again in the app, and nothing goes that the page did not show (my call)

- `skanpro://feedback`: one card with the words, the pictures and the
  Send button; under it, how to reach the person (optional) and a ticked
  box "add SKANPro's version and the system", each with its info dot; a
  line saying where it goes. After sending, a thank-you in place of the
  card; the address is kept for the next one.
- Pictures come by the button (file picker), pasting, or dropping one
  anywhere on the page. When the corner is opened over a web page, a
  picture of that page (the engine's `CapturePreview`, Windows) is
  offered at the top of the card with its site: it is only sent if the
  person adds it.
- Every picture is decoded and written again by the app
  (`feedback::fit`): the longest side at most 2560 px, PNG when that is
  2 MB or less (screenshots stay sharp), else JPEG at quality 90. Writing
  it again drops what a photo carries besides the pixels (EXIF, where it
  was taken, the camera). 16 MB at most before that.
- The line about the system is SKANPro's version, Windows' name, release
  and build (from the registry), the engine's version and the language.
  Nothing about pages, history or files. Unticked, it does not go.
- The words never go into `--trace`: the trace has the count of pictures,
  the size of the form and whether the system line went.
- What the page says when it fails: no connection, too many just now
  (429), too big, refused, the service not answering. The words stay in
  the box in every case.

## D-192 Alt+Shift+I and a main-menu line "Gửi góp ý" under Settings open the corner (my call)

- Alt+Shift+I is Chrome's "Report an issue"; nothing in SKANPro used it.
  On macOS there is no key (Option+Shift+I types a character there).
- The main menu: ... Task manager, Settings, Send feedback, -, Quit.
  Kept in `menus.rs` tests, `MainLines` in `smoke-windows.ps1` and the two
  main-menu checks of `smoke-linux.sh`.
- When the corner opens in front, it gets the keyboard (the page says
  `feedback.ready` once drawn): what is typed goes into its box.

## D-153 The feedback corner's logo is the living one too (my call, from the owner's "every logo")

- The feedback corner (D-190) drew its own glasses with pupils moved by
  CSS. Now `#fb-eyes` is an `svg[data-logo]` like the others: pages.js
  makes it alive after a page with its own script has drawn itself, and
  feedback.js only tells it what happens: it follows the words along the
  line as they are written, looks at a picture being added (curious), is
  excited while the feedback goes, loves it once it has gone, is sad if
  it could not go. Its old hop (a CSS animation of the svg's transform)
  and the CSS transition on its pupils are gone: they would fight the
  springs. Sleep, presses, the patch and the jokes come with it.

## D-200 A pin of the site in front is opened through the page's own link to it (batch 2, the owner's "pins load slowly"; how, my call)

- What was slow (RESEARCH 19.2): a pin always loaded its address, so
  pressing the YouTube pin while on YouTube threw the page away and
  loaded the whole site again (about 920 ms on the runner until the page
  stands still), where the site's own link to the same page changes only
  what differs (about 220 ms). Edge is no faster by address (837 ms);
  the gain is in using the site's own way.
- Now, when the tab in front shows a page of the same site (same scheme,
  host and port; http or https; not loading, not asleep),
  `assets/scripts/pin-link.js` looks in that page for a link a person
  could press to exactly the pinned page: same origin, path and query, no
  `#`, opening in the same tab, not a download, and showing on the page.
  If there is one it is clicked (a plain left click, as the page would
  get from the mouse) and the page does the rest. The page's answer:
  - `followed`: the page let the click through, the engine loads the
    link as from any click.
  - `taken`: the page's own router took the click (YouTube, most new
    sites). If the tab has not left the old page 3 s later, the app loads
    the pin's address after all (trace `pin-link late`), so a press is
    never lost; otherwise `pin-link shown`.
  - `none` (no such link, a different site, any error, no answer): the
    pin's address is loaded as before.
- Only the pinned page's exact address is followed, never a link that
  merely looks like it, so a pin always ends on what was pinned. Nothing
  of the page reaches the app except one of the three words; the trace
  says the word only, never an address.
- No setting: it is only faster and ends in the same place.
- Not on sites that fetch the whole next page from their server anyway
  and swap it in (Turbo, Turbolinks, pjax; the page has `window.Turbo`,
  a `turbo-frame` or `data-pjax`/`data-turbo-frame` links): GitHub's own
  way to its repository page took about 750 ms until the page stood still
  against about 430 for a load (run 48432825306), so there the address is
  loaded as before (`none`).
- Checked by the smoke tests on Linux and Windows on `tools/ci/www/spa.html`
  (a page with its own router, counting its loads): the pin of the page in
  front is taken by the router and the page does not load again; from a
  page with no such link the pin loads its address as before.

## D-201 Back and Forward show the page as it was left, from the engine's back/forward cache, as in Edge and Chrome (batch 2; my call)

- WebView2 has Chromium's back/forward cache off: Back loads the page
  again (the engine's reasons: `BrowsingInstanceNotSwapped` on the same
  site, `BackForwardCacheDisabled` from another). Edge keeps the page left
  behind whole and paused, and Back shows it at once (RESEARCH 19.2).
- SKANPro now asks the engine for it on Windows:
  `--enable-features=BackForwardCache,BackForwardCacheSize:cache_size/2`
  beside the switches it already gives (`BROWSER_ARGS`). At most 2 pages
  are kept a tab (Chrome keeps 6), for 10 minutes at most (the engine's
  own limit, 3 for pages that ask not to be stored); the engine lets them
  go when the machine is short of memory, and keeps none that it cannot
  restore safely (pages with unload handlers, open connections of some
  kinds, and so on: its own rules, as in Chrome).
- Measured on the runner (run 48432825306, SKANPro with and without it,
  twice each, one after the other): Back on the same site 6-7 ms against
  19-20 (Edge 9-10), from another site 87 against 182 ms by the script's
  clock; loads forward not slower (warm rounds: load 741 and 716 ms
  against 832 and 720, first paint 264 in both; GitHub six times 412
  against 418); memory after the loads the same (664 and 668 MB against
  725 and 617; Edge 888). A page restored so sends the app its start
  and end within a millisecond and asks the site for nothing.
- macOS (WKWebView) and Linux (WebKitGTK) keep pages so by themselves
  already. No setting: it is faster and costs nothing measurable.
- Checked by the Windows smoke test on www/bf-a.html and bf-b.html,
  whose titles say "(kept)" when shown from the cache: Back and Forward
  show the kept page, ask the site for nothing, and the app follows.

## D-096 A page that comes back whole from the back/forward cache gets back what the app knew of it (my call; found merging D-201)

- Since D-201 a page that Back or Forward goes to may come back whole
  from the engine's cache. The engine still tells the app that a page
  started and ended (within 2 ms, the trace of Windows run 48450790003),
  so the app started it afresh and forgot what it knew of it: what Shield
  had kept out of it (the count beside the shield went on Back) and the
  video it plays (the top bar's video button went, D-120). Such a page
  asks its site for nothing and its scripts do not start again, so
  nothing would ever tell the app again.
- Now, when a new page starts in a tab, what the app knew of the page left
  is set aside: its address as it was loaded, Shield's count, the videos
  seen. At most 4 pages a tab (the engine keeps 2, D-201). page.js tells
  the app when the page in front came back whole (`pageshow` with
  `persisted`, the message `kept`), and the app gives back what it set
  aside for that address in that tab (the same page whatever follows a
  `#`), once: Shield's count, with anything kept out since it came back,
  and the video button. The trace says `page-kept <tab> <count>`.
- page.js says it once more a second later, and the app takes one word a
  page start: on Windows the first word did not bring anything back in
  run 48458483490 (the page came back, its count did not), so every word
  heard is traced (`kept-heard <tab> <n> first|again
  given|taken|elsewhere|nothing`) and the smoke test also presses in the
  page after it came back, to see that its other words still arrive.
- A page that says `kept` without cause gets back what was known of itself
  in that tab, once, and nothing else.
- A page that changed its own address before it was left (pushState:
  YouTube) is set aside under the address it was loaded at, so it comes
  back without it, as it did before this.
- Checked by unit tests (the Shield view's memory, the pages set aside),
  the Linux smoke test (WebKitGTK keeps such pages by itself:
  `page-kept 0 0`, that engine shows no request to keep out) and the
  Windows smoke test's Shield part (www/bf-kept.html loads a picture the
  filters keep out: after Back its count comes back and stands beside the
  shield).

## D-097 WebView2's back/forward cache stays off after all: a page it gives back can no longer talk to the browser (accepted, my call; supersedes D-201; found in Windows runs 48458483490 and 48463847565)

- With D-201's switch a page that Back or Forward went to came back
  whole (its title said "(kept)"), but nothing page.js said from it
  reached the browser any more. Run 48463847565 at ded90e7: neither its
  word `kept` nor the same word a second later arrived (no `kept-heard`
  in the trace), and a press in the page gave the window's `press` but no
  `page-pressed` (on every other page the message `focus` follows a press
  within 2 ms). WebKitGTK delivers both (Linux smoke test:
  `kept-heard 0 1 first given`, `page-kept 0 0`). RESEARCH 19.2.
- page.js carries much of SKANPro: the page-first keys (Ctrl+D pins,
  Ctrl+K and the rest, D-094), saved passwords (keys.js), the dock
  getting out of the way, the top bar on the page's colour, the video and
  mini-player buttons, addresses that a page changes itself. All of it
  would go quiet on every page reached by Back or Forward, for as long as
  the person stayed on it. That is far worse than a Back that takes 20 ms
  instead of 6, so the switch is out of `BROWSER_ARGS` again: better and
  never worse, as the owner asks.
- D-200 (a pin through the page's own link) stays: it reaches the page
  through ExecuteScript, which works on every page. D-096 stays: WebKit
  (Linux, macOS) keeps pages whole by itself and gives back what the app
  knew of them; on Windows it never comes into play.
- Checked by the Windows smoke test: Back and Forward on www/bf-a.html
  and bf-b.html show the page loaded afresh (no "(kept)"), the app
  follows, and a press in the page reaches the browser; Back to
  www/bf-kept.html has Shield count what it keeps out again, and the
  count stands beside the shield.
- D-201 can come back only with a runtime where a page given back whole
  can still post to the browser. A `target=load` run can still try the
  switch (`browsers` with `skanpro+x`, `extra` the switch), and the smoke
  checks above say what a runtime does by itself.
