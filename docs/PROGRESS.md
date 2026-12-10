# Progress

The single place that says where the project stands. Update it in the same
change as the work it describes. Newest log entry first.

## Where things are
| Milestone | State |
|-----------|-------|
| M0 Research and project documents | done |
| M1 Shell and browsing (window, top bar, dock, tabs, internal pages, session) | works on Linux and on real Windows, the menus (main, tab, shield) and the tabs that open behind a page (D-062) included: 202 of 202 checks passed in run 17. Since D-089 SKANPro draws every menu itself, a page's right-click menu too, with Google Lens on pictures and videos (run 42: menus work; Google answered the form with 403, so since D-091 the browser posts it itself, not yet run). A page's size with Ctrl and the wheel, shown in the address field and kept per site (D-090, not yet run on Windows); macOS glue compiles but has never run, and has no menus |
| M2 Shield (network blocking, scriptlets, YouTube, counter, settings, diagnostics) | works on real Windows, on the test machine and on the owner's own computer, VnExpress and YouTube included. It answers YouTube's question about cookies by itself (D-057), and YouTube's video starts by itself (D-058, 25 of 25 starts on the owner's computer). The video that stood at 0:00 for up to 17 s there has data after 1 to 3 s in the build of run 16 (D-061; 12 of 12 starts on the owner's computer). On macOS nothing is judged yet |
| M3 Lightness (tab sleep ladder, alpha presenter, measurements against Edge) | started: a view out of sight asks the engine for a low memory target, tabs out of sight for 30 minutes sleep (D-066), a tab out of sight for 5 seconds that keeps the processor busy naps (the engine freezes its page) and is woken before it is wanted, by the pointer on its tile or Ctrl going down (D-086, since 0.4.6; before, 5 minutes as Chrome does, D-077): with three busy pages among nine tabs out of sight the engine's processor time fell from about 8 s to under 0.2 s in 10 s, coming back 33 to 60 ms with nothing loaded again. Quiet pages stay awake: napping them only pages memory out (RESEARCH.md 13.5). Downloads in parts were measured and not turned on (D-087). The task manager page shows what each part costs by tab. Measured beside Edge, Chrome and Servo on one machine (RESEARCH.md 11): idle 70 MB against Edge 314 and Chrome 141; five tabs 310 against 964 and 892. A YouTube video playing (RESEARCH.md 11.2): SKANPro 365 MB against Edge 373, the video's renderer the same as the engine's alone and Edge's, no frame dropped anywhere; SKANPro's own process was 20 MB of it, and keeps only the pictures that show since D-083 (about 8 MB less on a maximised full-HD window). The owner keeps WebView2 (D-075). Since 0.4.5 YouTube is told of AV1 only where the graphics card decodes it, so that it sends VP9 or H.264, which his card decodes (D-084; on the test machine YouTube sent VP9 to every browser, so its effect is not measured there), and the shell's frames begin on the screen's refresh, up to 500 Hz (D-085: 710 of 710 frames on time against 11 late of 699 by the old timer, RESEARCH.md 12.4). Not started: Mica |
| M4 Mini player, downloads, history, favicons, settings polish | done on Windows: the mini player (D-063) with a button on the video and no automatic pop-out by default (D-071), downloads with a button, a panel and a page (D-073), history, settings, task manager and the new tab page made again (D-072), incognito windows (D-074), Chrome's shortcuts, site icons in the dock (D-064), YouTube dislikes (D-068), extensions from the Chrome Web Store and Edge Add-ons (D-079, released as 0.4.1). Themes (ask 12): a theme colour that tints the bars and our pages, and a picture behind the new tab page, Bing's of the day or one's own (D-081, released as 0.4.2); themes from the Chrome Web Store, their colours on the bars and their picture on the new tab page (D-082, released as 0.4.3) |
| M5 Packaging and the two deliverables | Windows: SKANPro-Setup.exe installs into the drive and folder the person picks, and SKANPro updates itself with one click from the public repository `skan4life/skanpro-releases` (D-078); version 0.4.8 is out. macOS: not started |

## Waiting on the owner
- 0.4.8 went out on 2026-12-10 about 05:45 Berlin: Windows run
  48469401005's build (5a8352a, 589 of 589 checks, no script error, no
  engine process failed), all of his batch 2 of 2026-12-09 23:40 merged;
  `releases/0.4.8/` of the releases repository (commit 4c6ff02), the
  feed read back from GitHub's file server and checked against the key in
  `update.rs` (sha256 a28e0b41..., 14 937 683 bytes). A copy: project
  files `preview/0.4.8/`. His try of it is open. Instant Back (D-201) is
  not in it: WebView2 cuts a page it gives back whole off from the
  browser (D-097).
- 0.4.7 went out on 2026-12-09 about 21:00 Berlin: run 44's build
  (48384704664 at c5fefc6, 499 of 499 checks, Lens included), all six
  threads' work of his 18 asks merged; `releases/0.4.7/` of the releases
  repository (commit 2206312), the feed read back from GitHub's file
  server and checked against the key in `update.rs` (sha256
  6d018d19..., 14 469 212 bytes). A copy: project files
  `preview/0.4.7/`. His try of it is open.
- The code repository is public since 2026-12-09 20:20 Berlin, his choice
  (GitHub had refused run 44 at 19:49 once the month's included 12 USD of
  Actions was used up; standard runners are free for public
  repositories). He means to make it private again once he is happy with
  SKANPro; then Actions draws from the 12 USD a month again (Windows
  0.010 USD a minute, about 0.3 USD a run).
- 0.4.6 went out on 2026-12-09 about 15:01 Berlin: run 41's build
  (19a46b7, 371 of 372 checks; the one failure the test's own readout,
  Ctrl+9 being the last tab, put right after), `releases/0.4.6/` of the
  releases repository (commit 1f92c95), the feed read back from GitHub's
  file server and checked against the key in `update.rs` (sha256
  15f03a93..., 12 285 793 bytes). A copy: project files `preview/0.4.6/`.
  It answers his ask of 11:35 (tabs asleep within seconds that come back
  with no lag, faster downloads; 11:58: leave what cannot be done right):
  D-086 busy tabs nap after 5 s and wake ahead; D-087 downloads in parts
  measured and not turned on. His word on how switching tabs feels on his
  PC is open.
- 0.4.5 went out on 2026-12-09 about 10:21 Berlin: run 37's build
  (ec59c89, 357 of 357 checks), `releases/0.4.5/` of the releases
  repository (commit 74e0de7), the feed read back from GitHub's file
  server and checked against the key in `update.rs` (sha256 ffb72c6c...,
  12 263 839 bytes). A copy: project files `preview/0.4.5/`. It answers
  the plan he pasted that morning (RESEARCH.md 12; the report to him is a
  Claude Doc): D-084 (YouTube's codec) and D-085 (frames on the screen's
  refresh). Asked of him: Stats for nerds on a YouTube video in SKANPro
  and in Edge (Codecs: av01 is the processor, vp09 or avc1 the graphics
  card), which says whether D-084 changes anything on his PC.
- 0.4.4 (SKANPro's own memory, D-083) went out on 2026-12-09 about 09:00
  Berlin: run 34's build (fe4eaf6, 352 of 352 checks),
  `releases/0.4.4/` of the releases repository, the feed checked from
  GitHub's file server against the key in `update.rs`. A copy: project
  files `preview/0.4.4/`. With it the last open part of his 14 asks
  after preview 3 is done: on a YouTube video SKANPro's renderer is the
  engine's alone and Edge's, with no frame dropped, SKANPro in all uses
  less than Edge, and SKANPro's own process went from 20.2 to 17.4 MB on
  the test machine's window (about 7 MB more on his maximised full-HD
  window, by its size).
- 0.4.3 (Chrome Web Store themes, D-082) went out on 2026-12-09 07:43
  Berlin: run 33's build (6c16cb5, 352 of 352 checks),
  `releases/0.4.3/` of the releases repository (commit 85918ea), the feed
  checked from GitHub's file server against the key in `update.rs`
  (sha256 dec8afb7..., 12 256 605 bytes). A copy: project files
  `preview/0.4.3/`. With it his ask 12 (themes) is done. Of his 14 asks
  after preview 3, one part stays open: SKANPro's own share of memory on
  YouTube (asks 4 and 5, next step 4).
- 0.4.2 (themes, first half: the theme colour on the bars and pages, the
  new tab page's picture) went out on 2026-12-09 06:22 Berlin: run 31's
  build (83617ef, 337 of 337 checks), `releases/0.4.2/` of the releases
  repository (commit 818c12a), the feed checked from GitHub's file server.
  A copy: project files `preview/0.4.2/`. He was told that Chrome Web
  Store themes come in 0.4.3.
- 0.4.1 (extensions) went out on 2026-12-09 05:50 Berlin: run 30's build
  (4df6dc9, 332 of 332 checks), `releases/0.4.1/` of the releases
  repository (commit df99ba6), the feed checked from GitHub's file server
  against the key in `update.rs`. His installed 0.4.0 shows the update
  button within the hour. A copy: project files `preview/0.4.1/`.
- Preview 4 went out on 2026-12-09 about 03:30 Berlin as SKANPro 0.4.0:
  run 28's build (f597ad1, 285 of 285 checks), published as
  `releases/0.4.0/` of `skan4life/skanpro-releases` (commit 9fd4518; the
  README links the download), with `latest.json` signed by the update key.
  The feed and the installer were read back from GitHub's file server and
  checked against the key built into the program. A copy is in the
  project files (`preview/0.4.0/SKANPro-Setup.exe`, sha256 57f5484a...).
  Asked of him: install it into the folder he wants. From the next
  release on he gets the update button. His 14 asks after preview 3: all
  built except extensions (8) and themes (12).
- A third preview went to him on 2026-12-08 after run 22 (commit a58727b,
  `preview/SKANPro-ban-thu-3-windows.zip`, folder `SKANPro-ban-thu-3/`):
  his feedback on preview 2 built in (D-063 to D-068). Asked of him:
  several YouTube videos in a row (does the notice of interruptions or an
  ad still show), the mini player, Google sign-in and UniKey.
- A first preview went to the owner on 2026-12-08: run 13's build as a
  zip (the exe, `shield\`, an empty file `portable` so that all data stays
  beside the program, a guide in Vietnamese). It has no menus yet. Asked
  of them, because no test machine can: real YouTube with their own
  account, Google sign-in, Vietnamese typing (Telex, Unikey), and how the
  browser looks on their screen.
- A second preview went to them the same day, after round 7: run 16's
  build (commit ef328fd) packed the same way, with the three menus, the
  video that starts by itself, the answer to YouTube's question and
  D-061. Its guide names the switch for that answer in Shield's settings
  and asks them to keep the folder on drive C:
  (`preview/SKANPro-ban-thu-2-windows.zip` in the project files; a copy
  lies in `_pctest` on their computer).
- The same day the owner offered their Windows PC for testing. Seven
  rounds were run there (RESEARCH.md 10; how, in TESTING.md). What only
  he can try is still open: Google sign-in inside the browser, and typing
  Vietnamese with UniKey in the address bar.
- He decided one thing himself: YouTube's question about cookies is
  answered with "Accept all", without a click (D-057). He has been told
  what round 5 showed (the video starts by itself, Shield answered the
  question 19 times without a hang, no advertisement with Shield on),
  that a video waited 9 to 17 s at its start, and with the second
  preview that it has data after 1 to 3 s now (round 7). The switch for
  the answer in Shield's settings is named in the second preview's guide.
- His to decide, when asked: whether uBlock's people are told that their
  rule against the wait comes into the page too late on a fast connection
  (D-061). It is a message to the outside.
- Later: where Shield data updates are hosted if the public mirrors ever
  refuse us, and code signing (unsigned builds trigger SmartScreen and
  Gatekeeper warnings).

## Where the code lives
- GitHub: `skan4life/skanpro` (private), branch `main`. Build results are on
  the orphan branches `dist-windows` and `dist-macos` (TESTING.md); each
  run overwrites the one before.
- Working copy: cloud container, `/home/claude/skanpro` (lost after 30 days
  of inactivity; clone from GitHub again).
- Mirror for other sessions: `/mnt/project-files/skanpro/` (source tarball,
  docs and deliverables; `tools/sync.sh`).
- Owner's PC: `E:\Tạo Web SKANPro` (source and builds are copied there).

## What the app does today
The shell (M1):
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
  knows which: a new tab starts in the address bar and hands it to its
  page's own search box once the page is there (D-130), a click in the
  page or Enter or Esc hands it to the page, Ctrl+L takes it back.
- New tab page (starter tiles, most visited sites once there is history)
  and settings page, served from the binary. Settings apply at once: dock
  size, compact dock, theme, reduced motion, language, search engine,
  restore session, and Shield's (below).
- Links with `target=_blank` and `window.open` become tabs, with their
  opener (D-025); a window nobody clicked for is refused. `window.close()`
  closes the tab. Web pages can neither navigate to nor open `skanpro://`
  pages.
- A link clicked with the middle button or with Ctrl opens its tab
  behind the page, in the order the links were clicked; Shift with either
  brings the tab to the front (D-062). On real Windows for every link, a
  plain one included (run 17); on Linux for links that ask for a tab of
  their own.
- A page can fill the screen (video fullscreen); Esc gives the window back.
- Session and window geometry saved (2 s debounce) and restored.
- Shortcuts (`crates/skanpro/src/keys.rs`), also while a page has the
  keyboard: new/close/reopen tab, next/previous tab, tab 1-9, focus
  address, reload, stop, back/forward, devtools, settings. History,
  downloads and mini player are in the table but have nothing behind them
  yet.
- Three menus, the system's own (D-056, UI.md): behind the menu button,
  on a tab by a right click, and behind the shield, where the count for
  the page stands and the site in front can be paused. Linux and Windows;
  macOS has none.
- Sound: a page has to wait for a click before it plays aloud, the
  engine's own rule. On Windows the browser names YouTube to the engine
  as a site that may start by itself (D-058), and it does: the video
  began by itself in all 25 followed starts on the owner's computer
  (D-060).
- A tab whose journey ends on no new page (an address that is a file to
  keep) stays on its page, under its name and with its count.
- The accent colour is the system's (D-032).
- Windows: the exe has our icon, a manifest and version information
  (D-048, D-049). One SKANPro per profile: a second start hands its
  addresses to the browser that runs, or brings that browser to the
  front, and leaves at once (D-050).
- `--trace FILE` (D-031) for start-up numbers and for the smoke tests.

Shield (M2), on by default:
- Thirteen filter lists in six groups; nine are on from the start: ads,
  trackers, harmful sites, Vietnamese sites (D-037). A seventh switch,
  on from the start, uses a part of a tenth list: the rules that answer
  YouTube's question about cookies with "Accept all" (D-057). They ship beside the
  program as a data pack with uBlock Origin's scriptlets (D-038), so a
  fresh install blocks from its first page, and they are kept fresh over
  the network, each list at its own rhythm (D-041).
- The engine (Brave's adblock-rust) is built on a thread of its own at
  every start, in 0.15 to 0.3 s on the CI's Windows machine, while the
  window comes up (D-040).
- Windows: everything a page loads is judged, its frames and its workers
  included, and what a site's service worker fetches (D-043, D-054).
  Blocked is a 403 made on the spot or the stand-in a list names.
- Inside pages one script per site hides what the lists name, runs the
  scriptlets before the page's own scripts, and on YouTube watches for an
  advertisement that got through and skips it (D-042, RESEARCH.md 4).
- YouTube holds a video back at its start where its advertisements are
  not shown. The lists' rule against that often comes into the page a
  tenth of a second too late to hear the order; Shield listens from the
  start and says the order once more when the rule is there (D-061).
  The build of run 16 carries it; tried on the owner's computer (round
  7).
- The count of what was kept out stands beside the shield in the top bar,
  per tab, and the settings page has the total since a date.
- Settings page: Shield on or off, the YouTube guard, the six groups and
  "YouTube's cookie question", the paused sites, "update now" with the time of the last check, and the
  problem log (D-044, D-045). The site in front is paused from the
  shield's menu.
- Shield writes down what went wrong, on this computer only: an
  advertisement that got through, a video that stayed held back at its
  start (D-061), a list that could not be fetched, a script that failed,
  a site's service worker that hung (D-045, D-052).
- Linux (development only): the same inside pages, but nothing a page
  loads is judged, because WebKitGTK does not show it to the application.
  macOS: not done, see "Known limits".

Tests: 175 unit and snapshot tests (61 app, 60 core, 38 Shield, 16 UI), a
Linux smoke test of 75 checks, 46 checks of Shield's page script in a real
Chromium (`tools/dev/shield-e2e.sh`), and the Windows smoke test on CI
(TESTING.md): 202 checks in its last run (run 17, 48064389256, commit
c40bbc2), all of them passed, as in run 16 before it.

## Measured on real Windows
GitHub's hosted runner: Windows Server 2025, 4 virtual cores, no GPU,
WebView2 158.0.4370.45. Run 47985837391 (commit ca58e26), times in
milliseconds since Windows created the process. See RESEARCH.md 8 and 9.

| | first start of a fresh machine | five later starts, the middle one |
|---|---|---|
| window on screen, chrome painted | 124 | 71 |
| first page view made (the engine starts here) | 2014 | 544 |
| first page loaded | 2113 (new tab page) | 689 (a local test page) |

A second start that hands over an address is gone after 16 to 17 ms, one
that brings the minimised browser back after 54 ms.

Memory, private bytes of all processes together:

| | all | `skanpro.exe` alone (working set) |
|---|---|---|
| new tab page only | 108 MB in 7 processes | 17 MB (42 MB) |
| one small page | 112 MB | 18 MB (44 MB) |
| a YouTube video playing | 493 MB in 8 processes, 373 MB of it the page's own process | 23 MB (51 MB) |

`skanpro.exe` was 8 MB private before Shield; the difference is most
likely the filter engine with its nine lists (not measured apart). Edge on
the same machine has not been measured yet (M3).

Shield there: a script for a site is confirmed by the engine 8 to 9 ms
after it is handed over in a tab that has shown a page, 35 to 54 ms for
the first page after a start. On the real sites of that run: VnExpress 20
requests kept out, YouTube's front page 4, a video page 11 at first and 17
after 25 seconds, the video playing, no advertisement seen by the guard,
Shield's log empty. (The runner is a signed-out machine in a data centre:
what YouTube serves the owner at home may differ.)

### On a person's own computer
The owner's, 2026-12-08 (RESEARCH.md 10 has the rest): the window is on
the screen after 68 to 82 ms and the new tab page loaded after about 0.52
s. A new profile on a hard disk makes its first page wait 1 to 4 s (the
engine sets the profile up); on an SSD 14 ms. One YouTube video: 576 MB
in 9 processes, the same video in Edge 685 MB in 10. With Shield on,
YouTube's player is told of no advertisement at all, and none showed.
With the cookies accepted, the video itself waited 12.5 to 17.1 s at its
start in 6 of 6 starts of build d2df65d; with YouTube's order said once
more to uBlock's rule by the trial script it had data after 0.9 to 2.1 s
in 11 of 11 (round 6, RESEARCH.md 10.6). The build of run 16 says it
itself (D-061): 12 of 12 starts had data after 0.9 to 2.7 s, 9 of them
because Shield said the order again, while the build before it, started
between them, waited 16.8 and 4.4 s in 2 of 3 starts (round 7).

## Known limits and debts
A video that nobody clicked on (D-058, D-060):
- The browser names YouTube to the engine as a site that may start sound
  by itself, and that works (RESEARCH.md 10.5). One moment is not
  covered: a page that asks for sound with the very first script of its
  document, in a tab that has just come from another site, is refused
  once. YouTube's player asks later than that. Loading the page again,
  or any click, gets past it.
- macOS: no site may start sound by itself there.

The video that waits at its start (D-061):
- Tried in the build itself on real YouTube (run 16's build): 12 of 12
  starts on the owner's computer (round 7), 9 of 9 on the hosted machine.
  A wait of 1 to 3 s remains. That is the rule's own way of undoing the
  order: it has the video asked for a second time. Getting under it
  would mean undoing the order ourselves, which D-061 leaves to the
  lists.
- Shield can say the order again only when the page lets a timer run:
  while the page's scripts keep it busy (0.6 to 0.7 s in six starts of
  round 7) the wait is that much longer.
- It hangs on two names of uBlock's rule (`Map.prototype.has`,
  `onSnackbarMessage`). If the rule changes them, the video waits as
  before, Shield's log says "A video was held back at its start on
  YouTube", and the quick fixes are fetched out of turn.
- A video that waits although the order was said again (the rule's own
  ways of asking YouTube anew may stop working) is noted the same way;
  nothing more is done about it.
- Pages of YouTube inside other sites (an embedded player) get nothing of
  Shield's script for YouTube: a site's script goes to that site's own
  pages only.

YouTube's question about cookies (D-057):
- One of five automatic answers in round 4 on the owner's computer left
  the page on "Saving your choice": the answer was saved, the page did
  not load again, the video stood. Loading the page again by hand gets
  past it. It did not come back in 19 answers of round 5, the 2 of round
  6 nor the 3 of round 7, each followed from inside the page, so the
  cause is still not known. Two guesses, neither tested: both of uBlock's
  rules press the same button within the same moment, or something the
  page waits for after the press is kept out by Shield.
- uBlock's rule gives up 12 s after the page's start. A question that
  comes later stays on the screen.
- YouTube speaks English to the browser: the engine is not told the
  language the browser is set to.

Shield, Windows:
- In a tab that a page opened (a link that asks for a new tab, a pop-up)
  what the site's service worker fetches is not judged: WebView2 does not
  tell such a view about workers. Everything else there is filtered
  (D-054, RESEARCH.md 9.2).
- A page reached through a redirect to another host, as the first page of
  a tab made by us (an address from another program, a restored tab), and
  the first visit to another host of the site a tab is on, get their
  scriptlets 30 to 50 ms after the page's start instead of before it
  (D-053). The cure is designed, not built: every view of ours shows a
  page of the browser's own first ("priming", D-053's last paragraph).
- The first request of a service worker that the engine has just started
  again from the disk passes unseen now and then (RESEARCH.md 9.2).
- What is blocked leaves its empty box in the page where no cosmetic rule
  hides it (collapsing blocked elements is not done).
- The user's own filters are a file (`<profile>/shield/user.txt`), with no
  editor on the settings page.
- macOS: nothing is judged or hidden yet. WebKit wants the network rules
  compiled (`WKContentRuleList`) and the page script as a `WKUserScript`.

Windows:
- If the engine's browser process goes (a crash, or something ending it),
  every view is dead: pages stop, and every call to the engine fails
  (0x8007139f, "not in the correct state"). SKANPro does not start the
  engine again yet; it only writes `engine-failed` into the trace. Run 32
  lost its engine so a second after the start of section 9, on a fresh
  profile, and no other start of that run did; why is not known (the
  trace had no line for it yet).
- While a menu is up the shell stands still, and Windows draws our menus
  light also on a dark system (D-056).
- A file that a site offers for keeping lands in the Downloads folder and
  nothing on the screen says so.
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
- No menus: the menu button opens the settings, a tab and the shield
  have none (D-056).
- No site may start sound by itself there, YouTube neither (D-058).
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
- Tabs that open behind the page (D-062): on Linux and on the Mac a
  plain link is followed in place whichever button clicked it (the
  engines there ask for no window); on Linux Ctrl+Enter on a link opens
  in front; on the Mac every tab a page asks for opens in front. A link's
  menu has no line for it (WebView2's own says "Open link in new
  window"; not tried). On Windows such a tab is a window that a page
  opened: what its site's service worker fetches is not judged there
  (D-054).
- The Linux smoke test once lost the first click of a run: an `xwininfo`
  left waiting by a run that had been stopped by hand took it
  (TESTING.md, "Two traps"). The script cannot leave one behind any more.
- Linux (development only) pumps GTK every 5 ms, so it idles at about
  1.5 % CPU. Windows and macOS sleep in `ControlFlow::Wait`.
- A hover sweep across the dock cost about 40 % of one core in the debug
  profile. Measure in release in M3 before optimising.
- The code is not rustfmt-formatted (lines up to 150); do not run
  `cargo fmt` without a `rustfmt.toml` and a commit of its own.

## Next steps
1. The owner's word on preview 4 (release v0.4.0, D-078): installing into
   the folder he picks, and from the next release on the update button.
   Still open from preview 3: Google sign-in, UniKey, several YouTube
   videos in a row (the notice of interruptions, ads), the mini player.
2. Themes (his ask 12): out, D-081 as 0.4.2 and D-082 as 0.4.3. Not built:
   a theme's pictures for the bars themselves (`theme_toolbar`,
   `theme_frame` and the tab pictures are read for their colour only; a
   picture under our top bar would cost a redraw of it on every change).
3. Extensions (his ask 8, D-079) are out as 0.4.1. Not built: context
   menus, side panels, an extension's own shortcuts (the card says so).
4. RAM on YouTube: measured (RESEARCH.md 11.2) and SKANPro's own share
   cut where nothing gets worse (D-083). What is left of ours is Shield's
   lists (about 9.5 MB; they are what blocks) and the program itself.
   Nothing else to cut there without touching the engine or the lists.
   D-084 (0.4.5) asks YouTube for VP9 or H.264 where the graphics card
   does not decode AV1; whether YouTube sent AV1 to his PC at all is his
   Stats for nerds' to say (asked). Not covered: YouTube players embedded
   in other sites (`page.js` runs in top-level frames only).
5. Run 24 failed one check once: with SKANFkinAD paused on the test site,
   the page's picture came to `onerror` although its request was never
   sent (no `kept-out` line, nothing in the test server's log). Watch it.
6. When the engine's browser process goes, start it again and bring the
   tabs back (a new environment, each tab's view made again as a slept
   tab is woken), instead of leaving dead views.
7. macOS pass (Shield through `WKContentRuleList` and `WKUserScript`, the
   menus, the installer and updates), then one macOS CI run. Nobody on
   the project has a Mac.
8. Code signing (SmartScreen warns on every new download of an unsigned
   SKANPro-Setup.exe) needs a certificate, which costs money: his call.
9. 0.4.8, out (Waiting on the owner): Shield's watch on YouTube's
   player made cheap (aa4fee3, the long-use thread: 71 ms -> 8 ms of the
   page's main thread in 30 s, RESEARCH 19.1) and the YouTube
   measurement's `-Browsers`, page profile and look after leaving the
   site; all of batch 2: the flyouts' D-170 to D-173 (history panel on
   Ctrl+H, downloads panel on Ctrl+J, the switch on videos), the feedback
   corner's D-190 to D-192, the eyes' D-150 to D-153, one's own
   extensions (D-180), following another browser at every start (D-113),
   the dock and pins' D-160 to D-162 (the star, pins always shown from
   the inside out, a dragged tab never stuck), the pins-speed thread's
   D-200 (a pin of the site in front through the page's own link), and
   D-096 (a page back whole from WebKit's back/forward cache gets back its
   Shield count and video button). D-201 (the same cache in WebView2) was
   taken out again before the release: a page WebView2 gives back whole
   can no longer post to the browser (D-097). Who had which numbers:
   `/mnt/project-files/plans/2026-12-09-batch-2.md`.
Worth doing when there is a reason: telling Microsoft about the views
that are not told of workers (WebView2Feedback), telling uBlock's people
that their rule against YouTube's wait comes too late (D-061); only with
the owner's word, since they are messages to the outside.

CI budget: 48 Windows runs used so far by this branch (one more was
cancelled), about one each
by the threads of his 18 asks (18 to 38 minutes each now), 2 macOS runs
(the first window spike, a minute each), one memory measurement
(`target=measure`, run 48172337969) and five of a YouTube video
(`target=youtube`, about 20 minutes each: 48248340730 failed to reach its
ports, 48249759713, 48252980627, 48263979191 failed to fetch Shield's
pack, 48265135219 at 1080p), and the long-use thread's long YouTube runs
since. While the repository was private, Windows minutes were billed
double and macOS tenfold; since it went public (2026-12-09 20:20 Berlin)
the standard runners cost nothing. Once it is private again, the next
Windows run should carry a whole batch. Trying the trial script on a
hosted machine (workflow `pc-script`) builds nothing and takes a few
minutes; those runs are not counted here.

## Log
### 2026-12-10 (sixteenth session, continued: batch 2 merged, D-096, D-097, 0.4.8 out)
- Released 0.4.8 from Windows run 48469401005 at 5a8352a (589 of 589;
  the new Back checks of the pins and Shield parts passed: a page loaded
  afresh, the app following, the count beside the shield, a press in the
  page heard). Releases repository commit 4c6ff02; the served feed
  checked (signature, size, sha256 of the served file); a copy in
  `preview/0.4.8/`.
- Merged batch 2, each thread's head with its own Windows run first:
  long use 91ab336, the flyouts 773a421 and fc29c48, the feedback corner
  72755b0, the eyes 39ebc58 and b62b07c, own extensions 552e0f2,
  following another browser 4e850b5, the dock and pins 31371ec, pins
  speed be4d6f6 (its run 48450790003: 582 of 582). Whole-merge run
  48443947944 at e7d215f: 565 of 565.
- pages-e2e runs every page in a time zone where it is about noon
  (14aad5f): the eyes rest their lids at night and history groups by
  local day, and the container is on UTC.
- Found merging D-201: on Back to a page the engine kept whole the app
  heard a load start and end, started the page afresh, and nothing came
  to say again what Shield had kept out of it or that it plays a video:
  the count beside the shield went, so did the top bar's video button.
  D-096 (`app/kept.rs`, page.js `kept`) sets the page left aside and
  gives it back. The Linux smoke has four new checks for it (WebKitGTK
  keeps such pages too), the Windows smoke's Shield part two, on
  www/bf-kept.html.
- Windows run 48458483490 at e029514: 582 passed, the 2 new D-096
  checks failed: the page came back whole, its count did not. Run
  48463847565 at ded90e7 (page.js says `kept` again a second later,
  every word traced, a press in the page after): 585 passed, the 3 new
  checks failed, and the trace said why: nothing page.js says from a
  page WebView2 gave back whole reaches the browser, not even a press
  (`press` with no `page-pressed`). So D-201's switch is out again
  (D-097, RESEARCH 19.2): Back on Windows loads the page afresh, as in
  0.4.7, and every page keeps talking to the browser. D-096 stays for
  WebKit (Linux, macOS). The Windows smoke's Back checks (pins part and
  Shield part) now ask for a page loaded afresh, the app following it,
  the count beside the shield, and a press in the page reaching the
  browser.
- smoke-windows.ps1 is plain ASCII again (a Vietnamese word in 11b's
  comment; check-ps.py takes the files to look at as arguments).
- Tests on the whole: `cargo test --workspace` (app 230, core 221, UI 67,
  Shield 45, media 16 + 5), clippy clean on Linux, Windows and macOS,
  pages-e2e 452, keys-e2e 40, mini-e2e 114, smoke-linux 113, check-ps
  clean. Version 0.4.8 built in; notes `docs/releases/v0.4.8.md`.

### 2026-12-10 (thread "Mở lối tắt đã ghim và trang nhanh hơn", batch 2; branch `claude/project-thread-7pn30v`)
- The owner: pinned shortcuts load slowly and lag; invent ways for pins,
  sites and videos to open as fast as can be, only what is better and
  harms nothing. Measured first (RESEARCH 19.2, `target=load`,
  `tools/ci/measure-load.ps1`): SKANPro loads sites as fast as the engine
  alone and Edge; a pin was slow because it always loaded its address,
  so the YouTube pin on YouTube loaded the whole site again (1439 ms
  until the page stood still, against 177 by the page's own link).
- D-200: a pin of the site in front presses the page's own link to the
  pinned page (`assets/scripts/pin-link.js`, `app/pin_link.rs`); not on
  Turbo/pjax sites (GitHub), where that measured slower.
- D-201: Back and Forward from the engine's back/forward cache (WebView2
  has it off; Edge on): Back 6-7 ms against 20, nothing slower, no more
  memory.
- Smoke: Linux 103/103; Windows run 48438158199 503/503 with the D-200
  and D-201 checks.

### 2026-12-10 (dock and pins thread, "Sửa lỗi thanh dock và ghim": branch `claude/project-thread-6zj7ga`)
- The owner (2026-12-09 23:40 Berlin): a tab dragged back and forth two
  or three times in the dock stopped bouncing and stuck to the pointer;
  the pin should be a star and show without the pointer; the pins vanish
  when the address bar is pressed, the newest should stay, inside out.
- D-160: the star, outlined or filled, always in the address pill, and
  still there while it is pressed until something else is typed.
- D-161: pinned shortcuts shown by default (`pins_shown`, the old
  `pins_always` not read), right beside the address pill, the newest
  nearest; the wide address pushes them aside every frame and the oldest
  fold behind "»"; a pin pressed while typing lets the address go.
- D-162: four ways a dragged tile could stay stuck, closed (a release
  that went to another window, found by the button's state; the dock
  tucked from under a press; the tile drifting from the pointer; the last
  place out of reach), with a lift and a landing bounce. RESEARCH 21.
- Tests: `cargo test --workspace` (core 200, app 202, UI 61, Shield 45,
  media 16 + 5), clippy clean on Linux, Windows and macOS, pages-e2e (the
  two eye checks "the eyes open again" and "the pointer wakes them" fail
  as on 1d93f67, not this work), smoke-linux 94 of 94. The Windows smoke
  test's pins part is new, and a dock part drags a tab six times.
- Windows run 73 (48429757380 at b5825e2): 506 passed, 3 failed, all the
  test's: in its 900 px window the wide address leaves no room for a pin
  (the check now asks only that what fits is the newest), and the drags
  aimed at where the tiles stood before the tab in front folded into a
  tile on pickup (each landed a place off, one way). The app now traces
  `dock-held` once the others rest while a tab is held, and the test aims
  by it. No `press-lost` in any of the run's traces.
- Run 83 (48436759083 at 5041f10): 510 passed, 2 failed. The test let go
  on the middle of a tile, which keeps the place before (it now lets go
  half a place past); and in one of three drags a REAL fault: picking up
  the tab in front moved it a place right, judged against the pill while
  it closed up (fixed, D-162's fifth point, with a unit test that fails
  without it).
- Run 92 (48444378630 at 2a674bc, on the integration branch's 186fe31):
  538 passed, 1 failed, not this work (the history panel's Enter, fixed
  by the flyouts thread in fc29c48). Every pins and dock check passed: six
  drags each where let go (drop 2, 0, 2, 0, 2, 0), the last place, let go
  over the page; no `press-lost` in the trace. Then the integration
  branch at e7d215f merged in (the setting texts kept as `pins_shown`
  beside the new `ext_developer` ones).

### 2026-12-10 (thread "Thêm góc góp ý gửi ảnh và tin nhắn": the feedback corner; branch `claude/project-thread-8kym3u`)
- His ask, verbatim: "Thêm một mục góc í cho trình duyệt, có thể gửi ảnh,
  và nhắn. nó sẽ gửi về github hay chỗ nào đó!"
- His choices on two cards: a private repository of his, through a relay
  on his Cloudflare (D-190); the relay at `feedback.skanmine.com`. He made
  `skan4life/skanpro-feedback` and the token from the relay's `/setup`
  page himself (00:26 Berlin); the relay checked and kept it.
- Built: the relay `tools/feedback/worker.js` (deployed with its KV, rate
  limit and a cron every 30 min; `node tools/feedback/test.mjs`, 15/15);
  `crates/skanpro/src/feedback.rs` (pictures made again, the form, the
  send), `app/feedback.rs` (the corner's state, the page's messages, the
  picture of the page in front), the page `assets/pages/feedback.{html,
  css,js}` (D-191); Alt+Shift+I and the main-menu line (D-192).
  `pages.js` now gives info dots to any page that has a `#bubble`, not
  only the settings.
- Tested: `cargo test --workspace`; clippy on Linux, Windows (gnu) and
  macOS, clean; pages-e2e (30 feedback checks, pictures
  `target/pages-e2e/feedback-*.png`; the two eye checks that fail there,
  "the eyes open again" and "the pointer wakes them", fail the same
  without this work); keys-e2e, mini-e2e; the Linux smoke test, 0 failed,
  with its new part (Alt+Shift+I, type, Ctrl+Enter to `serve.py`'s
  stand-in relay); the Windows smoke has a part 12 for it (the page's
  picture, Tab Tab Space, Ctrl+Enter, the menu line, the words in no log).
- Windows run 76 (48431271907 at 230638d): 513 passed, 0 failed; all 14
  checks of part 12 (picture of the page on offer, Tab Tab Space, Ctrl+Enter,
  the relay got the words, one PNG and the system line, the menu line, the
  words in no log), and the real relay answered `{"ok":true,"ready":true}`.
  After it: the corner's tab has a speech bubble in the dock (was the
  magnifier), and a Windows server names itself from ProductName (the
  runner was "Windows 11"); unit tests, the dock snapshot `our-pages` and
  clippy on all three, no Windows run of its own.
- Not done: a picture of the page in front on Linux and macOS (no capture
  there yet). The relay is not exercised by CI beyond `GET /v1/ping`
  (noted in run.log): nothing is sent to his repository from tests.

### 2026-12-09 (thread "Đồng bộ từ Edge, Chrome và tài khoản": bring in another browser at every start; branch `claude/project-thread-dq1v44`)
- His asks, verbatim: "Còn phần đồng bộ hoá cũng rất là cùi, tìm cách sao
  đồng bộ khi đăng nhập tài khoảng đi, tài khoảng gg hay edge gì đó! xong
  nếu máy có sẵn thì sẽ có phần dồng bộ hoá tự động sao chép từ edge hoặc
  chrom qua cho nhanh!", then "ủa chứ không được như mấ trình duyệt kia à?
  tự lấy dự liệu" with Edge's "Nhập dữ liệu trình duyệt" page and its
  Chrome dialog (a Google sign-in button) as pictures.
- Researched (RESEARCH 18.6): Edge's page reads the files on the PC and
  can do it at every start; its Google button is most likely Google's Data
  Portability API: bookmarks, history and autofill, no passwords, EEA,
  Switzerland and UK only, restricted scopes (verification and a yearly
  security assessment for an app open to everyone, 100 warned test users
  and 7-day consents without). Not built (D-113).
- Built (D-113): the import page is now "Nhập dữ liệu trình duyệt" with
  passwords, bookmarks and history ticks; the bookmarks bar comes in as
  pinned shortcuts; "Nhập mỗi lần khởi động" (`passwords.follow`, on the
  import page and in settings' new part "Nhập dữ liệu") follows one
  profile: a look 3 s after
  the start, every 30 minutes and when the window comes back after 2
  minutes, skipped when its files did not change; new and changed
  sign-ins, new pages and the bar's links follow; a sign-in taken out
  there goes at a second whole look 10 s later; what the person saved,
  changed or took out here is theirs. SKANPro never asks by itself: a
  bubble offering it after a start was built, then taken out at the
  owner's word ("đừng có spam người dùng thấy phiền").
- Checked: `cargo test --workspace`, clippy for Linux, Windows and macOS,
  pages-e2e (every new check passed; the two eyes checks that fail fail
  the same on 1d93f67, the new tab page thread's), smoke-linux. Windows
  smoke section 11b written (TESTING, "Bringing in another browser at
  every start"): an Edge profile made on the runner with DPAPI and
  AES-GCM as Edge keeps it, switched on from settings.
- Not done: Google sign-in (above); sync between two computers (the owner
  needs none: "nếu có tôi cũng đâu cần đồng bộ", and he keeps neither
  OneDrive nor Google Drive).

### 2026-12-09 (thread "Thêm phần mở rộng tự làm": the person's own extensions, D-180; branch `claude/project-thread-fnd151`)
- His words: the extensions page cannot add an extension he made himself,
  as other browsers can. Built as Chrome and Edge have it (D-180): a
  switch "Chế độ nhà phát triển cho tiện ích" (`ext_developer`, off) on the
  extensions page and in Settings, with its dot; on, a bar springs open
  with "Nạp thư mục tiện ích" and "Thêm từ tệp .crx/.zip" (the system's
  dialogs), each card shows its id (copied by a press) and, for one of
  his own, where it came from (shown in Explorer by a press), a badge
  "Tự thêm" and "Tải lại". The folder is copied into the profile (the
  engine drops an extension whose files change), under an id that
  follows the folder (a key made from its place); a .crx is checked as a
  store's is; a .zip is unpacked with the store's checks. Failures are
  said in words in a box that shakes once, with "Thử lại".
- New: `crates/skanpro/src/ext/own.rs`; `Store::Own`, `Installed.source`;
  the worker's `Order::Own`; `platform::pick_file` (Windows; none on
  macOS and Linux, where extensions do not run); locale keys
  `settings.ext_developer*`, `ext.own.*`, `ext.id*`. No menu line changed.
- Checks: `cargo test --workspace` and clippy (Linux, Windows target,
  macOS) clean; pages-e2e all passed, pictures looked at (light, dark,
  the failure box). The Windows smoke test has a part for it in section 9
  (TESTING.md, "Extensions"): the real folder dialog answered by Windows
  messages, a folder named with Vietnamese letters, Reload with the
  version unchanged, a .zip, a folder that is no extension, removal.
  RESEARCH 23 has the engine's and Chromium's facts behind it.
- Windows run 71 (48428228748 at 8171e7d): every one of the 20 new checks
  passed. The folder dialog went into the folder on the first OK, and
  picked it on the second (OK with nothing written), as the test expects;
  the file dialog took the .zip at once. 517 passed and 1 failed (the new
  tab page's letters right after Ctrl+T inside a page: 2 of 3, a timing
  check of that thread's), but the log's last line said "0 failed": the
  test's own `$fails` at the script's level was the `$script:fails` that
  `Check` counts with. Renamed, and `tools/dev/check-ps.py` now refuses a
  variable that a function keeps as `$script:name` being set plainly at
  the script's level.
- Its picture 58c showed the toast "Đã thêm" with the new card out of
  sight, last in the list: the page now brings the card into sight and
  lights it once (D-180; pages-e2e and the smoke test check it).
- Windows run 81 (48435751630 at 7369609): all 21 own-extension checks
  passed, the card in sight and lit among them; 518 passed, 1 failed, and
  the log now says "1 failed": the new tab page's letters right behind
  Ctrl+T in the address bar (1 of 3 reached its box), that thread's
  timing check, which passed in run 71.
- pages-e2e: the new tab page's eyes fail two checks ("the eyes open
  again", "the pointer wakes them", lids at -185) whenever the machine's
  clock says 23:00 to 05:00: the eyes are sleepier at night (`night` in
  pages.js). Same at 8171e7d without these changes; the test should fix
  the clock. (Fixed at the merge: since 14aad5f every page in pages-e2e
  runs in a time zone where it is about noon.)

### 2026-12-09 (thread "Mở tải xuống dạng bảng nhỏ kế bên": flyouts and the switch on videos; branch `claude/project-thread-7m0is3`)
- His ask (batch 2, 23:40 Berlin): Ctrl+J small beside the toolbar like
  Edge, not a new tab, and the same wherever it can be; flyouts that go
  away on a press elsewhere, no X. And a beautiful switch for the video
  shrinking when he leaves its tab, in the controls under the video (his
  picture: YouTube's row of buttons), that remembers his choice.
- D-170: Ctrl+H (and the menu's History line) opens a history panel under
  the menu button: search box with the keyboard (marks optional: "viet
  nam" finds "Việt Nam", also on the history page), the pages by local
  day with icons, open in this tab, or behind with the middle button or
  Ctrl, remove with the x on hover, Up/Down/Enter/Escape, and "Open the
  History page" at the foot. D-171: Ctrl+J opens the downloads panel the
  button already had; it scrolls past six rows. Both close on a press
  elsewhere, Escape, a tab change or the window losing focus, and give the
  keyboard back to the page. Where the dock does not float the keys open
  the pages as before.
- D-172: the switch for `mini_on_tab_switch` on videos: in YouTube's row
  before the settings wheel, elsewhere a glass button above the mini
  player's button; SKANPro's own switch look (accent track, springing
  knob with the mini player's picture, stretches under the finger), words
  above it on hover. Kept in settings.json; every page and the settings
  page follow; "Mini player button on videos" turns both off (its dot
  says so). D-173: the message carries a per-start key, sent through the
  engine's own function taken before the page's scripts; refused without
  it, from another tab or from a page of ours.
- Checks: `cargo test --workspace` (all pass), clippy on Linux, for
  `x86_64-pc-windows-gnu` and `check-macos.sh clippy` (no warnings);
  mini-e2e 114 of 114 (new: the switch above the mini button, the press
  stays out of the page, a sniffing function in the engine's place never
  sees the key, a made-up press does nothing, YouTube's row: placed
  before the wheel, 48 px, YouTube's own click listener does not hear it,
  back after the page removes it, gone when the setting is off; pictures
  in `target/mini-e2e/`); skanpro-ui snapshots of the history panel
  (light, dark, hover, search, scrolled) and the scrolled downloads panel.
  pages-e2e: 2 checks of the new tab page's eyes ("open again", "the
  pointer wakes them", -184.9 px) fail here at 1d93f67 already, untouched
  by this thread.
- Windows smoke: the Ctrl+J and Ctrl+H section rewritten for the panels
  (opens, keyboard, Escape, a press on the page, typing narrows, Enter
  opens the first, the foot line opens the page; shots 26d to 26f), and
  the switch on the test's own video page (turns on, leaving the tab puts
  the playing video up by itself, back with its tab, off again, a
  message without the key refused; shots 21f to 21h).

### 2026-12-09 (eyes thread, batch 2: faces from typing, every logo alive, About; branch `claude/project-thread-4q0pzm`)
- His asks of 23:40 Berlin: many more faces and jokes for the eyes, a
  pirate's patch when hit too much, faces from what is typed (in Rust,
  costing nothing), asleep after about 5 minutes and woken only by a
  press, every logo alive like the new tab page's, the About text.
- D-150: `skanpro_core::mascot::mood_of` reads one of 20 moods from the
  box's text (about 530 words and phrases in Vietnamese and English, with
  and without marks; about 150 typed faces and emoji; negation, swearing,
  "hahaha", "huhu", mashing, "!!", "??", shouting); sent in the answer
  the box already gets. 1.5 to 3.6 µs a short text. New setting
  `eyes_feelings` (on) with its info dot.
- D-151: `assets/pages/eyes.js` (`/eyes.js`) makes every `svg[data-logo]`
  living: the new tab page, the settings' corner, About and preview, the
  installer. Faces from lids, brows, pupil shapes, blush, tears and small
  marks (UI.md). Drowsy at 3 minutes, asleep at 5, only a press wakes
  them (D-132's 45 s and 2 minutes are gone). Hurt ladder to a pirate's
  patch for 40 s; hidden jokes (hug, swirl, tickle, rest, Konami, hats on
  Christmas, new year and Tết); settings and installer logos answer what
  happens there. Same cost as the eyes before (RESEARCH 20.2).
- D-152: About has the living logo, a motto and a short paragraph.
- D-153: the feedback corner's logo (merged in at 186fe31) is the living
  one too, and answers what happens there.
- Checks: `cargo test --workspace` passed; clippy clean on Linux, Windows
  (gnu) and macOS; pages-e2e all passed (new checks in TESTING.md).
  Windows run 48432157419 at 8ac23b3: 499 of 499 passed; the logos are
  alive on the new tab page, in the settings (corner and preview) and in
  the installer (its pictures 01b, 40, 41, 64). Since then page-only
  commits (a new face takes the sleepy "z"s away, pages-e2e at noon),
  checked by pages-e2e.
  The logo is on four of our pages (new tab, settings, installer,
  feedback), all alive now; the shell itself draws no logo, and the program's icon
  stays a picture.

### 2026-12-09 (sixteenth session, continued: the threads merged, Windows refused)
- Merged into this branch, with every check run on the whole: the new tab
  page (ojcs07 to 530d037: D-130..D-133), saved passwords (dq1v44 to
  c2d6d4a: D-110..D-112), long use (7pn30v to 55aa50b: D-140..D-148); the
  video (D-120..D-122) and settings (D-100..D-103) work was in already.
  The main menu: History, Downloads, the two pin lines, Extensions,
  Passwords. RESEARCH: 17 the new tab page, 18 passwords, 19 long use.
  The Linux smoke's main menu lines gained "Mật khẩu".
- Tests: `cargo test --workspace` (app 202, core 200, UI 56, Shield 45,
  media 16 + 5), clippy clean on Linux, Windows and macOS,
  pages-e2e 345, keys-e2e 40, mini-e2e 98, smoke-linux 92 of 92 (the
  first start after the container came back took 13.6 s to its first
  page and missed two 15 s checks; the next run passed them all),
  check-ps clean.
- Run 44 was refused by GitHub before it started (the month's Actions
  money used up); he made the repository public and it ran at c5fefc6:
  499 of 499 passed, the pins part (peek, the pointer in the bar's empty
  stretch, a press, leaving, Ctrl+Shift+B both ways), Ctrl+0 and Lens
  (Google answered this time) included. Released as 0.4.7 with the notes
  in `docs/releases/v0.4.7.md`.

### 2026-12-09 (sixteenth session, continued: run 43, pinned shortcuts, ask 6)
- Windows run 43 (48362034551 at c903879, zoom, Lens posted by the
  browser, the video and settings work merged): 432 passed, 5 failed. One
  was SKANPro's: the engine's own Ctrl+0 went back to the site's size a
  moment after SKANPro had put the default (D-094: keys the page has
  first are no longer the engine's too). The video's menu now has its
  download line (the check knew none). Lens: runtime 158 names no address
  for a picture, so it was cut out of the page (D-095: the page names its
  address); the upload answers 303 to Google's results page, so the check
  counts Lens's answers; Google then showed the hosted runner its
  "unusual traffic" page (429), which no browser can help.
- D-093: pinned shortcuts in the top bar. Ctrl+D, the main menu or the pin
  at the address pill's end pins the page; the pins wait out of sight and
  pop out one after another when the pointer comes to the bar, go back
  when it leaves; Ctrl+Shift+B (and a setting, `pins_always`) keeps them
  out. A press opens the pin here, the middle button or Ctrl in a new tab
  behind, the right button gives its menu, "»" holds what does not fit.
  `pins.json`, at most 100, listed on the settings page with "Bỏ ghim".
  On Windows the frame now tells the shell about the pointer over the
  caption. page.js says the page's keys only after the page's own
  listeners.
- Tests: app 189, core 144, UI 53 (3 new pin tests), mini-e2e 90 (3 new "page keys"), pages-e2e
  all passed, clippy clean on Linux, Windows and macOS. Smoke: a pins part
  after the band part (shots 26l, 26m).
- Not yet run on Windows.

### 2026-12-09 (sixteenth session, continued: the top bar on the page's colour, ask 5)
- D-092: the top bar has no strip of its own. Its ground takes the colour
  at the top of the page in front (page.js reads it from the computed
  styles 6 px down at three points, after a frame so it never forces a
  layout; the app takes only `#rrggbb`, per tab and per site), SKANPro's
  own pages and store themes keep the theme's. Back/forward/reload and the
  buttons right of the address sit in glass pills like the dock's; the
  caption buttons take dark or light ink by the ground. The address pill
  is 30 high, swells under the pointer on a bouncy spring, and opens wide
  with an overshoot when pressed. Setting `top_follows_page` (on), in
  Appearance with its dot.
- Tests: app 184 (+1), core 136 (+1), UI 50 (+1 snapshot test,
  `snapshot_zoom` now lets the pointer leave the pill first); mini-e2e 87
  (13 new "top colour" checks); pages-e2e all passed; clippy clean on
  Linux, Windows and macOS. Smoke: a band part at the end of the zoom part
  (`www/band.html`, shots 26j/26k); the store theme part reads the bar on
  the same page before and after the theme.
- Not yet run on Windows.

### 2026-12-09 (sixteenth session, continued: run 42, a page's size, Lens posted by the browser)
- Windows run 42 (48347256161 at 1b346d2, the menus of D-089): 386
  passed, 8 failed. Read line by line: several page-menu checks compared
  the trace's kind with its fields (`Lines` keeps the kind; the new
  `Told` strips it), so some failed and some passed for nothing; the
  engine's picture-in-picture line is named `pictureInPciture` by runtime
  158, so the video's menu had two mini player lines (`menus.rs` knows
  both names now); Google answered Lens with its 403 page for a picture
  and a video's frame alike; a picture's address did not reach the menu
  once (now traced as `page-menu-target`); the hidden page's timer ticked
  41 times in 103 s, so its check asks for 15.
- D-091: Lens's form is posted by the browser itself, as the first page
  of a new tab (`NavigateWithWebResourceRequest`), no page of SKANPro's
  behind it, and without Chrome's entry point in the address.
  `assets/pages/lens.js` and the `/lens/` page are gone; a test checks
  that every page of ours keeps `form-action 'none'`. The trace says what
  came back for a form or a document that was not a plain answer
  (`doc-response`). Whether Google answers the test machine is run 43's
  to say; if not, the owner's PC.
- D-090 (his ask 2): a page's size with Ctrl and the wheel or the keys,
  kept for each site in `zoom.json`, a capsule at the right end of the
  address field ("110%", pressed: back to the default; the wheel over it
  steps), and in the settings the default size, a switch to keep sizes per
  site and the list of sites with "Quên" (`skanpro-core/src/zoom.rs`,
  `app/zoom.rs`, the top bar's capsule, RESEARCH 16). New smoke part on
  `www/zoom.html` (shots 26h, 26i).
- Tests: `cargo test --workspace` 381 passed (166 app, 133 core, 38
  Shield, 44 UI); clippy clean on Linux, Windows and macOS; pages-e2e
  passed (the eyes' reduced-motion check failed once, a known flake the
  new tab thread fixed); `check-ps.py` clean. Not yet run on Windows.
### 2026-12-09 (thread "Giữ SKANPro mượt khi dùng lâu": asks 4, 9, 13, 16, 17, 18; branch `claude/project-thread-7pn30v`)
- 17, closing ends everything (D-140): no tabs of the last time at a start
  (they wait behind Ctrl+Shift+T; "Reopen my tabs at startup",
  `reopen_tabs`, off, replaces `restore_session` so his saved `true` does
  not carry over); closing waits until the engine's browser process has
  ended. Ctrl+Shift+T after a start brings the tab back (Linux smoke,
  Windows smoke).
- 13, Task Manager (D-144): a start waits until the engine of the SKANPro
  before it has let go of the profile, so the engine is always this
  SKANPro's child; the Windows smoke test checks the parent process and
  photographs Task Manager (`11-task-manager.png`).
- 16, dislikes (D-141): the count goes to the dislike button in sight of
  the video shown, with today's class names, is put back when YouTube
  remakes its buttons, cleared on the next video, asked again when no
  answer came. `tools/dev/mini-e2e.sh` checks all of it.
- 16 and 18, files (D-142): history, session, site icons, downloads and
  Shield's count are written by a writer thread; the app thread only makes
  the bytes. `examples/history_cost.rs` measures the history at its cap.
- 9, cookie boxes (D-143): DuckDuckGo's autoconsent in Shield's data pack
  (`consent/`), brought into a page only when the ids and classes Shield's
  script reports are the marks of a box it knows (779 + 889 rules and its
  seven code CMPs); switch `shield.accept_cookies`, on, in settings
  (and in the SKANFkinAD panel, which lists every switch of Shield's
  settings by itself, settings thread). Sourcepoint's box, in a frame of
  its own site, is answered in that frame (D-148, Windows only; smoke
  `consent-frame.html`, shot `15c-cookie-box-in-frame`).
- 4, data that never needs clearing: what really slows or breaks a
  long-used profile is in RESEARCH 19 (the engine bounds cookies, cache
  and site storage itself; what breaks pages is a Cookie line too long
  for the server; what lagged was our own history, D-142). Built: pages a
  server refuses with 400/431 for piled-up cookies are mended by
  themselves, the fewest cookies dropped and sign-ins kept where they can
  be (D-145, Windows only, switch `fix_big_cookies`, on); the history
  forgets nothing, pages past the 5000 at hand go to an archive that is
  only added to and that the history page searches on a thread of its own
  (D-146). Windows smoke: `/cookies/signin` in section 6, the archive in
  the live section (shot `27b-history-archive`).
- Windows run 52 (48349077456, d21290e): 393 passed, 13 failed; 8 are the
  integration branch's own (run 42 has the same: Lens x4, "Search Google
  for", the video menu x2, the hidden timer), 1 a colour sample of the
  dock under a theme (#2068C5 for #1A73E8; passed in run 42). Mine: the
  process did not end after close twice (D-147: watchdog and outright
  end), a restart check still expected the old tabs back (now D-140's
  Ctrl+Shift+T), the next-video check's script had `\"` in a PowerShell
  string (check-ps.py now catches it). Passed on Windows: cookie boxes
  (both), dislikes in sight, the engine as SKANPro's child, Task Manager
  shows SKANPro (shot `11-task-manager`), the writer (history.json took
  the window up to 120 ms per write before; the window's part is now
  0.05 ms median, 9 ms most).
- All of the above is in 0.4.7 (run 44, 499/499).
- After 0.4.7, for 0.4.8 (RESEARCH 19.1): YouTube kept open 20 minutes
  with one video grows in none of SKANPro, the bare engine and Edge
  (the one jump to 731 MB came on YouTube's sign-in page for robots and
  never again). SKANPro takes 2-3 % of a core more while a video plays,
  all of it Shield's: uBlock's JSON.stringify rules for YouTube (kept:
  they keep the ads away; uBlock in Chrome costs the same) and Shield's
  own watch on the player, which searched the whole page three times a
  second (made cheap: 71 ms -> 8 ms in 30 s; shield-e2e all passed).
  YouTube's service worker runs while the site is open (SKANPro sees
  its requests) and stops after it is left, as in the bare engine.
  measure-youtube.ps1 gained `-Browsers` (workflow input `browsers`), a
  page profile (`tools/dev/profile-top.py`) and a look 60 s after
  leaving the site.
- Still open in this thread: more of 18, if the owner asks.

### 2026-12-09 (thread "Thêm mật khẩu và nhập từ trình duyệt khác": saved passwords, passkeys, import; ask 3)
- His ask, verbatim: "Thêm đồng bộ đăng nhập tài khoảng gg hoặc import dữ
  liệu từ trình duyệt khác! có mật khẩu, rồi khoá, key bảo mật kiểu vậy á!
  Phần này quan trọng làm kĩ vào, nhưng trải nghiệm mượt và sang trọng, nha
  tiện lợi và đơn giản á! không phiền!"
- Researched first (RESEARCH 18): Google's sync has been Chrome's alone
  since March 2021; Chrome 127+ binds its passwords to itself (`v20`);
  Firefox's `key4.db`; WebView2's own saver cannot be read or filled from;
  Windows Hello's prompt for a desktop window; Windows 11's passkey list.
- Built: SKANPro's own password vault sealed with a DPAPI key (D-110);
  `keys.js` in every page's top frame finds the sign-in fields; the list
  under the field and the "Save password?" bubble drawn by the shell
  (`keybox.rs`); the page `skanpro://passwords` (search, show and copy
  behind Windows Hello, edit, delete with undo, never-saved sites,
  Windows' passkeys, export); import from Edge, Chrome, Cốc Cốc, Brave,
  Opera, Vivaldi and Firefox on the PC, history too, and from CSV files
  (D-111); Hello for show/copy/export/passkey removal, refused where Hello
  is not set up (D-112). Settings: Passwords (offer, fill, a row to the
  page); a "Passwords" line in the main menu after Extensions.
- Checked: `cargo test --workspace`, clippy for Linux, Windows and macOS,
  keys-e2e 38/38, pages-e2e all passed, snapshots looked at. Windows smoke
  section 11 written (TESTING, "Saved passwords"). Run 51 (48348737113,
  22c38a8): the bubble, Save, the vault and its DPAPI key, the list after a
  restart, the passwords page, Hello's answer (none on the runner: the
  page says how to set it up) and no password in any trace or log all
  passed; one real fault: the engine's own list of names typed before
  stood over SKANPro's list, so a press filled the name alone. Fixed
  (D-110, `known`), with the main menu check that counted 15 lines. The
  other 7 failures of run 51 are the base's (Lens and the page menu, the
  same in run 42). Run 58 (48358953298, 90ca848): 408 passed, the same 7
  of the base failed, every check of section 11 passed; its pictures and
  trace showed two more faults (the list frozen half open and empty
  until the pointer moved; the list put up again after a fill), fixed
  after it (D-110) and checked by the run after it. Run 62 (48368404445,
  c112061, merged with the base at 676d590): 457 passed, 5 failed, all
  five the base's of its run 43 (Ctrl+0, the video menu, Lens x3), fixed
  by the base in 2426555; all 21 checks of section 11 passed, the list
  gone after a fill and not put up again, the page told of its sign-in
  before anything is pressed. Then merged with 2426555 (pins, D-093): the
  main menu is History, Downloads, the two pin lines, Extensions,
  Passwords; menus.rs tests and smoke `MainLines` say so.
- Not done, on purpose: Google sign-in or sync (not allowed), opening
  Chrome's `v20` passwords (only by what stealers do), the list and bubble
  on macOS and Linux (no window over the page there yet), Touch ID on
  macOS (the gate is in place for it), bookmarks (SKANPro has none yet).
- To look at on the owner's PC, with his approval: Windows Hello's prompt
  over SKANPro, his Edge profile coming in, Chrome's locked count and its
  CSV, a real site's sign-in with a throwaway account.

### 2026-12-09 (new tab page thread: "Sửa trang Thẻ mới và chú mắt", asks 10 and 11)
- Branch `claude/project-thread-ojcs07`, from d1b2027. Asks 10 and 11 of
  his 18 (2026-12-09 16:04 Berlin).
- D-130: the new tab page's search box works where it is, with the
  address bar's suggestions in a card under it; the keyboard goes from
  the address bar to the box once the page is there, with what was typed
  meanwhile. `app/newtab.rs` (the window's side), `bindSearch` in
  pages.js; page.js no longer hands keys over (`page.type` and
  `page.focus_address` are gone).
- D-131: sharp tiles. `site_icons.rs` keeps a 64 px `big` icon beside the
  favicon, `bigicon.rs` fetches it off the main thread, never from this
  machine or the local network for another host than the page's; page.js
  names the page's icons. Setting `sharp_site_icons`.
- D-132: the eyes perch at the calmest spot at the top when a picture is
  behind the page, and react (lids, blinks, moods, pull, dizzy,
  sunglasses, smile). Setting `eyes_lively`. Found and fixed: with less
  motion asked for, the eyes could stay frozen off-centre, and the
  sunglasses stay hidden, when a pointer event came before the page's
  settings (the flaky reduced-motion check noted above).
- D-133 (his ask of 18:16): setting `newtab_shortcuts`, off leaves only
  the eyes and the box (`newtab-clean.png`).
- Windows run 48349466880 (dbbbf17): 391 passed, 8 failed: the 7 page
  menu / Google Lens ones of 0.4.7 (the same on the integration branch's
  own run), and one of this thread, fixed in 3384829: letters typed while
  a new tab's view was made (82 to 94 ms) went to the page left behind.
- Windows run 48358894009 (3384829): 392 passed, 8 failed: the same 7,
  and the in-page Ctrl+T check with 2 of 3 letters in the box. Those
  letters went 16 to 31 ms behind Ctrl+T (Start-Sleep 30 sleeps in 15.6
  ms ticks), racing the press on its way through the engine to the app;
  one was lost in the switch. Now timed to 60 ms by a stopwatch, inside
  the view's 90 ms, and the app writes `newtab-hold` when it takes the
  keyboard (RESEARCH 17.2). The address bar variant passed.
- Windows run 48368381984 (6bfc637, the integration branch merged): 439
  passed, 6 failed: 5 page menu / Google Lens and 1 zoom (Ctrl+0), the
  integration branch's; and mine, again the test's timing: the 60 ms
  spin in PowerShell took 514 ms (a busy 2-core runner leaves a spinning
  thread behind for whole time slices), so the letters came after the
  hand-over and went straight to the box (3 of 3, none lost). native.cs
  `BurstThen` now times the two bursts itself, sleeping in 1 ms ticks at
  the highest priority.
- Tests, after merging the integration branch at 1b346d2: `cargo test
  --workspace` 385 passed (175 app, 129 core, 38 Shield, 43 UI); clippy
  clean on Linux, Windows and macOS; `tools/dev/pages-e2e.sh` 260 of 260
  (250 of 250 three times before the merge); `tools/dev/smoke-linux.sh`
  91 of 91 (a new check: a site's big icon, `tools/ci/www/icons.html`).
  The Windows smoke test's keyboard checks now expect the box to take the
  keyboard (sections 1 and 4), the live part types into the box and the
  bar, the theme part checks where the eyes perch.

### 2026-12-09 (settings thread: SKANFkinAD's settings in its panel, the settings page made again, info dots; asks 7, 8, 15)
- Branch `claude/project-thread-2p8mco`, from d1b2027. For the integration
  thread to merge, check on Windows and release.
- The settings page made again (D-100): side list and one column, a search
  that ignores Vietnamese marks, a small SKANPro at the top of Appearance
  that changes with the theme, colour, picture and dock, menus of ours for
  long choices, a pressed feel on every control.
- An info dot after every setting (D-101): what it is, what on does, what
  off does, the current one ringed. Every switch has `.on` and `.off`
  words in en and vi.
- SKANFkinAD's panel holds its settings and its log (D-102): the panel's
  two lines turn it to them; only its last line opens the page. Snapshots
  `panel-settings-*`, `panel-log-*`, `panel-settings-short*`.
- Two new settings (D-103): `dock_tuck` and `mini_button`, both on.
- The new tab page's eyes no longer follow the pointer before the page is
  booted (`look()` waits for `state`): the engine's own pointer move at the
  first layout made the reduced-motion check flaky.
- Rows other threads add the old way get their dot by themselves, and a
  hint "Bật: ... Tắt: ..." splits into the two cases (D-101); any other
  Shield switch with words shows in the panel (D-102).
- Windows smoke test: the panel section walks the new faces (31 to 31d).
  Run 54 (48350941716) at 022aff9, merged with 0.4.7 (1b346d2).
- Tests after the merge with 0.4.7: `cargo test --workspace` passed (166
  app, 122 core, 38 Shield, 44 UI); clippy clean on Linux, Windows and
  macOS; `tools/dev/pages-e2e.sh` all passed; `tools/dev/mini-e2e.sh` 0
  failed; `tools/dev/smoke-linux.sh` 90 of 90.
### 2026-12-09 (video download thread, "Thêm tải video chất lượng gốc": ask 14)
- The owner asked for a small download button on pages with a video, the
  qualities the video really has up to 4K and the original, picked from a
  menu. Built (D-120): a top bar button while the page in front has a
  video, its panel of qualities (largest first, the original marked, then
  the sound alone), a button on the video itself under the mini player's
  (D-122, setting `downloads.video_button`), and the download in the
  downloads list with pause, resume, cancel and retry.
- New crate `skanpro-media`: HLS and DASH read into qualities, and
  fragmented MP4, MPEG-TS and packed audio joined into one MP4 without
  re-encoding. App side `crates/skanpro/src/video/` (finding, fetching four
  pieces at a time, resuming), `app/video.rs`, `assets/scripts/grab.js`,
  `skanpro-ui/src/videopanel.rs`, `Icon::Video`, `TopButton::Video`.
- Never downloaded (D-121): YouTube (the owner's choice on a card, 17:08
  Berlin), DRM, encrypted HLS, live broadcasts; the panel says why.
- Tested: `cargo test --workspace` (the joining against ffprobe; nine end
  to end downloads through a local server in `video/served.rs`: HLS fMP4
  with its sound apart, DASH, TS, a plain MP4 with and without parts,
  pause and go on, AES-128 refused, a server saying no, the referrer);
  `tools/dev/mini-e2e.sh` (the button on the video, `grab.js` in
  Chromium); `tools/dev/pages-e2e.sh` (one known flaky check on the new
  tab page's eyes, not touched here); UI snapshots `video-*.png`; clippy
  on Linux, Windows and macOS. Windows smoke: a section with
  `tools/ci/www/video.html` and a three-second HLS stream in
  `tools/ci/www/video/`.
- Not yet: macOS and Linux have no panels over the page, so the button
  does not show there; cookies are only asked of WebView2.
- Windows run 50 (48348233637) at 5c6e4c0, merged with 1b346d2 (0.4.7):
  all 7 video checks passed (the engine saw the playlist, the button,
  180p/90p/sound alone, one MP4 with avc1 and mp4a, no pieces left);
  shots 26v and 26w. 7 failed, all in the page menu and Google Lens part
  (D-089), the same 7 as run 49 at 1b346d2 on the integration branch.
### 2026-12-09 (sixteenth session, continued: his 18 asks; the menus and Google Lens)
- He sent 18 asks at 16:04 Berlin and asked for them to be shared out
  over several threads and put together after. Five threads took asks 3,
  4, 7 to 11 and 13 to 18; this one keeps 1, 2, 5, 6 and 12 and puts the
  others' work together (plan: project files
  `plans/2026-12-09-threads.md`). His rule for all of it: only better and
  of higher quality, nothing harmful. Ask 9 (cookie boxes on every site):
  he chose "accept all" on a card, with a switch to turn it off.
- D-088: the engine's own words (its menu, dialogs, PDF viewer) in
  SKANPro's language, not Windows'.
- D-089: every menu drawn by SKANPro, a page's right-click menu too, with
  Google Lens on pictures and video frames (`lens.rs`, `app/ownmenu.rs`,
  `skanpro-ui/src/menu.rs`, `assets/pages/lens.js`). Found before any
  Windows run: the Lens page's policy named lens.google.com alone, and
  Chromium stopped Lens's redirect into google.com (pages-e2e).
- The smoke test reads the mini player's window as the engine's window
  that stays on top: its title is in the engine's language since D-088.
- Tests: `cargo test --workspace` 367 passed (166 app, 120 core, 38
  Shield, 43 UI); clippy clean on Linux, Windows and macOS; pages-e2e all
  passed, the Lens page among them. Not yet run on Windows.
### 2026-12-09 (sixteenth session, continued: tabs that nap at once, 0.4.6)
- He asked (11:35 Berlin) for tabs out of sight asleep within 5 or 1 s
  that come back with no lag and nothing loaded again, fast pages and
  downloads, little processor and memory on 4K video; 11:58: if it
  cannot be done, leave it rather than get it wrong. What other browsers
  do and what the engine allows: RESEARCH.md 13.
- D-086: a tab out of sight 5 s naps (`TrySuspend`) if its page uses 2 %
  of a processor or more, measured from the first look at the engine's
  processes since it went out of sight (`tasks::Busy`, a minute of looks
  kept per process); quiet pages are looked at again together every
  30 s (`naps.rs`). Woken ahead on the pointer over its tile and on Ctrl
  going down (the tabs beside the one in front). Never a nap for sound,
  the mini player, a page loading, our pages, a WebSocket, notifications,
  an upload of 256 KB or more, a title that changes out of sight
  (`page.js` posts `live`). `--nap-quiet` lets quiet pages nap, for
  measuring: it only paged memory out.
- D-087: Chromium's downloads in parts, tried and measured: 2.7 times
  faster where each connection is held back, slower where one connection
  is enough (Chromium reads the whole file back to hash it). Not turned
  on; smoke section 11 and the test server's `/big` removed.
- Found on the way: Chromium wakes the timers of a page out of sight once
  a minute after its first minute (RESEARCH.md 13.6); WebView2 158 does
  not report WebSockets to `WebResourceRequested`.
- CI: run 38 (7b33c34) 366 of 374 and run 39 (a29b86d) 372 of 374, the
  failures the test pages' and checks'; run 40 (fce54c5) 369 of 371 found
  a real fault (pages judged half a second apart reset each other's time:
  all "not yet" for good, busy tabs never napped again), fixed in 19a46b7;
  run 41 (19a46b7) 371 of 372, the failure the test's own readout. Nine
  tabs out of sight with three busy pages: about 8.3 s of processor time
  in 10 s with no naps, 0.05 to 0.13 s as built.
- Released as 0.4.6 (releases repository 1f92c95).
- Tests: `cargo test --workspace` 350 passed (156 app, 119 core, 38
  Shield, 37 UI); clippy clean on Linux, Windows and macOS.
### 2026-12-09 (sixteenth session, continued: the plan he pasted, 0.4.5)
- He pasted an English plan in two phases (a shared environment,
  `--js-flags=--max-old-space-size=256`, `--renderer-process-limit=4`,
  three feature flags, `TrySuspend` on every switch, `EmptyWorkingSet`,
  adblock-rust; then DirectComposition with wgpu and a second engine)
  and asked for something new rather than the plan as written. Each point
  weighed against Chromium's and Microsoft's sources (RESEARCH.md 12.1,
  12.2): three SKANPro has, two are on by default, one is about disk and
  power, two would crash or slow pages, `EmptyWorkingSet` was removed
  from Chromium in 2023, phase 2 adds memory. Report: a Claude Doc in
  Vietnamese, with what was measured.
- D-084: on YouTube's hosts `page.js` hides AV1 unless the engine says
  the graphics card decodes it (`decodingInfo`, `powerEfficient`).
  Checked in Chromium (`tools/dev/mini-e2e`) and in the Windows smoke
  test, section 7. On the hosted runner YouTube sent VP9 to every
  browser, Edge too: no effect to measure there (RESEARCH.md 12.4).
- D-085: frames begin 0.5 ms after the screen's refresh as DWM reports
  it (`platform::refresh()`), up to 500 Hz; `--frame-timer` keeps the old
  pacing; a `beat` trace line per frame. Smoke section 10 compares both:
  710 of 710 frames on time against 11 late of 699, painting about 2 ms.
- CI: run 35 stopped at the script check (`"$way:"`, now caught by
  `check-ps.py`), 36 cancelled (the trace kind `frame` was taken, renamed
  `beat`), 37 (48265529296, ec59c89) 357 of 357. The YouTube target now
  makes its own Shield pack (a673c9d); run 48265135219 measured 1080p with
  processor time and the codec. From run 38 the smoke log also notes the
  engine's answer about AV1.
- Released as 0.4.5 (releases repository 74e0de7).
- Tests: `cargo test --workspace` 333 passed (155 app, 104 core, 38
  Shield, 36 UI); clippy clean on Linux, Windows and macOS.
### 2026-12-09 (sixteenth session, continued: SKANPro's own memory on YouTube, 0.4.4)
- Measured a YouTube video playing in SKANPro, in the same engine with
  nothing of ours (`crates/skanpro/examples/bare.rs`), in that engine with
  our page script, extensions and a request filter, and in Edge
  (`build.yml` target `youtube`, `tools/ci/measure-youtube.ps1`,
  `tools/ci/regions.cs`, `tools/dev/memory-dump.py`; RESEARCH.md 11.2).
  Run 48249759713 (676b9a6): SKANPro 365.1 MB in all, Edge 372.8, the
  video's renderer the same in all four (after a collection 287.8 in
  SKANPro, 291.0 alone, 284.9 in Edge), 854 x 480 and no frame dropped
  anywhere. SKANPro's own process 20.2 MB: Shield's lists (8.5 MB heap,
  about 9.5 MB live) and softbuffer's bitmap of the whole window (2.5
  MB). The "63 to 75 MB over Edge" of section 11 was YouTube's robot
  page and its timing. The first try (48248340730) reached no port:
  `Invoke-RestMethod -NoProxy` needs PowerShell 7 (`shell: pwsh`).
- D-083: where the dock floats the surface is the top bar alone and the
  system paints the rest in the page's colour (`platform::fill_below`);
  a closed panel, an empty list of suggestions and a hidden floating
  window keep no picture (`Shell::dirty` now keeps a pending repaint, so
  that a panel closed by a press lets its picture go). Measured again
  (48252980627, fe4eaf6): our process 17.4 MB, the bitmap's region gone,
  everything else the same (SKANPro 362.1, Edge 379.0, no frame dropped).
- Run 34 (48252969071, fe4eaf6): 352 of 352, no engine process failed;
  the windows, the downloads panel and the suggestions look as before in
  its pictures. Released as 0.4.4.
- Tests: `cargo test --workspace` 331 passed (153 app, 104 core, 38
  Shield, 36 UI; the snapshots check that a closed panel and no
  suggestions keep no picture); clippy clean on Linux, Windows and macOS.
### 2026-12-09 (sixteenth session, continued: extensions out, themes)
- Run 31 (83617ef): 337 of 337, about 21 minutes; the day's picture
  fetched and drawn, drawn at once after a restart without asking the feed
  again, one's own drawn. Released as 0.4.2.
- Run 33 (6c16cb5): 352 of 352, no engine process failed; released as
  0.4.3. Run 32's lost engine did not come back.
- Run 32 (c60d590): 320 passed, 8 failed. Every check of the store theme
  passed (offered, asked, `theme-on` with #E8F0FE and #1A73E8, the top
  bar and the dock read off the screen, the picture at `50% 100%`, kept
  over a restart, removed). The 8 failures were the four extensions of
  section 9 refused with 0x8007139f: the engine's processes had gone
  about a second after that start (no engine process at rest, its
  debugging port closed). Now traced as `engine-failed`; the new tab
  page's empty blocked-count plate (nothing blocked yet) is hidden.
- Chrome Web Store themes (D-082): `ext/theme.rs` reads a theme's manifest
  (colours, the frame's colour from its picture or its tint, the new tab
  page's picture and where it goes), `Theme::from_store` puts the colours
  on the top bar and on a dock of its own with words that read,
  `wallpaper.rs` keeps the picture and serves it with its sniffed type,
  the panel asks "Use theme?", Settings has "Remove theme" and "Find
  themes". On the new tab page a theme's picture sits at its own size
  where the theme says, and the names sit on plates (the first try, a
  halo of the ground colour around dark words, smudged on a picture).
  Tests: `cargo test --workspace` 331 passed (153 app, 104 core, 38
  Shield, 36 UI); clippy clean on Linux, Windows and macOS;
  `tools/dev/pages-e2e.sh` all passed; `tools/dev/smoke-linux.sh` 85 of 85.
- Extensions (D-079, D-080). Run 29 (7762054): 316 passed, 15 failed
  (Google Translate's 1024-bit developer key refused, the engine's own two
  built-in extensions taken for strays, an extension's window closing as
  it opened, the page an extension names for its removal opening in a
  window of the engine's, and checks that expected the wrong thing). Run
  30 (4df6dc9): 332 of 332; the removal page came from the engine's
  `Secure Preferences` after 4 s and opened in a tab; three extensions at
  once loaded pages about as fast as none, at 360 MB against 246 MB at
  rest. Released as 0.4.1.
- Themes (D-081): the theme colour tints the top bar, the dock and our
  pages (388b6aa, snapshots `tinted-*`); the new tab page's picture (none,
  Bing's of the day, one's own), `wallpaper.rs` and `app/wallpapers.rs`,
  served at a token address; `--wallpaper-feed` for tests, with a stand-in
  feed in `tools/ci/serve.py`.
- Tests: `cargo test --workspace` 319 passed (146 app, 103 core, 38
  Shield, 32 UI); clippy clean on Linux, Windows and macOS;
  `tools/dev/pages-e2e.sh` all passed (once, the reduced-motion eyes
  check failed and passed on the next two runs: watch it);
  `tools/dev/smoke-linux.sh` 85 of 85.
### 2026-12-08 to 2026-12-09 (fifteenth session: the owner's asks after preview 3, then preview 4)
- His 14 asks after preview 3 (2026-12-08 22:05 Berlin, with six
  screenshots and his logo): YouTube's notice of interruptions judged
  toast by toast (D-069), the dock steps aside while he types or reads on
  (D-070, his card), a mini player button on the video and no pop-out by
  itself (D-071), the new tab page (D-072), downloads (D-073), incognito
  windows (D-074), his logo everywhere, the pages made again, Chrome's
  shortcuts. D-076: what the checks for them found.
- The engine: SKANPro, Edge, Chrome and Servo measured on one hosted
  machine (RESEARCH.md 11, run 48172337969). He keeps WebView2 (D-075),
  with RAM cut only where nothing gets worse. Freezing tabs out of sight
  (D-075) was measured in run 24 and narrowed to busy tabs (D-077).
- Installer and updates (D-078), version 0.4.0. Run 25 (2ce41e1): the
  update went through on real Windows by a click (found, fetched,
  checked, the new program with the same two tabs, nothing left, quiet
  removal), but the installer's window was blank: its view served our
  pages at http://skanpro.localhost/, which the navigation handler does
  not take as ours (the browser's views use https). Run 26 (34749bc):
  284 of 285, the remover's copy stayed in the temporary folder (the
  command removing it stood in it). Run 27 (4552cc2): 285 of 285, and
  updates looked for hourly. Publishing as a GitHub release was refused
  to this environment, so releases became folders of
  `skan4life/skanpro-releases` read from raw.githubusercontent.com (the
  feed address changed before any SKANPro went out with the old one).
  Run 28 (f597ad1): 285 of 285, published as 0.4.0 (preview 4).
- Found by the tests on the way: the remover, called in-process by a unit
  test, took the test program's own folder (`target/debug/deps`) with it;
  it now removes only a folder it made in the temporary folder.
- Tests: `cargo test --workspace` 266 passed (100 app, 101 core, 38
  Shield, 27 UI); clippy clean on Linux, Windows and macOS;
  `tools/dev/update-linux.sh` 14 of 14; `tools/dev/pages-e2e.sh` all
  passed. Run 24 (9799a39): 246 passed, 1 failed (Next steps, 5).
### 2026-12-08 (fourteenth session, a new chat; owner's feedback on preview 2)
- The owner's Word file (15:02 Berlin) and his card: the dock floats over
  the page, always shown. Built: D-064 (floating dock in a layered child
  window, small address pill that grows while typing, three suggestions,
  site icons, the active tab folds into a tile while dragged), D-065
  (SKANFkinAD and its panel), D-066 (task manager page, low memory target
  for hidden views, tab sleep on), D-067 (YouTube's notice of
  interruptions hidden), D-068 (dislikes), and the mini player's second
  half (D-063).
- Windows runs 18 (407d37a), 19 (e2041db), 20 (4402817), 21 (74dc539,
  223 of 223) and 22 (a58727b, 225 of 225: Return YouTube Dislike answered
  and the count shows on the button, Google's suggestions arrive, the mini
  player floats by itself and comes back). Run 20 met Google's robot check
  instead of YouTube; the mini player is tested on a page of ours
  (`tools/ci/www/mini.html`) since. Run 21: ureq's native-tls had no roots
  (RootCerts::PlatformVerifier now). Run 18: the
  floating dock, its shadow and the site icons work over WebView2. Runs 18
  and 19 lost the first click on the top bar after a tab's menu: winit
  drops a move to a place a window last heard of, so the main window never
  said the pointer was back; a press from another window than the last
  move now asks the system where the pointer is. Run 19: the task manager
  names the processes and tabs (8 processes, 2 rows with tabs); Return
  YouTube Dislike gave no answer there (failures are traced from run 20).
- Tests: `cargo test --workspace` 211 passed (69 app, 82 core, 38 Shield,
  22 UI); clippy clean on Linux, Windows and macOS; Linux smoke test 76 of
  76; Shield e2e two more checks (the notice); mini e2e 25 of 25.
### 2026-12-08 (thirteenth session)
- A hand-over file for a new chat (`/mnt/project-files/skanpro/
  handoff-skanpro.md`); the owner asked for it, and later the same day
  for the work to go on in a new chat.
- The mini player's way decided (D-063) and its facts written down
  (RESEARCH.md 9.9): the engine's own picture-in-picture window, asked for
  by the browser through the DevTools protocol as a click would ask; a
  page cannot ask for it by itself.
- Test first: the rules in `skanpro_core::mini` (15 unit tests), the
  switch `auto_mini_player` in the settings file (on by default, an older
  file keeps it on), the script `assets/scripts/mini.js` with
  `tools/dev/mini-e2e.sh` (25 checks in a real Chromium; deliberately
  broken ranking, live-stream skip and "forbidden" made five of them
  fail). The page script moved out of `web.rs` into
  `assets/scripts/page.js` and tells the browser when a video goes into
  the window or comes out (`{t:'mini', on}`). `web.rs` can hand the
  script its ask and read the engine's report of it (two tests).
- The main menu has the line "Video thu nhỏ" (Alt+P), greyed until the
  app asks the engine; both smoke tests expect it so. Linux smoke test
  75 of 75; `cargo test --workspace` 194 passed; clippy clean for Linux,
  Windows and macOS. No Windows run spent (still 17): the Windows smoke
  test's two menu checks were changed but have not run on Windows.

### 2026-12-08 (twelfth session)
- Tabs that open behind the page (D-062), test first: a link clicked
  with the middle button or with Ctrl opens behind, in the order clicked,
  and Shift brings it to the front. The rule is in the core
  (`clicks::opens_behind`, `TabStrip::open_from`, twelve unit tests). The
  engines do not say which click asked for a window, so the browser goes
  by the system's word about the last button that went down over a page
  (Windows: `WM_PARENTNOTIFY` to the window around the view; Linux: GTK's
  `button-press-event`), never by the page's.
- Linux: the smoke test has twelve more checks for it and passes whole
  (75 of 75). Two things it brought to light. The browser went black when a
  tab opened behind: wry leaves the window around a view that is made
  hidden on the screen (RESEARCH.md 1); each new view is hidden once
  more now, and a check counts the views on the screen. And a first click
  that did nothing in one run was the test's own doing: `xwininfo` asked
  about no window waits for a click, and one left behind by a stopped
  run took it (TESTING.md).
- Windows: eighteen checks in the smoke test, a plain link among them.
  Run 17 (48064389256, commit c40bbc2): 202 of 202 checks pass, no
  script error. Windows tells our window of every button that goes down
  over a page, with the right button and keys, and the engine asks for
  a window when a plain link is clicked with the middle button or with
  Ctrl. The raw input, written down beside it for that one run, has no
  line for any of the 25 clicks over pages and is out of the trace again
  (RESEARCH.md 9.8).
- The trace has `press` (Windows and Linux) and `window-asked`
  (Windows).

### 2026-12-08 (eleventh session)
- Round 5 on the owner's computer (build d2df65d, 26 starts): YouTube's
  video began by itself in all 25 followed starts, Shield answered the
  question about cookies 19 times without a hang, and no advertisement
  showed with Shield on. So D-058 works, and run 15's failing check was
  wrong, not the browser (D-060; the check asks twice now). But in 13 of
  22 starts the video stood at 0:00 for 9 to 17 s first.
- That wait, followed to its cause (RESEARCH.md 4, "The rule against the
  wait"). YouTube orders it where its advertisements are not shown.
  uBlock's rule against it is in the page in every start, but its code
  rides on script 29 of the page's 42, and the player's first answer is
  often handled before the page is read that far: the rule then never
  hears the order. A first guess (the sign comes before the player
  waits) was measured and was wrong; the rule's own flag, read from
  outside over the debugging line, and the moment its code came into the
  page showed what it was.
- Round 6 on the owner's computer (20 starts, the trial script's part
  `waits`): the rule lost that race in 17 of 18 starts, by about a tenth
  of a second. As the browser ships the video waited 12.5 to 17.1 s (6
  of 6); with the sign said once more it had data after 0.9 to 2.1 s (11
  of 11).
- Built, test first (D-061): Shield's watch on YouTube listens for the
  sign from the start of the page and says it once more when the rule
  has come, and tells the app when a video stays held back all the same
  (Shield's log, kind `wait`; the quick fixes are fetched out of turn).
  `tools/dev/shield-e2e.sh` has a third part for it, a page that arrives
  the way YouTube's does: 46 checks.
- The trial script has the parts `named`, `waits` and `held`
  (TESTING.md); `held` is for builds that carry D-061 and puts nothing
  into the page that Shield could take for the rule.
- Run 16 on real Windows (48047390788, commit ef328fd): 184 of 184
  checks pass, no script error, for the first time. The sound check that
  failed in run 15 passes now that it asks twice (D-060). The exe asks
  Windows for none of Microsoft's C runtime libraries.
- That build on real YouTube, part `held`. Hosted, 9 starts: data in
  store after 0.8 to 3.0 s in all. Round 7 on the owner's computer: 12
  of 12 starts after 0.9 to 2.7 s; in 9 of them the order had come
  before uBlock's rule and Shield said it once more; no video was noted
  as held back and no advertisement showed. The build before it, started
  between the two runs, waited 16.8 and 4.4 s in 2 of 3 starts.
- The part `held` reads what stands behind the rule as well, so a start
  says by itself whether the order came first (Shield's `since`).
- The second preview went to the owner: run 16's build, with the menus.

### 2026-12-08 (tenth session)
- Run 15 on real Windows (48015537325, commit d2df65d): 183 of 184 checks
  pass, no script error. The two faults of the shield's menu are gone
  (D-059), the trace names each request that is kept out, and a page
  nobody clicked on may not start sound.
- Its one failure: a page on a site the browser had named to the engine
  was refused sound all the same. The engine took the naming. So D-058's
  mechanism does not do what it was built for, as far as that page shows.
  Read for it: Microsoft's text for the permission (one sentence),
  Microsoft's own sample (it loads the page again after setting a
  permission), and Chromium 158's source, where the exception for single
  sites hangs on the setting for sound, not on one called autoplay.
  Nothing of that says what WebView2 does with its own kind. It is
  measured before anything is changed ("Known limits").
- The trial script for a person's computer can follow a start from inside
  the page now (parts `answer`, `causes`, `again`; TESTING.md). It checks
  its own tools first, and it is tried on a hosted Windows machine with
  Windows PowerShell 5.1 before it goes to anyone (workflow `pc-script`).

### 2026-12-08 (ninth session)
- Run 14 on real Windows (48001677935, commit e32205d): 178 of 180 checks
  pass, no script error. The three menus work there. The engine's
  debugging port opens when the machine's policy names it (RESEARCH.md
  9.6), so the real pages could be asked for the first time: the video
  played with Shield on, no advertisement in 39 answers of the player;
  the engine's mini video opened and went on with another tab in front; a
  file a site offers lands in the Downloads folder. (The video began 7.8 s
  after its page with Shield on and 2.8 s in a second start with Shield
  paused: one sample each, the first with nothing cached. On the owner's
  computer Shield made no such difference.)
- Its two failures, both in the shield's menu, are fixed, tests first
  where a test can reach (D-059): turning Shield back on for a site did
  not filter the page from its start, and the browser's own pages were
  offered a pause.
- Four rounds on the owner's computer with `tools/pc/try-on-pc.ps1`
  (TESTING.md; RESEARCH.md 10). What they showed: starts in 0.08 s; a new
  profile on a hard disk is slow for its first page; less memory than
  Edge on the same video; the mini video works; Shield empties YouTube's
  plan of advertisements; YouTube's question about cookies stands over
  the first video of every new profile in Europe.
- The owner chose that the browser answers that question with "Accept
  all" by itself (D-057). Built with uBlock Origin's own rules for it: a
  list can be used in part, the part has a switch of its own on the
  settings page, on by default. Checked against the real data pack: only
  YouTube's pages get the rules, other sites nothing from that list.
- The automatic answer uncovered that YouTube's video does not always
  start by itself: the engine's exception for well-known video sites
  depends on a list it reads some time after it starts (RESEARCH.md
  10.5). The browser now names YouTube to the engine itself (D-058).
  Whether that works is for run 15 and the fifth round to show.
- One automatic answer in five hung on "Saving your choice". Open.

### 2026-12-08 (eighth session)
- Run 13 on real Windows (47992436051, commit 948bb43): all 139 checks
  pass, no script error; the exe asks Windows for no runtime library
  (D-055). Its build went to the owner as the first preview.
- That run could not ask the real pages anything: the engine's debugging
  port stayed shut. The runner starts everything as an administrator, and
  an engine started that way takes no word from the environment
  (RESEARCH.md 9.6). The smoke test now tells the engine through the
  machine's policy and notes what the engine was started with. The
  pictures of the run show the video playing six seconds after its
  address was entered, with Shield on and with Shield paused alike.
- The three menus (D-056): what stands in them and what a line does in
  `menus.rs`, the system's part behind `platform::popup_menu` (Windows:
  `TrackPopupMenu`; Linux: GTK; macOS: none yet). On Linux all 62 smoke
  checks pass. On the way seven checks failed from one cause in the test
  itself, a click on a tab that was still sliding: the trace now says
  `dock moving` and where the tabs are when they have come to rest, and
  the tests wait for that (TESTING.md).
- Found in run 13's last picture and fixed, tests first: a tab forgot its
  page's name and count when an address turned out to be a file to keep
  (D-056, last paragraph; RESEARCH.md 9.7).
- The Windows smoke test has a part for the menus (6b, 41 checks) that
  reads each menu from two sides: the app's trace, and Windows itself
  through `native.cs`. It cannot be run here; run 14 will say.
- The owner offered their Windows PC for testing.

### 2026-12-08 (seventh session)
- Run 11 on real Windows (47985837391): 122 checks pass, none fails, no
  script error. It settled which view the engine tells what a site's
  service worker fetches: the view that holds the page, exactly one, and
  never a view made for a window that a page opened (RESEARCH.md 9.2,
  D-054). The run before had tried what the engine's makers advise (one
  view asks for all) and lost second tabs by it.
- The test pages now tell "blocked" from "failed", and the test server
  keeps a record of what reached it: it agrees with the pages request by
  request (RESEARCH.md 9.4).
- The ten visits of that experiment are checks now, and the two checks of
  new tabs judge the worker's requests again. Six more checks start the
  program the way a person does, which no test did: from a folder with
  Vietnamese letters in its name with its data beside it (a file called
  `portable` does that, `paths.rs`), and by a double click with no
  arguments at all. Not run on Windows yet.
- RESEARCH.md has a section 9 on how WebView2 gets a script into a page
  and what it tells of workers, with the run that measured each fact.
- Run 12 (47989550914): all 138 checks pass, the sixteen new ones among
  them, no script error. The program starts from a folder with Vietnamese
  letters in its name and by a plain double click.
- Found while packing the first preview: the exe needed Microsoft's Visual
  C++ runtime libraries, which a person's computer may not have; it would
  not have started there. The C runtime is linked in now (D-055), and the
  smoke test reads the exe for the libraries' names. Waits for run 13.
- YouTube makes videos wait before they start for people who block
  advertisements (RESEARCH.md 4); run 11 showed about twelve seconds of
  it, run 12 none. The smoke test now asks the video page what its player
  does, every half second, through the engine's debugging port, with
  Shield on and with Shield paused on YouTube. The same port probes three
  things that are not built: the engine's own mini video across tabs, a
  video started by a click, and a download. Waits for run 13.

### 2026-12-08 (sixth session)
- M2 Shield, from nothing to working on real Windows in seven runs (5 to
  11): the lists and the data pack (D-037 to D-039), the engine on its own
  thread (D-040), updates (D-041), the page script (D-042), what is judged
  (D-043), pausing a site (D-044), the problem log (D-045), the settings
  section, the count beside the shield.
- What real Windows taught, each with a run that showed it: a frame's
  document has to wait for its script (D-046) and the tab's own must not
  (D-051); a window that a page opens gets its script first and its
  requests watched after (D-047); a script handed over during a journey
  arrives late unless the page starts afresh, so it is sent after the tab
  as well (D-053); a service worker with fixed routes can hang for ever
  while starting, and is stopped after a second and a half (D-052, the
  engine's issue 5764).
- The icon (D-048), the exe's manifest and version information (D-049),
  one SKANPro per profile with hand-over of addresses (D-050).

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
