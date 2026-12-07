# Progress

The single place that says where the project stands. Update it in the same
change as the work it describes. Newest log entry first.

## Where things are
| Milestone | State |
|-----------|-------|
| M0 Research and project documents | done |
| M1 Shell and browsing on Windows (window, top bar, dock, tabs, internal pages, session) | in progress |
| M2 Shield (network blocking, scriptlets, YouTube, counter, settings, diagnostics) | not started (core proven in a spike) |
| M3 Lightness (tab sleep ladder, alpha presenter, measurements against Edge) | not started |
| M4 Mini player, downloads, history, settings polish | not started |
| M5 macOS port, packaging, the two deliverables | blocked on GitHub access for the macOS build |

## Waiting on the owner
- Connect GitHub and allow a private repository, so macOS builds can run on a
  hosted macOS runner (D-008).
- Later: where Shield data updates are hosted, and code signing (unsigned
  builds trigger SmartScreen and Gatekeeper warnings).

## Where the code lives
- Working copy: cloud container, `/home/claude/skanpro` (lost after 30 days
  of inactivity, so it is mirrored).
- Mirror for other sessions: `/mnt/project-files/skanpro/` (source tarball
  and deliverables).
- Owner's PC: `E:\Tạo Web SKANPro` (source and builds are copied there).

## Log
### 2026-12-07
- Owner chose the system WebView engine (D-001) and sent the six-point brief
  (SPEC.md).
- Researched wry, WebView2, WKWebView, adblock-rust, uBlock Origin's YouTube
  rules. Proved the ad-blocking core in a spike: uBO lists + generated uBO
  scriptlets through adblock-rust remove ad payloads from YouTube-shaped
  responses in real Chromium (RESEARCH.md sections 3 and 4).
- Wrote SPEC, the design document, DECISIONS, RESEARCH, UI, TESTING.
- Created the Cargo workspace (four crates) and a first window + child
  webview spike to prove the toolchain for Linux and Windows.

## Known issues and debts
(none recorded yet)

## Next steps
1. `skanpro-core`: settings, i18n, omnibox, tab strip, dock layout, springs.
2. `skanpro-ui`: theme, text, icons, top bar, dock, text field, snapshots.
3. `skanpro`: event loop, tabs as child webviews, internal pages, session.
4. First Windows build onto the owner's PC and a real-world check.
