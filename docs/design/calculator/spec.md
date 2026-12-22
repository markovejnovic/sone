# dial — "Calculator" design spec

A pocket calculator for the house. The top is a **display**: a picture of the speaker you are
controlling, the room's name, what is playing, and the volume as one big number with a printed
scale under it. Below it is a **keypad** of physical-looking keys. A row of **room keys** carries
a small picture of each room's speakers. A row of four **function keys** opens the rarer
controls, and two rows of **operating keys** hold transport and volume. Keys that latch have a
small **LED**, and a lit LED always means "engaged". The keypad keeps its shape on every page.
Only the display gets shorter, and only by as much as the open page needs. Typing a number and
pressing Return sets the volume, as you would enter a figure on a calculator.

Mockups (all PNGs are 2x, rendered by headless Chrome from `index.html` + `dial.css` + `dial.js`;
re-render with `./render.sh`):

| File | What |
|---|---|
| `png/a-main-light.png`, `png/a-main-dark.png` | (a) main screen, Living Room playing, 320 x 540 |
| `png/b-group-light.png`, `png/b-group-dark.png` | (b) Group page, Living Room + Kitchen grouped |
| `png/c-sound-light.png`, `png/c-sound-dark.png` | (c) Sound page for Living Room (tone + home theatre) |
| `png/c-sleep-light.png`, `png/c-mode-light.png` | (c) Sleep page and Mode page for Living Room |
| `png/c-sound-bedroom-dark.png` | Sound page for Bedroom (stereo pair: balance; bonded Sub: sub on/off + level) |
| `png/d-main-min-*.png`, `png/d-main-max-*.png`, `png/d-sizes-*.png` | (d) main screen at 300 x 480 and 380 x 660, and all three sizes side by side |
| `png/f-extremes-light.png` | the other two corners (300 x 660, 380 x 480) and the tallest pages at the minimum size |
| `png/e-states-light.png`, `png/e-states-dark.png` | discovering, no speakers, room offline, paused, grouped, TV source, muted, typing a volume, key map, Kitchen sound, Mode disabled for TV, Bedroom sound |
| `gpui-check/gpui-vs-html.png` | the main screen drawn **in GPUI 0.3** (`gpui-check/calc_keys.rs`) next to the HTML mockup, light and dark |
| `gpui-check/fonts.png` | which font families and weights GPUI resolves on this Mac (`gpui-check/calc_fonts.rs`) |

**Household correction carried into the design.** The brief puts the Sub in the Living Room.
The protocol research found it bonded to the Bedroom pair (`…:SW` in the Bedroom channel map).
So the Living Room Sound page has night, speech and surround but no sub controls. The Bedroom
Sound page has balance plus sub on/off and level. Controls appear when the topology says the
hardware is there, never by room name.

---

## 1. Window

| | Content size (pt) | Why |
|---|---|---|
| Default | **320 x 540** | Four 68 pt key columns and a 232 pt display. Calculator proportion (0.59) |
| Minimum | **300 x 480** | Narrowest column (63 pt) still fits `CROSSFADE` and room names. The display keeps at least 172 pt on the main screen. Every page fits (§6.6) |
| Maximum | **380 x 660** | Above 380 wide the keys become slabs. Above 660 tall the display would pass 0.8x its width and look empty. The art raster stays at or below 448 px |

- Aspect ratio is **not** locked. The layout algorithm (§2) absorbs any shape inside the box. All
  four corners are rendered (`d-sizes`, `f-extremes`).
- `WindowOptions`: `window_bounds` 320 x 540 centred, `window_min_size` 300 x 480,
  `titlebar: appears_transparent: true, traffic_light_position: (14, 14)`, no title text. Right
  after `open_window`, call `mac::limit_window(window, (380., 660.))` (gpui.md §2:
  `setContentMaxSize:` plus `FullScreenNone`). The green button then zooms between the user's
  size and the maximum. Clamp any programmatic resize to the same box yourself.
- The 38 pt title strip is the drag area (`window_control_area(WindowControlArea::Drag)`). The
  traffic lights belong to AppKit. Top-right of the strip: the brand mark `dial`
  (§3), printed like a calculator maker's name.
- Background is opaque (the shell gradient, §4). No vibrancy.
- dial has one window. Closing it quits the app (⌘W, ⌘Q, red button).

## 2. Layout grid and algorithm

Every number below is in points. `metrics()` in `dial.js` is the reference implementation, and
the GPUI build should port it 1:1. Compute it in `render()` from `window.viewport_size()`: it
costs nothing.

### 2.1 Constants

| Name | Value | Meaning |
|---|---|---|
| `P` | 12 | outer margin (left, right, bottom) |
| `G` | 8 | gutter between columns and between key rows |
| `T` | 38 | title strip height |
| `gD` | 10 | display to room tray |
| `gT` | 12 | room tray to function row (holds the printed group bracket) |
| `gP` | 12 | function row to page content |
| `DMIN` | 172 | smallest display on the main screen |
| `DMAX` | `round(0.8 * Dw)` | display height where the keys start growing instead |
| `DC` | 68 | smallest display (pages only) |
| `DFULL` | 150 | below this height the display uses its compact layout |

### 2.2 Derived sizes

```
C     = (W - 2P - 3G) / 4                 column width
Dw    = W - 2P                            display / keypad width
key   = clamp(round(0.84 C), 48, 60)      transport and volume rows
tray  = clamp(round(1.06 C), 64, 82)      room-key row
fn    = clamp(round(0.6 key), 32, 40)     function row
chrome = T + gD + tray + gT + fn + G + key + G + key + P
D     = H - chrome                        main-screen display height

if D < DMIN:   key  -= ceil((DMIN - D) / 4)  (not below 48), then tray takes the rest (not below 64)
if D > DMAX:   tray += 40% of the excess (up to 96); each key row += half the rest (up to 68);
               the display takes what is left
```

Columns start at `x = P + i (C + G)`. A span of `n` columns is `n C + (n - 1) G`.

| Window | C | key | tray | fn | D (main) |
|---|---|---|---|---|---|
| 300 x 480 (min) | 63 | 53 | 67 | 32 | 187 |
| **320 x 540 (default)** | **68** | **57** | **72** | **34** | **232** |
| 380 x 660 (max) | 83 | 68 | 96 | 40 | 300 |
| 300 x 660 | 63 | 68 | 96 | 40 | 300 |
| 380 x 480 | 83 | 55 | 74 | 33 | 175 |

### 2.3 Main screen, default size (y positions)

```
  0 ─ title strip (38) ── traffic lights (14,14) ─────────────── "dial" (right 16, top 13)
 38 ┌ DISPLAY  x 12..308, h 232, radius 14 ────────────────────────────────┐
    │ header y+12 (18): room name ............................ flags      │
    │ body  y+36..y+174: picture (left) ........................ 40 VOLUME │
    │ footer y+180: now playing (17) / y+206: level ruler (14)             │
270 └───────────────────────────────────────────────────────────────────────┘
280 [ Bedroom ]  [ Kitchen ]  [ Living Room ]    room tray, h 72, 3 equal keys
352   └──── printed group bracket lives here (gT) ────┘
364 [GROUP] [SOUND] [MODE] [SLEEP]               function row, h 34, one column each
406 [ ⏮ ] [        ⏯ (accent)       ] [ ⏭ ]       transport, h 57: col 1 | cols 2-3 | col 4
471 [ − ] [          MUTE            ] [ + ]       volume,    h 57: col 1 | cols 2-3 | col 4
528 ─ bottom margin 12 ─ 540
```

The two operating rows mirror each other: small keys at the ends, a wide key in the middle.
That keeps play/pause and mute on the centre line, where the hand lands.

### 2.4 Pages

A page (Group, Sound, Mode, Sleep) replaces the two operating rows. The display, the room tray
and the function row stay. The display gives up only the height the page asks for:

```
pageChrome = T + gD + tray + gT + fn + gP + P
Dp         = clamp(H - pageChrome - need(page), DC, D)
page area  = from y = T + Dp + gD + tray + gT + fn + gP, to H - P
```

If `need` still does not fit with `Dp = DC`, the page is rebuilt in its **compact form**: gaps
10 instead of 14, latch keys and group rows 44 tall, and optional rows dropped (§6). Pages are
top-anchored. Leftover space sits under the content.

| Page (fixture) | 300 x 480 | 320 x 540 | 380 x 660 |
|---|---|---|---|
| Mode | need 77, display 187 full | 81, **232 full** | 88, 300 full |
| Sleep | 128, 169 full | 136, **214 full** | 146, 294 full |
| Sound, Kitchen (tone only) | 121, 176 full | 125, 225 full | 132, 300 full |
| Sound, Living Room (tone + HT) | 183, 114 compact | 187, **163 full** | 194, 246 full |
| Sound, Bedroom (tone, balance, sub) | 218, 79 compact, compact form | 239, 111 compact | 246, 194 full |
| Group (3 rooms, 2 grouped) | 216, 81 compact, compact form | 216, **134 compact, compact form** | 304, 136 compact |

### 2.5 Display, full layout (`D ≥ 150`)

```
header:  top 12, height 18, left/right 14
footer:  top = D - 52: now-playing line (17), 9 gap, level ruler (14); bottom padding 12
body:    top 36, bottom D - 58  →  Bh = D - 94
N        = round(clamp(min(0.56 Bh, 0.26 Dw), 44, 96))      volume numeral size
numBox   = round(1.22 N)                                    two tabular digits
rw, rh   = art bounds width / 160, height / 160              from layout.json
S        = clamp(min(224, (Dw - 28 - numBox - 14) / rw, (Bh - 2) / rh), 64, 224)   art square
```

- The art square is placed so that its **visible** bounds start at x = 14. They are vertically
  centred in the body (+2 pt for the wide, low Playbar and Five pair).
- Numeral: right edge 14, top `36 + (Bh - 0.86 N - 14) / 2`, with its caption 2 pt below,
  right-aligned. `100` is drawn at 0.8 N so it fits the same box.
- At default size: Bh 138, N 77, numeral box 94, Playbar square 180 (visible 160 x 64).

### 2.6 Display, compact layout (`68 ≤ D < 150`)

One row, vertically centred on `D - 4`:

```
picture box  boxH = clamp(D - 30, 40, 72), boxW = clamp(1.4 boxH, 58, 84), at x 12, art fitted inside
text column  from 12 + boxW + 10  to  W - P - (14 + 1.22 N + 8): room name 14/17 semibold, now playing 11.5/16
numeral      N = round(clamp(0.36 D, 34, 44)), right 14, caption under it
level line   2 pt high, radius 1, inset 14, bottom 7: track + fill
```

When grouped, the compact name is `Living Room + 1`, not the full list.

## 3. Type

One family: the **system font** (`.SystemUIFont`, SF Pro). CoreText switches to the Display
optical size for large sizes on its own. Verified in GPUI on this Mac: THIN, LIGHT, NORMAL and SEMIBOLD all
resolve. The hidden `.SF NS Rounded` loads only through `add_fonts`, and then it loses its
weights, so it is not used. (Probe: `gpui-check/calc_fonts.rs`, output `gpui-check/fonts.png`.) All numbers use `FontFeatures([("tnum", 1)])` so values don't
jiggle.

| Role | Size / line (pt) | Weight | Tracking | Colour |
|---|---|---|---|---|
| Volume numeral, full display | N (44–96) / 1.0 N | Light (300) | 0 | `ink`; `ink-3` when muted |
| Volume numeral, compact | 34–44 / 1.0 | Light | 0 | `ink` |
| Room name (display) | 15 / 18 (compact 14 / 17) | Semibold | 0 | `ink`; "+ Kitchen" part `ink-2` Medium |
| Now playing | 13 / 17 (compact 11.5 / 16) | title Semibold `ink`, rest Regular `ink-2` | 0 | |
| Source tag (`SPOTIFY`) | 9 | Bold caps | 0.10 em | `ink-3` |
| Annunciator flag (`PLAYING`, `NIGHT`, `SLEEP 0:24`) | 9 / 12 | Bold caps | 0.09 em | `ink-2`, `ink` when it carries an LED |
| Numeral caption (`VOLUME`, `GROUP VOLUME`, `MUTED`) | 9 / 12 | Bold caps | 0.12 em | `ink-3` |
| Key legend | 10.5 / 12 | Semibold | 0.08 em | `ink` (`fn-ink` on function keys) |
| Key legend, more than 7 letters | 9.5 / 12 | Semibold | 0.04 em | as above |
| Function-key legend | 10 / 12 | Semibold | 0.07 em | `fn-ink`; `ink` when latched |
| Function-key sub-legend (`0:24`) | 9 / 11 | Semibold, tnum | 0.04 em | `ink-2` |
| Room-key name | 11 / 13 | Semibold | 0 | `ink-2`; `ink` when selected |
| Section label, printed bracket label | 8.5 / 10 | Bold caps | 0.14 em | `print` |
| Section note (right side, "2 of 3 rooms") | 9 | Semibold | 0.02 em | `ink-3` |
| Fader label | 10 / 12 | Semibold caps | 0.08 em | `ink-2` |
| Fader value | 13 / 14 | Semibold, tnum | 0 | `ink` |
| Group row: name / status | 12.5 / 15 Semibold; 10 / 13 Medium | | 0 | `ink`; `ink-2` |
| Sleep preset digits / unit | 20 / 22 Regular tnum; 8.5 / 11 Bold caps | | 0; 0.12 em | `ink`; `ink-2` |
| Brand `dial` | 11 | Semibold, lowercase | 0.22 em | `print` |
| Message lines (no speakers, notes) | 12.5 / 17 `ink-2`; 11 / 15 `ink-3`; notes 10.5 / 14 `ink-2` | Regular | 0 | |
| Key map (display) | keys 11 Bold `ink`; text 11.5 Regular `ink-2` | | 0.02 em | |

**Letter-spacing in GPUI.** GPUI 0.3 `TextStyle` has no tracking and no text transform. Write
legends in capitals in the source. For tracking, lay the glyphs out one by one: a flex row with
one child per character and `mr(size * em)` on all but the last. Verified in
`gpui-check/calc_keys.rs` (`fn tracked`). It matches Chrome's `letter-spacing` within a
hair. It loses kerning, which is invisible in tracked capitals. Do not track mixed-case text.

## 4. Colour tokens

Hex is `RRGGBB` or `RRGGBBAA`. "Warm grey" throughout. The accent is a signal amber used only
for the play key, LEDs and the floor glow. It is never used as text on a light background.

| Token | Light | Dark | Used for |
|---|---|---|---|
| `shell-top` / `shell-bot` | `#EEECE7` / `#E3E1DB` | `#232322` / `#1A1A19` | window background, 180° gradient |
| `display` | `#F9F8F4` | `#0D0D0C` | display face |
| `display-edge` | `#1E190F1A` | `#FFFAF012` | display hairline (inset, spread 1) |
| `display-inset-1` / `-2` | `#281E0A1A` / `#281E0A0D` | `#000000BF` / `#00000066` | display recess shadows |
| `ink` | `#1C1B19` | `#F3F1EC` | primary text, icons, level fill |
| `ink-2` | `#6E6A63` | `#A29E96` | secondary text |
| `ink-3` | `#8F8A82` | `#66625C` | captions, ticks, disabled legends |
| `ink-4` | `#1C1B191A` | `#F3F1EC1A` | ghost key ring |
| `print` | `#7F7A72` | `#6F6B64` | faceplate printing: section labels, brackets, brand |
| `face-line` | `#2820141A` | `#FFFAF014` | section rules |
| `key-top` / `key-bot` | `#FFFFFF` / `#F4F2EE` | `#3A3936` / `#302F2D` | raised key |
| `key-hover-top` / `-bot` | `#FFFFFF` / `#F8F6F3` | `#41403D` / `#363533` | hovered key |
| `key-down-top` / `-bot` | `#E2DFD8` / `#EAE8E2` | `#252423` / `#2A2927` | latched or pressed key |
| `key-edge` | `#281E0F1A` | `#FFFAF012` | key hairline |
| `key-hi` | `#FFFFFF` | `#FFFAF017` | top inner highlight, display lip |
| `key-shadow-1` / `-2` | `#3C2D1429` / `#3C2D1412` | `#0000008C` / `#0000004D` | key drop shadows |
| `fn-top` / `fn-bot` | `#E6E3DD` / `#DCD9D2` | `#2C2B29` / `#262523` | function key, house keys |
| `fn-down-top` / `-bot` | `#D2CFC7` / `#DBD8D1` | `#1B1B1A` / `#201F1E` | latched function key |
| `fn-ink` | `#57534D` | `#B3AFA7` | function-key legends |
| `acc-top` / `acc-bot` | `#FFBA3D` / `#F09A12` | `#FFC247` / `#F5A10F` | play key |
| `acc-ink` | `#2B1D03` | `#2B1D03` | glyph on the play key |
| `acc-edge` | `#96550059` | `#00000066` | play-key hairline |
| `acc-shadow` | `#F0960A40` | `#F0960A40` | play-key warm drop shadow |
| `led-off` | `#281E0F21` | `#FFFAF01F` | unlit LED |
| `led-on` | `#FF9F0A` | `#FFB224` | lit LED, typing caret |
| `led-glow` | `#FF9F0A8C` | `#FFB22499` | lit-LED halo |
| `glow` | `#FFA61E6B` | `#FFAA287A` | floor pool under a playing speaker |
| `glow-mute` | `#78746C4D` | `#A09C943D` | floor pool when muted |
| `track` | `#281E0F1A` | `#FFFAF01A` | level and fader tracks |
| `fill` | `#1C1B19` | `#F3F1EC` | level fill |
| `groove-1` / `groove-2` | `#281E0A29` / `#FFFFFFE6` | `#000000B3` / `#FFFFFF0D` | fader groove inset / lip |
| `focus` | `#FF9F0A99` | `#FFB22499` | keyboard focus ring |

Contrast (WCAG): `ink` on display 16.2:1 light, 17.2:1 dark. `ink-2` 5.1 / 7.3. Captions
(`ink-3`) on display 3.2 / 3.2. `print` on shell 3.3 / 3.3. `fn-ink` on function keys 5.4 / 7.0.
Play glyph on amber 7.3 / 7.8. Below 3:1 only for disabled legends (`ink-3` on keys), which is
intended.

Appearance follows the system: initialise from `cx.window_appearance()` and subscribe with
`cx.observe_window_appearance` (gpui.md §3). Both palettes are complete. Nothing is derived at
runtime.

## 5. Components

Shadows are written `[inset] (x, y) blur b spread s colour`, in the order to pass to
`.shadow(vec![…])`. Gradients are `linear_gradient(180., top, bot)`, two stops. Everything
here was drawn in GPUI in `gpui-check/calc_keys.rs`.

### 5.1 Display

- Radius 14. Fill `display`. Shadows: `inset (0,0) spread 1 display-edge`,
  `inset (0,2) blur 5 display-inset-1`, `inset (0,1) blur 1 display-inset-2`, `(0,1) key-hi`
  (the lip under the recess).
- `overflow_hidden()` (rectangular clip; all content is inset at least 12 pt, so the rounded
  corners never cut anything).
- **Header:** room name left (ellipsised). Annunciator flags right, 7 pt apart. Reading from the
  right edge: transport state (`PLAYING` with a lit LED dot / `PAUSED` with an unlit dot /
  `RECONNECTING` / `SEARCHING` / `IDLE`), then `MUTE`, `SLEEP 0:24`, `NIGHT`, `REPEAT` or
  `REPEAT 1`, `SHUFFLE`. Flags that don't fit are dropped from the left end. The name keeps at
  least 96 pt.
- **Level ruler:** track 4 high, radius 2, `track`. Fill from 0 to `vol` in `fill` (`ink-3` when
  muted; at least 4 wide). Eleven ticks every 10 %, 1 wide and 3 high at y + 8, in `ink-3` at
  70 %. The ticks at 0, 50 and 100 are 5 high, starting at y + 7.
- **Hit zones:** the whole display takes scroll for volume. The bottom 30 pt is the ruler drag
  zone. The numeral takes vertical drag and double-click (§9).

### 5.2 Speaker picture

- Rasterise each SVG **once per (art, device px)** with
  `cx.svg_renderer().render_parsed(parsed, SvgSize::Size(px, px))`. Draw `img(Arc<RenderImage>)`.
  Crisp in the first frame (gpui.md §4.1). Embed the SVGs with `include_bytes!`.
- On a page switch the display height animates. Keep the old raster and let the GPU scale it
  during the 180 ms. Re-rasterise at the final size when the animation ends, if the size
  changed by more than 2 device px.
- **Playing:** a floor pool. It is a pill `2 × 0.78 × floor.rx × k` wide and 8 high, centred on
  `floor.(cx, cy)` (`k = S/160`, +2k lower for the Playbar). It has **no fill**: its only paint
  is `BoxShadow (0,0) blur 0.15 S spread 0.06 S glow`. Element opacity `0.35 + 0.65 × vol/100`,
  so the pool doubles as a quiet level meter. Verified in GPUI (a filled core shows as a hard
  pill; leave it empty).
- **Muted:** the same pool in `glow-mute`.
- **Paused or stopped:** no pool; picture opacity 0.55.
- **Offline:** `img().grayscale(true)` at opacity 0.28.
- **Grouped:** the leader room's picture, plus the first other member's picture at 0.52 × S
  drawn *behind* it. The member's visible left edge sits at the leader's visible `x + 0.58 w`.
  Its visible bottom sits `min(14, 0.35 h)` above the leader's visible bottom (`w`, `h` = the
  leader's visible bounds). No badges. The name says `Living Room + Kitchen` and the tray bracket
  says the rest.

### 5.3 Keys

| Variant | Radius | Fill | Shadows |
|---|---|---|---|
| Raised (default) | 12 | `key-top → key-bot` | `inset (0,0) spread .5 key-edge`, `inset (0,1) key-hi`, `(0,1) blur 1 key-shadow-1`, `(0,2) blur 5 key-shadow-2` |
| Hover | 12 | `key-hover-top → -bot` | as raised |
| Pressed (mouse down) / latched | 12 | `key-down-top → -bot` | `inset (0,0) spread .5 key-edge`, `inset (0,1.5) blur 3 key-shadow-1`, `(0,1) key-hi` |
| Accent (play/pause only) | 12 | `acc-top → acc-bot` | `inset (0,0) spread .5 acc-edge`, `inset (0,1) #FFFFFF73`, `(0,1) blur 1 key-shadow-1`, `(0,3) blur 8 acc-shadow` |
| Accent pressed | 12 | `acc-bot → acc-bot` | `inset (0,1.5) blur 3 #96550066`, `(0,1) key-hi` |
| Function | 10 | `fn-top → fn-bot` | `inset (0,0) spread .5 key-edge`, `inset (0,1) key-hi`, `(0,1) blur 1 key-shadow-1` |
| Function latched | 10 | `fn-down-top → -bot`, legend `ink` | as "latched" |
| Disabled | any | as raised (accent becomes raised) | as raised; legend and icon `ink-3`, icons at 55 %; no hover, not focusable, LED at 50 % |
| Ghost (discovering) | 12 | none | `inset (0,0) spread 1 ink-4` |
| Focus (keyboard only, `focus_visible`) | +3 | — | adds `(0,0) spread 2 focus` outside |

- Pressed state draws on mouse-down with no animation. Release returns over 90 ms.
- **LED:** a 5 pt circle at (8, 7) from the key's top-left (4 pt at (7, 6) on function keys).
  Off: `led-off`. On: `led-on` plus `BoxShadow (0,0) blur 6 led-glow`. Meaning is always
  "engaged": the room is playing (room keys), the page is open (function keys), muted, the room
  is in the group, the mode is on.
- **Icons** are one-colour 24-unit SVGs drawn with `svg().path(..).text_color(..)`: transport and
  volume 22 pt (play/pause on the accent key 26 pt), inside legends 18–20 pt. Shipped set: `play`,
  `pause`, `stop`, `prev`, `next`, `minus`, `plus`, `speaker`, `speaker-mute`, `shuffle`,
  `repeat`, `repeat-1`, `crossfade`, `moon`, `speech`, `surround`, `loudness`, `sub`, `link`,
  `retry`, `tv`. The paths are in `dial.js` (`const I`).

### 5.4 Room key (tray)

- `N` equal keys across the full width (`(Dw - (N-1) G) / N` each), height `tray`.
- Inside: LED top-left (lit when the room's group is playing). The picture is fitted to a box
  `(w - 18) × (h - 32)`, centred, top 9, square capped at 128. The name is 11/13 at bottom 8.
- **Selected room:** latched (pressed-in fill, inset shadow), name in `ink`. Other names are `ink-2`.
- **Offline:** picture greyscale at 0.28, name `ink-3`. It can still be selected, which shows the
  offline display.
- **Order:** groups stay together. Groups are sorted by leader name and members follow their
  leader alphabetically. ⌘1–⌘9 follow this order.
- **Group bracket**, printed in the gap under the tray: from the first to the last key of the
  *current room's* group, inset 10. A 5 pt U shape, 1 pt `print` at 80 %. A 12 pt `link` glyph is
  centred on it over a `shell-bot` patch. Only the current room's group is bracketed. Other
  groups show through their lit LEDs.
- More than 4 rooms: the keys keep a minimum width of 64. Past that the tray scrolls
  horizontally (`overflow_x_scroll`) with the selected key kept in view.

### 5.5 Fader (faceplate control)

Height 40. Label top-left, value top-right. The groove is 6 high at y = 21, inset `cap/2 − 3` from
each end, radius 3, `track`, shadows `inset (0,1) blur 2 groove-1`, `(0,1) groove-2`. The fill
runs from the zero point (0 for 0–100, centre for ± ranges) to the value, in `ink-2` at 55 %.
Ticks sit 11 below the groove top, 1 × 3 in `ink-3` at 60 %: 11 ticks for −10..10 and 0..100,
7 for −15..15. Centred ranges get a 5 pt centre tick. The cap is 18 × 22, radius 6, with the
raised-key gradient and shadows plus a 1 × 10 centre line in `ink-3`. Its centre travels
`width − 18`.

- Drag anywhere on the fader (keep the drag state in `window.use_keyed_state`, gpui.md §4.2).
  Scroll changes the value by ±1. Double-click resets to 0 (centre) on every ± fader.
- **Disabled** (for example surround level while surround is off): the whole fader at 40 %
  opacity, no input.
- **Balance** shows `Centre`, `L 4` or `R 4` as its value, and printed `L` / `R` at the groove ends.

### 5.6 Faceplate printing

- **Section label:** 8.5 caps `print`, a 1 pt `face-line` rule filling the rest of the row, and an
  optional right note (9 Semibold `ink-3`). Height 18 including the gap below.
- **Bracket above keys** (`HOME THEATRE` over Night / Speech / Surround): a 5 pt ∩ shape 9 pt
  above the key row, inset 6 at each end, with its label centred on a `shell-bot` patch.

## 6. Pages and their contents

### 6.1 Main keypad (no page open)

| Row | Keys |
|---|---|
| Transport | `⏮` (col 1) · `⏯` accent (cols 2–3) · `⏭` (col 4) |
| Volume | `−` (col 1) · `MUTE` wide (cols 2–3: LED, speaker icon, legend; `MUTED` + crossed speaker when on) · `+` (col 4) |

Function row (always visible): `GROUP` · `SOUND` · `MODE` · `SLEEP`. Each latches its page open,
and pressing it again (or Esc) returns to the keypad. While a sleep timer runs, the `SLEEP` key's
LED is lit and it shows the remaining time as a sub-legend (`0:24`). The key works as a small
status display.

### 6.2 Group page

1. Section `PLAY TOGETHER`, note `n of m rooms`.
2. `GROUP VOLUME` fader, full width, 0–100. Present when two or more rooms are in the group.
   Omitted in the compact page form: the display carries group volume and takes the same drags.
3. One row per visible room, `RH = clamp(key − 6, 44, 54)` tall (44 in compact form), 8 apart.
   - Left, cols 1–2: a **latching row key**: LED (in this group), picture fitted to 30 × (RH − 18),
     name 12.5 Semibold, status 10 (`Leads · Playing`, `Joined`, `Paused · Line-In`,
     `Offline`). Pressing it adds the room to the current room's group or removes it.
   - Right, cols 3–4: for members, that room's own volume fader (value top-right, no label).
     For others, printed `PRESS TO ADD`.
4. House keys, three function-style keys sharing the full width, 40 tall: `GROUP ALL` ·
   `UNGROUP ALL` · `⏸ PAUSE ALL`.

With more rooms than fit, only the row list scrolls. The section label, group fader and house
keys stay put.

### 6.3 Sound page

1. Section `TONE`. `BASS` (cols 1–2, inset 6 on the right) and `TREBLE` (cols 3–4, inset 6 on
   the left) faders, −10..10 with a centre detent.
2. Then by capability:
   - **Home theatre** (the room's player answered `GetEQ NightMode` / its first RenderingControl
     event carries `NightMode`): one row of four latch keys,
     `LOUDNESS` · `NIGHT` · `SPEECH` · `SURROUND`, each with an icon over its legend. A printed
     `HOME THEATRE` bracket spans the last three. Below that, a `SURROUND LEVEL` fader (−15..15),
     with two `play1` pictures (20 × 32 each, overlapped) at its left so the control shows what it
     drives. The fader writes `SurroundLevel` while the source is TV and `MusicSurroundLevel`
     otherwise. Its label says which: `SURROUND LEVEL · TV` / `· MUSIC`. It is disabled while
     surround is off. On soundbars with several speech levels, `SPEECH` cycles Off → 1 … 4 and
     shows the level as a sub-legend.
   - **Otherwise:** `LOUDNESS` latch key (cols 1–2). If the room's channel map has `:SW`, a `SUB`
     latch key (cols 3–4).
   - **Stereo pair** (`LF,LF` / `RF,RF` map): a `BALANCE` fader, inset 12, L/R ends, value
     `Centre` / `L n` / `R n`.
   - **Sub present:** a `SUB LEVEL` fader (−15..15) with the `sub` picture (34 × 32) at its left.
     It is disabled while `SUB` is off.
3. Compact form: gaps 10, latch keys 44.

### 6.4 Mode page

Section `PLAY MODE`. One row of four latch keys, `clamp(key + 6, 56, 70)` tall, each with an
icon over the legend: `SHUFFLE` · `REPEAT` · `REPEAT 1` · `CROSSFADE`. `REPEAT` and `REPEAT 1`
are mutually exclusive. Pressing the lit one turns repeat off. The keys map onto the single
`PlayMode` enum (sonos.md §6.3).

Each key is enabled only when its token is in `CurrentValidPlayModes`. When the list is empty
(TV, line-in, Spotify Connect), all four are disabled. The section note reads `Not for TV` (or
`Not for this source`) and a 10.5 pt line under the keys explains. Crossfade can also be
refused (fault 712). Then the key flashes its LED twice and stays off.

### 6.5 Sleep page

Section `SLEEP TIMER`, note `24 min left` or `Off`. Two rows of four keys,
`clamp(key − 2, 46, 60)` tall, like a number pad:
`15` · `30` · `45` · `60` / `90` · `2 hours` · `+15 more` · `OFF` (function style). Digits are 20 pt
Regular with an 8.5 pt caps unit under them. Pressing a preset sets the timer to that length
from now. `+15` adds to the running timer and is disabled when none runs. `OFF` is lit when no
timer runs. No preset key stays lit, because a running timer counts down away from any preset.

### 6.6 Fit guarantee

At 300 x 480 the tallest pages (Group with three rooms, Bedroom Sound) fit in compact form with
a 79–81 pt compact display (`f-extremes-light.png`). Anything larger, such as five or more
rooms on the Group page, scrolls inside the page area as described.

## 7. States

| State | Display | Keys |
|---|---|---|
| **Discovering** (until the first player resolves; usually under 1 s) | Header `Looking for speakers`, flag `SEARCHING` with a pulsing LED. `generic` picture at offline treatment. To its right: "Listening for Sonos players on this network." and "Usually under a second." No numeral, no ruler | Tray: three ghost keys. Function and operating keys disabled |
| **No speakers found** (nothing within 10 s) | Header `No speakers found`, flag `IDLE` (unlit). Message: "Nothing answered in 10 seconds." and "Check that this Mac and the speakers are on the same network." | Transport row becomes one accent key `⟳ SEARCH AGAIN` across all four columns. Volume row and function keys disabled. Ghost tray |
| **Room offline** (SOAP timeouts or the room left the topology) | Picture greyscale at 0.28, numeral `––` in `ink-3`, caption `OFFLINE`, flag `RECONNECTING` (unlit dot), line "Not answering since 18:02 · retrying" | Its tray key greyed (and selectable). Transport, volume and function keys disabled while it is selected. Other rooms keep working |
| **Grouped** | Name `Living Room + Kitchen`. Leader and member pictures layered (§5.2). Numeral is the group volume, caption `GROUP VOLUME` | Tray bracket under the group. `−` / `+` / `MUTE` / ↑↓ act on the group (`SetRelativeGroupVolume`, `SetGroupMute`). Members' LEDs lit |
| **Home theatre / TV source** | Now playing `TV · optical` (from `x-sonos-htastream:…:spdif`). Flags as usual (`NIGHT` when on) | `⏯` becomes a plain disabled key showing a TV glyph and `TV` (the source offers neither Pause nor Stop). `⏮` / `⏭` disabled. Mute and volume work. Mode page disabled with its note |
| **Playing** | Floor pool lit (strength follows volume). Flag `PLAYING` with a lit dot | `⏯` shows pause. Room-key LED lit |
| **Paused / stopped** | Picture at 0.55, no pool. Flag `PAUSED` with an unlit dot | `⏯` shows play. Room-key LED off |
| **Stop-only source** (e.g. some radio) | as playing | `⏯` shows a stop square |
| **Muted** | Numeral and fill in `ink-3`, caption `MUTED`, flag `MUTE`, pool in `glow-mute` | `MUTE` latched, LED lit, legend `MUTED` with a crossed speaker |
| **Typing a volume** | Typed digits replace the numeral, in `ink`, followed by a 3 pt `led-on` caret (static, no blink). Caption `RETURN TO SET`. Level fill hidden | unchanged |
| **Key map** (hold ⌘ for 400 ms, or `?`) | Header `Keys`, flag `RELEASE ⌘ TO CLOSE`. Ten rows of shortcut / meaning (§8) | unchanged |
| **Write failed** (SOAP fault, or no echo event within 2 s) | Value snaps back to the device value | The control's LED (or the fader cap) flashes twice in `led-on`, 2 × 160 ms |

Transport gating follows `GetCurrentTransportActions`. `⏯` is enabled when the list contains
`Pause` or `Stop` while playing, or `Play` while not. `⏮` needs `Previous` and `⏭` needs `Next`.
Never hard-code it per source.

## 8. Keyboard

The root view holds focus in key context `Dial` (gpui.md §4.5).

| Keys | Action |
|---|---|
| `space` | Play / pause (stop when that is all the source offers) for the current room's group |
| `↑` / `↓` | Volume ±1 (group volume when grouped). `⇧↑` / `⇧↓` ±5. OS key repeat; writes coalesced |
| `0`–`9` | Type a volume: up to 3 digits, clamped to 100. `return`, `enter` or `=` sets it. `delete` removes a digit. `esc` cancels. Four idle seconds cancel |
| `m` | Mute toggle |
| `,` / `.` | Previous / next track (also `⌘←` / `⌘→`) |
| `←` / `→` | Previous / next room in tray order (wraps) |
| `⌘1` … `⌘9` | Go to room N |
| `g` / `s` / `r` / `z` | Open or close the Group / Sound / Mode / Sleep page (`r` for repeat & shuffle, `z` for sleep) |
| `esc` | Cancel typing, else close the page |
| `⌥space` | Pause all rooms |
| hold `⌘` (400 ms) or `?` | Key map in the display |
| `tab` / `⇧tab` | Move keyboard focus through the keys and faders of the open page (`window.focus_next/prev`) |
| `return` | Activate the focused key. Space stays play/pause everywhere: the root binding wins (verified, gpui.md §4.5) |
| on a focused fader: `←` `→` `↑` `↓` | Adjust by 1 (`⇧` by 5). Room and volume bindings pause until focus leaves (`esc` or `tab`) |
| `⌘w` / `⌘q` | Close / quit |

Volume digits beat "number keys select rooms" for this app: the user's own requests were "let's
do 30", "try 50", "try 40". `⌘` + digit keeps rooms one chord away.

## 9. Pointer

| Where | Gesture | Effect |
|---|---|---|
| Display, anywhere | scroll | Volume ±1 per wheel notch; trackpad 1 step per 8 pt of accumulated delta |
| Display, bottom 30 pt (ruler) | press / drag horizontally | Absolute volume at the pointer (`SnapshotGroupVolume` once at drag start when grouped) |
| Display numeral | drag vertically | Relative, 1 per 4 pt, up = louder |
| Display numeral | double-click | Start typing a volume (caret appears) |
| `−` / `+` | click; hold; `⇧`-click | ±1. Repeats after 400 ms every 80 ms, ±2 per step after 1.5 s. ±5 |
| Room key | click | Select the room |
| Room key | `⌥`-click | Add the room to the current room's group, or remove it (shortcut for the Group page) |
| Function key | click | Open or close its page |
| Fader | press, drag, scroll, double-click | Set, scrub, ±1, reset to 0 |
| Title strip | drag | Move the window |

Every volume path updates the model on every event (optimistic), sends through a latest-value
coalescer (one request in flight per player and control, at least 50 ms apart, the final value
always sent), and reconciles with events after a 500 ms quiet window (sonos.md §10).

## 10. Motion

Nothing animates while idle. With no state changing, the display link stops (gpui.md §6).

| What | Duration / easing | Notes |
|---|---|---|
| Key press | 0 ms in, 90 ms out, ease-out | pressed fill/shadow swap |
| LED on/off | 120 ms opacity | `with_animation((id, on as u64), …)` |
| Page open/close | display height `D ↔ Dp` 180 ms `ease_out_quint()`; operating rows fade out 80 ms; page content fades in 120 ms after 60 ms | the compact/full layout switch happens when the height passes 150, with a 100 ms crossfade |
| Level fill and fader cap | 100 ms ease-out for discrete changes (keys, typed entry, remote events); instant while dragging or scrolling | |
| Floor pool | opacity follows volume instantly; 200 ms fade on play/pause | |
| Picture paused/playing | 150 ms opacity | |
| Discovery LED pulse | opacity 0.35 ↔ 1, 1.2 s period, `.repeat().with_max_fps(30.)` | the only repeating animation; stops on success or at 10 s |
| Fault flash | 2 × 160 ms LED blink | |

All of these honour `cx.reduce_motion()` (end states only).

## 11. Every in-scope control, and how far away it is

"Actions" counts clicks from the main keypad with the right room selected.

| Control | Where | Actions | Keyboard | Protocol (sonos.md) |
|---|---|---|---|---|
| Play / pause | `⏯` | 1 | `space` | `Play` / `Pause` (or `Stop`) on the coordinator |
| Previous / next | `⏮` `⏭` | 1 | `,` `.` | `Previous` / `Next` |
| Now playing (read only) | display footer | 0 | — | URI prefix for TV / Line-In / Spotify labels; DIDL title · artist for tracks |
| Volume, fine steps | `−` `+`, display scroll/drag | 1 | `↑↓`, digits | `SetRelativeVolume` / `SetVolume` on the visible player |
| Mute | `MUTE` | 1 | `m` | `SetMute` (`SetGroupMute` when grouped) |
| Room switching | room tray | 1 | `←→`, `⌘1–9` | — |
| Group volume | display numeral when grouped; Group page fader | 1 | `↑↓` | `SetRelativeGroupVolume` / `SetGroupVolume`, `SnapshotGroupVolume` at drag start |
| Member volumes | Group page rows | 2 | `g`, `tab`, arrows | `SetVolume` on each member |
| Add / remove a room | Group page row key; `⌥`-click a room key | 2 (1) | `g`, `tab`, `return` | `SetAVTransportURI x-rincon:<leader>` / `BecomeCoordinatorOfStandaloneGroup` |
| Group all / ungroup all | Group page house keys | 2 | `g`, `tab` | as above, for every visible room |
| Pause all | Group page house key | 2 | `⌥space` | `Pause` (or `Stop`) on each playing coordinator |
| Shuffle, repeat, repeat one | Mode page | 2 | `r`, `tab` | `SetPlayMode` |
| Crossfade | Mode page | 2 | `r`, `tab` | `SetCrossfadeMode` |
| Bass, treble | Sound page faders | 2 | `s`, `tab`, arrows | `SetBass`, `SetTreble` |
| Loudness | Sound page latch | 2 | `s`, `tab` | `SetLoudness` |
| Balance (stereo pair) | Sound page fader | 2 | `s`, `tab`, arrows | `SetVolume` on `LF` / `RF` |
| Night mode | Sound page latch (home theatre) | 2 | `s`, `tab` | `SetEQ NightMode` |
| Speech enhancement | Sound page latch | 2 | `s`, `tab` | `SetEQ DialogLevel` |
| Surround on/off | Sound page latch | 2 | `s`, `tab` | `SetEQ SurroundEnable` (event name `SurroundEnabled`) |
| Surround level | Sound page fader | 2 | `s`, `tab`, arrows | `SetEQ SurroundLevel` (TV) / `MusicSurroundLevel` |
| Sub on/off, sub level | Sound page (rooms with `:SW`, here Bedroom) | 2 | `s`, `tab` | `SetEQ SubEnable` / `SubGain` on the visible player |
| Sleep timer | Sleep page presets; remaining time on the `SLEEP` key and in the display flags | 2 | `z`, `tab` | `ConfigureSleepTimer`; remaining time read when `SleepTimerGeneration` changes, counted down locally |

## 12. Building it in GPUI 0.3

- **Verified by building** (`gpui-check/calc_keys.rs`, run with `DIAL_SHOT`-style offscreen
  render). Two-stop key gradients, stacked inset and outer shadows, the inset display, LED halos,
  the shadow-only floor pool, pre-rasterised art, per-glyph tracked legends and Light tabular
  numerals all render as in the mockup (`gpui-check/gpui-vs-html.png`). The probe places the
  tray art by hand; follow §5.4 for the real placement.
- **Not used:** radial gradients, element blur, div transforms, text shadow and vibrancy. GPUI
  cannot draw them. The one effect HTML needed help with is the floor pool: CSS paints no
  outer shadow under its own box, so the mockup emulates GPUI's shadow with a blurred, filled
  pill. Implement it as the shadow-only element in §5.2.
- **Structure:** one `Root` view holds the model (rooms, groups, per-control shown/confirmed
  values) and the `metrics` for the current viewport. Elements are absolutely positioned from
  `metrics`. Flex is only used inside keys and rows. The `.flex_shrink_0()` gotcha does not
  arise.
- **Drags:** faders, the ruler and the numeral use window-level mouse listeners from a
  `canvas`, with drag state in `use_keyed_state` (gpui.md §4.2/4.3). Never `capture_pointer`.
- **Fonts:** `.SystemUIFont` only. `FontWeight::LIGHT` for numerals, `SEMIBOLD` / `BOLD` for
  legends. GPUI weights are numeric; use 600, not 650.
- **Window limits:** min 300 x 480 through `window_min_size`; max through `setContentMaxSize:`
  plus `FullScreenNone` (gpui.md §2, `mac.rs`).
- **Shots for agents:** keep the dev-only `shot` feature and the `DIAL_SHOT` hook from gpui.md §8.
  Add a `DIAL_STATE=<fixture>` env var so the fixtures in `dial.js` (`main`, `group`, `sound`,
  `soundBedroom`, `tv`, `offline`, `discovering`, …) can be reproduced and compared against
  these PNGs.

## 13. Art brief for the final redraw

Keep the research `render` style: white shell, charcoal grille, three-quarter camera, soft
contact shadow, 8 % outline plus white inner rim, generated by `tools/gen.py`, no text, masks or
images. It must read on all four grounds it sits on: light display `#F9F8F4`, light keys
`#FFFFFF → #F4F2EE`, dark display `#0D0D0C` and dark keys `#3A3936 → #302F2D`. The charcoal
grille against the dark key is the weakest pairing. Keep the white inner rim strong enough there.

| Drawing | Used in | Size range (visible box) |
|---|---|---|
| `five-pair` | Bedroom: display, tray, group row | 30–200 pt wide |
| `one-sl` | Kitchen | 20–130 pt tall |
| `playbar` | Living Room | 30–200 pt wide |
| `play1` | surround-level fader (drawn twice, overlapped) | 20 x 32 |
| `sub` | sub-level fader | 34 x 32 |
| `five`, `generic` | single Five; unknown models, discovering, no speakers | as above |

- Below 48 pt the perforation texture shimmers and the contact shadow smears. Ship a
  `-small` variant of each drawing without the texture and with a blur of 1 or less. Use it
  whenever the box is under 48 pt (room keys at minimum size, group rows, HT/sub fader
  pictures).
- `group.svg` is not needed. Grouped rooms compose two real pictures (§5.2).
- Keep `layout.json` (bounds and floor) for every drawing, small variants included. Picture
  placement and the floor pool are computed from it.

## 14. Resource budget

- Idle: no timers, no animations, no polling while events flow. Polling fallback follows
  sonos.md §8.7: 2 s while key, 10 s while visible and inactive, none while hidden or minimised.
- Textures: one display picture at up to 448 px square (800 KB BGRA), three room-key pictures
  at up to 256 px, and small page pictures. Under 2.5 MB in all, rasterised once per size.
- No font loading beyond the system font. No SVG `<text>` (gpui.md §4.1: 363 ms and 4.8 MB).
