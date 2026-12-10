# UI design

The owner's brief: bouncy, a little glass, must not look AI-made, simple,
easy to read, uncluttered, one clear focal point. Tabs live in a dock at the
bottom, like the macOS Dock.

## Character
A quiet instrument that looks like part of the computer it runs on. Neutral
grey chrome (the same family as Windows 11 Mica and the macOS window frame),
the operating system's own accent colour, real spring physics. The only
colour that is ours to add comes from the sites themselves: their icons in
the dock.

What we avoid on purpose because it reads as generated: cream backgrounds
with a clay or terracotta accent, purple or indigo gradients, glow blobs,
sparkle icons, emoji in the chrome, centred marketing copy, all-caps
eyebrow labels, identical rounded cards with the same soft shadow,
everything rounded to the maximum, drop shadows on everything.

Boldness is spent in exactly one place: the dock and the way it moves.
Everything else stays still and plain. In the top bar the focal point is the
address pill: the only centred element and the only one with a surface of
its own.

## Layout (logical pixels)
```
+--------------------------------------------------------------------------+
| (<  >  R)          [  lock  youtube.com               ]     (S 12  ...) _ # X |  top bar, 38
+--------------------------------------------------------------------------+
|                                                                          |
|                               web page                                   |
|                                                                          |
+--------------------------------------------------------------------------+
|              ( [f] [f] [ f  Active tab title ] [f] [f]  [+] )            |  dock strip, 64
+--------------------------------------------------------------------------+
```
- Top bar: back, forward, reload on the left; address pill in the middle
  (max width 720); Shield button with the page's blocked count and the menu
  button on the right; then the caption buttons on Windows. macOS keeps its
  traffic lights on the left, so the navigation buttons start after an inset.
- Since D-092 the top bar (38 high) has no strip of its own and no hairline
  under it: its ground is the colour at the top of the page in front (the
  theme's on SKANPro's own pages, under a store theme, where the page gives
  none, or with `top_follows_page` off), fading over about 150 ms. Back,
  forward and reload share one glass pill, the buttons right of the
  address another (30 high, radius 15): shadow 4 px blur 1 px down, the
  theme's top colour at 96 %, the dock's pill colour, its shine from 45 %
  to nothing downwards, a 1 px rim in the pill edge colour. The right pill's
  left edge follows a spring (420/26) as buttons come and go. Hover and
  press glows are round (2.5 px in from the button, pressed 90 %). Caption
  buttons: ink #1B1B1F on a ground lighter than luminance 0.36, else
  #F2F2F5; hover is that ink at 9 %, press 16 %, close red as before.
- The address pill: 30 high, the theme's top colour under its surface, a
  pill-edge rim and a shadow (4 px blur, 1 px down; 7 px and 2 px raised).
  Under the pointer it swells 14 px wider and 2.8 px taller around its
  middle on the bouncy spring (380/18), its surface halfway to the focused
  one; pressed, it opens to its wide size on a spring (420/26) that
  overshoots about 8 %.
- Pinned shortcuts (D-093, D-161): chips 30 x 30, 2 px apart, in a glass
  pill like the navigation pill, its inner end 10 px short of the address
  pill at rest (minus half its swell), growing outwards towards the
  navigation pill (no closer than 10 px to it). Inside out: the newest pin
  next to the address, older ones further out; "»" on the outer end holds
  what does not fit, oldest first. Out at rest by default; while the
  address pill opens wide they move out with its left edge every frame,
  folding behind "»" as room runs out, and come back on the same springs.
  Coming out, each chip pops 28 ms after the one before from the inside
  (the last by 220 ms) on the bouncy spring, growing from nothing, the
  glass pill growing out of its inner end (a little past and back). With
  the setting off: out of sight at rest, out when the pointer has rested
  90 ms in the bar, back 450 ms after it leaves, out 1.8 s after a pin is
  made. The icon is 16 px in a chip (pressed 90 %); a site without one
  gets its first letter on a tile of its colour (radius 28 % of the
  tile). Under the pointer a chip's glow is the buttons' hover glow and
  the address pill shows a 13 px filled star, the title in ink and the
  site in ink2.
- The pin button (D-093, D-160): 24 px, 3 px in from the address pill's
  right end, a five-pointed star 15 px (pressed 88 %), the zoom capsule
  moving left to make room; outlined in ink2 on a page that is not
  pinned, filled in the accent on one that is. Shown on every page that
  can be pinned, the pointer on the pill or not, and while the pill is
  pressed, until something else is typed; the resting address keeps its
  room at both ends so it stays centred. It bounces (spring kicked to 6,
  from at least 0.85) when a pin is made or taken away.
- Dock strip: a centred pill that holds one tile per tab and a "+" tile.
- A page's size (D-090): while it is not the default, a capsule at the
  right end of the address pill, 4 px in from its edges: a 13 px
  magnifier (plus when bigger, minus when smaller), 3 px, "110%" in
  11.5 px semibold, 7 px padding each side. Accent at 22 % (dark) or
  13 % (light), its ink the accent mixed into the text colour; it glows
  under the pointer and dips to 92 % under a press. It pops in from 30 %
  with a spring, bounces on every change, shrinks to nothing at the
  default (jumps with less motion), and the address's text makes room for
  it as it grows. Not shown while the address is being typed in.

## Dock geometry
| Preset  | strip | pill | tile | active chip max |
|---------|-------|------|------|-----------------|
| S       | 52    | 40   | 30   | 160             |
| M (default) | 64 | 48  | 36   | 190             |
| L       | 76    | 58   | 44   | 220             |
| Compact (toggle) | 44 | 34 | 26 | no title      |

- Inactive tab: square tile with the favicon (or the first letter of the site
  on a tinted tile when there is no icon).
- Active tab: a wider chip, favicon plus title, with a close button on hover.
- Fitting: when tabs do not fit, first the active chip gives up its title
  width, then every tile shrinks toward 24 px, then the dock scrolls
  (wheel or drag) and keeps the active tab in view. Edges fade when scrolled.
- Drag a tile sideways to reorder (D-162): picked up, it jumps a little
  (lift spring kicked by 6) and rides on a soft shadow (9 px blur, 4 px
  down), held exactly under the pointer while the others make room; let
  go, it springs into its place and lands with a bounce (pop kicked by
  -3). Reduce-motion keeps neither kick. Middle click closes. Right click opens the
  tab menu.
- Where a new tab stands: one from the plus button or Ctrl+T, at the end.
  One that a page opens, right beside that page, in front. A link
  clicked with the middle button or with Ctrl opens behind the page and
  the page keeps the screen; several of them stand after it in the order
  they were clicked. Shift with either brings the tab to the front
  (D-062).

## Menus
SKANPro draws its menus itself (D-089; until then they were the system's,
D-056): the main menu, a tab's, the shield's and a page's right-click menu.
They are drawn like the panels, in the window over the page, in the
theme's surface with a 12 px radius and a soft shadow. A menu springs out
of the point or the button it was opened from (bouncy), its highlight
slides from row to row, a pressed row dips to 95 % and springs back, and
the chosen row blinks once (90 ms) before the menu goes. Rows are 32 px,
rules 9 px, a line of words 28 px; the menu is 196 to 360 px wide, 6 px
in from the window's edges. A tick or an icon gets a column of its own
before the words; a line that opens more rows has a chevron, and its rows
take the menu's place with a line back at their top. Up, Down, Enter and
Escape work as in a system menu; the page gets the keyboard back after.
Where the shell has no window over the page, the system's menus stay.
- The menu button (three dots): New tab, New incognito window, Reopen
  closed tab, a rule, History, Downloads, Extensions, a rule, Mini player
  (Alt+P; "Put the video back" while the page's video is in the window),
  a rule, SKANFkinAD, Task manager, Settings, a rule, Quit. Each line
  names its shortcut at the right. Only what the browser can do today
  stands in it: a line that does nothing teaches people not to look.
- History (Ctrl+H) and Downloads (Ctrl+J) open panels, not tabs, where
  the dock floats (D-170, D-171): they spring out of the menu button and
  the downloads button like a menu, 372 and 340 px wide, scroll inside,
  and go away on a press anywhere else or Escape; no close button. The
  history panel: a search box with the keyboard, the pages by day (Today,
  Yesterday, weekday, date), each row the site's icon or letter on its
  tint, title, site, time (an x on hover), and "Open the History page" at
  the foot.
- A tab, by a right click: Reload, Duplicate, a rule, Close tab, Close
  other tabs. The click does not switch to that tab.
- The shield: how much was kept out of the page in front (a line that only
  says so), Pause on this site or the way back, a rule, Open SKANFkinAD.
  Where the dock floats, the shield button opens SKANFkinAD's panel
  instead: the count and the switch for this site, then two lines that
  turn the panel to its settings and to its log, with a back arrow; only
  the settings' last line opens the settings page (D-102).
- A page, by a right click: SKANPro's lines for what was clicked first (a
  link: Open in new tab, Open in incognito window; a picture: Search image
  with Google Lens, with the search icon; a video: Search this frame with
  Google Lens, Mini player; selected words: Search Google for "the
  words"), a rule, then the engine's own lines in its order and words.
- On a video (page.js, D-071, D-120, D-172): glass buttons at its right
  edge while the pointer is on it: the switch "Pop out when you switch
  tabs" (the same switch as on SKANPro's pages, accent when on, a knob
  with the mini player's picture), the mini player's button at the
  middle, the download button under it. On YouTube the switch sits in the
  player's own row before the settings wheel instead, with its words in a
  small dark bubble above it.
A line that cannot be picked now stays in its place, greyed (nothing to
reopen, no other tabs to close): menus that change their length make the
hand miss. A page's menu opens with its corner at the click, the corner
that keeps it inside the window. The button's menus hang under the button
with their right edges in line, a tab's menu above the tab with their left
edges in line. A click on a menu's own button closes it. macOS has no
menus yet.

## Settings
One centred column of groups beside a side list of the parts (a row of
icons under 860 px), a search at the top, and one memorable thing: a small
SKANPro at the top of Appearance that shows the theme, colour, new tab
picture and dock as they are chosen (D-100). Every setting has an info dot
after its name (D-101): pressed, it says what the setting is, what on does
and what off does, the current one ringed. A new row needs `data-info`
with its key, a `.name`, its control, and the words `<key>.on`,
`<key>.off` (and `<key>.hint` when it needs a sentence of what it is) in
both languages. Long choices open a menu of ours, never the system's.

## Motion
All motion is a damped spring integrated per frame; nothing uses fixed-time
easing. Two presets:
- bouncy: stiffness 380, damping 18 (visible overshoot) for hover lift,
  press, tab pop-in and the active chip.
- snappy: stiffness 520, damping 34 (almost no overshoot) for layout shifts.
Effects: hover lifts a tile 4 px and scales it to 1.12; press squashes to
0.92; a new tab pops in from 0.4; a closing tab collapses its width.
The event loop only wakes for frames while a spring is still moving.
Setting "Reduce motion" makes every spring settle at once.

## Glass
v1 paints the glass itself: translucent pill over a soft gradient strip,
1 px inner highlight on the top edge, hairline outline, one soft shadow under
the pill. Real OS blur (Mica on Windows 11, vibrancy on macOS) needs an
alpha-aware presenter and is planned for the lightness milestone.

## Colour tokens
| Token      | Light      | Dark       |
|------------|------------|------------|
| bg         | #F4F4F6 to #ECECEF | #232326 to #1C1C1F |
| surface    | white at 78% | white at 7% |
| ink        | #1B1B1F    | #EDEDF0    |
| ink-2      | #62626B    | #A2A2AB    |
| ink-3      | #9898A1    | #70707A    |
| hairline   | ink at 9%  | ink at 10% |
| accent     | system accent (default #0067C0 on Windows, #007AFF on macOS) | system accent (default #4CC2FF / #0A84FF) |
| ok (shield)| #1A7F4B    | #5BC98F    |
| danger     | #D93025    | #F2675C    |

The neutrals carry a trace of blue so they sit well next to Mica and the
macOS frame; they must never drift warm (the first palette was a warm cream
with an orange accent and was dropped for looking like a generated page,
see DECISIONS.md D-022). The accent is used for exactly four things: the
loading segment in the address pill, the loading arc on a tab, the caret and
selection in the address bar, and switches that are on. Theme follows the OS
by default; settings can force light or dark. The internal pages (new tab,
settings) receive the same tokens from the app, so page and chrome always
match.

A theme colour the person picks (not the system's) also tints (D-081,
`Theme::tint`): the bars' background takes 12 to 15 % of it, the dock's
pill and the address pill a little, and the pages get the same tinted
`bg` and `surface`. The text colours stay as they are, so contrast does
not change.

The new tab page's picture (D-081) fills the page behind everything,
`object-fit: cover`, and fades in once decoded (0.35 s, none with reduced
motion). A veil darkens the top 32 % (from 22 %) and the bottom 38 % (to
38 %), where words sit on it; on it the sites' names, the blocked count
and the credit are white with a soft shadow, the tiles and the search pill
keep their surface. The credit sits in the bottom right corner, one line,
clear of the dock in the middle (`max-width: 50vw - 250px`), and goes
below 760 px.

A theme from the Chrome Web Store (D-082) puts its toolbar colour under
the top bar and its frame colour under the dock (`Theme::from_store`; the
dock has a `Theme` of its own, `Theme.dock`), and its words where they
read at 4.5:1, else black or white. Our pages take the tint of its
livelier colour; the new tab page stands on its `ntp_background`. Its
picture is not stretched: it sits at its own size where the theme says,
on that ground, without the veil, and the sites' names and the blocked
count sit on small plates (`surface`, a hairline ring, fully round) so
they read on the picture and off it.


## The new tab page's search box and eyes (D-130, D-132)
The search box is a 48 px pill (radius 24, one soft shadow); focused it
rises 1 px and grows to 1.012, pressed it gives to 0.985. Its rows open in
a card 8 px under it, as wide, radius 18, over the tiles, with a spring
(`hits-in`); a row is 42 px, radius 12, an icon (the site's favicon or a
glyph), the main text and a quieter detail; the row picked by the arrows
and the one under the pointer have the hover background, a pressed row
gives to 0.98. The × to clear pops in when there is text and gives to 0.8
when pressed.

The eyes sit 188 px wide above the box (156 below 640 px). With a picture
behind the page they perch at the top, 112 px wide, 16 px down, with a
drop shadow, at the middle or a fifth in from either side, whichever is
calmest on the picture; their place above the box keeps its room. Their
springs: pupils 170/17, lids 900/38 (upper) and 420/28 (lower), the body
260/15, its stretch 520/14 (it wobbles back). Pupils go 36 x 26 units (of
1024) toward what they look at, the lids are a darker pink toward their
edge with a lash line. Nothing moves with less motion or `eyes_lively`
off, and the cursor no longer says they can be pulled.

## The eyes' faces, on every logo (D-150, D-151)
Two eyes have to say everything, so a face is a few strong parts, never
many small ones, and every face is a pose the springs move to (no frames
drawn by hand):
- Lids: how far down (0 open to 1 shut), the upper ones tipped toward
  the middle (cross) or away (sad, worried), the lower ones up for a
  smile (happy, laugh, yummy). Wink: one shut, the other smiling.
- Brows (`#D8424A`, the glasses' red, darker): hidden at rest, they come
  only with a face that needs them: up for surprise, tipped in for anger,
  out for sadness, one higher for curious.
- Pupils: size (small with fear, big and shiny when cute), or a shape in
  their place: heart (love), star (excited), spiral (dizzy), ✕ (struck).
- Around: blush under the lenses (shy, love, cute, hugged), tears down
  the cheeks (sad: one; crying: two from each eye, with sobbing), the
  anger mark top right, a sweat drop (nervous, scared), drool (yummy),
  hearts up (love), sparkles (excited), "!" and "?" over the glasses, "z"
  (asleep), sunglasses (proud, incognito, a double click), the pirate's
  patch with its strap, a hat on Christmas, the new year and Tết (mai
  flowers). Small logos (the settings' corner, the preview) leave the
  marks around out.
- The body: hops (excited, happy), trembles (scared, struck), sways
  (sleepy), sobs, squashes when it lands; pulled it stretches like rubber
  (30 px at 188 px wide, as far for its size).
- Each face holds about 3 s and then eases back; a new face clears the
  old one's marks first.

## Type
System UI font (Segoe UI on Windows, SF on macOS). 13 px in the address pill,
12 px in dock chips, 11 px for the Shield count. Weights 400 and 600 only.

## Icons
Drawn as vector paths in `skanpro-ui/src/icons.rs`, 1.5 px strokes, round caps.
No icon font, no bitmap assets.

## The app icon
`assets/icons/skanpro.ico` (Windows), `skanpro.icns` (macOS), `skanpro.png`
(512 px), all drawn by `tools/icon/make.py` (D-048). A graphite plate with
rounded corners (top `#2D2D33` to bottom `#1C1C20`, a faint light rim), the
dock as a strip of glass in its lower half with four places, three small
tabs at rest in them, and the tab of the second place in the air above,
turned by ten degrees, in yellow `#FFC629`: the one that hops. The yellow
belongs to the icon alone; inside the browser the accent stays the
system's (D-032).
From 16 to 32 px the picture is set by hand on whole pixels (no turn, and
at 16 px three tabs in all); from 40 px up it is laid out by proportion. Change the numbers at the top of the script and run it again;
then look at every size, the small ones enlarged, before committing.

## Text rules
Every visible string goes through i18n. Vietnamese is the default. Labels are
short verbs or nouns; no exclamation marks; no jargon.
