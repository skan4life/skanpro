# Research notes

Facts that were checked, where they came from, and what is still unknown.
Add to this file whenever something is learned the hard way.

## 1. Engine layer (`wry` 0.58)
Read from the crate source in `~/.cargo/registry/src/*/wry-0.58.2`.
- Child webviews: `WebViewBuilder::build_as_child(&window)` with `with_bounds`.
  On Windows the webview lives in a container HWND (class `WRY_WEBVIEW`,
  `WS_CHILD | WS_CLIPCHILDREN`). On Linux it needs X11 and a pumped GTK loop.
- Hooks we use: `with_ipc_handler` (the request URI is the source URL of the
  message), `with_navigation_handler`, `with_new_window_req_handler`,
  `with_on_page_load_handler`, `with_document_title_changed_handler`,
  `with_download_started_handler`, `with_download_completed_handler`,
  `with_custom_protocol`, `with_initialization_script[_for_main_only]`.
- Windows extras: `with_environment` (share one WebView2 environment between
  all tabs), `with_additional_browser_args` (replaces wry's default args, so
  re-add what we want), `with_https_scheme`, `controller()`, `webview()`,
  `environment()`, `set_memory_usage_level`, `reparent(hwnd)`.
- macOS extras: `with_webview_configuration`, `manager()` (the
  `WKUserContentController`), `reparent(ns_window)`, traffic-light inset.
- wry does NOT handle: fullscreen element changes on WebView2
  (`ContainsFullScreenElementChanged`), JS dialogs on macOS, accelerator keys.
  Its own `WebResourceRequested` handler only answers custom-protocol URLs,
  so a second handler of ours can coexist.
- Init scripts are injected into subframes too. `window.ipc` is only reliable
  from the top-level frame in WebView2.
- WebView2 on the GNU target links `WebView2Loader.dll` dynamically
  (`webview2-com-sys/src/lib.rs`), so the DLL must ship beside the exe.
  The MSVC target (what CI builds) links the loader statically: the CI
  output is a single exe.

Learned while writing the app (wry 0.58.2 source, and running on Linux):
- Per-webview calls that exist: `load_url`, `url()`, `reload()`,
  `evaluate_script`, `set_bounds`, `set_visible`, `focus`, `focus_parent`,
  `set_background_color`, `open_devtools` / `close_devtools` /
  `is_devtools_open` (feature `devtools`). History: `go_back`, `go_forward`,
  `can_go_back`, `can_go_forward`. There is no `stop()`: Windows goes
  through `controller().CoreWebView2()?.Stop()`, the others run
  `window.stop()` for now.
- The navigation handler is called for sub-frame navigations too on macOS
  and Linux, so "allow the next internal navigation once" flags get eaten
  by iframes. `web::Shared::may_navigate` names the expected page instead.
- WebKitGTK registers custom schemes on the shared `WebContext`: building
  a second webview with the same `with_custom_protocol` panics with
  "Duplicate custom protocol". Ask `context.is_custom_protocol_registered`
  first. On Windows and macOS registration is per webview.
- Custom protocol addresses: `skanpro://localhost/<page>` on macOS and
  Linux, `https://skanpro.localhost/<page>` on Windows (`with_https_scheme`).
  A real local server could answer the second spelling on other systems,
  so it is treated as internal on Windows only.
- Page load events on Windows: wry's `Started` is WebView2's
  `ContentLoading`, which fires after the response arrived. An early
  "loading" signal needs our own `NavigationStarting` handler.
- New windows on Windows: wry's `NewWindowRequested` handler does not pass
  `IsUserInitiated` on, and runs our callback deferred (after the event
  returns). The WebView2 reference says the Edge popup blocker is off
  inside WebView2 and that this flag is how an app blocks script-opened
  popups. Plan: a second handler of ours records the flag in a cell that
  the deferred callback reads. (Reference not reachable from the container;
  confirm on real Windows.)
- New windows on macOS: `WKPreferences.javaScriptCanOpenWindowsAutomatically`
  defaults to true on macOS (false on iOS). Turn it off through
  `with_webview_configuration`.
- `with_background_color` on macOS goes through the private `drawsBackground`
  key (transparent webview), so we do not call it there.
- wry disables SmartScreen in its default browser arguments
  (`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`); see
  D-021 before changing the arguments.
- winit 0.30 key events: `physical_key` prints (`{:?}`) as the W3C `code`
  name ("KeyT", "Digit1", "ArrowLeft"), which is what a page reports too.
  One parser (`keys::Key::from_code`) serves both.
- X11 delivers key presses to the child window under the pointer. With the
  pointer over the page, shell shortcuts arrive in the page; on Linux a
  small script forwards them over IPC (development only).

## 2. Drawing the shell
- `softbuffer` 0.4.8 presents opaque pixels only (Win32: DIB + BitBlt,
  macOS: CGImage without alpha). Mica or vibrancy needs our own presenter.
- `winit` 0.30 on Windows keeps `WS_CLIPCHILDREN`, so painting the parent
  never paints over a child webview.
- `cosmic-text` 0.19: `FontSystem::new()` scans all system fonts; build the
  font database by hand instead (D-010).

## 3. Ad blocking (`adblock` 0.13.6, Brave's adblock-rust)
Spike in `/home/claude/research/spike` (not in the repo), numbers from a
4-core cloud container, release build:
- Lists: uBO filters, badware, privacy, unbreak, quick-fixes; EasyList;
  EasyPrivacy; ABPVN. Source mirror:
  `https://raw.githubusercontent.com/uBlockOrigin/uAssetsCDN/main/{filters,thirdparties}/...`
  and `https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn_ublock.txt`.
- Parse 4.3 ms, build engine 118 ms, serialize 8.74 MB in 8.8 ms,
  deserialize 8.2 ms. A cold request check costs 70 microseconds to 1.4 ms.
- uBO lists must be parsed with `PermissionMask::from_bits(1)` and trusted
  scriptlets must carry `permission: 1`, otherwise the YouTube rules that use
  trusted scriptlets are silently dropped.
- API shape: `FilterSet::add_filter_list(text, ParseOptions{permissions,..})`
  returns metadata (`.metadata.title`, `.metadata.expires`);
  `Engine::new_with_filter_set`; `engine.use_resources(Vec<Resource>)`;
  `engine.check_network_request(&Request::new(url, source, type, "get")?)`
  gives `.should_block()`, `.redirect`, `.exception`, `.rewritten_url`;
  `engine.url_cosmetic_resources(url)` gives `hide_selectors`,
  `procedural_actions`, `exceptions`, `injected_script`, `generichide`;
  `engine.hidden_class_id_selectors(classes, ids, exceptions)`.
- The default feature `single-thread` makes `Engine` `!Send`. We keep it off
  so the engine can be built on a worker thread and moved to the main thread.
- Feature `content-blocking` converts filters to Safari content-blocker JSON
  (the macOS network layer).
- Brave's published `resources.json` does not contain uBO's scriptlets. Ours
  is generated from `gorhill/uBlock` (`src/js/resources/scriptlets.js` exports
  `builtinScriptlets`: 153 entries, 34 trusted) plus 51 redirect resources
  from `src/web_accessible_resources` (aliases from
  `src/js/redirect-resources.js`). Function-style resources are invoked as
  `name("arg", ...)`; `.fn` dependencies use mime `fn/javascript`.
- Injected script size per site: youtube.com/watch 87 KB with 17 hide
  selectors; youtube.com/ 18 KB; m.youtube.com 56 KB; facebook.com 64 KB.

## 4. YouTube (state of uBO quick-fixes, 2026-12)
What uBlock Origin does today, and therefore what Shield does through the
same rules:
- `json-prune` on `playerResponse.adPlacements`, `playerAds`, `adSlots` and
  their top-level twins, for inline data, `fetch` and XHR responses.
- A `replace-node-text` rule patches YouTube's `serverContract` bootstrap so
  player requests carry tokens that select an ad-free response shape.
- `trusted-edit-inbound-object` on `JSON.stringify` rewrites player requests.
- Detection of server-side ad segments ("SSAP") with `seekTo(duration)`.
- `onAbnormalityDetected` is suppressed.
Server-stitched ads cannot be pruned on the client. For those, and for any
day the rules lag behind YouTube, our own guard watches for the player's
`ad-showing` state, mutes, seeks to the end, presses skip and records a
"slip" so the quick-fixes list is refreshed at once.

End-to-end check (headless Chrome, a local page that imitates YouTube's data
flow, script injected first): `adPlacements`, `playerAds` and `adSlots` are
removed from `JSON.parse`, `fetch().text()` and XHR; `fetch().json()` keeps
`playerAds` exactly as uBO's rule says; no script errors. The inline
`ytInitialPlayerResponse` object is not pruned by these rules (the patched
bootstrap handles it on the real site).

Why AdGuard "sometimes stops blocking" (owner's complaint), as far as the
research shows: YouTube ships A/B variants of the player several times a
week; a blocker that updates its YouTube rules daily or by extension release
runs stale rules for hours, and a blocker that filters at the network level
cannot see server-stitched segments at all. Our answer is the 6-hour
quick-fixes refresh, the immediate refresh on a slip, and the guard.

## 5. Build and test environment (cloud container)
- Ubuntu 24.04, root, Rust 1.97, Node 22, Chrome, Xvfb, mingw-w64, NSIS.
- Reachable: crates.io, raw.githubusercontent.com, static.rust-lang.org,
  git over HTTPS to github.com, apt, and the GitHub REST API through
  `gh api` for the attached repository. Not reachable: youtube.com,
  google.com, docs.rs, learn.microsoft.com, easylist.to, GitHub release
  downloads. Real YouTube can only be tested on the owner's PC.
- Rust targets installed: Linux, `x86_64-pc-windows-gnu` (builds a working
  exe) and `aarch64-apple-darwin` (type-check only, TESTING.md).
- Real Windows and macOS runs happen on GitHub's hosted runners (D-024).
- The owner's PC ("SKANDE", Windows x64) has no Rust toolchain. The folder
  bridge runs a Linux VM that cannot reach GitHub and cannot delete files.

## 6. Still unknown (verify on the owner's PC)
- Does WebView2 allow native picture-in-picture for `<video>`?
- Cost of a wildcard `WebResourceRequested` filter on a heavy page.
- Is `AddScriptToExecuteOnDocumentCreated`, called inside
  `NavigationStarting`, always applied to that navigation's document?
- Google sign-in inside WebView2 and WKWebView.
- Mica through an alpha-aware GDI presenter.
- Does `AcceleratorKeyPressed` see our shortcuts while devtools or a
  `<select>` popup has the keyboard? (It does while a page has it: 8.)

## 7. Keyboard and focus (winit 0.30.13, wry 0.58.2)
Read from the crate sources after a stray "l" appeared in the address bar
on Windows.
- Keys held when the window gets the keyboard: on `WM_SETFOCUS` winit asks
  for the state of every key and sends a `KeyboardInput` press for each one
  that is down, with `is_synthetic: true` (`keyboard.rs`,
  `synthesize_kbd_state`). Ordinary keys come first, with the text they
  would give without modifiers, then the modifiers, and all of it before
  `ModifiersChanged` and `Focused(true)`. On `WM_KILLFOCUS` the releases
  are made up the same way. X11 does the same on `FocusIn`
  (`handle_pressed_keys`). A handler that does not look at `is_synthetic`
  types those keys (D-033).
- `Focused(true)` needs both `WM_NCACTIVATE` (active) and `WM_SETFOCUS`;
  `Focused(false)` comes when either is lost, so also when a WebView2
  child takes the keyboard while our window stays in front.
  `platform::focus_went_to_page` tells that apart from Alt-Tab with
  `GetForegroundWindow`.
- `Window::focus_window()` is not `SetFocus`. Windows: when the window is
  visible, not minimised and not the foreground window, it injects an Alt
  press and release with `SendInput` and calls `SetForegroundWindow`.
  macOS: `activateIgnoringOtherApps(true)` and `makeKeyAndOrderFront`.
  X11: a `_NET_ACTIVE_WINDOW` message to the window manager (D-034).
- Alt in a winit window: `WM_SYSKEYDOWN` goes to `DefWindowProc`;
  `WM_SYSKEYUP` only when the window has a native menu, so Alt alone does
  not start menu mode; `WM_MENUCHAR` answers `MNC_CLOSE` (no beep for
  Alt+letter).
- The text of a key press is the `WM_CHAR` that `TranslateMessage` queued,
  found with `PeekMessage`. With Ctrl held, `text` is what the key gives
  without Ctrl (Ctrl+L has the text "l"; the control character is in
  `text_with_all_modifiers`), so the handler has to look at the modifiers
  itself before it types anything. That is why a synthetic L, which
  arrives before `ModifiersChanged`, looked like plain typing.
- wry: `focus_parent()` is `SetFocus(parent)`, the winit window;
  `focus()` is `controller.MoveFocus(PROGRAMMATIC)`. The container window
  (`WRY_WEBVIEW`) hands `WM_SETFOCUS` to its first child. wry forwards the
  parent's `WM_SETFOCUS` to the webview only for webviews that are not
  children, so for ours nothing moves the keyboard behind our back. It
  does not listen to WebView2's `GotFocus` / `LostFocus`.
- X11 (development only): a key goes to the window under the pointer when
  that window is a descendant of the focus window, whatever the toolkit
  thinks. With the pointer over the page the page gets the keys even
  while the address bar shows a caret. The Linux smoke test moves the
  pointer on purpose (`over_bar`, `over_page`).
- X11 key repeat: about 660 ms delay, then one press every 40 ms. Those
  are real presses, not synthetic ones.

## 8. Real Windows: what the CI runner showed
GitHub's `windows-latest`: Windows Server 2025 Datacenter (build 26100),
4 virtual cores, one 1024x768 screen at 96 DPI (work area 1024x720), no
GPU, WebView2 runtime 158.0.4370.45. Edge, Chrome and Firefox are
installed. A terminal window sits in front of the desktop until the smoke
test minimises everything.

What cannot be judged there:
- Corners and Mica. Without a GPU the compositor squares the corners and
  has no backdrop materials.
- Absolute speed. Two starts of the same binary minutes apart: window on
  screen after 82 and after 164 ms.

Answered there (they were open questions in section 6):
- winit does report `Focused(false)` when a WebView2 child takes the
  keyboard, and `GetForegroundWindow` still names our window then. In the
  trace `keyboard page` is followed by `window-focus off` within 15 ms
  whenever the window itself had the keyboard before.
- `AcceleratorKeyPressed` sees Ctrl+T, Ctrl+W and Ctrl+L before the page
  does, and `GetKeyState` inside the handler is right even when the whole
  chord arrives in one `SendInput` call.
- `SetFocus` on our own window (wry's `focus_parent`) takes the keyboard
  from a page, and `MoveFocus` gives it back. Hiding the WebView2 child
  that has the keyboard hands it to our window by itself.
- A window started from a script comes up in front, with the keyboard,
  without `focus_window()`.
- Our maximise button, answering `HTMAXBUTTON`, gets Windows 11's snap
  layouts flyout.
- Alt alone inside a page arrives at the top-level window as
  `WM_SYSCOMMAND` `SC_KEYMENU` with lparam 0 (D-036); Alt+Space as the
  same with lparam 32, and brings up the window menu at the top left
  corner of our frameless window.
- An edge dragged to the taskbar makes Windows stretch the window over
  the full height of the screen. That is the system's snap, not ours.

Where a start goes (milliseconds since the process was created; a fresh
machine, then a later start, the faster of the two that were measured):

| mark | cold, before D-035 | cold | warm |
|------|------|------|------|
| `main` (Windows loads the exe) | 24.5 | 21.6 | 17.3 |
| `loop-ready` | 28.2 | 25.7 | 20.8 |
| `window-created` (window made, frame taken over, placed) | 41.5 | 43.5 | 33.1 |
| `colours-read` (theme and accent) | 43.8 | 46.5 | 35.4 |
| `shell-ready` (fonts, text engine) | 359.0 | 69.6 | 37.7 |
| `surface-ready` | 359.6 | 70.1 | 38.0 |
| `on-screen` (`ShowWindow` returned) | 422.6 | 120.0 | 72.9 |
| `window-shown` (the chrome is painted) | 437.7 | 139.8 | 81.9 |
| first `view-created` (WebView2 up) | 2626 | 2003 | 557 |

- `ShowWindow` is the largest single step that is left: 35 to 78 ms. It
  is the first activation of a window in the process; what happens inside
  has not been taken apart yet (our own handlers in it are small).
- Making the first page view takes 0.5 s warm and about 2 s on a machine
  where WebView2 has not run yet. It runs on the UI thread, inside wry,
  which pumps messages while it waits; winit holds back our events until
  it returns (the fonts found by the worker thread waited for it too).
- Memory: `skanpro.exe` 7 to 8 MB private (31 MB working set). WebView2
  with one small page: six processes, 87 to 95 MB private together, the
  largest of them 32 to 37 MB.
