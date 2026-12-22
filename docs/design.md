# Sone: UI spec

The app is Sone; the code and this document still call it dial.

dial is a pocket calculator for the house. The top of the window is the **display**, full width
and up behind the traffic lights: beside them the room's name, a few annunciator flags and the
**equalizer button**; under them a picture of the selected room's speakers, what is playing,
and the volume as one big numeral over a printed 0-100 ruler. Under it is a **keypad**: a tray
of **room keys** (each shows that room's speakers) and one row of **transport keys** (previous,
play/pause, next). The ruler has a knob to drag and a **mute button** at its right end. The
equalizer button opens the **Sound page**
in the display's body, in place of the picture and numeral. Amber always means "on" or
"playing", on the thing itself: there are no indicator dots.
Typing a number and pressing Return sets the volume.

This is the "Calculator" design (`docs/design/calculator/spec.md`) after both judges' must-fix
items and the grafts from the other two designs. Where the two disagree, this file wins.

Scope: transport, volume and mute (room and group), tone, home theatre, sub, balance. Rooms are
grouped in another app (the Sonos app); dial shows a group and steers its volume and mute. Not
in scope: grouping, play modes, the sleep timer, sources, favourites, queues, search, alarms,
album art, setup.

The GROUP, MODE and SLEEP function keys and their pages (grouping, shuffle, repeat and
crossfade, the sleep timer) were removed, with the `SLEEP`, `REPEAT` and `SHUFFLE` flags, the
house keys (`GROUP ALL`, `UNGROUP ALL`, `PAUSE ALL`; `⌥space` still pauses every room) and
⌥-click on a room key. dial-sonos keeps the protocol for all of them. Then the `SOUND` function
key and its row gave way to the equalizer button on the display, and the transport flag
(`PLAYING`, `PAUSED`, `STOPPED`, `RECONNECTING`) went: the play key, the picture and the line
already say it.

## 0. Mockups

`docs/design/final/` holds the reference renders. All are 2x PNGs drawn by headless Chrome from
`docs/design/final/src/{index.html,dial.css,dial.js}` (`./render.sh` re-renders them). The HTML
uses only effects GPUI 0.3 can draw; `dial.js` `metrics()` and the page `need` functions were
the layout algorithm of section 2, which the GPUI build ported 1:1 before it dropped the
function row.

| File | What |
|---|---|
| `01-main-playing-{light,dark}.png` | Living Room playing a track, 320 x 540 |
| `02-main-paused-{light,dark}.png` | Bedroom paused on line-in (prev/next disabled, as the source reports) |
| `03-group-{light,dark}.png` | Group page: Living Room + Kitchen, Bedroom can be added |
| `04-sound-living-room-{light,dark}.png` | Sound page for the Living Room on TV: tone, home theatre, surround channel row |
| `05-discovering-{light,dark}.png` | Looking for speakers (after the first 400 ms) |
| `06-no-speakers-{light,dark}.png` | Nothing answered in 10 s |
| `07-min-300x480-{light,dark}.png`, `08-max-380x660-{light,dark}.png` | Main screen at the minimum and maximum window size |
| `09-states-{light,dark}.png` | TV plate, muted, typing a volume, grouped, after Pause all, write failed, room offline, polling, key map, Mode and Sleep pages keeping the volume row, Mode on TV, Bedroom and Kitchen Sound pages, grouping pending, the blank first 400 ms |
| `10-fit-at-minimum-light.png` | The tallest pages at 300 x 480 |
| `11-sizes-{light,dark}.png` | All five size corners side by side |
| `12-group-max-light.png` | Group page at 380 x 660 |
| `art/*.svg` | The app's regular drawings, which the mockups draw; `tools/art/gen.py` writes them, with `dial.js`'s `LAYOUT` block from the same layout records, and `tools/art/check.py` fails if either drifts. `group.svg`, `layout.json` and `gen-v2.patch` are the preview art the final art started from (section 13) |

The mockups show what a frame looks like. Where a mockup and this text disagree on behaviour,
this text wins. dial draws only the dark renders' palette. They predate the removal of GROUP,
MODE and SLEEP and of the function row, and
are not re-rendered: they still draw four function keys and the transport flag, their sizes
follow the old layout, and `03`, `09`, `10` and `12` draw the removed pages, `09` the removed key map too. The app's own shots
(`tools/shot.sh`, `docs/screenshots/`) show the screen as it is.

## 1. Window

| | Content size (pt) | Why |
|---|---|---|
| Default | **320 x 470** | Four 68 pt key columns and a 245 pt display body |
| Minimum | **300 x 420** | The display body keeps 172 pt and every Sound page fits (section 2.3) |
| Maximum | **380 x 600** | Wider than 380 the keys become slabs; taller than 600 the display passes its width and looks empty; the art raster stays at or below 448 px |

- The aspect ratio is free. Every shape inside the box is handled by the layout algorithm.
- `WindowOptions`: `window_bounds` the remembered size (else 320 x 470) centred on the main
  display, `window_min_size` 300 x 420, `titlebar` with `appears_transparent: true`,
  `traffic_light_position: (14, 14)` and title `Sone` (not drawn). Right after `open_window`,
  set `contentMaxSize` 380 x 600 and `FullScreenNone` on the NSWindow
  (`docs/research/gpui.md` section 2). The green button then zooms to the maximum.
- Programmatic resizes ignore AppKit's limits; clamp them yourself, including the remembered size.
- The top 38 pt is the title strip and the drag area (`window_control_area(Drag)`), over the
  display's title row (section 5.1). The traffic lights belong to AppKit; the room's name
  starts at x 86, right of them, and the equalizer button takes its own clicks. There is no
  brand print.
- Opaque background (the shell gradient), no vibrancy. One window; closing it quits.
- dial remembers the window size and the selected room between launches.

## 2. Layout

All numbers are points. Compute everything from `window.viewport_size()` in `render()`; it is a
handful of arithmetic and costs nothing. Elements are absolutely positioned from these numbers;
flex is used only inside a key or a row.

### 2.1 Constants

| Name | Value | Meaning |
|---|---|---|
| `P` | 12 | outer margin (left, right, bottom) |
| `G` | 8 | gutter between columns and between key rows |
| `T` | 38 | title strip, over the display's title row |
| `gD` | 10 | display to room tray |
| `gT` | 12 | room tray to transport row (holds the printed group bracket) |
| `DMIN` | 172 | smallest main-screen display |
| `DMAX` | `round(0.8 Dw)` | display height at which the keys start growing instead |

### 2.2 Main screen

```
C      = (W - 2P - 3G) / 4                 column width
Dw     = W - 2P                            display and keypad width
key    = clamp(round(0.84 C), 48, 60)      transport row
tray   = clamp(round(1.06 C), 64, 82)      room-key row
chrome = T + gD + tray + gT + key + P
D      = H - chrome                        display height

if D < DMIN:  need = DMIN - D
              key  = max(48, key - ceil(need / 2));  need -= old key - key
              tray = max(64, tray - max(0, need));    recompute D
if D > DMAX:  extra = D - DMAX
              tray = min(96, tray + round(0.4 extra)); extra -= tray growth
              key  = min(68, key + floor(extra));  recompute D
```

Column `i` starts at `x = P + i (C + G)`; `n` columns span `n C + (n - 1) G`. From the top:
title strip, display (`D`), `gD`, tray, `gT`, transport row, `P`.

| Window | C | key | tray | D |
|---|---|---|---|---|
| 300 x 420 (min) | 63 | 57 | 70 | 221 |
| **320 x 470 (default)** | **68** | **68** | **85** | **245** |
| 380 x 600 (max) | 83 | 68 | 96 | 364 |
| 300 x 600 | 63 | 68 | 96 | 364 |
| 380 x 420 | 83 | 60 | 82 | 206 |
| 340 x 540 | 73 | 68 | 96 | 304 |

The transport row is a 1-column key, a 2-column key, a 1-column key.

### 2.3 The Sound page

The Sound page replaces the display's body: the picture, numeral, line and ruler. The title
row, the tray and the transport row stay. The page keeps at least 4 under the title strip and
14 at the body's bottom; it takes the first of these that fits the body (`D - 18`):

1. Regular rows: gaps 14, latch keys `clamp(key - 4, 46, 60)`.
2. Compact rows: gaps 10, latch keys 44.
3. Compact rows with the gaps narrowed by the shortfall over their count, down to 6.
4. And then the transport keys shrink (to 48), then the tray (to 64), so the body grows by what
   they give; the window's rows still sum to `H`.

Only a soundbar or a stereo pair with a Sub on short, wide windows needs step 4. Its rows, in
order: bass and treble faders 40, then (home theatre) bracket gap 22 + latch row + gap + channel row 40, or
(otherwise) gap + latch row + gap, then balance (fader 40 + gap + 6) if a stereo pair, then sub
channel row 40 if a sub. The page is centred in the body, with at least 4 above it and 14 under
it when it fills the body.

Results (these are the layout unit tests): gap, latch key, need, body, keys.

| Page (fixture) | 300 x 420 | 320 x 470 | 380 x 600 |
|---|---|---|---|
| Kitchen (`soundKitchen`) | 14, 53, 107, D 221, keys 57 | 14, 60, 114, D 245, keys 68 | regular |
| Living Room (`sound`) | 14, 53, 169, D 221, keys 57 | 14, 60, 176, D 245, keys 68 | regular |
| Bedroom (`soundBedroom`) | 10, 44, 200, D 221, keys 57 | 10, 44, 200, D 245, keys 68 | 14, 60, 228, D 364, keys 68 |
| Playbar + Sub (no fixture; the tallest page a room can have) | 8.5, 44, 203, D 221, keys 57 | 10, 44, 206, D 245, keys 68 | regular |

A home theatre is never a stereo pair, so no page has both the surround row and balance.

### 2.4 Display

The face spans the window's width from its top edge down to `T + D`. Its title row, centred on
y 20 (the traffic lights'), and its body, `D` tall under the strip, inset `P` like the keypad:

```
header    x 86 to 12 before the equalizer's glyph, height 18
equalizer 30 x 24 centred on y 20; its 18 pt glyph's ink ends 14 from the window's right
          edge, mirroring the traffic lights 14 from the left (the hover pill reaches past it)
footer    top D - 56: now-playing line 17, gap 13, ruler 14, bottom padding 12
ruler     x 23 to 12 before the mute glyph less 9 (the knob overhangs 9 at each end)
mute      30 x 24, centred on the ruler's track; its glyph ends at the numeral's right edge
body      top 10, bottom D - 62          Bh = D - 72
N        = round(clamp(min(0.56 Bh, 0.26 Dw), 44, 96))     numeral size
numBox   = round(1.22 N)                                   two tabular digits
rw, rh   = art bounds width / 160, height / 160            from the art layout record
S        = clamp(min(224, (Dw - 44 - max(numBox, 92) - 14) / rw, (Bh - 2) / rh), 64, 224)   art square
```

92 is the widest numeral caption: `GROUP VOLUME`, 88.5 pt at 9 pt Bold tracked 0.12 em, plus its
3 pt inset (`dial_kit::layout::CAPTION_BOX`). Without it the caption runs into the Playbar at
the minimum size; `dial.js` still sizes against `numBox` alone, so the mock overlaps there.

- The art square is placed so its **visible** bounds start at x 22, 8 in from the now-playing
  line and the ruler (which start at 14), and are centred vertically
  in the body (2 pt lower for the wide, low Playbar and Five pair).
- Numeral: right edge 22, 8 in from the mute button's glyph (at 14), top `10 + (Bh - 0.86 N - 14) / 2`, caption 2 pt below it,
  right-aligned, in a box `N` tall whatever it shows. `100`, set or typed, is drawn at `0.8 N`,
  or smaller if it and the caret would not fit `numBox`, on the baseline of `N`-sized digits.
- Message states (discovering, no speakers): the picture keeps the left; the message column
  starts 16 pt right of the picture's visible bounds and takes half of `Dw`. No numeral, no footer.
- Message states have no equalizer; their header runs to the numeral's right edge.
- At the default size: Bh 173, N 77, Playbar square 162 (visible 144 x 58).

## 3. Type

One family: the system font (`.SystemUIFont`, SF Pro). CoreText picks the Display optical size
for large sizes. Thin, Light, Normal, Medium, Semibold and Bold resolve in GPUI on this Mac
(`docs/design/calculator/gpui-check/fonts.png`). Do not load `.SF NS Rounded` or any other font.
Every number uses `FontFeatures([("tnum", 1)])`.

| Role | Size / line | Weight | Tracking | Colour |
|---|---|---|---|---|
| Volume numeral, full | N (44-96) / 1.0 N | Light 300 | 0 | `ink`; `ink-3` muted |
| Room name (title row) | 15 / 18 | Semibold | 0 | `ink`; the `+ Kitchen` part Medium `ink-2` |
| Now-playing line | 13 / 17 | title Semibold `ink`, rest Regular `ink-2` | 0 | |
| Feedback message (same slot) | 13 / 17 | Regular | 0 | `ink` |
| Source tag (`AIRPLAY`) | 9 | Bold caps | 0.10 em | `ink-2` |
| Annunciator flag | 9 / 12 | Bold caps | 0.09 em | `ink-2` |
| Numeral caption (`GROUP VOLUME`, `OFFLINE`, `⏎` while typing; none for the plain volume, muted or not) | 9 / 12 | Bold caps | 0.12 em | `ink-2` |
| Key legend | 10.5 / 12 | Semibold caps | 0.08 em | see section 5.3 |
| Key legend, 8+ letters | 9.5 / 12 | Semibold caps | 0.04 em | as above |
| Room-key name | 11 / 13 | Semibold | 0 | `ink-2`; `ink` when selected |
| Bracket label (`HOME THEATRE`) | 8.5 / 10 | Bold caps | 0.14 em | `print` |
| Fader label | 10 / 12 | Semibold caps | 0.08 em | `ink-2` |
| Fader value | 13 / 14 | Semibold, tnum | 0 | `ink` |
| Message lines (discovering, no speakers) | 12.5 / 17 and 11 / 15 | Regular | 0 | `ink-2` |
| Tooltip | 11 / 14 | Regular | 0 | system tooltip look: `ink` on `display`, 1 pt `key-edge`, radius 6 |

**Tracking in GPUI.** `TextStyle` has no letter spacing or text transform in 0.3. Write capitals
in the source. A tracked legend is shaped once, keeping the font's kerning, and each glyph is
painted at its shaped x plus `size * em` for every glyph before it (`dial_ui::legend::Tracked`).
One flex child per glyph with `mr(size * em)`, as the first GPUI check did, drifts wide: GPUI
rounds each text element's width up to a whole point, about 13 device px over `CROSSFADE`. A
full draw measured 0.1-0.4 ms either way. Never track mixed-case text.

## 4. Colour

dial is dark only, whatever the system's appearance; the mockups' light palette is not used.
Hex is `RRGGBB` or `RRGGBBAA`. Warm greys. One accent, the icon's vermilion, used only for the play
key, the icons of engaged latch keys, the open equalizer's caps, the typing caret and the floor
glow under a playing speaker. It is never
text.

| Token | Value | Used for |
|---|---|---|
| `shell-top` / `shell-bot` | `#232322` / `#1A1A19` | window background, 180° gradient |
| `display` | `#0D0D0C` | display face, tooltip |
| `display-edge` | `#FFFAF012` | display hairline (inset, spread 1) |
| `display-inset-1` / `-2` | `#000000BF` / `#00000066` | display recess shadows |
| `ink` | `#F3F1EC` | primary text, icons, ruler fill |
| `ink-2` | `#ADA9A1` | every secondary text that carries information |
| `ink-3` | `#66625C` | disabled legends, ticks, the muted numeral; never information |
| `ink-4` | `#F3F1EC1A` | ghost key ring, plate ring |
| `print` | `#ADA9A1` | faceplate printing: section labels, brackets |
| `sel` | `#F3F1ECC7` | selected-room ring |
| `key-top` / `key-bot` | `#3A3936` / `#302F2D` | raised key |
| `key-hover-top` / `-bot` | `#41403D` / `#363533` | hovered key |
| `key-down-top` / `-bot` | `#252423` / `#2A2927` | pressed or latched key |
| `key-edge` | `#FFFAF012` | key hairline |
| `key-hi` | `#FFFAF017` | top inner highlight, display lip |
| `key-shadow-1` / `-2` | `#0000008C` / `#0000004D` | key drop shadows |
| `glyph-hover` | `#FFFAF00F` | equalizer button under the pointer |
| `glyph-down` | `#FFFAF01C` | equalizer button held down, or open |
| `plate` | `#FFFAF006` | inert label plate (TV) |
| `acc-top` / `acc-bot` | `#F25A26` / `#E04414` | play key, around the icon's `#E94A17` |
| `acc-ink` | `#1A0802` | glyph on the play key |
| `acc-edge` | `#00000066` | play-key hairline |
| `led-on` | `#FF5A28` | an engaged latch key's icon, the fault flash, the typing caret |
| `led-ring` | `#FF5A28` | the open equalizer's caps |
| `glow` | `#F24E1C66` | halo behind a playing speaker |
| `glow-mute` | `#A09C943D` | halo when muted |
| `track` | `#FFFAF01A` | ruler and fader tracks |
| `fill` | `#F3F1EC` | ruler fill |
| `groove-1` / `groove-2` | `#000000B3` / `#FFFFFF0D` | fader groove inset / lip |
| `focus` | `#FF5A2899` | keyboard focus ring |

Contrast (WCAG; `python3 docs/design/final/src/contrast.py` checks every pair below and exits 1
on a miss):

- `ink-2` reaches 4.5:1 or better on every surface it sits on: display 8.3, shell-bot 7.4,
  raised key 4.9, latched key 6.7, the hovered equalizer 7.4.
- `led-on` is 5.0:1 on the latched key it lights and 6.3 on the display (the caret); 3.7 on a
  raised key, which it never lights. The open equalizer's caps are `led-ring`,
  4.8 on `glyph-down`.
- `ink-3` is 3.2:1 on the display: enough for ticks (non-text), and used for nothing a person
  must read.
- Play glyph on vermilion 4.6 (`acc-bot`) to 5.8 (`acc-top`). `contrast.py` reads the mockup's
  CSS, which has the amber accent and not the equalizer's tokens; the vermilion and equalizer
  figures above are computed by hand.

The shell sets the theme global once and puts the app in AppKit's dark appearance, so the
traffic lights and tooltips match. The palette is complete; nothing is derived at runtime.

## 5. Components

Shadows are `[inset] (x, y) blur b spread s colour`, in the order to pass to `.shadow(vec![..])`.
The blurs are CSS blurs: CSS blurs with a Gaussian of sigma `b / 2`, and GPUI's `blur_radius` is
the sigma, so every shadow goes through `dial_ui::shadow`, which halves it once; copy the numbers
as they are. Gradients are `linear_gradient(180., top, bot)` with two stops.

### 5.1 Display

- Full width, from the window's top; bottom corners radius 18, fill `display`, shadows
  `inset (0,-1) display-edge` (a hairline along the bottom) and `(0,1) key-hi`.
  `overflow_hidden()`.
- **Header**, in the title row: room name left (15/18 Semibold), ellipsised. Up to two flags
  right, 7 pt apart, in priority order `NIGHT`, `SPEECH` from the right, then the
  equalizer button (section 5.5). If the flags do not fit, drop them from the left until the
  name keeps `min(its natural width, 96)`. Measure with `window.text_system().shape_line`.
- **Status flag**, rightmost: the word `POLLING` in `ink-2`, with the polling tooltip (section
  7), while events are blocked. No dot. While discovering the title row says `Looking for
  speakers` and the body's grey speaker breathes (section 10). A room's display says nothing
  about play: the play key and the picture say it, the line says offline.
- **Ruler**: track 4 high, radius 2, `track`; fill from 0 to the volume in `fill` (`ink-3` when
  muted, at least 4 wide); eleven 1 x 3 ticks every 10 % at y + 8 in `ink-3` at 70 %, the ticks
  at 0, 50 and 100 are 5 high from y + 7. The fader's knob (section 5.6, 18 x 22) sits centred
  on the fill's end and the track, so the ruler reads as something to drag. Fill and knob hide
  while typing a volume.
- **Mute button**, right of the ruler: a glyph key like the equalizer, `speaker` 18 pt; while
  muted it is held down (`glyph-down`) with `speaker-mute`. Tooltip `Mute (M)` / `Unmute (M)`.
  It acts on the group when grouped; the grey numeral and ruler fill say it too.
  Nothing else prints `MUTE`: the button is the word.
- **Now-playing line** shows, in this order of preference: a feedback message (section 7, for
  3 s), the offline status, or what is playing (section 6.3).

### 5.2 Speaker picture

- Each picture is a full-colour SVG (section 13). Rasterise it **once per (art, variant, device
  px)** with `cx.svg_renderer().render_parsed(parsed, SvgSize::Size(px, px))` and draw
  `img(Arc<RenderImage>)`. That is crisp and present in the first frame. Quantise the square to
  multiples of 8 pt before rasterising, and scale the nearest raster while a live resize runs;
  rasterise the final size once the size has been still for 150 ms. Re-rasterise on a
  scale-factor change. Keep at most 16 rasters (about 2.5 MB).
- Use the `-small` variant whenever the art square `S` (the size the 160-unit canvas is drawn
  at) is under 96 pt: below that the 1.5-unit perforation pitch drops under 2 device px and
  shimmers. In practice: tray keys and channel rows use it; the display uses the regular
  drawing.
- **Placement** comes from the art's layout record: `bounds [x0, y0, x1, y1]` and
  `floor [cx, cy, rx, ry]` in viewBox units (0-160). Scale by `k = S / 160`. "Fitted in a box"
  means the largest `S` whose visible bounds fit, centred on them.
- **Playing**: a halo behind the image that follows the speaker's shape: the drawing's
  silhouette (the small variant's alpha) blurred by 12 viewBox units, its alpha doubled so it
  reaches past the edge, filled with `glow` and dropped 6 units toward the floor. It is drawn
  **behind** the image, so only its rim shows. Opacity `0.35 + 0.65 x volume / 100`, so it
  doubles as a quiet level meter. Each drawing's halo is rasterised once per colour at 128 px
  and scaled; it is all blur, so the scaling does not show.
- **Muted**: the same halo in `glow-mute`.
- **Paused or stopped**: no pool; image opacity 0.70.
- **Offline**: `img().grayscale(true)`, opacity 0.36.
- **Grouped**: the leader room's picture, plus the first other member's picture at `0.52 S`
  drawn **behind** it. The member's visible left edge sits at the leader's visible
  `x + 0.58 w`; its visible bottom sits `min(14, 0.35 h)` above the leader's visible bottom
  (`w`, `h` are the leader's visible bounds). No badges.

### 5.3 Keys

| Variant | Radius | Fill | Shadows | Legend |
|---|---|---|---|---|
| Raised | 12 | `key-top -> key-bot` | `inset (0,0) spread .5 key-edge`, `inset (0,1) key-hi`, `(0,1) blur 1 key-shadow-1`, `(0,2) blur 5 key-shadow-2` | `ink` |
| Hover | 12 | `key-hover-top -> -bot` | as raised | as raised |
| Pressed (mouse down) | 12 | `key-down-top -> -bot` | `inset (0,0) spread .5 key-edge`, `inset (0,1.5) blur 3 key-shadow-1`, `(0,1) key-hi` | as raised |
| Latch, off | 12 | as raised | as raised | `ink-2` |
| Latch, on | 12 | as pressed | as pressed | legend `ink`, icon `led-on` |
| Selected room | 12 | as raised | `inset (0,0) spread 1.5 sel`, `inset (0,1) key-hi`, `(0,1) blur 1 key-shadow-1`, `(0,2) blur 5 key-shadow-2` | name `ink` |
| Accent (play/pause, SEARCH AGAIN) | 12 | `acc-top -> acc-bot` | `inset (0,0) spread .5 acc-edge`, `inset (0,1) #FFFFFF73`, `(0,1) blur 1 key-shadow-1`, `(0,2) blur 5 key-shadow-2` (no glow) | `acc-ink` |
| Accent pressed | 12 | `acc-bot -> acc-bot` | `inset (0,1.5) blur 3 #7A200866`, `(0,1) key-hi` | `acc-ink` |
| Glyph (the equalizer, on the display) | 7 | none | none | `ink-2` |
| Glyph, hover | 7 | `glyph-hover` | none | `ink-2` |
| Glyph, pressed or page open | 7 | `glyph-down` | `inset (0,1) blur 2 display-inset-1` | `ink`; open: the caps in `led-ring` |
| Plate (inert label) | 12 | `plate` | `inset (0,0) spread 1 ink-4` only | `ink-2`; no hover, no press, not focusable, default cursor |
| Ghost (discovering) | 12 | none | `inset (0,0) spread 1 ink-4` | none |
| Disabled | any | as raised (an accent key becomes raised) | as raised | `ink-3`, icons at 55 %; no hover; not focusable |
| Focus (keyboard only, `focus_visible`) | +3 | | adds `(0,0) spread 2 focus` outside | |

- Mouse-down draws the pressed state at once; release returns over 90 ms. Actions fire on
  mouse-up inside the key (so a press can be cancelled by dragging off).
- **No LEDs.** A key whose state can be engaged shows it on itself: a latch key (page latches,
  channel-row lamp keys) is pressed in with its icon in `led-on`; a room key's picture glows
  (section 5.4); the equalizer lights its caps. A failed write blinks the key's icon in
  `led-on` twice.
- **Icons**: one-colour 24-unit SVGs drawn with `svg().data(bytes).size(..).text_color(..)`.
  Transport and volume 22 pt (26 pt on the accent key), 18 pt beside a legend, 20 pt above a
  legend on latch keys. Set: `play`, `pause`, `stop`, `prev`, `next`, `minus`, `plus`,
  `speaker`, `speaker-mute`, `moon`, `speech`, `surround`, `loudness`, `sub`, `link`, `retry`,
  `tv`, and `equalizer` (three tracks with their caps) with its halves `equalizer-tracks` and
  `equalizer-caps`, whose tracks break where the caps sit. The path data is in
  `docs/design/final/src/dial.js` (`const I`), except the equalizer's, drawn for dial;
  `speaker-mute` is `mute` there, `loudness` is `loud`, `sub` is `subicon`.
- **Tooltips** on every key, fader and lamp: the action and its shortcut, sentence case,
  `Mute (M)`, `Volume down (↓)`, `Sound (S)`, `Close Sound (Esc)`, `Surround on or off`. Show
  after GPUI's default delay.

### 5.4 Room key (tray)

- `n` equal keys across `Dw`, each `(Dw - (n-1) G) / n` wide, `tray` tall. Past four rooms the
  keys keep a minimum width of 64 and the tray scrolls horizontally, keeping the selected key in
  view.
- The picture says what the room does, as the display's does (section 5.2): the floor glow
  while its group plays (strength following the room's volume, `glow-mute` when muted), stepped
  back while it does not, greyscale while it does not answer. No dot.
- Picture fitted to the box `(w - 18) x (h - 32)` at (9, 9), centred, square capped at 128. The
  name 11/13 at bottom 8, centred, ellipsised at 92 % width. The art must never overlap the
  name; check every room at 300 x 480 in a DIAL_SHOT render.
- Selected: the selected-room variant (raised, `sel` ring, name `ink`). Others: name `ink-2`.
- Offline: picture greyscale at the offline opacity, name `ink-3`. Still selectable.
- A click selects the room.
- Order: groups stay together. Groups sort by coordinator name; members follow their
  coordinator alphabetically. `⌘1`-`⌘9` follow this order.
- **Group bracket**, printed in the `gT` gap: from the first to the last key of the *current
  room's* group, inset 10 at both ends; a 5 pt U, 1 pt `print` at 80 %, with a 12 pt `link`
  glyph centred on it over an 18 x 12 `shell-bot` patch. Only the current room's group gets one.

### 5.5 Equalizer button

A glyph key at the right of the display's title row, 30 x 24, its 18 pt `equalizer` glyph's
ink as far from the right edge as the traffic lights are from the left (section 2.4). Pressing
it opens the Sound page in the display's body; pressing it again, or Esc, closes it. It stays where it is either way. While the page
shows it is held down (`glyph-down`, recessed) and its caps turn `led-ring` vermilion on `ink`
tracks: the slider caps of the page it opened. It has no other mark: night sound and speech
already show as flags. Disabled while the room does not answer. It occludes the title strip's drag
area, so a click on it never moves the window.

Why on the display: the page is about the room the display shows, and a key of its own between
the tray and the operating rows floated, belonging to neither.

### 5.6 Fader

Height 40. Label top-left, value top-right (`+2`, `0`, `-3`, `Centre`, `L 4`). Groove 6 high at
y 21, inset `cap/2 - 3` from each end, radius 3, `track`, shadows `inset (0,1) blur 2 groove-1`,
`(0,1) groove-2`. Every fader is signed: fill from the centre (0) to the value, `ink-2` at 55 %.
Ticks 1 x 3 in `ink-3` at 60 %, 11 below the groove top: 11 ticks for -10..10, 7 for -15..15,
and a 5 pt centre tick at full opacity. Cap 18 x 22, radius 6, raised-key gradient and shadows,
a 1 x 10 centre line in `ink-3`; its centre travels `width - 18`.

- **Faders never jump.** A press starts a drag relative to the press point: nothing changes until
  the pointer moves 3 pt, then the value follows the pointer's travel at the groove's scale (⌥
  held: quarter speed). A click without movement steps the value by 1 toward the click
  (⇧-click: 5). Scroll: ±1 per wheel notch, 1 per 8 pt of trackpad delta. Double-click resets
  it to 0. Keep the drag state in `window.use_keyed_state`, never
  `capture_pointer` (`docs/research/gpui.md` section 4.6).
- Focused (Tab): ← → ↑ ↓ adjust by 1, ⇧ by 5.
- Disabled (surround level while surround is off, sub level while the sub is off): the whole
  fader at 40 % opacity, no input.
- Balance prints `L` and `R` (8.5 Bold caps `ink-2`) 11 pt outside the groove ends.

### 5.7 Channel row

One row that shows a satellite, its level and its switch: the picture box (44 x 40: two
overlapped `play1` pictures 22 x 30 at (0, 6) and (18, 9), or one `sub` 36 x 32 at (2, 5)), a
fader from x 48 to `Dw - 44 - 12`, and a **lamp key** 44 x 40 at the right edge (latch variant,
18 pt icon centred and vermilion while on, no legend, tooltip names it). The lamp key is the on/off
switch; the fader is disabled while it is off.

### 5.8 Faceplate printing

- **Bracket above keys** (`HOME THEATRE` over Night and Speech): a 5 pt ∩, 1 pt `print` at 85 %,
  9 pt above the key row, inset 6 at both ends, the label centred on it over a `shell-bot` patch.

### 5.9 Typing caret

A 3 pt wide `led-on` bar, radius 1.5, `0.72 N` tall, 3 pt after the typed digits. Static, no
blink.

## 6. Screens and pages

### 6.1 Main keypad

| Row | Keys |
|---|---|
| Transport | `⏮` (col 1), centre key (cols 2-3), `⏭` (col 4) |

The centre key follows the coordinator's `CurrentTransportActions` (never hard-coded per source):

| State | Centre key |
|---|---|
| Playing, actions contain `Pause` | accent, `pause` |
| Playing, `Stop` but no `Pause` | accent, `stop` |
| Playing, neither (TV) | **plate**: `tv` icon 16 + `TV AUDIO` (or the source label in caps, `LINE-IN`) |
| Not playing, actions contain `Play` | accent, `play` |
| Not playing, no `Play` | disabled raised key, `play` |

`⏮` needs `Previous`, `⏭` needs `Next`; otherwise they are disabled. Volume and mute always
work while the room answers.

### 6.2 Sound page

`BASS` (cols 1-2, 6 short on the right) and `TREBLE` (cols 3-4, 6 in from the left) faders,
-10..10, at the page's top: no section label, no note.

Then by capability, decided from the hardware the topology and events report, never from the
room's name:

- **Home theatre** (the room's first RenderingControl event carries `NightMode`, or `GetEQ
  NightMode` succeeds): three equal latch keys across the width, `LOUDNESS`, `NIGHT`,
  `SPEECH`, each with a 20 pt icon over the legend; a `HOME THEATRE` bracket over the last two.
  Then the **surround channel row**: two `play1` pictures, a fader labelled
  `SURROUND LEVEL`, which writes `SurroundLevel` while the source is TV and `MusicSurroundLevel`
  otherwise (the label does not say which), -15..15, and the surround
  lamp key (`SurroundEnable`).
- **Otherwise**: a `LOUDNESS` latch key over columns 1-2.
- **Stereo pair** (`LF,LF` and `RF,RF` in the channel map): a `BALANCE` fader inset 12 at both
  ends, -10..10, value `Centre` / `L n` / `R n`.
- **Sub** (`:SW` in the room's channel map; here the Bedroom): the **sub channel row**: the `sub`
  picture, `SUB LEVEL` -15..15 (`SubGain`), and the sub lamp key (`SubEnable`).

Speech enhancement is on/off (`DialogLevel` 0/1).

### 6.3 What the now-playing line says

From the coordinator's `AVTransportURI` prefix first, the DIDL only for tracks
(`docs/research/sonos.md` section 6.1):

The title is Semibold `ink`; what follows it is Regular `ink-2`, 7 pt after it. Weight and
colour part them: dial prints no middle dot (U+00B7) or other separator anywhere, and
`crates/kit/tests/no_middle_dot.rs` fails the build of the tests if one comes back. A rest cut short keeps at
least its first letter and `…`.

| Source | Line |
|---|---|
| `x-sonos-htastream:…:spdif` | **TV** optical (`:hdmi` → HDMI ARC) |
| `x-rincon-stream:` | **Line-In** |
| `x-sonos-vli:…spotify` | Spotify's mark (`spotify` icon, 14 pt `ink-2`), then **title** artist, or **Paused** / **Playing** when no track data |
| `x-sonos-vli:…airplay` | `AIRPLAY` tag, then as Spotify |
| queue, file, stream | **title** artist (radio: **station** song) |
| nothing | `Nothing playing` in `ink-2` |

## 7. States

| State | Display | Keys |
|---|---|---|
| **Blank** (first 400 ms after launch, while discovery runs) | empty display face | ghost tray, every other key disabled. Mostly this is all anyone sees before the rooms appear |
| **Discovering** (400 ms to 10 s) | header `Looking for speakers`, `generic` picture at offline treatment and breathing, message `Listening for Sonos players on this network.` / `Usually under a second.` | as blank |
| **No speakers found** (10 s) | header `No speakers found`, message `Nothing answered in 10 seconds.` / `Check that this Mac and the speakers are on the same network.` | transport row becomes one accent `⟳ SEARCH AGAIN` key across all four columns; the rest disabled; ghost tray |
| **Playing** | floor pool (strength follows volume) | centre key pause (or stop, or plate); the room key's picture glows |
| **Paused / stopped** | picture stepped back, no pool | centre key play; the room key's picture stepped back |
| **TV source** | line **TV** optical | centre key is the TV plate; `⏮` `⏭` disabled; `space` says `TV can't be paused, use Mute (M)` |
| **Muted** | numeral and ruler fill `ink-3`, pool `glow-mute`; the mute button held down, crossed speaker | unchanged |
| **Grouped** (in another app) | name `Living Room + Kitchen` (`+ 2` for three or more), leader and member pictures, numeral is the group volume, caption `GROUP VOLUME` | tray bracket; the ruler, mute, ↑ ↓, `m`, scroll and drags act on the group |
| **Typing a volume** | digits replace the numeral with the caret, caption `⏎` (Return sets it), ruler fill hidden | unchanged |
| **Feedback message** | the now-playing line shows the message in `ink` for 3 s, then fades back (200 ms) | unchanged |
| **Write failed** (SOAP fault or time-out) | the value snaps back to the device's; message `Kitchen didn't respond` | the control's icon, or the fader cap, flashes vermilion twice. The display's numeral and ruler have neither, nor has the play key, so a failed volume or transport write only snaps back and says so |
| **Room offline** (time-outs, or gone from the topology) | picture offline, numeral `––` in `ink-3`, caption `OFFLINE`, line `Not responding since 18:02, trying again` | its tray key greyed but selectable; transport, volume and the equalizer disabled while it is selected, and an open Sound page gives way to the keypad until it answers; other rooms keep working |
| **Household lost** (every room unreachable: the Mac on another network or woken from sleep, the power out) | as **Discovering** while dial looks for the household again, then as **No speakers found** until a room answers; the household is looked for again at once, after 30 s, 2 min, then every 10 min, and on wake | as discovering and no speakers found; the rooms come back as they were when one answers, or another household's when the Mac moved |
| **Polling** (no event arrived within 3 s of subscribing) | the title strip shows `POLLING` (9 pt Bold caps `ink-2`, no dot), tooltip: `Live updates are blocked, probably by the macOS firewall. dial checks every 2 s instead. Allow incoming connections for dial in System Settings › Network › Firewall.` | unchanged |

Messages are plain sentence case, no exclamation marks:

| Trigger | Message |
|---|---|
| Pause all | `Paused 2 rooms`, `Paused 2 rooms, TV can't be paused`, `Nothing is playing` |
| `space` on TV | `TV can't be paused, use Mute (M)` |
| A write failed | `Kitchen didn't respond` |

## 8. Keyboard

The root element holds focus in key context `Dial`.

| Keys | Action |
|---|---|
| `space` | Play / pause (stop when that is all the source offers) for the current room's group |
| `↑` `↓` | Volume ±1 (group volume when grouped); `⇧↑` `⇧↓` ±5. Key repeat works; steps are summed |
| `0`-`9` | Type a volume, up to three digits, clamped to 100. `return`, `enter` or `=` sets it, `delete` removes a digit, `esc` cancels, 4 idle seconds cancel |
| `m` | Mute |
| `,` `.` (also `⌘←` `⌘→`) | Previous / next track |
| `←` `→` | Previous / next room in tray order, wrapping |
| `⌘1` … `⌘9` | Room N |
| `s` | Open or close the Sound page |
| `esc` | Cancel typing, else close the Sound page |
| `⌥space` | Pause all rooms |
| `tab` / `⇧tab` | Move focus through the keys, and the faders of the Sound page while it is open (`window.focus_next/prev`) |
| `return` | Activate the focused key (`space` stays play/pause everywhere) |
| on a focused fader: `←` `→` `↑` `↓` | Adjust by 1 (`⇧` 5); room and volume bindings pause until focus leaves |
| `⌘r` | Search again: look for the speakers and re-read every room |
| `⌘w` / `⌘q` | Close / quit |

Number keys set the volume rather than pick rooms: the user's own requests were "let's do 30",
"try 50", "try 40". There is no key map: the tooltips name each key's shortcut.

Menus: the app menu (`About Sone`, `Search Again ⌘R`, `Quit Sone ⌘Q`).

## 9. Pointer

| Where | Gesture | Effect |
|---|---|---|
| Display body, anywhere but the mute button | scroll | volume ±1 per notch; trackpad 1 per 8 pt of accumulated delta |
| Display, bottom 38 pt (ruler and knob) | press and drag horizontally | **relative**: nothing until 3 pt of travel, then volume follows the travel at the ruler's scale (⌥: quarter speed). `SnapshotGroupVolume` once at drag start when grouped |
| Display, bottom 38 pt | click without movement | volume ±1 toward the pointer (⇧ ±5) |
| Numeral | drag vertically | relative, 1 per 4 pt, up is louder (⌥: 1 per 16 pt) |
| Numeral | double-click | start typing a volume |
| Room key | click | select the room |
| Equalizer button | click | open or close the Sound page |
| Mute button | click | mute or unmute |
| Fader | press, drag, click, scroll, double-click | section 5.6 |
| Title strip | drag | move the window |

Every volume path updates the shown value on every event, sends through the household's
coalescer, and reconciles with events after a 500 ms quiet window
(`docs/architecture.md` section 5).

## 10. Motion

Nothing animates while idle: with no state changing, GPUI's display link stops and the app
draws nothing.

| What | Timing | Notes |
|---|---|---|
| Key press | 0 ms in, 90 ms out, ease-out | pressed fill and shadows |
| Page open / close | geometry switches at once; page content fades in over 120 ms | the art is rasterised once at the new size |
| Ruler fill, fader cap | 100 ms ease-out for discrete changes (keys, typed entry, events); none while dragging or scrolling | |
| Floor pool | opacity follows volume at once; 200 ms fade on play / pause | |
| Picture paused / playing | 150 ms opacity | |
| Discovering | the grey speaker breathes: opacity 0.4 ↔ 1, 1.6 s period, `.repeat().with_max_fps(30.)` | stops on success or at 10 s |
| Fault flash | two 160 ms blinks of the key's icon or the fader cap in `led-on` | |
| Message line | appears at once, fades out over 200 ms after 3 s | |

All honour `cx.reduce_motion()` (end states only).

## 11. Every control and how far away it is

"Actions" counts clicks from the main keypad with the right room selected.

| Control | Where | Actions | Keyboard |
|---|---|---|---|
| Play / pause | centre key | 1 | `space` |
| Previous / next | `⏮` `⏭` | 1 | `,` `.` |
| Now playing (read only) | display line | 0 | |
| Volume, fine | ruler, display scroll, numeral | 1 | `↑` `↓`, digits |
| Mute | mute button, right of the ruler | 1 | `m` |
| Room | tray | 1 | `←` `→`, `⌘1-9` |
| Group volume | the display when grouped | 1 | `↑` `↓` |
| Pause all | keyboard only | none | `⌥space` |
| Bass, treble | Sound page faders | 2 | `s`, `tab`, arrows |
| Loudness | Sound page latch | 2 | `s`, `tab` |
| Balance (stereo pair) | Sound page fader | 2 | `s`, `tab`, arrows |
| Night, speech | Sound page latches (home theatre) | 2 | `s`, `tab` |
| Surround on/off and level | Sound page channel row | 2 | `s`, `tab` |
| Sub on/off and level | Sound page channel row (rooms with a sub) | 2 | `s`, `tab` |

## 12. Building it in GPUI 0.3

- Verified by building (`docs/design/calculator/gpui-check/calc_keys.rs`): two-stop key
  gradients, stacked inset and outer shadows, the inset display, the shadow-only
  floor pool, pre-rasterised art, per-glyph tracked legends and Light tabular numerals.
- Not used, because GPUI cannot draw them: radial gradients, element blur, div transforms, text
  shadows, vibrancy.
- Drags (faders, ruler, numeral) use window-level mouse listeners registered in a `canvas`
  paint closure, with drag state in `window.use_keyed_state` (`docs/research/gpui.md` 4.2).
- Fonts: `.SystemUIFont` only; `FontWeight::LIGHT` numerals, `SEMIBOLD` / `BOLD` legends.
- Screenshots: `DIAL_SHOT` + `DIAL_STATE` (`docs/architecture.md` section 9) reproduce every
  mockup state but the removed pages; compare against the PNGs here.

## 13. Speaker pictures

Style: the research `render` set (`docs/research/art.md`): soft-lit three-quarter view, white
shell, charcoal grille with a faint perforation, rim highlights, soft contact shadows, an 8 %
black outline and a white inner rim so one file works on both appearances. Generated by
`tools/art/gen.py` (from `docs/research/art/tools/gen.py` plus `docs/design/final/art/gen-v2.patch`),
never edited by hand.

Format: plain SVG 1.1, `viewBox="0 0 160 160"`, `width="160" height="160"`. Only `path`,
`circle` (in a pattern), `linearGradient`, `radialGradient`, `pattern`, `clipPath`,
`feGaussianBlur`. No `<text>` (363 ms and 4.8 MB the first time), no CSS, masks, images or links.

| Drawing | Used for | Visible box range |
|---|---|---|
| `five-pair` | stereo pair of Fives (Bedroom): display, tray | 30-200 pt wide |
| `five` | a single Five (S24) | 30-200 pt wide |
| `one-sl-pair` | stereo pair of One SL (household B's Living Room): display, tray | 30-200 pt wide |
| `one-sl` | One SL (S22, S38): Kitchen | 20-130 pt tall |
| `play1-pair` | stereo pair of Play:1: display, tray | 30-200 pt wide |
| `generic-pair` | stereo pair of any other model: display, tray | 30-200 pt wide |
| `playbar` | Playbar (S9): Living Room | 30-200 pt wide |
| `play1` | Play:1 (S1): surround channel row (drawn twice), a room of Play:1s | 20-130 pt tall |
| `sub` | Sub: sub channel row | 32-40 pt |
| `generic` | any other model; discovering and no-speakers states | 20-130 pt tall |

Model mapping, from each player's `/xml/device_description.xml`: `displayName` first (`Five`,
`One SL`, `Playbar`, `Play:1`, `Sub`), then `modelNumber` (`S24` five, `S22` one-sl, `S9`
playbar, `S1` play1, `Sub` sub), anything else generic; so household B's One SL (`S38`) is a
one-sl. A room's picture is its visible player's drawing; a stereo pair of a Five, One SL,
Play:1 or any other model is that model's `-pair` drawing. There is no `group` drawing: a group
composes two real pictures (section 5.2).

Each drawing ships twice: `<name>.svg` and `<name>-small.svg` (used when the art square is
under 96 pt). The small variant has no perforation pattern, contact-shadow blur at most 1, and
outline and rim strokes thickened so they survive at 20-60 pt of visible drawing. Each has a layout record: `bounds [x0, y0, x1, y1]` (the visible
drawing) and `floor [cx, cy, rx, ry]` (the floor ellipse), in viewBox units, identical for both
variants.

The final set must fix what the judges saw (the preview in `docs/design/final/art/` already
does the first item):

1. **Dark grounds.** The charcoal grilles must stay legible on `display` dark `#0D0D0C` and on
   the dark key `#3A3936 -> #302F2D`: rim light 0.34 at the top fading to 0.4 of that at the
   bottom (not to zero), grille albedo `#4A4C52`.
2. **Sub.** Not a white toaster or a plug: black gloss (`gloss_dark`, preview) with the slot
   reading as a hole through the body. Check it at 32-40 pt on all four grounds; if it still reads
   as a box with a hole, turn the camera so more of the slot's inner wall shows and give the
   inner walls the darker interior material.
3. **Generic.** A neutral, unbranded smart speaker: a soft capsule (`W 124, H 176, D 124,
   R 54`), full grille wrap to 90 %, a light top cap with a small status LED. No woofer and
   tweeter cones.

State is drawn around the picture, never by changing the SVG (section 5.2). Grounds the art must
read on: light display `#F9F8F4`, light key `#FFFFFF -> #F4F2EE`, dark display `#0D0D0C`, dark
key `#3A3936 -> #302F2D`.

## 14. Resource budget (UI side)

- Idle: no animation, no repeating timer. One-shot timers only for the quiet window and the
  message line.
- Textures: the display picture at up to 448 px square (800 KB BGRA), tray pictures at up to
  256 px, small pictures; under 2.5 MB together, each rasterised once per size.
- No fonts beyond the system font; no SVG `<text>`.
