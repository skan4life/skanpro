# UI design

The owner's brief: bouncy, a little glass, must not look AI-made, simple,
easy to read, uncluttered, one clear focal point. Tabs live in a dock at the
bottom, like the macOS Dock.

## Character
A quiet instrument. Warm neutral surfaces, one accent colour used sparingly,
real spring physics. What we avoid on purpose because it reads as generated:
purple or indigo gradients, glow blobs, sparkle icons, emoji in the chrome,
centred marketing copy, everything rounded to the maximum, drop shadows on
everything.

The focal point is the page. In the chrome, the focal point is the address
pill: it is the only centred element in the top bar and the only one with a
surface of its own.

## Layout (logical pixels)
```
+--------------------------------------------------------------------------+
| <  >  R            [  lock  youtube.com               ]      S 12  ...  _ # X |  top bar, 44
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
- Dock strip: a centred pill that holds one tile per tab and a "+" tile.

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
- Drag a tile sideways to reorder. Middle click closes. Right click opens the
  tab menu.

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
| bg         | #F3F1EC    | #1B1A18    |
| surface    | #FCFBF8    | #2A2926    |
| ink        | #1D1C1A    | #ECEAE4    |
| ink-2      | #6B6860    | #A19E96    |
| hairline   | ink at 9%  | ink at 12% |
| accent     | #F0591C    | #FF7A45    |
| ok (shield)| #1F7A4D    | #5BC98F    |
Theme follows the OS by default; settings can force light or dark.

## Type
System UI font (Segoe UI on Windows, SF on macOS). 13 px in the address pill,
12 px in dock chips, 11 px for the Shield count. Weights 400 and 600 only.

## Icons
Drawn as vector paths in `skanpro-ui/src/icons.rs`, 1.5 px strokes, round caps.
No icon font, no bitmap assets.

## Text rules
Every visible string goes through i18n. Vietnamese is the default. Labels are
short verbs or nouns; no exclamation marks; no jargon.
