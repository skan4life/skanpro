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
- A child view made hidden is only half hidden on X11 (wry 0.58.2,
  `webkitgtk/mod.rs`, `new_x11`). wry makes an X window around the view,
  shows everything once (`gtk_window.show_all()`, its own cure for a view
  that would not come up later) and then hides the view again with
  `set_visible(false)`; but it writes down the window it made only after
  that call, so the call hides the page's widget and leaves the window
  around it on the screen: as large as the bounds given, black, above the
  other views, taking every click. Seen with `xwininfo -tree`: the outer
  window `IsViewable`, the one inside it `IsUnMapped`. A second
  `set_visible(false)` once the view exists hides both
  (`platform/linux.rs`, `webview_created`). Nobody saw it while every
  view was shown the moment it was made; a tab that opens behind its page
  (D-062) is not, and the browser went black. Windows is not touched by
  it: there a view made hidden is hidden (`put_IsVisible`).
- WebKitGTK does say how a window was asked for: the `create` signal
  carries a navigation action with the mouse button and the keys held
  (`webkit2gtk` 3.1, `NavigationAction::mouse_button`, `modifiers`,
  `is_user_gesture`). wry hands on its address alone, and for a link's
  ordinary journey (`decide-policy`) likewise, answering the engine
  itself: a handler of ours connected after wry's never runs. GTK tells
  the view's widget of the button and the keys before the page hears of
  the click (`button-press-event`), which is what the browser goes by.
- WebKitGTK asks for a window when a link that wants a tab of its own
  (`target=_blank`) is clicked with the middle button; a plain link it
  follows in place whichever button clicked it (measured under Xvfb,
  2026-12-08).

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
- A `replace-node-text` rule writes code into one of the page's own
  scripts. It watches for YouTube's order to wait and has the video loaded
  again ("The rule against the wait" below).
- `trusted-edit-inbound-object` on `JSON.stringify` rewrites the player
  requests that carry that code's mark, so that YouTube answers them
  without the order.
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

Videos that wait before they start ("fake buffering", since June 2025).
YouTube tests an answer to blockers that sits on its servers. When the
player's answer was made with advertisements in it, the video's first
request for data (`/videoplayback`, the SABR protocol) is told to hold off
for 80 % of the advertisements' length: a 15 s advertisement makes 12 s of
waiting, at the start of the video only. Whoever watches the advertisement
does not notice, the wait passes meanwhile. The client can only ask for an
answer made without advertisements: uBO's rule sets
`playbackContext.contentPlaybackContext.isInlinePlaybackNoAd` in the
player request (the `JSON.stringify` rule above, with a second hook on
`Object.assign` because YouTube freezes `JSON.stringify`), which helps for
a video opened by a click inside YouTube. A video opened cold (an address
typed, a link from elsewhere) has its player answer inside the page's HTML
(`ytInitialPlayerResponse`), made before any script ran, and can still
wait; taking that answer out to force a second request breaks live
streams and is called a bad idea by the people who tried it. Source:
https://iter.ca/post/yt-adblock/ (2025-06-20). (That is the rule of 2025.
The rule the lists carry in 2026-12 does rescue a video opened cold, when
it is in time: "The rule against the wait" below.)
- Seen here: in run 47985837391 the test video stood at 0:02 fourteen
  seconds after its page had loaded, about twelve seconds of waiting; in
  run 47989550914 the same address was playing four seconds after the
  load. Since run 13 the smoke test measures it at every run, with Shield
  on and with Shield paused on YouTube (TESTING.md).
- Run 13 [47992436051] could not ask the page (9.6), so there are only its
  pictures: the video itself was playing six seconds after its address
  was entered, with Shield on (19 requests kept out by then) and with
  Shield paused on YouTube alike, and no advertisement is to be seen in
  either. No twelve seconds of waiting that day.
- Followed request by request on the hosted machine (the trial script's
  part `again`, pc-script run 48024362808, eight cold starts of one
  video on a network in the USA, nobody signed in): six starts waited,
  the video beginning 13.7 to 14.3 s after the program's start; two did
  not, beginning after 1.9 and 2.2 s. The six are exactly the starts in
  which the player's answer named `playerAds`, `adPlacements` and
  `adSlots` (all three empty once Shield had been at them); of the two
  quick ones, one named none of the three and the other only an empty
  `adPlacements` (the first visit of a new profile). In a waiting start the
  player's first request for video data (`POST .../videoplayback`, 1.37 s)
  was answered in 26 ms, `play` was called at 1.42 s, and the next such
  request went out at 13.55 s: 12.2 s in which the player asked for
  nothing, then the video began within 0.13 s. So the wait is an order
  in that first answer, as the source above says, and nothing on our side
  was slow. The owner's computer (Germany) shows it too, once cookies
  are accepted there (10.4).
- What a browser could do and an extension in Chromium cannot: change the
  page's HTML answer before the page sees it (uBO does that on Firefox
  only, where extensions may filter response bodies). Not built.

The rule against the wait, as the lists carry it in 2026-12, and why it
misses (measured 2026-12-08; D-061 is what came of it). uBlock's quick
fixes hold one long rule for `www.youtube.com` (`rpnt` on `script`, the
line that names `serverContract`). It writes some 3,300 characters of code
in front of one of the page's own scripts: the first whose text matches
`(function serverContract()`, `if (window.ytcsi` or `writeEmbed`.
- What the code does. It reads the page's settings
  (`ytcfg.data_.INNERTUBE_CONTEXT.client.userAgent`) and keeps a flag and
  a list of three ways to ask YouTube anew (`channel`, `oaeb`, `eafg`; two
  of them for an embedded player). It puts a function of its own between
  `Map.prototype.has` and its callers and one between
  `Array.prototype.push` and its callers, and takes two things for signs
  of the order: the player asking a map for `onSnackbarMessage`, and a
  `Uint8Array` of 104 or 105 bytes put on a list. At a sign it looks at
  the player: if it waits for data (`getPlayerStateObject().isBuffering`),
  has nothing in store (`getStatsForNerds().buffer_health_seconds` reads
  "0.00 s") and no picture yet (`resolution` reads "0x0"), the flag goes
  up. From `DOMContentLoaded` on it looks again at every change of the
  page: flag up and the player still so, and it writes a mark into the
  settings' user agent and calls `loadVideoById`. The rules after it in
  the list (`trusted-edit-inbound-object` on `JSON.stringify`) see the
  mark in the player's new request and add what makes YouTube answer
  without the order. The same code seeks past advertisements stitched
  into the video ("SSAP") and keeps `onAbnormalityDetected` from being
  heard (through `Promise.prototype.then`; no other rule touches that, so
  a `then` that reads as a proxy means the rule's code is in the page).
- Where the code lands. On YouTube's watch page it is script number 29
  of the 42 written into the page, the one that goes on
  `if (window.ytcsi) {window.ytcsi.tick('js_ld', null, '');}` (number 40
  would have matched too). That script runs when the page has been read
  almost to its end, a few thousandths to 0.4 s before
  `DOMContentLoaded`.
- The player does not wait for that. It starts from the head of the page,
  asks for video data 0.7 to 1.6 s into the document and has its answer
  20 to 290 ms later. Handling that answer it gives both signs, twice
  each within 2 ms, and at that moment it holds what the rule asks for
  (in every sign counted). So it is a race between "the first answer is
  handled" and "the page has been read to script 29". Where the answer
  is handled first, nobody listens yet: the rule's flag stays down for
  the whole wait (read from outside, below), and the video stands until
  the time YouTube ordered is over. Where the rule's code is there first,
  it acts at once: two new requests for the player's answer, a mark,
  video in store one to two seconds after the sign.
- Counted. Hosted machine (pc-script runs 48039715130 and 48041908969, 15
  starts with the signs counted): the signs came before the rule's code
  in 5 and after it in 10; the rule acted in all 10. Left alone, the
  video then waited 12.9 s in the first run and 4.3 s in the second (how
  long YouTube orders differs). The owner's computer, where the video
  server answers in 20 to 60 ms: before the rule in 17 of 18 starts
  (10.6).
- A sign said once more. Asking `Map.prototype.has` for
  `onSnackbarMessage` on a map of one's own, once the rule's code is
  there and while the player still waits, makes the rule act as if it had
  heard the player: the same mark, the same two requests. Shown with the
  rule's real code on a local page that arrives in two pieces, on the
  hosted machine (2 of 2) and on the owner's computer (11 of 11, 10.6).
  Shield does it since D-061.
- Reading the rule's flag from outside, with nothing put into the page.
  Over the engine's debugging line `Runtime.evaluate` names
  `Map.prototype.has`; `Runtime.getProperties` on that gives the internal
  property `[[Handler]]`, on that the function `apply`, on that the
  internal `[[Scopes]]`, and the scope called `Closure` holds the rule's
  variables: `r` the flag, `o` the ways left, `t` all three (`RuleHolds`
  in `tools/pc/try-on-pc.ps1`).
- What standing between a function and its callers costs (headless
  Chromium, calls in a loop): `Map.prototype.has` itself about 3.6 ns a
  call, behind one proxy about 31 ns, behind two 41 to 48 ns. YouTube's
  watch page calls `has` 250 to 5,300 times until it is read to its end
  and about 20,000 times in its first 12 s; `Array.prototype.push` 15,000
  to 25,000 times and 320,000 to 590,000 times (the owner's computer and
  the hosted machine alike). One more listener on `has` costs well under
  a millisecond in those 12 s; on `push` it would cost several.
- Another rule of the list aims at the same wait from another side:
  `nano-stb, [native code], 17000, 0.001` makes a timer of 17 s whose
  function is the engine's own run out a thousand times faster. The waits
  measured here were not that timer: they ended when the player's next
  request for video data was answered.

The notice "Experiencing interruptions?" (looked up 2026-12-08, after the
owner still saw it in preview 3; screenshot: the English words in a dark
toast at the bottom left of a watch page).
- It comes with the order to wait, also where the wait is undone. Since
  2025 YouTube draws its toasts in a box made once for the page:
  `snackbar-container.ytSnackbarContainerHost`, opened with the class
  `ytSnackbarContainerOpened`, each toast a `.ytSnackbarContainerSnackbarContainer`
  with its words in `span[role="text"]`. Older pages use the paper toast
  `tp-yt-paper-toast#toast` (`#text-container > yt-formatted-string#text`).
- uBlock's quick-fixes list hides the older kind for every toast of that
  shape: `www.youtube.com###toast:has(> #text-container > yt-formatted-string#text.yt-notification-action-renderer)`.
  adblock-rust gives it to the page as a plain CSS rule (Chromium knows
  `:has`), so Shield already applies it. A rule for the newer box is in the
  list but switched off (`!www.youtube.com##.ytSnackbarContainerOpened:has(...)`).
- Others' fixes: the userscript "YouTube Interruptions Popup Remover"
  (greasyfork 552318, MIT, v1.6.1) removes a `.ytSnackbarContainerSnackbarContainer`
  whose words contain "Experiencing interruptions?", English only. The
  Firefox add-on "Experiencing Interruptions Fix for YouTube" (NimblePanda,
  MIT, v1.10.2, 2026-11-23) hides the popup with rules it fetches from
  GitHub; its source is not linked from its page and AMO cannot be reached
  from the container. Brave's forum (July 2026): no fix of Brave's own;
  people turned off personalised ads in Google's ad centre.
- Why D-067 let it through: it hid every toast for 15 s from the order and
  showed them again at the first click or key. A notice that stood longer,
  or a click on the video while it stood, brought it back (the e2e page
  shows both: tools/dev/shield-e2e, "also after a click", "16 s").
- The same list now also takes `Array.prototype.push` of a 104 or 105 byte
  `Uint8Array` as a sign of the order, and drops `Promise.then` callbacks
  whose code mentions `onAbnormalityDetected`.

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
- ~~Does WebView2 allow native picture-in-picture for `<video>`?~~ It
  does: 10.2.
- Cost of a wildcard `WebResourceRequested` filter on a heavy page.
- Google sign-in inside WebView2 and WKWebView (only the owner can try:
  nobody types a password for him).
- Typing Vietnamese with UniKey in the address bar (the same).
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
- winit asks Windows for raw input by itself: when the event loop is made
  it registers for every mouse and keyboard
  (`register_all_mice_and_keyboards_for_raw_input`, with
  `DeviceEvents::WhenFocused`: no `RIDEV_INPUTSINK`, so only while the
  program is in front) and turns each `WM_INPUT` into a `DeviceEvent`.
  The app never asked for that and never read them. They tell of a
  button or a movement with no word on where the pointer is, and of a
  button over a page they do not tell at all (9.8). A point for M3:
  `listen_device_events(DeviceEvents::Never)` would spare the program a
  wake-up for every movement of the mouse over its own bar.

## 8. Real Windows: what the CI runner showed
GitHub's `windows-latest`: Windows Server 2025 Datacenter (build 26100),
4 virtual cores, one 1024x768 screen at 96 DPI (work area 1024x720), no
GPU, WebView2 runtime 158.0.4370.45. Edge, Chrome and Firefox are
installed. A terminal window sits in front of the desktop until the smoke
test minimises everything.

What cannot be judged there:
- Corners and Mica. Without a GPU the compositor squares the corners and
  has no backdrop materials.
- Anything that differs for a program started by an administrator: the
  runner starts everything that way, a person does not (9.6).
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
- What the exe asks Windows for (its import table, read from the exe of
  run 47989550914): system libraries, the C runtime's API sets
  (`api-ms-win-crt-*`, the Universal CRT, part of Windows since 10) and
  `VCRUNTIME140.dll` with `VCRUNTIME140_1.dll`. The last two are no part
  of Windows. They come with Microsoft's Visual C++ package, which many
  programs install and the test machine has (Visual Studio), so every test
  passed; on a computer without them the program would not start at all
  ("VCRUNTIME140.dll was not found"). Rust links the C runtime this way by
  default on the MSVC toolchain; `-C target-feature=+crt-static` puts it
  into the exe (D-055). The second library is asked for by C++ code, which
  here is the WebView2 loader that `webview2-com` links in.
  (https://docs.rs/crate/static_vcruntime/3.0.0 lays out which parts are
  Windows' own.)

## 9. WebView2: how a script gets into a page, what is told of workers
What sections 3 and 4 need from the engine on Windows. Checked in three
places: the SDK's own text (`WebView2.idl` of Microsoft.Web.WebView2
1.0.4370.26), Chromium's source at the version the runtime is built from
(the runner's WebView2 158.0.4370.45 is Chromium 158; read at tag
158.0.8127.135), and the Windows runner itself. A number in brackets is
the GitHub Actions run of `build.yml` that measured it. 9.5 says how to get
at the first two again.

### 9.1 A script "for every document"
- `AddScriptToExecuteOnDocumentCreated` is the DevTools command
  `Page.addScriptToEvaluateOnNewDocument`. The browser's own process
  stores the script at once, with the state of the view's DevTools session
  (`content/browser/devtools/protocol/page_handler.cc`). The process that
  runs the page learns of it through that session.
- While the tab itself is on its way to another document, that session is
  suspended: `RenderFrameDevToolsAgentHost::DidStartNavigation` suspends
  it, `DidFinishNavigation` resumes it
  (`content/browser/devtools/render_frame_devtools_agent_host.cc`,
  `devtools_session.cc`). What is sent meanwhile is kept and delivered
  afterwards: a script, the answer that confirms it, and `ExecuteScript`
  too. A handful of commands pass regardless (`ShouldSendOnIO`: some of
  `Debugger.*`, `Emulation.setScriptExecutionDisabled`, `Page.crash`,
  `Performance.getMetrics`, `Runtime.terminateExecution`). None of them
  is of use here.
- What the new document gets depends on where the engine starts it.
  Chromium calls a document's home in a process a frame host. A new frame
  host is given the session's whole state when it is made, scripts
  included, so a script handed over during the journey still runs first.
  In a frame host that is kept, the script arrives when the journey is
  over, which is after the document began.
- The frame host is kept for the first journey of a view that the browser
  made itself (its first, empty document belongs to no site), and for a
  journey inside one site. (Chromium's own default from 157 to 161 is a
  new frame host for every document, `RenderDocument` in
  `content/common/content_navigation_policy.cc`, and an embedder can say
  no to it: `RenderFrameHostImpl::ShouldChangeRenderFrameHostOnSameSiteNavigation`.
  WebView2 158 keeps it, as the runner shows.) A new one is made for a
  journey to another site from a page that has a site.
- A frame on its way does not suspend the tab's session. A frame's
  document can therefore be held back until its script is confirmed
  (D-046); the tab's own cannot (D-051).
- A window that a page opens: "Once the NewWindow is set the underlying
  web contents of this CoreWebView2 will be replaced" (the SDK on
  `put_NewWindow`). A handler or a filter set up before that is never
  called; a script registered before it is kept, and must be confirmed
  before the window is handed over (D-047). Chromium starts a window
  that has no tie to its opener (`noopener`) for the site of the address
  it is given, and afresh when a redirect leads to another site.
- `ExecuteScript` during a journey is one of the things kept back: it
  runs in the new document, as soon as the journey is over (D-053).

Where the scriptlets were when the page's first script ran
[47980775634; "late" is how long after that script they ran]:

| journey | scriptlets |
|---------|------------|
| a view of ours, its first page, the address named from the start | there |
| the same, sent on by a redirect to another host | 45 ms late (another site), 38 ms (the same site) |
| a view that has shown a page, to another site (typed, a link, a redirect) | there |
| a view that has shown a page, by a link to another host of the same site, first visit | 28 ms late |
| a new tab (it shows a page of ours), an address typed, redirect or not | there |
| a window that a page opens for another site, also through a redirect to a third | there |
| the same with no tie to its opener, through a redirect to another site | there |

The engine's answer for a script came after 7 to 15 ms in a view that had
shown a page, after 33 to 50 ms for the first page after a start, and
after about 1 ms for a window that a page opens [47980775634]. A script
sent after the tab ran 40 to 157 ms after it was sent. The run after it
gave the same picture [47985837391]: 8 to 9 ms, 35 to 54 ms, 1 to 2 ms;
the late pages 45, 50 and 29 ms; and the answer for a script handed over
while its tab was on the way came when the journey was over, after 81 to
178 ms.

### 9.2 What service workers ask for
A service worker is a script that a site keeps running behind its pages.
It belongs to the site, not to a tab, and it can fetch on its own or answer
what its pages ask for by fetching it itself.
- A view can ask to be told of workers' requests too:
  `ICoreWebView2_22::AddWebResourceRequestedFilterWithRequestSourceKinds`
  with the kinds DOCUMENT (1), SHARED_WORKER (2), SERVICE_WORKER (4) or
  ALL; `ICoreWebView2WebResourceRequestedEventArgs2::RequestedSourceKind`
  says which it was. The plain filter, which is all that an engine without
  that interface has, shows documents' requests only.
- What the SDK says of it: "Because service workers and shared workers
  run separately from any one HTML document their WebResourceRequested
  may be raised for any CoreWebView2 that has appropriate filters added in
  the same CoreWebView2Profile. [...] You should only add a
  WebResourceRequested filter for [...]SERVICE_WORKER or
  [...]SHARED_WORKER on one CoreWebView2 per CoreWebView2Profile to avoid
  handling the same WebResourceRequested event multiple times."
- That advice does not hold on WebView2 158. With the worker kinds asked
  for by one view only (the oldest one alive), a worker's requests were
  kept out for pages in that view and passed untouched for pages in a
  second tab and in a window that a page opened [47980775634].
- With every view asking, each request of a worker is told to exactly
  one view: the view that holds the page which set the worker to work
  [47985837391, the part "workers and views", ten visits]:

  | the page is in | the site's worker | told to | the page saw |
  |----------------|-------------------|---------|--------------|
  | view 1, the first tab | new | view 1 | kept out |
  | view 1, the next site | new | view 1 | kept out |
  | view 2, a second tab | new | view 2 | kept out |
  | view 2 | started under view 1, which has left the site (running 15 s) | view 2 | kept out |
  | view 2 | of the site that view 1 is showing (running 16 s) | view 2 only | kept out |
  | view 3, a window that a page opened | new | no view | loaded |
  | view 3, sent on by its address bar | new | no view | loaded |
  | view 3 | started under view 2 (running 25 s) | no view | loaded |
  | view 2, the first tab closed | new | view 2 | kept out |
  | view 2 alone | from before (running 47 s) | view 2 | kept out |

  So it goes by the page that is the worker's client, not by the view
  that asked first and not by the view under which the worker started.
- No request was ever told twice, in that run or in the one where every
  view asked before [47973912632]: on the test sites every request of a
  worker has an address of its own, and none is in a trace twice. (On
  YouTube the same address does come again, seconds apart: the worker
  asking again, in the one view there was.) The app still counts a
  request once if it should be told twice (D-054).
- A view made for a window that a page opened (`put_NewWindow`) is told
  nothing of workers, whatever it asks for and wherever it goes later:
  not what the worker fetches, and not the fetch of the worker's script
  itself. Everything else of such a page is told as usual (its own
  requests, its frames', its dedicated workers').
- How a worker's request arrives: source kind 4. The fetch of the
  worker's script itself has context OTHER (16) and the registering page
  as `Referer`. What that script imports has context SCRIPT (6), and a
  `fetch()` of the worker has XML_HTTP_REQUEST (7), not FETCH; both carry
  the worker's script as `Referer` (cut down to the origin when the
  request goes to another origin, as the web's default policy has it). A
  page's request that the worker fetches for it keeps the page as
  `Referer` (seen on YouTube, below). That header is all that says which
  site asked.
- A worker kept from an earlier visit, which the engine starts again for
  this one, has its first request pass unseen now and then (two or three
  times in a run of some thirty visits); what it asks for 25 ms later is
  seen [47985837391].
- What a page asks for and its worker answers by fetching it reaches the
  app as the worker's request only.
- On the real sites of that run 44 requests of workers were told, all
  let through: VnExpress's worker loading its parts (Workbox, from
  storage.googleapis.com), YouTube's (`/sw.js`) loading its own
  (`app_shell`, `sw.js_data`, the player's scripts and styles), and eight
  requests for scripts and styles of the site that carry YouTube's video
  page as `Referer`: what the page asked for and the worker fetched.
- Nothing else in the SDK sees requests of workers.
  `ICoreWebView2Profile9::ServiceWorkerManager` lists registrations
  (origin, scope, the active worker's script) and passes messages. Not
  tried: the DevTools domain `Fetch` on the workers' own targets
  (`Target.setAutoAttach`), which would be a second way of filtering
  beside the first.

### 9.3 Service workers that never finish starting
WebView2Feedback issue 5764. An application that listens to what pages
load (`WebResourceRequested`) can leave a service worker "starting" for
ever after a restart of the browser, when the worker serves its pages
from its cache by fixed routes (`InstallEvent.addRoutes`), as Gmail's
does. The page then waits for ever for what it asked.
- Reproduced on the runner every time with the pages `routed-*`
  (TESTING.md): after each restart the page stayed at "data stuck"
  [47964053109]. The engine reports such a worker as `starting` four
  times within 4 ms and then says nothing more; stopped after three
  seconds, it was `starting` again at once and `running` 4 ms later
  [47973912632].
- The engine tells one view about the workers of every site, once that
  view has asked (`ServiceWorker.enable`, then the event
  `ServiceWorker.workerVersionUpdated`, through
  `CallDevToolsProtocolMethod` and `GetDevToolsProtocolEventReceiver`).
  A healthy start from the disk takes 4 to 36 ms by those reports.
- `ServiceWorker.stopWorker` ends the stuck start. The engine starts the
  worker afresh within milliseconds for what was waiting, and the page
  gets its data: after 2974 and 2985 ms with a limit of three seconds
  [47973912632], after 1467 and 1472 ms with a second and a half
  [47980775634]. D-052 is the watch built on this.

### 9.4 The test machine
- The pages of the tests tell "blocked" from "failed" since a run in
  which three requests of a worker failed with Shield turned off
  [47980775634]: the app had let them through (its trace says so), the
  worker's timers had fired in a bunch, and nothing says whether the
  requests ever reached the test server, which then kept no record and
  queued only five connections. It keeps a record now (TESTING.md).
- The record of the next run [47985837391] agrees with the pages request
  by request: 63 requests for the blocked address reached the server, and
  each of them is one that a page called "loaded" (the paused site, Shield
  off, the windows that pages opened, three first requests of workers
  just started again). Nothing that a page called "blocked" is in it.
  The failure did not come back.

### 9.5 Getting at the sources again
- The SDK: `https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/<version>/microsoft.web.webview2.<version>.nupkg`
  is a zip with `WebView2.idl` in it, where every method's rules are
  written out (the pages on learn.microsoft.com are made from it, and the
  cloud container cannot reach those).
- Chromium at a version:
  `https://raw.githubusercontent.com/chromium/chromium/<tag>/<path>`. The
  tag is the Chromium version, which shares its first number with the
  WebView2 runtime's (`run.log` names the runtime).

### 9.6 An engine started by an administrator takes no word from the environment
- Run 13 [47992436051] set `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` to
  `--remote-debugging-port=9333` (and 9334) before starting the program,
  and every question to that port ended with "No connection could be made
  because the target machine actively refused it": the port was never
  opened.
- Why: when the program that hosts WebView2 runs elevated, the engine
  ignores the `WEBVIEW2_*` environment variables and the same settings
  under the person's own part of the registry (`HKCU`). It honours what
  the program itself asks for through the API and what stands under the
  machine's part (`HKLM`). Microsoft, "Develop secure WebView2 apps",
  section "For an elevated host app, use appropriate override flags"
  (learn.microsoft.com/microsoft-edge/webview2/concepts/security, read
  2026-12-08); "WebView2 browser flags" says it in one sentence: elevated
  apps ignore flags set through the local device's environment.
- GitHub's hosted Windows machines run every step as an administrator
  with UAC turned off (GitHub's documentation of its runners), so there
  the program is always elevated. `run.log` says so near its top from run
  14 on.
- Where the setting stands in the registry (the SDK's text for
  `CreateCoreWebView2EnvironmentWithOptions`):
  `{Root}\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments`,
  a value named after the program. `HKLM` is looked at first, then
  `HKCU`; the name tried first is the process's Application User Model
  ID, then the name of its exe (`skanpro.exe`), then `*` for every
  WebView2 program. What is found is appended to what the program asked
  for.
- From the sources: Chromium 158 starts the debugging server whenever
  the switch reaches it, unless a policy forbids it or, in branded
  builds, the user data folder is the default one (ours never is:
  `remote_debugging_server.cc`). And nothing in our exe reads these
  overrides: the variable's name is nowhere in it, and the loader's
  function for it is not linked in. That leaves the runtime's own client
  library.
- The smoke test now writes the machine's value for `skanpro.exe` (and
  still sets the variable), takes both away when the first page is there,
  and notes what the engine's main process was started with and which
  ports it listens on. Whether the port opens that way is for run 14 to
  show.
- For people: nothing changes. A person's start is not elevated, and if
  someone does start the browser as an administrator, nothing in their
  environment can hand the engine extra switches, which is as it should
  be.

### 9.7 A journey that ends on no new page
- An address that turns out to be a file to keep (the server answers with
  `Content-Disposition: attachment`): WebView2 saves the file into the
  account's Downloads folder by itself and stays on the page it was on.
  Nothing on the screen says so: the picture taken a second after the
  file had arrived shows no list of downloads. The trace of run 13
  [47992436051] has `nav-start` and `doc-request` for the address and then
  `load-finished` for the page the tab was on, with no `load-started`
  between them.
- WebKitGTK ends such a journey the same way. Where the account has no
  Downloads folder (the cloud container) it keeps the file in the folder
  the program was started in.
- WKWebView may tell nothing at all at the end of such a journey: to be
  looked at in the macOS pass.
- What the app makes of it: D-056, last paragraph.

### 9.8 A window that a page asks for: which click was it?
For D-062 (a tab that opens behind its page).
- WebView2 does not say. What `NewWindowRequested` carries, by the SDK's
  own text and by the bindings the program is built with
  (`webview2-com-sys` 0.39.1): `Uri`, `Handled`, `IsUserInitiated`,
  `NewWindow`, `WindowFeatures`, `GetDeferral`; `Name` (its second
  interface) and `OriginalSourceFrameInfo` (its third). No word on where
  the tab should go (in front, behind, a window of its own), on the mouse
  button or on the keys.
- On Microsoft's feedback board a host asks exactly this ("I can not
  detect the Ctrl in the CoreWebView2_NewWindowRequested") and is told:
  "By default, a ctrl+click results in a new tab (which in WebView2 is a
  NewWindowRequested)", and that the easiest way today may be "to inject
  javascript that listens for link clicks on the page" (WebView2Feedback,
  discussion 3870, read 2026-12-08). A question on Microsoft's Q&A site
  takes the same for granted of the middle button and of Shift
  (learn.microsoft.com/answers/questions/647608). Measured in run 17
  [48064389256]: a plain link clicked with the middle button, and one
  clicked with Ctrl, each raised `NewWindowRequested` (with
  `IsUserInitiated`), and the page stayed where it was.
- Windows itself tells the windows around a window that is clicked:
  `WM_PARENTNOTIFY`, "sent to a window when a significant action occurs
  on a descendant window", and "also sent to all ancestor windows of the
  child window, including the top-level window". The low word of
  `wParam` names what happened: `WM_LBUTTONDOWN` (0x0201),
  `WM_MBUTTONDOWN` (0x0207), `WM_RBUTTONDOWN` (0x0204), `WM_XBUTTONDOWN`
  (0x020B), `WM_POINTERDOWN` (0x0246), and `WM_CREATE` / `WM_DESTROY`
  for a child that is made or closed; `lParam` is where the pointer is. A
  window made with `WS_EX_NOPARENTNOTIFY` does not send it
  (learn.microsoft.com/windows/win32/inputmsg/wm-parentnotify, read
  2026-12-08). The engine's windows belong to another process, and the
  word reaches ours all the same. Measured in run 17: every click made
  over a page in the first start, thirteen of them, is a `press` line in
  the trace, with the button that was used; none is missing and none is
  there twice.
- The keys held at that moment are read with `GetKeyState`, as inside
  the engine's handler for shortcuts (section 8, D-026). It is right at
  this moment as well: the same run's `press` lines say Ctrl for the
  clicks made with Ctrl held, Ctrl and Shift for the one with both, and
  neither for the rest.
- From the button going down to the engine asking for the window: 73 to
  90 ms in the ten requests of that start (`window-asked`), on the hosted
  machine. The browser remembers a press for three seconds.
- The raw input does not tell of a button that goes down over a page.
  winit's `DeviceEvent`s were written into the trace for this one run
  (`raw-button`). Its traces hold 25 presses over pages and 57 buttons
  going down by the raw input, and no press has a raw line within 150 ms
  of it: the raw lines come where the script clicks the browser's own
  bar, frame and dock. In the first start all thirteen clicks over pages
  lie between two raw lines that are 45 s apart.
- Where Chromium puts such tabs
  (`TabStripModelOrderController::DetermineInsertionIndex`): one that
  opens in front, right beside the tab that opened it; one that opens
  behind, after the last of the tabs in a row that came of that tab. The
  tab strip keeps for every tab which tab opened it.

### 9.9 The mini window (picture-in-picture)
For D-063. Read and measured 2026-12-08.
- A page may open the window only with a click behind it ("user
  activation"). Measured in the Chromium that comes with Playwright, in
  the container: `video.requestPictureInPicture()` run through the
  DevTools protocol (`Runtime.evaluate`) was refused with
  `NotAllowedError`; the same with `userGesture: true` opened the window.
  Run 17 had found the same on real Windows through the debugging port
  (10.2): the browser can ask as a click would, the page by itself
  cannot.
- The page hears of it: `enterpictureinpicture` and
  `leavepictureinpicture` reach a listener on the window (they bubble,
  and a capturing listener hears them anyway). Closed by the page
  (`document.exitPictureInPicture()`), the video plays on in the page.
- Chromium's window has two ways out (source:
  `content/browser/picture_in_picture/video_picture_in_picture_window_controller_impl.cc`,
  main, read 2026-12-08): closing it may pause the video
  (`Close(should_pause_video)`); the button back to the tab calls
  `CloseAndFocusInitiator()`, which asks the page's `WebContents` to
  `Activate()` and closes without pausing. Whether WebView2 shows that
  button, and what becomes of the request (it has no tabs), is not known.
- What others do when the person leaves a tab whose video plays:
  - Chrome 134 (developer.chrome.com/blog/automatic-picture-in-picture-media-playback,
    2025-02-05): it opens the window by itself for sites that ask for it
    (the Media Session action `enterpictureinpicture`), when the video is
    in the top frame, has been audible within the last two seconds, has
    audio focus and plays, the site is safe by Safe Browsing and the
    person has watched enough there; never while another window is open,
    unless that one was opened by itself and is about to close. The
    window closes by itself when the page is shown again. The first time
    the person is asked whether to allow it for the site.
  - Chrome 142 (developer.chrome.com/blog/automatic-picture-in-picture-initiated-by-the-browser,
    2026-03-18): the same for any site, behind the flag "Browser
    initiated automatic picture in picture", with more conditions: one
    ordinary player only (not muted, has played, no `MediaStream`), a
    picture, no camera or microphone in use.
  - Opera 83 (ghacks.net, "Opera browser will automatically pop-out
    videos when you switch to a different tab"): "Automatically pop out
    videos when possible", on from the start; the video pops out when
    another tab is chosen and goes back when its tab is.

## 10. A person's own Windows computer: what the trials showed
The owner's computer, 2026-12-08, with `tools/pc/try-on-pc.ps1`
(TESTING.md says how a round is run). Windows 11 Home build 26300, Intel
i5-10300H, 32 GB, a GTX 1650 beside the Intel graphics, 1920 x 1080 at
100 percent, an ordinary account (not an administrator), WebView2
158.0.4370.61. The network there counts as Germany for YouTube. Each
round's report, pictures and traces are in the project files under
`pc/round1` to `pc/round7`. A number in brackets is the round. (Round 5
ran build d2df65d: 26 starts, 25 of them followed from inside the page.
Round 6 ran the same build: 20 starts, all followed. Round 7 ran build
ef328fd, the first with D-061, and d2df65d beside it: 18 starts, all
followed.)

### 10.1 Starting
- The window is on the screen 68 to 82 ms after Windows made the process;
  the new tab page is loaded after about 0.52 s (the middle one of four
  starts on an existing profile) [2].
- **A new profile on a hard disk makes the first page wait.** The
  project's folder is on `E:`, a hard disk (Seagate ST1000LM035); `C:` is
  an NVMe SSD. On `E:` the first page of a profile that had just been made
  began to arrive 1.1 to 4.2 s after it was sent for; in a new profile on
  `C:` after 14 ms; in an existing profile on `E:` after 10 ms [2]. The
  engine's own record of such a start shows it setting up the profile's
  network folder and cookie database in that time. Not the proxy, not
  background fetches, not the graphics card: each was switched off in a
  start of its own and the wait stayed [2].
- Memory, private bytes of the program and everything it started: the new
  tab page alone 177 MB in 7 processes, of which `skanpro.exe` itself 18
  MB. One YouTube video (cookies refused): 576 MB in 9 processes; the same
  video in Microsoft Edge 158 on a guest profile: 685 MB in 10 [2].

### 10.2 The mini video
- The engine's own picture-in-picture works in WebView2 on a real
  computer: asked for as a click in the page would, it opened (384 x 216),
  and the video went on playing in it with another tab in front
  (`document.hidden` true, the time moving) [1].

### 10.3 YouTube's question about cookies
- A profile that has never been to YouTube gets "Before you continue to
  YouTube" there (`ytd-consent-bump-v2-lightbox`), 2 to 4 s after the
  page's start, in English (we do not tell the engine a language yet).
  While it stands the video does not play.
- The answer is kept in the cookie `SOCS`: it begins `CAI` after "Accept
  all", `CAE` after "Reject all". After either the page loads itself
  again, about 0.2 s after the press [3, 4].
- uBlock Origin's rules for it (list "uBlock filters - Cookie Notices",
  seven rules that name only YouTube's hosts) press "Accept all" with the
  scriptlet `trusted-click-element`. Read in its source: with a delay of
  1000 it waits 1 s from the document's start, then looks for the button
  for 11 s, watching every change to the page, and clicks it the moment it
  exists. On an English page two of the rules name the same button, so it
  is clicked twice in a row.
- In five automatic answers one hung: the panel said "Saving your
  choice" for the 24 s that were left, the cookie was saved (`CAI`), and
  the page did not load again [4]. Not understood. The trace now names
  every request Shield keeps out (`kept-out`), and the next round records
  what the page sends.
- 19 automatic answers followed from inside the page [5] (12 on new
  profiles as the browser ships, 3 with nothing of Shield but the
  pressing, 3 with one of the two rules taken back, 1 on a profile
  started again): the page came back in every one, none hung. The
  question came into the page 3.4 to 17.5 s after the program's start and
  was pressed 0.10 to 0.17 s later, twice within 3 ms where both rules
  apply (two `POST consent.youtube.com/save` follow) and once where one
  was taken back. The page's new document began 1.0 to 2.8 s after the
  press. Behind the question the video had usually begun to play already;
  it halts when the question is up. What made one answer hang in round 4
  did not show again and stays unknown.

### 10.4 Shield and the advertisements YouTube plans
- What YouTube's player is told to show (`ytInitialPlayerResponse`): with
  Shield on, `adPlacements`, `adSlots` and `playerAds` are there and
  empty; with Shield paused on YouTube, one placement [3]. No
  advertisement showed in any of 83 answers of the player with Shield on.
  The video began 7.5 to 9.7 s after the program's start with Shield on,
  7.9 to 10.2 s with it paused, 6.8 s in Edge [2, 3]: Shield does not
  slow it. (Those profiles had refused YouTube's cookies.)
- With the cookies accepted, as the browser ships since D-057 [5]: no
  advertisement in any of 22 followed starts with Shield on; with nothing
  of Shield but the rule that presses "Accept all", an advertisement in
  each of 3 starts (the player's plan held 1 placement, 3 slots, 1 player
  advertisement). Pictures of both are in `pc/round5`.
- **But the video waits** [5]. In 13 of those 22 starts the video stood
  at 0:00 for 9.1 to 17.4 s before it began (four times 9.1 to 9.9 s,
  nine times 16.0 to 17.4 s); in the other 9 it began 0.9 to 2.9 s after
  it was started: the wait of section 4, now on a person's computer. On
  a profile that had its answer already, which is every start but a
  person's first, 6 of 7 waited. Request by request it is section 4's
  picture: the first `POST .../videoplayback` 2.36 s after the program's
  start, answered in 37 ms; `play` at 2.43 s; the next request for video
  data at 18.58 s; playing at 18.66 s.
- **The 9 quick starts are the ones uBlock's rule rescued** [5]. In each
  of them, and in none of the 13, the page asked YouTube for the player's
  answer anew (`POST /youtubei/v1/player`, twice, 0.11 to 0.21 s apart):
  the rule against the wait (section 4) had seen it and had the video
  loaded again. The rule is in the page in all 22 (it is part of the
  script Shield puts there); it acted in 9 and missed 13. (A plan that
  names nothing but `adBreakHeartbeatParams` is an answer that came from
  such a second asking; it is not a start for which YouTube had planned
  nothing, as an earlier reading here had it.) Why it misses: 10.6.

### 10.5 Sound that nobody clicked for
Why YouTube's video sometimes stood at 0:00 with the big Play button
(D-058). Read in Chromium's source at tag 158.0.8127.135:
- A page may start sound if its document has had a click or a key, or
  was reached by one from a page of the same site, or carries one of
  three marks from the browser: "force allow", "the user's exception",
  "high media engagement" (`AutoplayPolicy::IsDocumentAllowedToPlay`,
  `third_party/blink/renderer/core/html/media/autoplay_policy.cc`).
  Otherwise `play()` fails with `NotAllowedError`.
- A click carries over to the next page only when the page itself asked
  for the journey, and to the same site
  (`content/browser/renderer_host/navigation_request.cc`): never for an
  address the browser was given, and not for a page that loads itself
  again when nobody had clicked in it.
- "High media engagement" is given when the page is about to arrive
  (`MediaEngagementContentsObserver::ReadyToCommitNavigation`): to sites
  where the profile has seen enough playing, and to the sites on a list
  that comes with the browser, **once that list has been read**
  (`MediaEngagementService::HasHighEngagement`,
  `media_engagement_preloaded_list.cc`). The list is the component "MEI
  Preload", file `preloaded_data.pb`, and it is read by a background job
  of the lowest priority (`mei_preload_component_installer.cc`).
- The engine's switch `--autoplay-policy=no-user-gesture-required`
  overrules all of it (`media/base/media_switches.cc`).
On the owner's computer:
- WebView2 has the list: a folder `MEIPreload` in the runtime's own
  folder and one in the profile's `EBWebView`, and the profile's
  `Preferences` keep `media_engagement` for YouTube.
- When the list was there the video started by itself (three first
  starts of new profiles, where the page took seconds to arrive) [4].
  When the browser was started again on that profile and reached YouTube
  0.9 s after its start, the video stood: "the page counts as touched by
  its user: false", and `play()` answered "NotAllowedError: play() failed
  because the user didn't interact with the document first" [4]. In round
  3 it stood in both starts that answered the question by themselves.
- A click that Shield's rule makes is no touch: the page that loads after
  "Accept all" had none [4].
- With the engine started with the switch above, the video played after
  the automatic answer [4].
What wry does: when a program names engine switches of its own
(`with_additional_browser_args`, as we do), wry leaves out the ones it
would otherwise set, the autoplay switch among them. So `with_autoplay`
changes nothing on Windows; the engine's own rule has been in force
there all along.
The engine's switch for one site: `ICoreWebView2Profile4::
SetPermissionState` with `COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY` (the
SDK's text: it "affects the autoplay attribute and play method of the
audio and video HTML elements", and what is set "persists across
sessions"). Microsoft's documentation says no more about it than that.
The engine keeps it in the profile's `Preferences` as the content setting
`autoplay` for the site, `"setting": 1`.

What that permission does, measured (hosted machine, WebView2
158.0.4370.45, the trial script's part `named`, pc-script run
48030299371): a quiet tone started with `new Audio(blob).play()` on
example.com, nobody clicking, the site named with `--sound-from` or not.
- Not named: refused 3 s after the page came; in the document after a
  reload refused at 0, 11, 26, 59, 107, 206, 407, 807 and 1607 ms, and
  4 s later.
- Named, the tab started on that site: plays at 3 s; in the document
  after a reload plays at 0, 11, 27, 56, 107, 207, 407, 806 and 1606 ms,
  and 4 s later. The page counted as not touched by its user throughout.
- Named, the tab started on example.org and sent on to example.com:
  refused on example.org; on example.com refused at 0 ms, plays at 10,
  25, 53, 113, 204, 404, 804 and 1604 ms, and 4 s later.
So the permission does what its name says. In a tab that comes from
another site it takes hold a moment after the document began (under 10
ms); a sound started with the document's very first script is still
refused there. YouTube's player asks about 0.46 s after its document
began. Run 15's failing check asked with the first script of a page
reached from another site: the check was wrong, not the mechanism
(D-060).
- Not explained: in the third case the page counted as touched by its
  user, although nothing was asked of it as a click would
  (`PageHandler::Navigate` sets no such mark). The refusal at 0 ms and
  the second case, which plays untouched, speak for the permission. A
  start that is not named and reached the same way would settle it; it
  has not been run.
- On real YouTube, hosted machine (part `ways`, run 48028497953): with
  YouTube written into the profile as visited 25 times and never heard,
  so that the engine's own list no longer counts for it (below), the
  video started by itself in all 9 starts.
- On the owner's computer [5], build d2df65d: playback began by itself in
  all 25 followed starts, 19 of them after an automatic answer and the
  page's reload, 6 on a profile started again 1 to 2 s into the video's
  page; "touched by its user: false" in each. Rounds 3 and 4, before the
  permission, had the video standing in exactly those two situations.

More of Chromium's own exceptions, read in the same source, for the day
the permission is not enough:
- The list of well-known sites stops counting for a site once the profile
  has seen that site 20 times (`MediaEngagementService::HasHighEngagement`
  answers no when `score.visits() >= GetScoreMinVisits()` and the
  profile's own score is not high). From then on only the profile's own
  score counts: playbacks / max(visits, 20), high from 0.3, and it stays
  high down to 0.2 (`media_engagement_score.cc`).
- A playback is counted only for a tab that was "recently audible" and is
  not muted (`media_engagement_contents_observer.cc`), and that mark
  hangs on a browser tab (`RecentlyAudibleHelper`, found through
  `tabs::TabInterface`). In every trial here the count of playbacks
  stayed 0 (the owner's computer: 6 visits [5]; hosted: 6 visits), but
  every trial was muted or had nothing to play sound with, so whether
  WebView2 ever counts one is not known.
- The mark "the user's exception" comes from an explicit setting for
  SOUND for the site, and the code that hands it on is also built on a
  browser tab in 158 (`sound_content_setting_observer.cc`). Written into
  a trial profile by hand, the engine kept the setting; whether it acts
  on it could not be told apart, because the permission already let the
  video play (part `ways`).

### 10.6 The wait at the start: found, and answered
Round 6 [6], the trial script's part `waits`, twice (20 starts): what
section 4 says of uBlock's rule against the wait, counted on this
computer, and whether saying a sign once more helps here.
- As the browser ships, 6 starts. In all 6 both signs of YouTube's order
  came before the rule's code was in the page. The video server had
  answered the player's first request in 36 to 43 ms; the signs came 0.89
  to 1.17 s into the document and the rule's code within 0.04 to 0.13 s
  after them. The rule's flag stayed down, and the video waited 16.4,
  16.5, 16.7, 12.5, 16.6 and 17.1 s with nothing in store.
- With the sign said once more by the script, as soon as the rule's code
  was there (0.09 to 0.16 s after the sign), 12 starts. The signs came
  before the rule in 11. The rule then acted in all 11 (a mark, two new
  requests for the player's answer), and the video had data in store 0.9
  to 2.1 s after it had begun to wait: six times 0.9 to 1.0 s, five
  times 2.0 to 2.1 s (in those five the player let a second pass between
  the new answer and its request for data). In the twelfth start the
  first request took 138 ms, the rule's code was there first and acted
  by itself (1.0 s).
- So here the rule loses the race almost every time (17 of 18 in this
  round, 13 of 22 in round 5), by about a tenth of a second, and the
  sign said again makes up for it every time.
- Seen beside it and not followed up: in the second run some requests for
  video data were answered 403, and some went to a name that could not
  be found, in starts of both kinds. Every video played all the same.

The build that says the sign itself (D-061; run 16, commit ef328fd),
tried with the part `held`, which puts nothing into the page that could
be taken for a listener. Whether the order came before the rule is read
from outside in that part: Shield keeps the time of a sign that came
while nobody else listened (`since`), and the rule's list of ways left
(`o`) and the player's mark tell whether the rule asked YouTube anew.
- Hosted first, 9 starts in two runs: the video had data in store after
  0.8 to 3.0 s in all 9. Where `since` was read (3 starts) the order had
  come before the rule in 1; the rule acted in all 9. The build before
  it, started the same way there minutes earlier: 4.9 s where the order
  came first, 2.3 s where the rule heard it.
- Round 7 [7], two runs of 6 starts with the new build and one of 3 with
  the old build between them, within ten minutes.
  - New build, 12 starts: data in store after 2.0, 1.3, 0.9, 1.0, 2.1,
    1.2 s and 2.6, 2.4, 2.3, 2.5, 2.7, 2.3 s. In 9 of the 12 the order
    came before the rule's code was in the page; Shield said it once
    more, and the rule asked anew in every one. In the other 3 the rule
    heard the order itself. The browser noted no video that stayed held
    back, and no advertisement showed.
  - Old build, 3 starts: 2.4 s where the rule heard the order itself;
    16.8 s and 4.4 s where the order came first and nobody acted. (The
    wait YouTube orders is not always the same length: 12.5 to 17.1 s in
    round 6, 4.4 s once here, 4.3 and 12.9 s on the hosted machine.)
  - The three first visits, on new profiles: the browser pressed the
    answer to YouTube's question (2 presses, none by a person), the page
    came back and the video played.
- What remains is the rule's own way of undoing the order: the video is
  asked for a second time. A start where the rule heard the order by
  itself took as long (2.0, 1.2, 2.3 s; the old build's 2.4 s) as one
  where Shield had to say it again. In the second run of the new build
  the page did nothing on a timer for 0.6 to 0.7 s around the moment the
  rule's code came (the script's reading every 20 ms stood still: the
  rule "after 1.1, by 1.7 s"). Shield's own look every 50 ms waits as
  long, and those six waits are the longer ones.
- The rule was in time more often than in round 6: 4 of 15 starts
  against 1 of 18. Why is not known. The counters of the part `waits`
  were not in the page this time, and it was another hour.
- The requests for video data answered 403, or sent to a name that could
  not be found, came only in the first document of a first visit this
  round (both builds), and on the hosted machine in most starts. The
  video played every time. Still not followed up.

## 11. Memory beside Edge, Chrome and Servo; what WebView2 offers to use less

Measured on 2026-12-08 on GitHub's hosted Windows machine (run
48172337969, `build.yml` with `target=measure`, script
`tools/ci/measure-memory.ps1`; results on the branch `dist-measure`:
`memory.log`, `memory.csv`, a picture per window). SKANPro is the preview
3 build (a58727b). Private working set, which is what Task Manager shows,
summed over each browser's processes; the median of three samples once
the numbers settled; one round, the same pages for all.

| Scenario | SKANPro | Edge | Chrome | Servo (nightly) |
|---|---|---|---|---|
| just opened | 70.3 MB (7 processes) | 313.7 (7) | 141.0 (9) | 73.8 (1) |
| five tabs, as opened | 92.9 (7) | 531.8 (17) | 511.6 (16) | |
| five tabs, each shown once | 309.7 (13) | 963.7 (42) | 892.4 (37) | |
| a YouTube page | 368.8 (9) | 305.7 (8) | 345.1 (11) | 450.7 (1) |
| an article | | | | 210.5 (1) |

- SKANPro with Shield off, five tabs each shown: 808.1 MB in 39
  processes. Most of what SKANPro saves with several tabs is what Shield
  keeps out (frames and scripts of advertisers, each a process of the
  engine), and tabs that load only when shown; not the engine.
- YouTube showed every browser on that machine its check for robots
  instead of a video, so the YouTube row is that page, not playback.
  Servo also drew the page wrongly. SKANPro's 63 MB more than Edge there
  was that page and its timing, not SKANPro: on a video that plays, the
  same engine alone, SKANPro and Edge use the same (section 11.2).
- The owner's numbers on his PC (Task Manager, one YouTube video playing,
  2026-12-08): the WebView2 group 603 to 685 MB (renderer 399 to 422,
  GPU 111 to 149), his Edge with its own tabs 2008 MB at the same time.

What WebView2 offers ([ICoreWebView2_3](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_3),
[ICoreWebView2_19](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_19)):

- `MemoryUsageTargetLevel` LOW for a view that is not shown: SKANPro has
  set it since D-066 (`platform::set_in_front`).
- `TrySuspend` (D-075, built; D-077: only busy pages): "similar to putting a tab to sleep
  in the Edge browser". It pauses the page's timers and animations,
  minimises the renderer's CPU, and "allows the operating system to reuse
  the memory that was used by the renderer process". The controller's
  `IsVisible` must be false; the view "will be automatically resumed when
  it becomes visible". Best effort: a running script finishes first, and
  the conditions of Edge's sleeping tabs (sound, a call, ...) can refuse
  it (the handler then says `isSuccessful` false). All APIs still work on
  a suspended view, but "some APIs like Navigate will auto resume the
  WebView": check `IsSuspended` before such calls (SKANPro runs scripts in
  hidden tabs: Shield, the dislike count, the downloads page). Nothing is
  reloaded: unlike the 30-minute sleep (`discard_after_minutes`), which
  destroys the view.

Downloads ([ICoreWebView2Profile](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile)):
the engine's default folder is "the system default download folder path
for the user"; a folder that is not there "is created at the time of the
next download". SKANPro sets `ResultFilePath` itself (D-073), so it finds
the folder as Windows names it (`SHGetKnownFolderPath(FOLDERID_Downloads)`,
which follows a Downloads folder moved to another drive) and makes it when
missing (D-076).

### 11.1 Freezing measured, and Shield's share on YouTube (run 24)

Windows run 24 (48188251156, commit 9799a39, hosted Windows Server 2025,
WebView2 158.0.4370.45):

- Freezing every tab out of sight (D-075 as first built, after 20 s in
  the test): coming back to a frozen tab took 48 and 35 ms from the key to
  the page drawn again, against 22, 30 and 29 ms for a tab that was not
  frozen (`tab-back`). Nothing was loaded again. But the two real sites
  out of sight (VnExpress, Wikipedia) cost next to nothing before they
  were frozen: the whole engine used 47 ms of processor time in 10 s
  (0.5 % of one processor) and 120.6 MB private; with both frozen, 94 ms
  and 176.9 MB. The page out of sight is already slowed by the engine
  (timers at most once a second, then once a minute) and asked for less
  memory (D-066), so freezing a quiet page saves nothing that shows.
- Chrome freezes a tab hidden and silent for more than five minutes only
  when it is "CPU-intensive" (Energy Saver on), unless it does calls,
  drives a device or holds a Web Lock or IndexedDB connection that blocks
  others; its threshold is set "to freeze approximately 10% of background
  tabs", and tabs allowed to show notifications were first left out
  ([Chrome's blog](https://developer.chrome.com/blog/freezing-on-energy-saver),
  [intent to ship](https://groups.google.com/a/chromium.org/g/blink-dev/c/OVoSqEhtpNI)).
  Edge's sleeping tabs freeze any tab after 2 hours by default, with a
  list of exceptions (sound, capture, WebUSB, Web Locks, ...;
  [Edge FAQ](https://techcommunity.microsoft.com/t5/articles/sleeping-tabs-faq/td-p/1705434)).
  SKANPro follows Chrome (D-077).
- YouTube's watch page with Shield on and with Shield paused on the site,
  the same video, one start each: the renderer 356.3 MB private with
  Shield, 349.9 MB without; all of SKANPro and the engine 480.1 MB with,
  488.5 MB without. Shield's share of YouTube's memory is lost in the
  noise; the 60 to 75 MB that SKANPro's renderer had over Edge's and
  Chrome's (section 11, table) does not come from Shield (nor from
  SKANPro: section 11.2 measures none on a playing video). The video began
  2.4 s after its page with Shield (2 frames dropped of 501), 1.0 s
  without (0 of 609): the 1 to 3 s that uBlock's rule against the wait
  costs (D-061).
- One check failed for the first time in run 24 and passed in run 23:
  after Shield was paused on the test site, the test page's picture
  failed without reaching the test server and without Shield blocking it
  (`kept-out` has no line for it, `served.txt` no request). Not explained
  yet; watched in the next runs.

### 11.2 A YouTube video playing: SKANPro, the engine alone, Edge (run 48249759713)

`build.yml` with `target=youtube` (script `tools/ci/measure-youtube.ps1`,
results on the branch `dist-youtube`: `youtube.log`, `youtube.csv`, a
picture and the engine's own memory account per browser and round),
2026-12-09, hosted Windows Server 2025 (8 GB, no GPU), WebView2 and Edge
158.0.4370.45, commit 676b9a6 (0.4.3 plus the measuring tools). The same
video (`dQw4w9WgXcQ`), the same viewport (1000 x 622, what SKANPro's
`--window-size 1000x660` leaves the page), started as a click would,
advertisements skipped (none came); 25 s to settle, then three samples
10 s apart; two rounds, the order reversed in the second. Four browsers:

- `skanpro`: SKANPro as shipped (Shield, its scripts, extensions on).
- `bare`: `crates/skanpro/examples/bare.rs`, the same engine in a window
  with nothing of ours (wry, the same environment flags).
- `parts`: `bare` with SKANPro's page script, extensions on and a
  request filter that only looks (what Shield costs the engine, without
  Shield's lists).
- `edge`: Microsoft Edge, a fresh profile, the window sized to the same
  viewport.

Medians over six samples, private working set (MB):

| | Total | Video's renderer | Engine main | GPU | Our process | Dropped frames |
|---|---|---|---|---|---|---|
| SKANPro | 365.1 | 269.9 | 34.9 | 10.4 | 20.2 | 0 of 1186 |
| engine alone | 352.0 | 275.2 | 31.9 | 10.8 | 5.5 | 0 of 1136 |
| engine + our parts | 359.8 | 282.5 | 33.6 | 10.6 | 3.8 | 0 of 1144 |
| Edge | 372.8 | 264.6 | 58.0 | 11.5 | | 0 of 1139 |

- The same quality everywhere: 854 x 480 ("large", what YouTube picks for
  that viewport), video ahead by 47 to 69 s, no frame dropped.
- The renderer is the engine's, whatever hosts it: the engine's own
  account just after a collection (memory-infra dump, `private_footprint`)
  gave 287.8 MB for SKANPro's renderer, 291.0 for the engine alone, 284.9
  for Edge's. Sample to sample a renderer moves by 5 to 10 MB as the video
  buffers; the first sample of a round is often 70 MB higher (the page
  still settling).
- Edge's main process uses 58 MB where WebView2's uses 32 to 35: Edge's
  own browser features. SKANPro's main process is 3 MB over the bare
  host's: the request filter and the extensions (`parts` is in between).
- What SKANPro adds is its own process: 20.2 MB, against 3.7 (round 1)
  and 7.5 MB (round 2) for the bare host. Regions (VirtualQueryEx and
  QueryWorkingSetEx, `tools/ci/regions.cs`): 18.6 to 18.9 MB private in
  the working set, of it one heap region of 8.5 MB (Shield's lists: the
  engine holds about 9.5 MB live once built, 31 MB at the peak of the
  build, given back) and one of 2.5 MB: softbuffer's bitmap of the whole
  window (1000 x 660 x 4 bytes; `CreateDIBSection` with no file section is
  private memory). On the owner's maximised full-HD window (1920 x 1032)
  that bitmap is about 7.6 MB, though only the top bar's 38 rows of it
  are ever shown where the dock floats (D-083). (MB here are 1024 x 1024
  bytes, as Task Manager counts them.)
- After D-083 (run 48252980627, fe4eaf6, the same script and video): our
  process 17.4 MB (median of six, every sample 17.4 to 17.9) against
  20.2; its regions show the 2.5 MB bitmap gone and 15.8 to 15.9 MB
  private in the working set against 18.6 to 18.9. Everything else as
  before: SKANPro 362.1 MB in all, Edge 379.0, the engine alone 345.6,
  with our parts 348.5; the video's renderer 272.1, 265.2, 270.5 and
  271.8; 854 x 480 and no frame dropped (0 of 1236 in SKANPro).
- The engine's own account (`tools/dev/memory-dump.py`): how to read it is
  in TESTING.md. Collected with `Tracing.start` (category
  `disabled-by-default-memory-infra`, `memoryDumpConfig.triggers` empty,
  `transferMode` `ReportEvents`) and `Tracing.requestMemoryDump`, on the
  browser's DevTools socket (`/json/version`); one process's dump can come
  in several events.

## 12. A plan the owner pasted (2026-12-09), point by point

The owner pasted an English plan in two phases for "a single YouTube tab
consumes over 400MB" and "zero-delay (120-240Hz), minimal-RAM/CPU" at
"maximum rendering quality", with his own words: see whether it can be
done, it is not required, be creative and try something new. What each
point does, checked against sources and the code (the report to him is a
Claude Doc; D-084 and D-085 are what was built instead).

### 12.1 Phase 1

- One shared `CoreWebView2Environment`: SKANPro has one per profile
  (`Engine::environment()`, a OnceCell in `platform/windows/mod.rs`);
  every tab and every popup (the opener's environment) uses it.
- `--js-flags=--max-old-space-size=256`: a cap on V8's old generation per
  isolate. A page at the cap that a collection cannot bring under it ends
  in V8's out-of-memory crash ("Aw, Snap"). Node.js documents the same
  flag (https://nodejs.org/api/cli.html#--max-old-space-sizesize-in-mib).
  YouTube's heap is far below it (`JSHeapTotalSize` in the YouTube
  measurement), so it saves nothing there and breaks large web apps.
- `--renderer-process-limit=4`: a soft limit. "While this can be exceeded
  (e.g., if Site Isolation is enabled and the user has more open sites
  than the limit)", and over it Chromium "makes an attempt to start
  randomly reusing same-site processes"
  (https://chromium.googlesource.com/chromium/src.git/+/refs/heads/main/docs/process_model_and_site_isolation.md).
  So with Site Isolation (on by default on desktop) different sites still
  get processes of their own; only tabs of one site are merged, which then
  share one main thread (a busy or hung tab takes its siblings along). The
  pages' own memory does not change.
- `QuickIntensiveWakeUpThrottling`: the feature is
  `QuickIntensiveWakeUpThrottlingAfterLoading`, shipped on by default
  (Intent to Ship, about 1 % median processor time in the background:
  https://groups.google.com/a/chromium.org/g/blink-dev/c/5SZB2CFFGqE).
  Background timers, not memory.
- `CalculateNativeWinOcclusion`: `kCalculateNativeWinOcclusion` is enabled
  by default on Windows (`ui/base/ui_base_features.cc`). SKANPro also tells
  the engine itself when a view is hidden, and lowers a hidden view's
  memory target (D-066).
- `TurnOffStreamingMediaCachingOnBattery`: Microsoft's 2019 proposal not
  to write streamed media (requests with a Range header) to the disk cache
  on battery power: 309 KB/s fewer disk writes and 62 mW in their test;
  flag `TurnOffStreamingMediaCaching`, off by default. Power and disk, not
  memory (an in-memory cache was rejected for adding 36 MB of working set)
  (https://microsoftedge.github.io/MSEdgeExplainers/MediaCacheReduction/explainer.html).
- `TrySuspend` on every tab switch: SKANPro freezes busy hidden tabs after
  five minutes, never tabs with sound or in the mini player (D-077);
  freezing quiet tabs saved nothing and made switching back slower
  (22-30 ms to 35-48 ms, 11.1). The owner's condition (2026-12-08):
  switching must not get slower.
- `EmptyWorkingSet` on frozen renderers ("~400MB down to <30MB"): pages
  leave the working set for the standby list or the page file, which is
  what Task Manager's column counts; nothing is freed, and the first
  touch after the switch back brings them in again by hard faults.
  Chromium had exactly this and removed it on 2023-03-10 (commit
  c5ebaaecf4b86ade4957c1870f9e698f6a349c3c, bug 1189677): it had stayed
  behind a flag that was never enabled, and "trimming the working set is
  now considered bad for performance on Windows".
- adblock-rust through `WebResourceRequested`: that is Shield
  (adblock-rust 0.13.6, every request through the handler, plus cosmetic
  filters and scriptlets).

### 12.2 Phase 2, and YouTube's codecs

- CompositionController with DirectComposition and wgpu or gpui: answers
  the "airspace" problem (an app's own drawing cannot go over a hosted
  view). SKANPro floats its dock and panels over the page in layered
  windows (D-064), and WebView2 draws pages on the graphics card at the
  screen's rate itself. A Direct3D 12 or wgpu device costs tens of MB to
  exist; the shell draws on the processor, only what changed, nothing at
  rest. What 240 Hz did need in the shell is pacing: D-085.
- A second engine (libservo) for static pages: the owner kept WebView2 on
  2026-12-08; Servo measured 451 MB on YouTube's page and drew it wrong
  (11); two engines in use add up.
- YouTube and AV1 on graphics cards that do not decode it: a 4K video
  stutters on an RTX 2070, "Your GPU doesn't have av1 hardware decode, so
  it's too slow for av1 4k" (https://learn.microsoft.com/en-us/answers/a/7510281,
  2024-04-17); a Microsoft support answer for frames skipped above 480p
  in Edge on a Ryzen 5 7520U: "If av01/opus is displayed → hard decode is
  not active. If it shows vp09.00.51.08.01.000000 → the hard [decode] is
  working", and h264ify to force H.264
  (https://learn.microsoft.com/en-us/answers/a/8108826, 2025-03-31).
  Turing (GTX 16, RTX 20) and Intel UHD 630 decode VP9 and H.264, not AV1.
- `MediaCapabilities.decodingInfo` answers `supported`, `smooth` and
  `powerEfficient` (https://developer.mozilla.org/en-US/docs/Web/API/MediaCapabilities/decodingInfo).
  On the hosted runner (no graphics card) the engine's answer about AV1
  was not `powerEfficient` true: YouTube's page there was told `av1 false`
  and the check that ties the two passed (run 37). The answer itself is
  noted in the smoke test's log from run 38 on ("AV1 by the graphics
  card, as the engine answers a page").

### 12.3 The compositor's timing (D-085)

- `DwmGetCompositionTimingInfo` takes NULL for the window since Windows
  8.1 and fills `DWM_TIMING_INFO` (packed): `qpcVBlank` (counter value
  of a vertical blank), `qpcRefreshPeriod`, `rateRefresh` (a ratio).
  Chromium (`ui/gl/vsync_provider_win.cc`) uses `qpcVBlank` as the beat's
  origin and `qpcRefreshPeriod` as its step, falling back to the rate when
  the period is under 1 ms ("A 29 microsecond interval was seen") or under
  half of what the rate says.
- winit 0.30 waits with a high-resolution waitable timer
  (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) when the system has one:
  wakes come late by a fraction of a millisecond, never early.

### 12.4 Measured: frames on the beat, YouTube at 1080p (2026-12-09)

Both on GitHub's hosted Windows runner: Windows Server 2025 Datacenter
10.0.26100, 2 logical cores (AMD EPYC 7763), 8 GB, "Microsoft Hyper-V
Video" (no graphics card, no hardware video decoding), a 1024 x 768
screen at 64 Hz (a refresh lasts 15625 us), WebView2 runtime and Edge
158.0.4370.45.

Frames (smoke test section 10, run 37 = 48265529296 at ec59c89, the
commit 0.4.5 was built from; 357 checks passed, 0 failed). A fresh
profile each, four tabs, the pointer swept along the dock for 5 s; the
ways alternate (blank, timer, timer, blank) so that the machine's load
falls on both.

| way | frames | on time (of those after another) | never seen | a refresh showed the frame before again | painting, median / 95th (us) |
|---|---|---|---|---|---|
| blank-1 | 360 | 357 of 357 | 0 | 0 | 1908 / 2741 |
| timer-1 | 357 | 348 of 354 | 0 | 6 | 1599 / 2209 |
| timer-2 | 348 | 340 of 345 | 0 | 5 | 1666 / 1814 |
| blank-2 | 356 | 353 of 353 | 0 | 0 | 2263 / 2787 |

- On the beat 710 of 710 frames were on time; by the timer 11 of 699
  came a refresh late, so the screen showed the frame before twice.
- Painting the shell at 1000 x 660 takes about 2 ms on this machine,
  under 2.8 ms for 95 % of the frames. A 240 Hz screen leaves about
  3.7 ms after `AFTER_BLANK`. No 240 Hz screen could be tried here.
- Frames on the beat painted 0.3 to 0.6 ms slower than by the timer. Not
  explained; my guess: they paint just when DWM composes, on two cores.

YouTube (`target=youtube` run 48265135219 at a673c9d, which differs from
ec59c89 only in the name of a trace line). One video
(https://www.youtube.com/watch?v=dQw4w9WgXcQ, 25 frames a second) asked
for at hd1080 and shown at 1920 x 1080, page 1000 x 622, two rounds of
three samples per browser; medians of the six samples, MB of private
working set; processor time as percent of one core over each sample's
10 to 13 s.

| browser | total | renderer | engine main | gpu | program | JS heap used | processor: all / renderers | dropped (round 1, round 2) |
|---|---|---|---|---|---|---|---|---|
| SKANPro | 404.9 | 312.1 | 34.2 | 10.6 | 17.6 | 56.6 to 68.3 | 11.5 / 9 | 4, 0 |
| bare engine | 390.9 | 311.8 | 32.2 | 10.7 | 3.7 | 55.2 to 69.2 | 9 / 7 | 0, 0 |
| bare + our parts | 385.9 | 307.1 | 33.5 | 10.6 | 3.8 | 55.5 to 76.5 | 7.5 / 6 | 0, 0 |
| Edge | 412.3 | 295.1 | 57.0 | 11.6 | - | 56.9 to 62.7 | 11.5 / 8 | 0, 1 |

- YouTube sent VP9 to all four, Edge included
  (`vp09.00.51.08.01.01.01.01.00 (248) / opus (251)`), although the
  engine plays AV1 there (the smoke test's other site is told `av1
  true`). So YouTube does not send AV1 wherever a browser says it plays
  it; on this machine it chose VP9 itself (my guess: two cores and no
  graphics card). D-084 had nothing to change here, and these numbers
  cannot show its effect. What YouTube sends to a machine with more
  cores and a graphics card that lacks AV1 (the owner's) is not
  measured: his Stats for nerds will say.
- The renderer is the engine's: SKANPro's equals the bare engine's.
  SKANPro in all is 14 MB above the bare engine, its own process (17.6
  against 3.7 MB). Edge's renderer is 17 MB smaller, its main process
  23 MB larger; Edge in all is 7 MB above SKANPro.
- Processor: one sample swings between 5 and 19 % on this machine, so the
  medians (7.5 to 11.5 %) do not tell the four apart. The VP9 here is
  decoded by the processor (no graphics card), in every browser alike.
- The JS heap (55 to 77 MB used) is far below the 256 MB cap the pasted
  plan proposed (12.1).

## 13. Tabs that nap at once and wake before they are wanted; downloads in parts (2026-12-09)

The owner (11:35 Berlin): tabs out of sight should sleep within 5 or 1
seconds, yet come back with no lag and nothing loaded again; pages and
downloads fast, the whole line used; little processor and memory, on 4K
video too, the quality untouched. 11:58: if it cannot be done, leave it
rather than get it wrong. What was built: D-086 (naps). Downloads in
parts were measured and are not turned on (D-087).

### 13.1 What other browsers do with tabs out of sight

- Chrome: timers of a hidden page run at most once a second, after five
  minutes hidden once a minute (intensive throttling). Energy Saver
  freezes a tab hidden and silent for more than five minutes only when it
  is CPU-intensive, a threshold "to freeze approximately 10% of background
  tabs" ([Chrome's blog](https://developer.chrome.com/blog/freezing-on-energy-saver)).
  Memory Saver gives a tab's page back after a while unused; it loads
  again when shown.
- Edge: Sleeping Tabs freeze any tab after the time chosen (2 hours by
  default), except a page with sound, a call, a capture, a device, a Web
  Lock ([Edge FAQ](https://techcommunity.microsoft.com/t5/articles/sleeping-tabs-faq/td-p/1705434)).
  WebSockets, notifications and picture-in-picture are not on the list.
- Firefox unloads tabs only when memory runs short.
- None of them freezes a tab within seconds of leaving it, and none wakes
  a tab before it is shown: a frozen tab wakes as it is shown, a given-back
  one loads then. Waking ahead on the pointer over the tab or on Ctrl
  going down is SKANPro's own (D-086).

### 13.2 WebView2: freezing, waking, flags

- `ICoreWebView2_3::TrySuspend` freezes the page of a view that is not
  visible; the engine refuses pages in the states of Edge's list.
  `Resume` wakes it; showing the view wakes it too. Freezing lowers the
  page's memory target and waking sets it back to normal: SKANPro sets it
  low again for a page that is still out of sight (D-066's rule).
- `GetProcessExtendedInfos` (runtime 114+) names the engine's processes
  and the frames each serves (D-066): what a page out of sight costs in
  processor time is its processes'.
- Switches for the engine: the app's `--enable-features` and
  `--disable-features` are merged with WebView2's own, a disable wins;
  other switches given twice take the last value. The machine policy
  `HKLM\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments`,
  a value named after the exe, is added to them (the smoke test uses it
  to turn a feature off for one start). Microsoft says these switches are
  for trying things, and that an app should not rely on them: one may
  change or go with a new runtime.

### 13.3 Chromium's downloads in parts (D-087)

- `kParallelDownloading` is on in Chrome for Android and off elsewhere
  ([download_features.cc](https://source.chromium.org/chromium/chromium/src/+/main:components/download/public/common/download_features.cc));
  `kUseParallelRequestsForHTTP2` and `kUseParallelRequestsForQUIC` are on.
- A download goes in parts only if
  ([download_job_factory.cc](https://source.chromium.org/chromium/chromium/src/+/main:components/download/internal/common/download_job_factory.cc),
  `IsParallelizableDownload`): it is kept in a file, not obfuscated, not
  answered by a service worker; it came from a navigation with
  credentials; the answer has a strong validator (ETag or Last-Modified),
  Accept-Ranges or Content-Range, and a Content-Length of at least
  1,365,333 bytes; over HTTP/1.1 (HTTP/2 and QUIC by their own features);
  a GET over HTTP or HTTPS.
- Then 3 requests at most, each part at least 1,365,333 bytes, and a new
  one only while more than 2 s remain
  ([parallel_download_utils.cc](https://source.chromium.org/chromium/chromium/src/+/main:components/download/internal/common/parallel_download_utils.cc)).
- It helps where each connection is held to a rate: many file hosts,
  servers under load, lines that lose packets, where one connection does
  not fill the line. Where one already fills it, it changes nothing.
- The risk measured: the parts are written into one file at their
  places, and Windows fills a file with zeros up to where a write lands;
  on a big file that may hold the download up a moment.
- Measured (13.5): faster where the server holds back each connection
  (160 MB at 8 MB/s a connection: 7.51 s against 20.13 s), slower where
  one connection is enough (400 MB as fast as the test machine serves
  it: 4.19 and 5.00 s against 3.93 and 3.07 s).
- Why slower, in the source
  ([base_file.cc](https://source.chromium.org/chromium/chromium/src/+/main:components/download/internal/common/base_file.cc)):
  a write that leaves a hole marks the download sparse (Chromium's own
  word: the file is not made sparse for Windows) and drops its running
  SHA-256; `Finish` then reads the whole file back to compute it
  (`CalculatePartialHash`). A file in one piece is hashed as it comes.
  With the zeros above, both costs grow with the file. Not turned on
  (D-087).

### 13.4 Not done: loading pages ahead

- Fetching or prerendering the link under the pointer, on every site,
  sends requests the person never made: some links log out, confirm,
  unsubscribe or use up a one-time token. SKANPro does not. Pages that
  ask for it themselves (speculation rules) get what the engine gives
  them.
- 4K video: what makes it cheap is the graphics card decoding it (D-084,
  0.4.5). Nothing more was found to take off it without taking off
  quality.

### 13.5 Measured: runs 38 (48293700395, commit 7b33c34) and 39 (48300214948, commit a29b86d)

Run 38:

Hosted Windows Server 2025, 2 cores, no graphics card, WebView2
158.0.4370.45. Ten tabs, nine out of sight (TESTING.md, "Tabs that nap");
three samples of 10 s per round; memory of all of SKANPro's and the
engine's processes.

| round | private working set (Task Manager) | committed | processor time in 10 s |
|---|---|---|---|
| no naps | 280.8, 282.3, 280.9 MB | 510.6, 509.0, 503.0 MB | 9016, 8953, 8844 ms |
| as built (busy pages nap) | 262.4, 265.3, 265.4 MB | 494.9, 495.1, 494.3 MB | 8984, 8906, 9078 ms |
| every page naps (`--nap-quiet`) | 193.1, 196.3, 198.9 MB | 487.5, 488.7, 489.4 MB | 8906, 8859, 8984 ms |

- No page napped in the second round: the busy test pages counted their
  rounds in their titles out of sight, and the title rule kept them
  awake, as it should (fixed in the test pages for run 39). So the first
  two rounds differ by nothing but chance: about 15 MB of working set and
  of committed memory is the noise between two starts.
- Quiet pages napping (the third round: the test pages, Wikipedia and
  VnExpress froze; the chat, the timer and the upload were kept awake by
  their rules and stayed awake): the working set fell by about 75 MB, the
  committed memory by 12 MB, within the noise. Freezing asks the engine
  for less memory; what it gives is mostly paged out, not given back. The
  processor time did not change: the quiet pages out of sight cost next
  to nothing awake (their shares, `tab-cpu`: 0 to 1.5 % of one
  processor; Wikipedia up to 0.6, VnExpress up to 1.5).
- Coming back: a quiet page that had napped came back in 34 ms (the
  engine wakes it as it is shown), against 30 and 31 ms awake. Ctrl going
  down woke the napping neighbours (`tab-woken ... ctrl`), and they came
  back `woken` in 38 and 53 ms. The pointer test had nothing to wake (its
  tab was kept awake by its title).
- The chat out of sight heard every message (the longest wait under
  2.5 s); the upload's ten pieces all arrived while it was out of sight.
- WebView2 158 never reported the chat's WebSocket to
  `WebResourceRequested` (no line from a trace written for it): page.js's
  word is what keeps a chat awake.
- Downloads: 400 MB at full speed went in three parts (the second and
  third requests 0.63 s after the first, from 133 and 267 MB on), 4.19 s,
  against 3.93 s in one piece. 40 MB held to 4 MB/s per connection was not
  split (one request, 10.04 s; in one piece 10.06 s). The engine decides
  once, as the file starts, whether more than 2 s are left at the speed so
  far; my reading is that the first bytes arrive here in a burst and the
  file seemed nearly done. Run 39 uses 160 MB at 8 MB/s. Both files came
  down byte for byte.

Run 39, with the test pages put right (the busy pages count in their
titles only in sight; the timer's and the upload's titles are read with
" - SKANPro" after them; 160 MB at 8 MB/s a connection):

| round | private working set (Task Manager) | committed | processor time in 10 s |
|---|---|---|---|
| no naps | 258.1, 260.0, 260.8 MB | 491.1, 491.1, 488.2 MB | 7781, 8172, 8328 ms |
| as built (busy pages nap) | 226.6, 228.8, 229.2 MB | 481.4, 481.8, 481.4 MB | 188, 16, 78 ms |
| every page naps (`--nap-quiet`) | 165.4, 133.9, 135.7 MB | 491.2, 491.2, 491.4 MB | 78, 62, 47 ms |

- As built, the three busy pages (`tab-cpu` 25.8 to 26.1 % of one
  processor each) napped and the quiet ones (0 to 0.9 %) stayed awake.
  Nine tabs out of sight went from about 8.1 s of processor time in
  10 s, nearly one of the machine's two processors, to about 0.1 s. The
  working set fell by about 31 MB, the committed memory by 8 MB.
- Every page napping took the working set down by another 60 to 90 MB
  and the committed memory not at all: paged out, not given back, as in
  run 38. The processor time hardly moved: quiet pages cost next to
  nothing out of sight.
- Coming back (ms from the key or click to the page drawn): with no
  naps 34 to 41, all awake. As built: awake 33 to 39, woken ahead 44, 50
  and 58, from a nap with no warning 41. Every page napping: woken ahead
  30 to 43, from a nap with no warning 33 and 39. No page loaded again;
  the busy page went on where it was. On this machine waking ahead did
  not make coming back faster: the engine wakes a napping page as it
  shows it about as fast.
- The pointer on tile 3 woke its tab (`tab-woken 3 hover`); Ctrl going
  down woke the tabs on either side of the one in front (1, 3, 4). Tab 1,
  woken by the Ctrl of Ctrl+3 as the first tab's neighbour, was still
  awake when Ctrl+2 brought it (a tab woken ahead naps again only after
  30 s); the check of a nap with no warning now reads Ctrl+5's tab.
- Out of sight the chat heard every message (the longest wait under
  2.5 s), the upload's ten pieces all arrived, and the timer was never
  napped; it had counted 61 in 104 s, Chromium's own doing (13.6).
- Downloads: 160 MB at 8 MB/s a connection in parts 7.51 s (three
  requests, the second and third 0.13 s after the first), in one piece
  20.13 s; 400 MB as fast as the machine serves it in parts 5.00 s, in
  one piece 3.07 s. Byte for byte the server's file all four times.

Run 40 (48307385734, commit fce54c5), the same without downloads in parts:
as built 47 to 78 ms of processor time in 10 s against 8094 to 8312
with no naps; working set 227 to 231 MB against 267 to 269, committed
479 MB against 498 to 503. It also showed a fault of D-086 as built:
after the switches every page out of sight was found `not-yet` every
2 s (82 times in the round), because each look started every page's time
again and the pages came up half a second apart; the busy tab 4 never
napped again, and came back awake. Fixed (D-086). The timer counted 50 in
103 s out of sight, never napped: Chromium's own throttling (13.6) varies
from run to run, so its check now compares with the round with no naps.

Run 41 (48313626294, commit 19a46b7), with the fault fixed: as built 47 to
125 ms of processor time in 10 s against 8266 to 8422 with no naps;
working set 228 to 229 MB against 255 to 259, committed 489 to 490 MB
against 487 to 489 (no saving there in this run). No `not-yet`, 23
judgements; tabs 3 and 4 napped again after each switch, and tab 4 came
back from a nap with no warning in 57 ms (54 with every page napping).
Coming back otherwise 29 to 43 ms. The timer counted 87 in 103 s out of
sight, never napped; the round with no naps read the wrong tab (Ctrl+9
is the last tab, as in Chrome), the one check that failed, since put
right in the test.

### 13.6 Chromium's own rule for timers out of sight

- A page out of sight has its timers woken at most once a second, and
  after 10 s out of sight they get 1 % of the processor's time
  ([features.h](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/platform/scheduler/common/features.h)).
- Intensive wake-up throttling, on by default
  ([blink features.cc](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/common/features.cc),
  `kIntensiveWakeUpThrottling`): the timers of a page out of sight that
  run again and again (setInterval, a chain of setTimeout) wake at most
  once a minute once the page has been out of sight for its grace
  period: 5 minutes while it is loading, 60 s once it has loaded
  (`GetIntensiveWakeUpThrottlingGracePeriod`,
  `kIntensiveWakeUpThrottling_GracePeriodSecondsLoaded_Default`, in the
  [scheduler's features.cc](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/platform/scheduler/common/features.cc)).
  An administrator can turn it off (policy
  `IntensiveWakeUpThrottlingEnabled`).
- Measured in WebView2 158 (run 39): a page that counts a tick a second
  in its title, out of sight for about 100 s and never napped, counted
  61: every second for the first minute, then once a minute.
- What it means for SKANPro: a quiet page out of sight is held to a
  wake-up a minute by the engine itself after a minute, which is much of
  why it costs next to nothing awake (D-086). Pages that must keep time
  out of sight (a cooking timer, a focus timer) read the clock rather than
  count ticks, as they must in Chrome and Edge. SKANPro leaves the rule as
  it is.

## 14. A page's right-click menu and Google Lens (D-089, 2026-12-09)

### 14.1 WebView2's context menu
- `ICoreWebView2_11::add_ContextMenuRequested` hands over the menu the
  engine would show: its items (`ICoreWebView2ContextMenuItem`: a number,
  a name, its label with `&` key marks, its shortcut, enabled, checked,
  kind, children), the target (`ICoreWebView2ContextMenuTarget`: kind
  page, image, selected text, audio, video; the link, the source of the
  picture or video, the selection, whether it is editable), and where
  (`Location`, in the view's pixels). With `Handled` set and a deferral
  taken, nothing shows until the deferral is completed, after
  `SelectedCommandId` if a line was picked
  ([Customize context menus](https://learn.microsoft.com/microsoft-edge/webview2/how-to/context-menus)).
- An item's `Name` is its English label in lower camel case ("Save as"
  is `saveAs`); extensions' items are `extension`, custom ones `custom`,
  spell checking `spellCheck`
  ([CoreWebView2ContextMenuItem](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/winrt/microsoft_web_webview2_core/corewebview2contextmenuitem)).
  So the engine's "Picture in picture" is `pictureInPicture`.
- The labels are in the engine's language (D-088), so SKANPro shows the
  engine's lines in Vietnamese without a word list of its own.

### 14.2 Google Lens from a browser
- Chrome's new tab page sends a picture to Lens with a form
  ([lens_form.ts](https://chromium.googlesource.com/chromium/src/+/lkgr/chrome/browser/resources/new_tab_page/lens_form.ts),
  [lens_form.html](https://chromium.googlesource.com/chromium/src/+/lkgr-android-internal/chrome/browser/resources/new_tab_page/lens_form.html)):
  a POST, `multipart/form-data`, the file in the field `encoded_image`, to
  `https://lens.google.com/v3/upload` with `ep` (the entry point: `ccm`
  for the context menu, `cntpubb` for that page), `re=df`, `s=4`, `hl`
  (the language), `st` (the time in ms), and `vpw`/`vph` (how big the
  answer will be shown). Its other form, a GET with `url=`, is the upload
  by address.
- Google asked Mozilla to drop the upload by address and keep the upload
  by bytes; Firefox 155 did
  ([bug 2056669](https://bugzilla.mozilla.org/show_bug.cgi?id=2056669)).
- Lens's answer may come as a redirect into google.com, where its results
  are shown now (not seen from here: the cloud container cannot reach
  Google; the Windows run will say). Chromium holds a redirect after a
  form's POST to the sending page's `form-action` as well: the browser side checks it again with `is_redirect`
  ([form_submission_throttle.cc](https://chromium.googlesource.com/chromium/src/+/67.0.3392.0/content/browser/frame_host/form_submission_throttle.cc)).
  Seen in pages-e2e: with `form-action https://lens.google.com` the
  redirect was stopped ("Sending form data to '...upload...' violates the
  following Content Security Policy directive"); with google.com named
  as well, it went through.
- A form sent while its page is still being read replaces that page's
  history entry (the HTML standard's form submission: the document "has
  not yet completely loaded"); seen in Chromium by pages-e2e, history one
  longer than before the sending page, Back to the page before it.
- Not reachable from the cloud container (lens.google.com and google.com
  are refused by its proxy): Lens's real answer is seen only on the
  Windows test machine (picture `29c-lens`) and on the owner's PC.

### 14.3 Run 42: Google refused the form from SKANPro's page (D-091)
- Windows run 42 (48347256161, 1b346d2): the menu, the picture and its
  cutting all worked; both posts (a picture and a video's frame) were
  answered with Google's "403. That's an error. We're sorry, but you do
  not have access to this page." (picture `29c-lens`). In the same run a
  search on google.com from the same machine was answered as usual, so
  the machine's address alone is not the whole story (not proven either
  way: Lens may treat a cloud address more strictly than Search does).
- What differed from Chrome's own menu: the form came from a page, so it
  carried that page's origin (`skanpro://localhost`) and was a form one
  site sends to another (`Sec-Fetch-Site: cross-site`), with Chrome's own
  entry point (`ep=ccm`) in the address. Chrome's menu has the browser
  post it: `CoreTabHelper::SearchWithLens` builds the multipart body and
  `PostContentToURL` opens it with `OpenURLParams::post_data`, a
  navigation no page started.
- WebView2 does the same with
  [`NavigateWithWebResourceRequest`](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_2#navigatewithwebresourcerequest)
  and a request from `CreateWebResourceRequest(uri, "POST", body,
  "Content-Type: ...")`: "Method can only be either GET or POST. Provided
  post data will only be sent only if the method is POST and the uri
  scheme is HTTP(S)"; the request's headers replace the runtime's, Cookie
  excepted.
- Also seen in run 42: WebView2 runtime 158 names its picture-in-picture
  line `pictureInPciture` (sic) in `ContextMenuItem.Name`; and for the
  test page's picture, which is a link, the menu came without the
  picture's address (`lens asked image` went straight to `lens captured`,
  no `not-fetched`): the trace now says what the engine reported
  (`page-menu-target <kind> link <scheme> source <scheme> (has-source|
  no-source|source-unknown)`).

## 15. How sites send video, and taking it whole (D-120, D-121, 2026-12-09)

### 15.1 The ways a video reaches a page
- A plain file (`<video src="clip.mp4">`): MP4, WebM, MOV. The browser
  asks for parts of it (`Range`); servers that allow parts answer 206 with
  `Content-Range: bytes a-b/total`. Downloading it is fetching it.
- HLS (Apple, [RFC 8216](https://www.rfc-editor.org/rfc/rfc8216) and its
  [second edition draft](https://datatracker.ietf.org/doc/draft-pantos-hls-rfc8216bis/)):
  a master playlist lists the variants (`#EXT-X-STREAM-INF` with
  `BANDWIDTH`, `RESOLUTION`, `FRAME-RATE`, `CODECS`, `VIDEO-RANGE`) and
  their sound or pictures apart (`#EXT-X-MEDIA` groups); each media
  playlist lists its pieces (`#EXTINF`), in MPEG-TS, in fragmented MP4
  after an `#EXT-X-MAP` init piece, or as packed audio (ADTS AAC with an
  ID3 `PRIV` frame `com.apple.streaming.transportStreamTimestamp` that
  says where it starts). Pieces can be byte ranges of one file
  (`#EXT-X-BYTERANGE`), marked missing (`#EXT-X-GAP`), or come after a
  discontinuity with another init piece (inserted ads do this). No
  `#EXT-X-ENDLIST`: live. `#EXT-X-KEY` with `METHOD=AES-128` encrypts each
  piece with a key the site hands any player; `SAMPLE-AES` and FairPlay
  (`KEYFORMAT="com.apple.streamingkeydelivery"`) are DRM.
- MPEG-DASH (ISO/IEC 23009-1; [DASH-IF guidelines](https://dashif.org/guidelines/)):
  an XML manifest (MPD) of periods, adaptation sets and representations.
  Pieces come from `SegmentTemplate` (`$Number$`, `$Time$`, with
  `%0Nd` widths, a `SegmentTimeline` whose `r="-1"` repeats to the end of
  the period), `SegmentList`, or one file indexed by `SegmentBase` (the
  `sidx` box), with `BaseURL` at every level. `presentationTimeOffset`
  shifts a representation's times. `ContentProtection` marks DRM (Widevine,
  PlayReady); `type="dynamic"` is live. Several periods are usually an ad
  break and the programme: the longest is the programme.
- Media Source Extensions ([MSE](https://www.w3.org/TR/media-source-2/)):
  the page's own player (hls.js, dash.js, Shaka, Video.js, JW Player...)
  fetches the pieces above with `fetch`/XHR and feeds them to the
  `<video>`, whose `src` is then a `blob:` address that says nothing. So
  the manifest has to be seen on the network or found in the page, never
  read from the element.
- Encrypted Media Extensions ([EME](https://www.w3.org/TR/encrypted-media-2/)):
  `video.mediaKeys` set means the picture is decrypted inside the
  engine's content decryption module. Netflix, Disney+, Prime Video,
  Spotify's video, most paid TV. Never taken apart (D-121).
- YouTube: its own player on MSE, pieces from `googlevideo.com` whose
  addresses are signed with a cipher that changes with the player
  ("rolling cipher") and, since 2024 and 2025, need proof-of-origin tokens
  and its own protocol (SABR) for many formats
  ([yt-dlp PO token guide](https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide)).
  [YouTube's terms](https://www.youtube.com/t/terms) forbid downloading
  unless YouTube shows a way. Hanseatisches OLG Hamburg, 5 U 54/23 of
  21 November 2024 ([openJur](https://openjur.de/u/2498326.html)): the
  rolling cipher is an effective technical measure under § 95a UrhG, and
  a service made to get around it breaks § 95a (3). Cốc Cốc (Vietnam)
  downloads YouTube on the desktop. The owner chose not to (D-121).

### 15.2 What a downloaded video is made of
- Fragmented MP4 (ISO/IEC 14496-12): an init piece (`ftyp`, `moov` with
  each track's `stsd` and `trex` defaults) and pieces of `moof`
  (`tfhd`, `tfdt` start time, `trun` sizes, durations, composition
  offsets) and `mdat`. Base offsets may be the `moof` itself
  (`default-base-is-moof`), or the end of the previous run.
- MPEG-TS (ISO/IEC 13818-1): 188-byte packets, PAT and PMT name the
  streams; H.264 comes as Annex B (start codes), AAC as ADTS. In MP4,
  H.264 needs length-prefixed NAL units and an `avcC` box built from the
  stream's SPS and PPS (ISO/IEC 14496-15); AAC needs an `esds` with its
  AudioSpecificConfig, which the ADTS header gives.
- Joining picture and sound untouched: one MP4 with a sample table per
  track (`stts`, `ctts`, `stss`, `stsc`, `stsz`, `stco`/`co64`), the
  pieces' data placed in time order in chunks of at most a second, the
  `moov` first so that players start at once. A track that starts later
  than the other gets an empty edit for the gap; the first composition
  time, a single edit of the source, and DASH's presentation time offset
  give where each starts. Checked against ffprobe for HLS TS, HLS fMP4
  with its sound apart, DASH, packed audio, AV1 with Opus
  (`crates/skanpro-media/tests/join.rs`) and end to end through a local
  server (`crates/skanpro/src/video/served.rs`).
- ffmpeg would do the joining, but it is LGPL or GPL, a large library to
  ship, and SKANPro needs only the copying of boxes; the XML of DASH is
  read with roxmltree (MIT or Apache-2.0).

### 15.3 WebView2 for this
- `WebResourceRequested` with `COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL` and
  every source kind (Shield's, 9.2) tells of the playlists a page's
  player fetches (context `FETCH` or `XML_HTTP_REQUEST`) and of files
  played directly (`MEDIA`), in frames too.
- `ICoreWebView2_2::CookieManager` → `GetCookies(uri)` gives the cookies a
  request to that address would carry (domain, path, secure), HttpOnly
  ones too
  ([docs](https://learn.microsoft.com/microsoft-edge/webview2/reference/win32/icorewebview2cookiemanager)).
  wry's own `cookies_for_url` waits for the answer by pumping messages on
  the main thread; SKANPro asks without waiting instead.
- `ExecuteScript` (wry's `evaluate_script_with_callback`) returns the
  script's value as JSON: `grab.js` returns its findings that way.

## 16. A page's size (D-090, 2026-12-09)

### 16.1 WebView2's zoom
- [`CoreWebView2Controller.ZoomFactor`](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2controller.zoomfactor):
  the size the host puts lasts across navigations ("the zoom factor is
  persisted across navigations"); `ZoomFactorChanged` is raised when it
  changes, by the host or by the person (Ctrl and the wheel, Ctrl+plus,
  Ctrl+minus, while `IsZoomControlEnabled`); a value out of range is
  brought into it.
- A size the person makes applies to the page only and is dropped at the
  next navigation, back to the host's size; the engine's Ctrl+0 goes to
  the host's size too, not to 100 %
  ([WebView2Feedback #3459](https://github.com/MicrosoftEdge/WebView2Feedback/issues/3459)).
  So a size meant to stay for a site has to be put by the host, and the
  person's own has to be made the host's before the page changes.
- Chromium's sizes for the keys and the wheel
  (`components/zoom/page_zoom_constants.cc`, `kPresetZoomFactors`): 25,
  33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400,
  500 %. Chrome keeps a person's size per host (`HostZoomMap`, the port
  not part of it) and a private window starts from the normal window's
  sizes without writing any.
- Not settled here (the Windows run says): whether putting the size the
  view already shows makes it the view's own without an event; and when
  the engine's reset at a new page arrives against `ContentLoading`. The
  trace says each step: `zoom <tab> <percent> person|engine`, `zoom-put`,
  `zoom-view`, `zoom-asked`.

## 17. The new tab page: why the tiles were blurry, the keyboard hand-over (2026-12-09, new tab page thread)

### 17.1 Site icons
- WebView2's `GetFavicon` (`ICoreWebView2_15`) returns "the downloaded
  favicon" and says nothing of its size
  ([GetFaviconAsync](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.getfaviconasync)).
  Measured on the Windows runner (96 dpi, run 48313626294 of 19a46b7,
  traces `live`, `live-plain`, `extensions` on `dist-windows`): every
  favicon came at
  16 x 16, vnexpress.net and youtube.com included. A tile draws it at
  64 px: four times enlarged, hence the owner's "mờ mờ".
- Chrome's most visited tiles prefer the site's touch icon:
  `components/ntp_tiles/icon_cacher_impl.cc` uses `large_icon_url` (a
  touch icon) before the favicon, wants 128 px frames, and for tiles it
  has no good icon for asks Google's server (`t0.gstatic.com/faviconV2`)
  ([source](https://chromium.googlesource.com/chromium/src/+/HEAD/components/ntp_tiles/icon_cacher_impl.cc);
  [LargeIconService](https://chromium.googlesource.com/chromium/src/+/205191a32c9db91062c5342e901b2da2d67a49e5/components/favicon/core/large_icon_service.h)).
  SKANPro asks no third party: only the site itself, for what its own
  page names (D-131).
- Where a site keeps a big icon: `<link rel="apple-touch-icon">` (180 px
  when no size is given, Apple's current size), `rel="icon"` with
  `sizes`, `rel="fluid-icon"` (GitHub, 512 px), the web app manifest's
  `icons` (often 192 and 512, some only `purpose: maskable`, which is cut
  to a circle by design and so taken last), and `/apple-touch-icon.png`
  at the root, which Safari asks for unnamed. SVG icons need a vector
  renderer; the `image` crate has none.
- A fetch by the browser itself goes around the engine's guard of the
  local network: since Chrome 142 a public page's requests to a private
  address or to the machine itself need the person's permission (Local
  Network Access,
  [Chrome's post](https://developer.chrome.com/blog/local-network-access),
  [intent to ship](https://groups.google.com/a/chromium.org/g/blink-dev/c/cwu_RUmBpzY)).
  So `bigicon.rs` keeps to internet addresses for every host but the
  page's own (D-131).
- The `image` crate reads ICO by its largest entry, and PNG, JPEG, WebP,
  GIF, BMP; `bigicon::make_icon` takes any of them of 48 px or more.

### 17.2 Handing the keyboard to the page's search box
- A new tab's page is there (`page.hello`) 95 to 170 ms after the tab
  came to the front on Linux (WebKitGTK, debug build), 17 ms for a page
  that was there already (`newtab-keys` against `keyboard shell` in the
  smoke test's traces). Keys typed in that gap go to the address bar,
  which has the keyboard, and move to the box with it.
- On the Windows runner (run 53, `trace4`): Ctrl+T inside a page reached
  the app as the page's command, the new tab's view was made in 82 to 94
  ms and the tab was in front 150 ms after the command. The view is made
  on the window's thread, so what is typed in that time waits in the
  queue for whichever window had the keyboard: the page left behind,
  unless the window takes it first (D-130). Letters sent within a
  millisecond of Ctrl+T, as a macro tool sends them, are handed to the
  page by the engine before the app hears of Ctrl+T at all.
- Run 48358894009 (`trace4`): with the window taking the keyboard first,
  Ctrl+T inside a page was the app's command at 4901.8 ms, sent no
  earlier than 4880 (the test's last check before it), and the window
  held the keyboard at about 4907.6: 6 to 28 ms after the press. Letters
  sent "30 ms" behind it went 16 to 31 ms behind, since Windows sleeps
  in clock ticks (15.6 ms here): "If dwMilliseconds is greater than one
  tick but less than two, the wait can be anywhere between one and two
  ticks" ([Sleep function](https://learn.microsoft.com/windows/win32/api/synchapi/nf-synchapi-sleep)).
  Two of three reached the box; the first, caught by the engine as the
  keyboard left it, reached neither the box nor the page. Letters sent
  60 ms behind by a stopwatch come after the hold and still inside the
  view's making. Taking the keyboard inside the engine's accelerator
  event itself would be sooner, but that event holds the engine's
  thread while it runs, and moving focus sends that same thread a
  message: not tried.
- Run 48368381984: a 60 ms spin in PowerShell (`while` on a Stopwatch)
  let the letters go 514 ms after Ctrl+T, while the app made the view
  (134 ms) and the engine started its page: on a busy 2-core machine a
  thread that spins uses up its time slice and waits behind the others
  for whole slices, where one that sleeps is woken with a boost. So the
  test's helper (`BurstThen` in native.cs) sleeps in 1 ms ticks
  (`timeBeginPeriod(1)`) at the highest thread priority. The window for
  the letters to be held is wide: the app held the keyboard 10 ms after
  the command and handed it to the box 340 ms after it.
- Focus and keys reach the page from the window by two roads (the
  window's script call and the engine's input), whose order is not
  promised: so the box puts the text from the address bar before any key
  that reached the page first, not over it (`__skanproTake`).

## 18. Saved passwords, passkeys, and bringing things in from other browsers (D-110 to D-112, 2026-12-09)

### 18.1 Google's sync is Chrome's alone
- Google's Chromium blog, 15 January 2021, "Limiting Private API
  availability in Chromium"
  (https://blog.chromium.org/2021/01/limiting-private-api-availability-in.html):
  from 15 March 2021 third-party Chromium builds may no longer use Chrome
  Sync and the other private Google APIs; their keys were revoked. Arch
  Linux's announcement of the same
  (https://lists.archlinux.org/pipermail/arch-dev-public/2021-January/030260.html).
  Edge, Brave, Vivaldi and Opera each run a sync of their own.
- What a person can take out of Google: Google Password Manager's export
  (https://passwords.google.com/options), Chrome's
  (chrome://password-manager/settings), Edge's (edge://wallet/passwords),
  Firefox's (about:logins): all CSV with at least url, username, password.

### 18.2 Reading other browsers' passwords on the same PC
- Chromium on Windows: `Local State` holds `os_crypt.encrypted_key`,
  "DPAPI" + a DPAPI blob for the account; each password in `Login Data`
  (SQLite, table `logins`) is `v10` + 12-byte nonce + AES-256-GCM.
- Chrome 127 (July 2024) added app-bound encryption: "v20" values whose
  key only a service running as SYSTEM opens, and only for Chrome itself
  (Google security blog, 30 July 2024,
  https://security.googleblog.com/2024/07/improving-security-of-chrome-cookies-on.html).
  First for cookies, since then for passwords too. Ways round it exist
  (running as SYSTEM, injecting into Chrome) and are what information
  stealers do: not for SKANPro. Firefox's importer counts such passwords
  as unreadable too and sends people to Chrome's CSV export (Bugzilla
  1960560).
- Firefox: `logins.json` (base64 DER of NSS's SDR: a key id, the cipher
  and its IV, the body) and `key4.db` (SQLite; `metaData` checks the
  primary password, `nssPrivate` holds the key, PBES2 with PBKDF2-SHA256
  and AES-256-CBC, older profiles 3DES). With a primary password set the
  key cannot be had without it: such a profile is shown as locked.
- SQLite: the file format (https://www.sqlite.org/fileformat2.html) is
  small enough to read the tables needed with a few hundred lines of
  Rust; pages still in `-wal` of a browser that is open are read from
  there.

### 18.3 WebView2's own password saving
- `ICoreWebView2Settings4::IsPasswordAutosaveEnabled`, off by default
  (https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2settings4).
  When on, the engine shows its own save prompt and keeps the passwords in
  its profile; there is no API to list them, add to them or fill from
  them, so it cannot be the place SKANPro keeps passwords. Left off.
  `IsGeneralAutofillEnabled` is about addresses and form words, not
  passwords.

### 18.4 Windows Hello and DPAPI
- `CryptProtectData` / `CryptUnprotectData` with an entropy (extra words):
  only the same Windows account, on that PC (or its roaming profile),
  with the same words opens the blob
  (https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata).
  The smoke test opens SKANPro's key with the words and fails without
  them (section 11, `native.cs` `Unseal`).
- `IUserConsentVerifierInterop::RequestVerificationForWindowAsync`
  (https://learn.microsoft.com/en-us/windows/win32/api/userconsentverifierinterop/nf-userconsentverifierinterop-iuserconsentverifierinterop-requestverificationforwindowasync):
  the Windows Hello prompt over a desktop program's window; answers
  Verified, DeviceNotPresent, NotConfiguredForUser, DisabledByPolicy,
  DeviceBusy, RetriesExhausted or Canceled. In windows-rs 0.62 its
  `IAsyncOperation` and completion handler live in the `windows-future`
  crate.

### 18.5 Passkeys and security keys
- WebAuthn in WebView2 goes to Windows' WebAuthn API, as in Edge: Windows
  Hello, a phone by QR code, a USB or NFC security key. Windows keeps the
  passkeys made with Hello.
- Windows 11 22H2 and later list and remove them:
  `WebAuthNGetPlatformCredentialList`, `WebAuthNFreePlatformCredentialList`,
  `WebAuthNDeletePlatformCredential`
  (https://learn.microsoft.com/en-us/windows/win32/api/webauthn/nf-webauthn-webauthngetplatformcredentiallist,
  https://learn.microsoft.com/en-us/windows/win32/api/webauthn/nf-webauthn-webauthndeleteplatformcredential).
  Looked up in `webauthn.dll` at run time: naming them in the program's
  imports would stop it starting on Windows 10.

### 18.6 Bringing in at every start; signing in with Google (D-113)
- Edge's own page (`edge://settings/profiles/importBrowsingData`): a row
  per browser, "Import browser data on every launch" for one of them, and
  in the Chrome dialog ticks for history, favourites, passwords and
  autofill plus a Google sign-in button (seen in the owner's screenshots,
  2026-12-09). Without the sign-in it reads the files on the PC, as 18.2.
- Google's Data Portability API is the only door Google opens for another
  program to Chrome data in an account. Its Chrome scopes are
  `dataportability.chrome.autofill`, `.bookmarks`, `.history`
  (restricted) and `.dictionary`, `.extensions`, `.reading_list`,
  `.settings` (sensitive); none for passwords
  (https://developers.google.com/data-portability/user-guide/scopes).
  People in the EU/EEA, Switzerland and the UK only, none under 18
  (https://support.google.com/accounts/answer/14452558,
  https://developers.google.com/data-portability/user-guide/overview).
  Restricted scopes need Google's verification with a security
  assessment, renewed yearly (same overview page). An app left in
  "Testing" works for at most 100 listed test users, who see an
  "unverified app" warning, and their consent ends after 7 days
  (https://support.google.com/cloud/answer/15549945). That Edge's button
  uses this API is my reading (it only offers what the API has, and no
  passwords); Microsoft does not say.
- Chromium `Bookmarks` (JSON): `roots.bookmark_bar.children`, each
  `{type: "url", name, url}` or `{type: "folder", children}`; the file is
  written whole on every change. Firefox: `places.sqlite`, `moz_bookmarks`
  under the folder with guid `toolbar_____`, `type` 1 a link whose `fk` is
  the `moz_places.id`.
- When a profile changed: the size and modified time of `Login Data`,
  `Login Data For Account`, `History` (and their `-wal`), `Bookmarks`
  (Firefox: `logins.json`, `key4.db`, `places.sqlite` and its `-wal`).
  Chromium writes `History` as the person browses, so a profile in use
  changes often; reading it is a few ms for thousands of rows with the
  reader of 18.2.
- Edge 158 on Windows still seals its passwords with the DPAPI key
  (`v10`): they come over. Chrome 127+ (`v20`) do not (18.2).

## 19. What slows or breaks a long-used profile (ask 4, 2026-12-09)

The owner's belief: cookies, site data and history pile up, the browser
lags and pages break, so they have to be cleared. What the engine (WebView2
= Chromium) actually does with each, and what SKANPro did:

- Cookies are bounded by the engine itself: 180 per site (eTLD+1), purged
  down by 30; 3300 in all, purged down by 300, keeping those used in the
  last 30 days (`kDomainMaxCookies`, `kDomainPurgeCookies`, `kMaxCookies`,
  `kPurgeCookies`, `kSafeFromGlobalPurgeDays` in
  https://chromium.googlesource.com/chromium/src/+/master/net/cookies/cookie_monster.cc).
  The engine looks up only the site's own part of its map for each
  request (https://www.chromium.org/developers/design-documents/network-stack/cookiemonster/),
  so their number does not slow pages down.
- But what is SENT is not bounded: every cookie of a site, up to 180 x
  4 KB, goes with every request, and servers refuse a long Cookie line:
  nginx's default `large_client_header_buffers 4 8k` takes no header line
  over 8 KB and answers "400 Bad Request: Request Header Or Cookie Too
  Large" (https://linuxize.com/post/fix-nginx-request-header-or-cookie-too-large/);
  431 is the standard answer (RFC 6585 section 5;
  https://developer.mozilla.org/docs/Web/HTTP/Reference/Status/431, which
  names "too many cookies" as the common cause and clearing cookies as the
  remedy). This is the breakage that "clear your cookies" fixes, and the
  one SKANPro now mends by itself (D-145).
  `HttpStatusCode` on WebView2's NavigationCompleted is the server's status
  for any navigation that got an answer (0 only when none came):
  https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2navigationcompletedeventargs2
- The disk cache is bounded by the engine: from the free space, 80 % of
  it below 100 MB, 80 MB up to 800 MB, 10 % up to 2 GB, 200 MB up to
  20 GB, 1 % above, and never more than 4 times the default, which on
  Windows is 320 MB: so 320 MB on any disk with 32 GB free
  (`PreferredCacheSize` in
  https://chromium.googlesource.com/chromium/src/+/main/net/disk_cache/cache_util.cc);
  the least recently used entries go first. Clearing it makes the next
  visits slower, not faster.
- Site storage (IndexedDB, Cache Storage, service workers) may use up to
  60 % of the disk per site, and is evicted, least recently used site
  first, only when the disk runs short or the browser passes 80 % of it
  (https://developer.mozilla.org/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria).
  It does not slow other sites; it only takes disk space. Left to the
  engine.
- History: the engine's own is not what the history page, address bar and
  new tab page read; SKANPro's is. It was capped at 5000 pages, silently
  forgetting the rest (D-146 keeps them in an archive), and it was written
  whole, about 850 KB, on the window's thread after every title change,
  which is the lag that grew with use (D-142 moved it to a thread of its
  own).
- What else SKANPro keeps is bounded: site icons 96 sites, downloads list
  300, Shield's own log 256 KB.

### 19.1 YouTube kept open 20 minutes (ask 16, 2026-12-09)

GitHub's Windows runner (as in 12.4), `target=youtube minutes=20`, one
video each at hd1080, a sample a minute.

- Run 48358448329 (at 283e28a, the next video every 3 minutes):
  YouTube asked the runner to sign in "to prove you're not a robot" from
  the second video on, in Edge too, so only the first 3 minutes were a
  video. In minute 20 SKANPro's video renderer went from 141 to 731 MB,
  and to 1278 MB of private working set seconds later, with the page's
  JavaScript heap flat at 55 MB, no long task and 3 % of a core. The
  engine's dump: malloc 3.1 GB, of it 1.34 GB V8's own malloc
  (`v8/main/malloc`) and 1.68 GB in 40 KB pieces (V8 zone segments are
  up to 32 KB: my guess, a compiler or parser zone that ran away). Edge
  on the same sign-in page did not. Seen once; cause unknown.
- Run 48369143656 at e82b1be (one video looped, skanpro / bare engine /
  Edge, 20 minutes each): no growth in any. Private working set in all,
  minutes 4 to 20: SKANPro 219-313 MB, bare 205-244, Edge 238-260;
  renderer SKANPro 188-265, bare 177-205, Edge 188-205. Page answers in
  0.1-0.2 ms, no long task, in all three. Dropped frames: SKANPro 4 of
  30587, the others 0.
- What differs, steadily: processor time while the video plays, minutes
  3 to 20: SKANPro 5-8 % of one core in all (its renderer 4-6), bare 2-3
  (renderer 2), Edge 3 (renderer 2). SKANPro's own process: 0.
- SKANPro's renderer holds a worker heap of 34 MB (`v8/workers`; bare
  and Edge 2-3 MB) and 104 MB in `partition_alloc/buffer` (bare and Edge
  29-30). The trace shows YouTube's service worker (sw.js) running from
  11.8 s and never stopped in 20 minutes; Chromium stops an idle one after
  30 s unless DevTools is attached to it (my guess: what WebView2 does to
  see a worker's requests, `worker-request` in the trace, keeps it alive;
  not checked).
- Run 48385168823 at 2cf14b7 (8 minutes each; skanpro, parts = the bare
  engine with SKANPro's page script, extensions and every request passed
  through the program, but no Shield; bare). Processor, minutes 4 to 8:
  SKANPro 5-6 % of a core (renderer 4), parts 2-3 (1-2), bare 2-3 (2).
  So the extra is Shield's. The page's main thread over 30 s
  (`Profiler`, tools/dev/profile-top.py): SKANPro busy 1239 ms (4.1 %),
  parts 730, bare 791. Of SKANPro's extra:
  - uBlock Origin's own YouTube rules: eight
    `trusted-edit-inbound-object, JSON.stringify, 0, ...` filters in
    quick-fixes (they make YouTube's requests ask for playback without
    ads), each a Proxy on JSON.stringify that clones the argument
    (`structuredClone`) and runs its query: 103 ms, and the collector
    106 ms against 10-14. uBlock Origin in Chrome pays the same; kept,
    since they are what keeps the ads away.
  - Shield's own watch on the player, a `querySelector` with a class-only
    part three times a second: 71 ms (0.5-0.7 ms a look); the toast lookup
    every 5 s: 14 ms. Made cheap (aa4fee3): 0.003 ms a look in Chromium on
    15000 elements, 0.19 ms right after a class changed somewhere.
  - The dislike count's look every 1.5 s (page.js): 14 ms.
  - The engine's own work outside script ("(program)"): 839 ms against
    621-678; not broken down.
- `Target.getTargets`: YouTube's service worker is `attached=True` in
  SKANPro and in parts (both see the workers' requests), `False` in bare;
  `runningStatus` running in SKANPro after 8 minutes. So seeing a worker's
  requests keeps it running (34 MB of worker heap in 19.1's run).
- Run 48393524819 at 34ed3aa (aa4fee3's cheaper watch; 5 minutes each,
  skanpro and bare). Shield's watch now 8 ms in 30 s (was 71 ms, and 62
  ms of `querySelector`, now none); the page's main thread busy 952 ms
  in 30 s (was 1239; bare 497 this time, 791 before: the runner varies).
  The processor per minute is still 6 % against 2: the rest is uBlock's
  JSON.stringify rules (editObj 86 ms) and the collection after their
  clones (230 ms against 14), which uBlock Origin in Chrome pays alike.
  The dislike count's lookup: 10 ms in 30 s, left as it is.
- Leaving YouTube for a blank page: 60 s later its service worker is
  `stopped` in SKANPro as in bare, the renderer 12.9 MB (bare 11.5). So
  the attached worker runs only while the site is open and costs nothing
  after; nothing to do about it.

### 19.2 How fast pages and pins come (batch 2, the owner's "pins load slowly", 2026-12-10)

GitHub's Windows runner, `target=load` (`tools/ci/measure-load.ps1`,
TESTING "Measuring how fast pages come"). Every browser from a fresh
profile, navigations made through its DevTools port, the page's own
Navigation Timing; "still" = no element added or removed for 500 ms.

- Why a pin was slow: it always loaded its address, so the YouTube pin
  pressed on YouTube threw the page away and loaded the whole site again.
  Run 48429065906 at 4639503, ms until the page stands still, medians of
  2: YouTube by address 919 (Edge 837), by the page's own link 220 (Edge
  198); Wikipedia 363 against 189 (Edge 245 both ways, the link
  `followed` as a plain click). GitHub answered `none`: the address
  used, github.com/microsoft/WebView2Feedback, is a 404 page now (the
  repository lives under MicrosoftEdge), with no link to it; every GitHub
  number of these two runs is of GitHub's 404 page. This is D-200.
- Run 48432825306 at bf3603a (the right GitHub address; SKANPro twice
  with and twice without the back/forward cache, interleaved): YouTube
  by address 1439 / 1084 ms in SKANPro (bare 880, Edge 900: see the
  request filter below), by the link 177-192 in all. Wikipedia 360 / 276
  against 217 / 221. GitHub's repository link from its issues page was
  `taken` by GitHub's own Turbo, and was slower: about 750 ms until the
  page stood still against about 430 by address, in every browser
  (Turbo fetches the whole next page from GitHub and then swaps the
  frame). So pin-link.js leaves sites that fetch whole pages anyway
  (Turbo, Turbolinks, pjax) to a load, as before.
- SKANPro is not slower than the engine alone or Edge once a site was
  seen (run 48425831687 at d3c25dc, medians over 4 sites, rounds 2 and 3
  = warm): load 908 / 638 ms against bare 871 / 700 and Edge 930 / 938.
  vnexpress.net is faster with Shield: load 775 against 920 bare and
  3676 Edge, 132 requests against 204. Round 1 (nothing cached): SKANPro
  first paint 830 against 582 bare; SKANPro was the first browser of the
  run each time (run 3 interleaves). After the cache is emptied: 943
  against 876 bare, 928 Edge.
- YouTube's first paint with a request filter: in some browser
  instances about 1000 ms, in others about 230, the same within one
  instance (six visits from another site each, first byte about 70 ms
  in all, the same requests and bytes). Run 48425831687: SKANPro, filter
  and parts slow, bare and Edge not. Run 48429065906: SKANPro 244 (Edge
  310). Run 48432825306: the first SKANPro 924-1048 ms, the second
  192-264; with the back/forward cache 188-376 bar one 1048; filter
  (the engine alone asking the program about every request, the answer
  always "go on") 1008-1200; bare 188-260 and Edge 212-344, never slow.
  In the slow ones the first paint waits for DOM ready (about 930 ms);
  the SKANPro trace shows the page committed at 77 ms and its first
  request the app saw 555 ms later (276 in a fast one). That looked
  like the cost of asking the program about requests at all, but run
  48448373609 (two of each, six visits each, interleaved) found the same
  slow first paint in the engine alone (the second bare: 5 of 6 at
  1096-1284 ms) and in Edge (2 of 6: 1136, 1408). So it is YouTube's
  own: some visits get a page whose first paint waits for DOM ready,
  whichever browser asks. Not ours to mend.
- The same run shows a second split, from the third visit on: in some
  instances DOM ready comes at about 460 ms, largest paint about 650,
  long tasks about 320 ms; in the others about 1000, 1100-1400 and 770.
  Fast: the engine asking only about the page's own requests
  (`pagefilter`) 2 of 2, the engine alone 1 of 2. Slow: the engine
  asking about its workers' requests too (`filter`) 0 of 2, SKANPro 0
  of 2, Edge 0 of 1. Every visit was under YouTube's service worker.
  Too few instances to blame asking about workers' requests. Run
  48451048558 (`filter` against `pagefilter`, five each) never came
  back: the hosted runner lost touch with GitHub after 47 minutes and
  nothing was published. Left there on purpose: even if asking about
  workers' requests were the cause, the only cure is to stop asking,
  and then whatever a site's service worker fetches for its pages
  (ads and trackers too) would pass Shield unjudged. SKANPro is level
  with Edge on this page (DOM ready 1122 against 1056, Edge never in
  the fast group either), so nothing changes.
- Back: WebView2 never keeps a page in the back/forward cache. Its
  reasons: `BrowsingInstanceNotSwapped` on the same site,
  `BackForwardCacheDisabled` from another site (both in the engine
  alone, with or without a filter, and in SKANPro). Back reloads the page:
  13 to 21 ms for a small local page, 78 ms for one from another site.
  Edge 158 keeps it: Back in 7 to 9 ms, 28 ms from another site.
- With `--enable-features=BackForwardCache` (run 48429065906,
  `skanpro+x`), SKANPro keeps pages too: Back 5 ms on the same site,
  16 ms from GitHub (against 78), the page's `pageshow` with
  `persisted`. SKANPro's own state follows: the engine sends the
  navigation's start, load start and load end within 1 ms and no request
  for the document. Chromium's own limits apply as in Chrome: 6 pages
  (`BackForwardCacheSize` `cache_size`), 10 minutes, no-store pages 3.
- In that run `skanpro+x` looked 40 to 50 ms slower on forward loads
  (GitHub six times: first paint 414 against 358; YouTube 292 against
  244), one browser after the other on a busy runner. Run 48432825306
  interleaved them with `BackForwardCacheSize:cache_size/2`: no cost
  forward (warm rounds: load 741 and 716 ms against 832 and 720, first
  paint 264 in both; GitHub six times 412 against 418), Back on the same
  site 6-7 ms against 19-20 (Edge 9-10), from GitHub 87 against 182 by
  the script's clock; memory after the loads 664 and 668 MB against 725
  and 617 (Edge 888), four renderers against two. Shipped as D-201.
- What that costs the app's own state (found merging D-201, Windows run
  48450790003 at be4d6f6, its trace): on Back to a kept page the app hears
  `load-started` and `load-finished` 1.4 ms apart and no `doc-request`, so
  it starts the page afresh: Shield's count for it goes to 0 and its
  video sightings (D-120) are dropped, and nothing the page did while it
  loaded happens again (no request, no `loadedmetadata`, page.js's own
  once-only messages stay said). Only `pageshow` with `persisted` comes,
  in the page. D-096 sets the page left aside and gives it back on that.
- And what it costs the page's own words, the end of D-201 (Windows runs
  48458483490 at e029514 and 48463847565 at ded90e7, runtime 158): a page
  given back whole can no longer post to the browser. Its title changed
  on `pageshow` (`persisted`), so its scripts ran, but page.js's word
  `kept` never arrived, neither at once nor a second later, and a press
  in the page brought the window's `press` without page.js's `focus`
  (on every page loaded the usual way that message follows within 2 ms).
  ExecuteScript still reached such pages (D-200's pin-link.js). The
  WebView2 documentation says nothing of it; Chromium itself has to close
  and reopen what talks to a page across the cache, as it does for
  extensions' message ports
  (https://chromium.googlesource.com/chromium/src.git/+/HEAD/extensions/docs/back_forward_cache.md),
  so the embedder's own channel is likely left closed. WebKitGTK delivers
  such a page's words (Linux smoke test: `kept-heard 0 1 first given`).
  So the switch is off again on Windows (D-097).

## 20. The eyes' faces and every living logo: what they cost (D-150 to D-152, 2026-12-09, eyes thread)

### 20.1 Reading a mood from what is typed, in Rust
- `skanpro_core::mascot::mood_of`, release build, measured in its own
  test with `Instant` (this container, 2026-12-09): a short search with no
  mood ("thời tiết hà nội hôm nay") 3.6 µs, a short one with a mood ("chán
  quá đi") 1.5 µs, a 540-character text 132 µs (the text is cut at 512
  characters). The first version looked at the text once per face (about
  150 of them): 25 µs and 540 µs; the faces are now kept by their first
  sign and the text is looked at once.
- What it rides on: the answer to `newtab.query` the app sends anyway, so
  no message of its own; one `Option<&str>` more in that JSON.
- Vietnamese typed without marks is the common case (people type fast);
  marks typed as separate combining characters (U+0300 to U+036F, some
  keyboards) are compared as bare letters. Short marked words are
  ambiguous without their marks ("an" an toàn / ăn, "so" so sánh / sợ,
  "com" .com / cơm), so they match bare only when listed as safe (`~`).

### 20.2 The page side, measured in Chromium (Playwright + DevTools)
`tools/dev/eyes-cost.mjs` (new tab page, 1280 x 760, frames counted
through `requestAnimationFrame`, `Performance.getMetrics` script and task
time). The eyes before this work (1d93f67's pages) against these, two
runs each; the spread is the eyes' random blinks:

| | before | now |
|---|---|---|
| still, 12 s: frames a second | 3.5 to 4.8 | 3.7 to 7.8 |
| still: script ms a second | 0.70 to 1.10 | 0.64 to 1.67 |
| pointer moving, 3 s: frames a second | 100 | 100 |
| pointer moving: script ms a second | 18.7 to 20.6 | 19.2 to 23.0 |
| a face playing (crying, 3 s) | (none) | 60 frames, 15 to 17 ms/s |
| after the face, 6 s | (none) | 3.5 to 9.7 frames, 0.6 to 1.8 ms/s |
| page script memory | 1.62 to 1.65 MB | 1.17 to 1.30 MB |
| DOM nodes | 187 | 196 |

- About 0.2 ms of script a frame either way. What it took to get there:
  each drawn value is written only when it changed (a style write costs a
  style pass even unchanged), the reduce-motion query is made once (it was
  asked on every pointer move: as much time as the drawing), one timer
  while the pointer rests on the logo (it was set again on every move),
  one size read per move. The frames while still are blinks (every 2.6 to
  6.8 s, 10 to 20 frames each), and, after 12 s alone, now and then a look
  about.
- Nothing runs while nothing moves, while the page is out of sight, or
  with less motion or lively eyes off; a sleeping logo stops after its
  "z"s (30 s).

### 20.3 Tết by Vietnam's calendar
- The hat's Tết dates (2027 to 2036) are computed with Hồ Ngọc Đức's
  lunar calendar algorithm at UTC+7, the one Vietnam's calendars use
  (https://www.informatik.uni-leipzig.de/~duc/amlich/), and checked
  against UTC+8 (China): the same days except 2030, where Vietnam's first
  day is 2 February and China's 3 February (the new moon falls between
  the two midnights). 2027: 6 February, as Vietnamese calendars say
  (thuvienphapluat.vn, "Tết 2027 vào ngày nào").

## 21. Dragging tabs in the dock; the pins beside the address (D-160 to D-162, 2026-12-09, dock and pins thread)

### 21.1 Where a mouse release goes on Windows
- `SetCapture`: only the foreground window can capture the mouse; a
  background window that tries gets mouse messages only while the cursor
  is over its visible part, and even a captured mouse lets the person
  click another window
  (https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setcapture).
  winit captures on a button press. The floating dock is a layered window
  that never takes the focus (WS_EX_NOACTIVATE, D-064), so a press on it
  while another program is in front starts a drag whose release goes to
  whatever window is under the pointer when it comes up: a page (the
  engine's own process), the desktop. The shell then held a press with no
  release: the tile stayed on the pointer.
- `GetAsyncKeyState` says whether a button is down now, by the physical
  button, not the one it is mapped to (a left-handed swap, `SM_SWAPBUTTON`,
  has to be undone by the caller). It answers 0 when the desktop is not
  the active one, or the foreground thread is another process's and the
  desktop does not allow hooks or journal recording
  (https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getasynckeystate).
  On an ordinary desktop that is allowed; the 150 ms the app waits (D-162)
  also covers a real release still in the queue: the button state changes
  as the input is read, the message comes after.
- Input sent with `mouse_event`/`SendInput` (the smoke test's hands)
  changes the same button state, so the check sees the test's presses as a
  person's.

### 21.2 What the drags did, measured
- Linux (Xvfb, xdotool, real app): six drags back and forth all landed;
  none stuck. Nothing of the four faults of D-162 needs Windows except the
  lost release, but the tuck (D-070) needs a page that scrolls under the
  pointer, which the drags here did not do.
- The unit test that drags a tab two places right and back six times
  found the last fault itself: the tab never reached the last place
  (the clamped centre of the dragged tile equals the last tile's centre,
  and `<` never passes). Fixed by judging the pointer's place unclamped.
- Windows run 83 (the system's own mouse, 25 ms between moves): picking
  up the tab in front with a 16 px pull moved it one place right in one
  drag of three. Picked up, it folds from its chip (110 to 114 px) into a
  36 px tile and the pill closes up by half the difference; the place was
  judged against the pill's position on the way there, so for a frame or
  two the tab counted as about 37 px further right than it was drawn. The
  unit test `picking_up_the_tab_in_front_moves_it_nowhere` (eight moves
  before a frame comes, as a mouse sends them) fails without the fix.
- A tab takes the next place once its middle passes the middle of the
  tile there (strictly): letting go on that middle keeps the place before
  (run 83's test aimed there and stayed a place short).

### 21.3 How many pins fit
- A chip is 30 px with 2 px between (32 per pin). In a 1100 px window the
  stretch between the navigation pill and the resting address holds 7
  places (6 pins and "»", or 7 pins); pressed, the address grows to its
  wide size and 2 places remain (the newest pin and "»"). In a 760 px
  window 3 places at rest (2 pins and "»"). Snapshots
  `topbar-pins-pushed.png` and `topbar-pins-more.png` show both.

## 22. Flyouts instead of tabs; a switch inside a site's video player (D-170 to D-173, 2026-12-09)

### 22.1 What Edge does
- Edge opens downloads as a flyout under its toolbar button since 2021,
  Ctrl+J included; the full page is a link at its top
  ([Introducing the new downloads experience](https://techcommunity.microsoft.com/t5/articles/introducing-the-new-downloads-experience/m-p/2111551)).
  History became a hub of the same kind, with search, opened by Ctrl+H
  ([Improvements to history in Microsoft Edge](https://techcommunity.microsoft.com/discussions/edgeinsiderannouncements/improvements-to-history-in-microsoft-edge/1896552/replies/2262142)).
  Both go away on a press elsewhere. Chrome opens both as tabs.
- SKANPro's other pages stay tabs: settings, passwords, extensions and
  the task manager are places one works in, not a glance (Edge keeps them
  as tabs too). Favourites/bookmarks do not exist in SKANPro (pins,
  D-093, are the bar itself).

### 22.2 Light dismiss in the shell
- The panels live in a layered window of their own over the page
  (D-064). A press in the page goes to the engine's window, not ours, so
  the shell hears of it only as the window losing the keyboard. A panel
  opened by a key therefore takes the keyboard (`host.focus_shell`); a
  press in the page takes it back, `Focused(false)` comes, and the panel
  closes. Once it has closed by Escape or a press, the keyboard goes back
  to the page (`UiAction::FocusPage`). The handler that gives the page the
  keyboard when the window comes back to the front must not do so while a
  panel has it, or the panel's search box loses the keyboard at once.

### 22.3 The local day without time zone data
- `GetLocalTime` and `GetSystemTime` read at the same moment give the
  offset (rounded to 15 minutes, which every zone in use is a multiple
  of); `localtime_r`'s `tm_gmtoff` elsewhere. One offset for the whole
  list is wrong by an hour for a page seen before a summer time change
  within the last week, in its time only, not its day unless near
  midnight; left so.

### 22.4 YouTube's row of buttons
- The player is `#movie_player` (class `html5-video-player`); its bottom
  bar `.ytp-chrome-bottom` > `.ytp-chrome-controls` > `.ytp-right-controls`
  holds the buttons, each `.ytp-button`: subtitles
  (`.ytp-subtitles-button`), the settings wheel (`.ytp-settings-button`),
  theatre (`.ytp-size-button`), full screen (`.ytp-fullscreen-button`).
  The 2025 redesign kept these names and put the right-hand buttons in
  rounded groups; userscripts that add a button there insert it before or
  after one of these
  ([YouTube Fix Bottom Right Fullscreen Button after redesign 2025](https://greasyfork.org/scripts/553562-youtube-fix-bottom-right-fullscreen-button-after-redesign-2025/code),
  [YouTube Custom Speed Control Button](https://greasyfork.org/scripts/576018-youtube-custom-speed-control-button)).
  Not checked against the live site from here (youtube.com is not
  reachable from the build container): the Windows smoke test checks the
  switch on the test's own page, and the switch falls back to the glass
  button when the wheel is not found.
- YouTube's player plays or pauses on a click anywhere in it, and takes
  Space and K from the document: a control inside it must stop its own
  events (tested with such a listener in `tools/dev/mini-e2e`).
- The switch is copied in height from the wheel (`getComputedStyle`) and
  takes its `float`, so it sits in the row whether the row is a flex box
  (2025) or floats (before).

### 22.5 What a page can see of what page.js sends
- wry defines `window.ipc` as a frozen object whose `postMessage` calls
  `window.chrome.webview.postMessage(s)` (WebView2) or
  `window.webkit.messageHandlers.ipc.postMessage(s)` (WebKit) by name at
  each call (wry 0.58.2, `src/webview2/mod.rs` line 1002,
  `src/wkwebview/mod.rs` 725, `src/webkitgtk/mod.rs` 356). A page can
  assign its own function to `chrome.webview.postMessage` and so read
  every message page.js sends through `window.ipc`. Fine for hints; not
  for a key. page.js binds the engine's function when it starts (scripts
  added with `AddScriptToExecuteOnDocumentCreated` run before the page's
  own), and the mini-e2e test puts a sniffing function in the engine's
  place and checks the key never reaches it.

## 23. An extension of one's own: what the engine does with a folder, and how ids are made (D-180, 2026-12-09)

- `ICoreWebView2Profile7::AddBrowserExtension(folder)`: the folder is the
  top of an unpacked extension, with its `manifest.json`. "During
  installation, the content of the extension is not copied to the user
  data folder", and "changing the content of the extension will cause the
  extension to be removed from the installed profile". Adding from the
  same folder again reinstalls it; "when two extensions with the same Id
  are installed, only the later installed extension will be kept". A name
  starting with `_` is refused (`E_ACCESSDENIED`), a folder without a
  valid manifest gives `ERROR_FILE_NOT_FOUND`.
  Source: https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile7
  So a developer's folder cannot be given to the engine as it is (the next
  save would remove the extension): SKANPro copies it, and Reload copies
  it again.
- How Chromium names an extension: 32 letters `a` to `p`, the first 16
  bytes of a SHA-256, each half-byte a letter (`crx_file::id_util::GenerateId`,
  components/crx_file/id_util.cc). Of the manifest's `key` when it has
  one: base64 of the public key's DER bytes, PEM header lines allowed
  (`Extension::ParsePEMKeyBytes`, extensions/common/extension.cc); the
  bytes are hashed, not checked as a key. Without a key, an unpacked
  extension is named from its folder's path (`GenerateIdForPath`, the path
  lowercased on Windows): the copy's path would give a new id at every
  Reload, and with it the loss of what the extension saved. Hence the key
  SKANPro writes into the copy, made from the source folder's place
  (`ext::own::key_for_place`): a 294-byte SubjectPublicKeyInfo of an
  RSA-2048 key (modulus from SHA-256 in counter mode, top and low bits
  set, exponent 65537), so that any tool reading it finds a key of the
  usual shape. A store's package keeps its developer's key (D-079).
- Chrome 137 (2025) stopped honouring `--load-extension` in Chrome's own
  builds, because unwanted and malicious software used the flag to put
  extensions into people's browsers; developers use "Load unpacked" in
  developer mode or Chrome for Testing.
  Source: https://groups.google.com/a/chromium.org/g/chromium-extensions/c/1-g8EFx2BBY
  SKANPro has no such flag either: its own extensions come only through
  the extensions page, in developer mode, by the person's hand.
- The system's file dialog can be answered from outside, for a test: it
  is a `#32770` window of the program that showed it; the name goes into
  the Edit inside its field with id 1148 (WM_SETTEXT), and WM_COMMAND
  IDOK to the dialog does what its OK button does
  (`tools/ci/native.cs`: `DialogOf`, `Choose`, `Cancel`). What the folder
  dialog does with a whole path written in it is noted in the run's log.

## 24. Sending feedback without a secret in the program (D-190 to D-192, 2026-12-09)

- A public program cannot hold a GitHub token: anyone can read it out.
  So a relay that holds it is needed, or the person's own GitHub account.
- Cloudflare Workers, free plan: 10 ms of CPU a request (waiting on the
  network does not count), 100,000 requests a day; the relay parses only a
  small JSON and never decodes a picture, so it stays far under that.
  Sources: [Workers limits](https://developers.cloudflare.com/workers/platform/limits/),
  [pricing](https://developers.cloudflare.com/workers/platform/pricing/).
- The rate limit binding (`ratelimit`, a `namespace_id` and `simple:
  { limit, period }`, period 10 or 60 s) counts per key in the place the
  request arrives, which is enough to slow one sender down. Generally
  available since 2025-09.
  [Rate limit binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/).
- GitHub fills in the form for a new fine-grained token from the address:
  `github.com/settings/personal-access-tokens/new?name=&description=&expires_in=none&issues=write&contents=write`
  (the repository itself must still be picked by hand: "Only select
  repositories"). [Template URLs for fine-grained PATs](https://github.blog/changelog/2025-08-26-template-urls-for-fine-grained-pats-and-updated-permissions-ui),
  [managing your personal access tokens](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens).
- And the form for a new repository: `github.com/new?name=&owner=@me&visibility=private&description=`.
  [Pre-fill form fields when creating a new repo](https://github.blog/changelog/2023-04-27-pre-fill-form-fields-when-creating-a-new-repo).
  This session may not create a repository in his account (`user/repos`
  is refused for a repository outside its scope), so he made it from that
  link.
- An issue cannot take a picture through the API; the relay commits each
  picture with the Contents API and links it as
  `github.com/OWNER/REPO/blob/HEAD/PATH?raw=true`, which a private
  repository serves to whoever may read it (its owner).
- WebView2's `CapturePreview` gives the page in sight as a PNG (already
  used for Lens, section 14); WebKitGTK and WKWebView glue in SKANPro have
  none yet, so the offer is Windows only.
- Re-encoding with the `image` crate keeps none of a JPEG's EXIF or a
  PNG's text chunks: the corner relies on that (a test checks a JPEG with
  EXIF comes out without it).

