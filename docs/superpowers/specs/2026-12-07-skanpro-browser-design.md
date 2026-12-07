# SKANPro browser — design

Date: 2026-12-07 · Status: working design (owner delegated the "how"; every choice below is Claude's call unless marked **owner**).

## 1. Intent

A browser for people tired of heavy, noisy browsers: opens instantly, stays out of the way, costs little RAM/CPU,
blocks ads (YouTube included) out of the box, and has one distinctive piece of UI — tabs in a bouncy bottom dock.
No AI, no feeds, no services. Vietnamese by default. (**owner**)

## 2. Approaches considered

### 2.1 Rendering engine (owner continued on the basis of A)

| | A. System WebView via `wry` | B. Embedded Chromium (CEF) | C. Servo |
|---|---|---|---|
| Size | ~10 MB app | 150 MB+ | ~60 MB |
| Web compat | Edge-level on Windows (WebView2), Safari-level on macOS (WKWebView) | Chrome-level everywhere | Many big sites still break (0.8, Oct 2026) |
| Security updates | Microsoft/Apple patch the engine | We must ship every Chromium patch | Small team |
| Effort | Lowest | High | High, risky |

**Picked A.** It is the only option that matches "nhẹ, nhanh" and ships soon. The engine sits behind a `WebEngine`
boundary in `crates/skanpro` so B can replace it later without touching the shell.

### 2.2 Shell UI (top bar + dock)

| | 1. Drawn natively in Rust (tiny-skia + cosmic-text, CPU) | 2. HTML/CSS in an extra WebView | 3. GPU toolkit (egui/iced/gpui) |
|---|---|---|---|
| Extra RAM | ~10 MB | +35–60 MB (one more renderer process) | +40–100 MB (GPU context/driver) |
| First paint | tens of ms, before the engine starts | after WebView init (~0.3 s cold) | 100 ms+ (GPU init) |
| Native window behaviour (snap, resize, drag) | exact, we own hit-testing | awkward (webview covers the edges) | ok |
| Polish effort | high (we draw everything) | low | medium |
| Text input / IME / a11y | we implement | free | partly |

**Picked 1.** It is the lightest and the only one that shows chrome before the engine is up, which is the
whole point of the product. Cost accepted: we hand-build a small widget set (buttons, one text field, the dock)
and accessibility comes later. Heavy screens (settings, history, downloads, new tab) are **internal HTML pages**
rendered by the content engine, so we do not hand-draw forms.

### 2.3 Ad blocking

| | a. `adblock-rust` engine in-process + uBO lists | b. Bundle uBlock Origin Lite as a WebView2 extension | c. Own rule engine |
|---|---|---|---|
| Cross-platform | yes (macOS via content rule lists) | Windows only | yes |
| YouTube | uBO's live rules via a scriptlet runtime | uBOL lags uBO on YouTube (no remote rules in MV3) | we would chase YouTube alone |
| Counter/settings in our UI | native | hard (extension ↔ host) | native |

**Picked a.** Verified in a spike (see RESEARCH §4): 170k rules compile in ~120 ms, deserialize from cache in ~8 ms,
and the engine-assembled uBO scriptlets strip `adPlacements/adSlots/playerAds` from fetch/XHR/JSON.parse in Chromium.

## 3. Architecture

```
┌──────────────────────────── skanpro (bin) ─────────────────────────────┐
│ winit event loop (main thread)                                          │
│  ├─ Shell: skanpro-ui renders TopBar + Dock into pixmaps → Presenter    │
│  ├─ TabManager: one wry WebView per live tab (child of the window)      │
│  ├─ Shield runtime: adblock engine + per-tab state (main thread)        │
│  ├─ IPC router: page ⇄ shell messages (JSON), privilege by origin       │
│  ├─ Internal pages: skanpro://localhost/* served from embedded assets   │
│  └─ Platform glue: windows.rs (WebView2 COM, frame), macos.rs, linux.rs │
│ background threads: list download/compile, favicons, history writes     │
└──────────────────────────────────────────────────────────────────────────┘
      ▲ skanpro-core (settings, i18n, omnibox, tabs, dock layout, springs, history, session)
      ▲ skanpro-shield (engine wrapper, lists, YouTube guard, stats, diagnostics)
      ▲ skanpro-ui (theme, text, icons, widgets, offscreen-testable)
```

- **One window, three bands**: top bar (40 px), content (webview of the active tab), dock strip (44–76 px).
  Nothing we draw overlaps the webview, so no z-order tricks. Menus are native OS menus (`muda`).
- **Threading**: all state lives on the main thread. wry/WebView2 callbacks never touch `App` directly; they post
  `UserEvent`s through the `EventLoopProxy`. Only synchronous decisions (block request? allow navigation?) read
  shared `Rc` state.
- **Animation**: springs in `skanpro-core::spring`; while any spring is active the loop wakes every frame,
  otherwise it sleeps (`ControlFlow::Wait`) → idle CPU 0 %.
- **Presenting**: `Presenter` trait. v1 uses `softbuffer` on all platforms (opaque). Windows later gets a GDI
  strip presenter with per-pixel alpha so Mica shows through (glass); macOS gets CALayer strips.

## 4. Shell design (see `docs/UI.md` for geometry and visual language)

- **Top bar**: back / forward / reload, centered address pill, Shield button with blocked count, menu, window
  controls (Windows) or traffic-light inset (macOS). Doubles as the title bar (custom `WM_NCHITTEST` on Windows).
- **Dock**: centered pill at the bottom. Each tab is a tile with its favicon; the active tab is a wider chip
  with the title; hovering a tile springs it up and expands it to show its title ("fisheye chips"). "+" tile opens
  a tab. Tiles shrink as tabs are added (down to a minimum), then the dock scrolls. Drag to reorder.
- **Address field**: native-drawn text field with selection, clipboard, IME, inline autocomplete from history.
- **Shortcuts**: one `Command` table; sources are winit keys (shell focused), WebView2 `AcceleratorKeyPressed`
  (page focused, Windows), and the macOS menu bar.
- **Fullscreen video**: WebView2 `ContainsFullScreenElementChanged` → hide bands, window fullscreen.

## 5. Tabs and memory

- Webviews are created lazily: a restored session only loads the active tab.
- Sleep ladder for background tabs (exempt: playing audio, mini player, pinned by user rule):
  1. hidden → after 30 s: WebView2 `MemoryUsageTargetLevel = Low`;
  2. after 5 min: `TrySuspend` (0 % CPU);
  3. after 30 min or under memory pressure: discard the webview, keep URL/title/icon; reload on click.
- All tabs share one WebView2 environment (one browser process, one GPU process).
- Browser args tuned for less background work (see RESEARCH §2).

## 6. Shield (ad blocker)

**Data**: filter lists (uBlock filters ×5, EasyList, EasyPrivacy, Peter Lowe, ABPVN on by default) fetched from
their official mirrors; uBO scriptlet + redirect resources packed by `tools/shield-pack` into `resources.json`.
GPL data is a separate downloadable pack, never linked into the binary. uBO's own lists get the "trusted"
permission (needed for `trusted-*` scriptlets, exactly like uBO).

**Engine**: `adblock-rust` 0.13 on the main thread. Lists compile on a worker thread → serialized blob cached on
disk → main thread deserializes (~8 ms). Until the first compile finishes (first run only) a tiny built-in
baseline list is active.

**Network layer**
- Windows: `AddWebResourceRequestedFilterWithRequestSourceKinds("*")` + `WebResourceRequested` → engine check →
  empty 403 response for blocks, redirect-resource body for `$redirect` rules. Counter increments per tab.
- macOS: lists converted with adblock-rust `content-blocking` to `WKContentRuleList`s (native, zero IPC). Blocked
  count is estimated from failed loads re-checked against the engine.

**Page layer (scriptlets + cosmetic)**
- At `NavigationStarting` the shell asks the engine for the target site's script (`url_cosmetic_resources`),
  unioned over known sibling hostnames of the same registrable domain, and (re)registers it with
  `AddScriptToExecuteOnDocumentCreated` so it runs before any page script in every frame.
- Hide selectors go in an adopted stylesheet. Generic cosmetic rules: a throttled observer reports new
  classes/ids over IPC; the engine answers with selectors.
- A small always-registered, host-gated **YouTube guard** (our own code) is the fallback: if an ad still starts
  (`.ad-showing`) it mutes, seeks to the end, clicks skip, and reports a *slip*.

**Self-healing + diagnostics** (owner's "tự thu thập lỗi"): every slip, scriptlet exception, list download
failure and per-site "something broke" report is appended to a local `shield-log.jsonl` (no browsing history
beyond the hostname, never uploaded automatically). A slip triggers an immediate quick-fixes refresh.
The Shield page shows the log and has an "export report" button.

**Update pipeline**: lists every 6 h (quick-fixes) / 24 h (others) with ETag; resource pack from the project's
update endpoint once hosting exists (see §11).

**UI**: toolbar shield with per-page count; native menu for "pause on this site"; `skanpro://shield` page with
totals, per-list toggles, update now, allowlist, log.

## 7. YouTube specifics

- Primary: uBO quick-fixes rules (request rewriting + response pruning) through the scriptlet runtime.
- Fallback: YouTube guard skip logic; anti-adblock popup removal via cosmetic rules.
- Never touch the stream itself; no proxying; no experimental flags by default.
- Background playback: a tab that is audible is never slept.

## 8. Mini player (PiP)

Try in order: (1) the engine's native Picture-in-Picture (`requestPictureInPicture`, WebKit presentation mode);
(2) our own pop-out: reparent the tab's webview into a small always-on-top window and make the main `<video>`
fill it; the tab shows a "playing in mini player" placeholder. (2) is engine-independent and needs no user
gesture, so it also powers "auto mini player when I switch tabs" (setting).

## 9. i18n, settings, storage

- `assets/locales/en.json` is the source of truth; `vi.json` is the default locale. Shell and pages use the same keys.
- `settings.json`, `session.json`, `history` (append-only store), `bookmarks.json`, `shield/` under the OS app-data dir
  (`%APPDATA%\SKANPro`, `~/Library/Application Support/SKANPro`). A `portable` marker next to the exe keeps data beside it.
- WebView profile in `<data>/webview`. Private window = separate in-memory profile.

## 10. Security model

- Web content is untrusted: IPC from content pages can only report (titles, classes for cosmetic lookup, slips).
- Privileged IPC (settings, history, shield control) requires both the message source URL and the tab's committed
  URL to be `skanpro://localhost`. Internal pages send `frame-ancestors 'none'` and are refused to cross-site fetchers.
- Internal origin uses the `.localhost` workaround host on Windows so nothing can leave the machine.
- No remote code is executed in the shell. Shield scripts run only inside page contexts.

## 11. Open items that need the owner

1. **GitHub** is not connected, so macOS builds (which need a Mac runner) cannot be produced yet.
2. **Hosting for Shield resource packs / app updates** (GitHub Releases or the owner's Cloudflare) — later.
3. **Code signing** (Windows certificate, Apple Developer ID) — optional, removes OS warnings.

## 12. Testing strategy

- Unit tests: core logic (omnibox, dock layout, springs, settings, i18n completeness), shield wrapper.
- UI snapshots: `skanpro-ui` renders states to PNG; reviewed visually and diffed.
- Shield e2e: headless Chromium page simulating YouTube player responses with the engine-generated script.
- App smoke: Linux/X11 build under Xvfb (WebKitGTK ≈ WKWebView) for flows; Windows build on the owner's PC
  via remote control of the desktop; macOS via CI self-test + screenshot.

## 13. Milestones

M0 research + docs · M1 shell + browsing on Windows · M2 Shield + YouTube · M3 lightness (sleep ladder, GDI
presenter, measurements) · M4 mini player, downloads, history, settings polish · M5 macOS + packaging.
