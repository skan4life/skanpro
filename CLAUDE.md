# SKANPro — project context for Claude

SKANPro is a desktop **web browser** (Windows 11 + macOS) written in **Rust**.
Owner: Le Minh Duy (writes Vietnamese; reply to them in Vietnamese, keep code/comments/identifiers in English).

Read these before changing anything, in this order:

1. `docs/SPEC.md` — what the owner asked for (verbatim) and the acceptance criteria.
2. `docs/superpowers/specs/2026-12-07-skanpro-browser-design.md` — the design and why.
3. `docs/DECISIONS.md` — decision log (append, never rewrite history).
4. `docs/PROGRESS.md` — where the work stands, what is next, known issues. **Update it at the end of every work session.**
5. `docs/RESEARCH.md` — verified technical facts with sources (APIs, pitfalls).
6. `docs/UI.md` — design language and dock geometry.
7. `docs/TESTING.md` — how to build, run and test on each platform.

## Non-negotiables (from the owner)

- Rust. Fast, minimal RAM/CPU. No background services. **No AI features of any kind.**
- UI: bouncy, a little glass, simple, uncluttered, one clear focal point, must not look "AI-generated".
- Tabs live in a **bottom dock** (macOS-dock-like "hotbar"), not at the top. Size adjustable in settings; tabs auto-shrink to fit.
- Default search engine: Google.
- Source strings in English, shipped default UI language **Vietnamese**; everything translatable (`assets/locales/*.json`).
- Built-in ad blocker ("Shield") that is fast, shows a blocked counter, has clear settings, logs its own failures, and handles **YouTube** well.
- Video mini-player (picture-in-picture) that keeps playing while the user switches tabs.
- Deliverables: one Windows build and one macOS build.

## Layout

```
crates/skanpro-core    platform-independent logic (settings, i18n, omnibox, tabs, dock layout, springs, history, session, the eyes' moods)
crates/skanpro-shield  ad-block engine wrapper (adblock-rust), list updates, YouTube guard, stats, diagnostics
crates/skanpro-ui      shell rendering (tiny-skia + cosmic-text), widgets, theme, icons; renders offscreen for tests
crates/skanpro         the app: winit event loop, wry webviews, platform glue, IPC, internal pages
assets/                internal pages (HTML/CSS/JS), locales, icons
tools/                 build-time scripts (shield resource generator, packaging)
docs/                  everything above
```

## Rules of the road

- Never block the main thread: WebView2 delivers every network request to it (`WebResourceRequested`).
- All content coming from a web page (IPC messages, titles, URLs) is untrusted. Privileged IPC only for `skanpro://` pages.
- GPL-licensed data (uBlock Origin scriptlets, filter lists) is **downloaded/packaged as separate data**, never compiled into the binary.
- Every user-visible string goes through i18n. Add the key to `en.json` and `vi.json` together.
- Prefer deleting code over adding settings. Simple beats configurable.
- Run `cargo test --workspace` and `cargo clippy --workspace` before calling anything done; re-render the UI snapshots when touching `skanpro-ui`.
