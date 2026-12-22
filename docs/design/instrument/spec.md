# dial / Instrument: design spec

dial is a small control panel for the speakers in the house. It should look and work like a
precision hi-fi component. The hero is a rotary volume scale engraved around a picture of the
speaker. Under it sit a row of transport keys and a row of function keys with lamps, like the
front panel of an amplifier. Two pages hold everything else: **Rooms** (grouping and per-room
volume) and **Sound** (tone, home theatre, playback, sleep). Nothing on screen animates once
state is settled.

Everything here can be built with plain GPUI 0.3 as described in `docs/research/gpui.md`. The
build uses solid fills, two-stop linear gradients, box shadows (including inset and spread),
rounded rects, 0.5 pt borders, `opacity`, `img(RenderImage)` for the pictures, `svg()` for the
icons, and stroked or filled paths in a `canvas` for the scales. It uses no radial gradients,
no element blur and no div transforms.

| File | What it shows |
|---|---|
| `01-main-{light,dark}.png` | Main panel, Kitchen playing a queue track, 340 x 580 |
| `02-rooms-{light,dark}.png` | Rooms page, Living Room grouped with Kitchen, Bedroom on its own |
| `03-sound-living-room-{light,dark}.png` | Sound page for the Living Room (tone, home theatre, playback, sleep) |
| `04-main-min-312x500-*.png`, `04-main-max-400x700-*.png` | Main panel at the minimum and maximum window sizes |
| `05-state-*.png`, `05-states-board-*.png` | Discovering, none found, offline, paused, home theatre (TV), grouped, muted, six rooms (compact selector) |
| `06-sound-bedroom-*.png` | Sound page for a stereo pair with a bonded Sub (balance and sub controls) |
| `07-components-*.png` | Every component in every interaction state |
| `icons/*.svg` | The icon set, 20 x 20, one colour, for `svg()` |
| `mock/` | HTML/CSS/JS sources. `mock/render.sh out.png <screen> <light\|dark> [w] [h]` re-renders a screen with headless Chrome at 2x. `node mock/export-icons.js icons` rewrites the icons |

All sizes are in points (1 pt = 2 px on this Mac). "s" is the dial scale, `D / 320`.

---

## 1. Window

| | Content size | Why |
|---|---|---|
| Default | **340 x 580** | Calculator proportions (about 3:5). The dial is 308 pt, the picture is 169 pt, and each of the four function keys is about 71 pt wide. That fits beside other windows on a laptop screen |
| Minimum | **312 x 500** | The three room names (10 pt caps) still fit in one line, the dial is still 246 pt, and the four function keys keep 64 pt each, so "SLEEP 28′" still fits. Below this, labels collide |
| Maximum | **400 x 700** | The dial reaches its cap of 360 pt. A bigger window would only add empty panel, because the content is fixed |

* `WindowOptions { window_bounds: Windowed(centered 340x580), window_min_size: 312x500, titlebar:
  appears_transparent: true, traffic_light_position: (14, 12) }`. The 14 pt traffic-light
  frame is then centred on the 38 pt title strip (centre y = 19).
* Right after `open_window`, call `mac::limit_window(window, (400., 700.))`. It sets
  `setContentMaxSize:` and `FullScreenNone`, so the green button zooms to the maximum. Don't
  lock the aspect ratio. Clamp every programmatic resize yourself.
* Window background: solid `bg`. Don't use `Blurred`: the panel should look opaque and
  machined, and vibrancy can't be captured offscreen.
* The window drags by its title strip, and by the empty background of the selector row
  (`WindowControlArea::Drag`).
* Remember the last size and the last selected room between launches.

## 2. Layout

### 2.1 Main panel (top to bottom)

| Row | Height | Content |
|---|---|---|
| Title strip | 38 | Traffic lights only. Drag area |
| Room selector | 34 | Lamps and names (see 4.2) |
| Display (flex) | rest | The dial (D x D) plus the now-playing block (40, pulled up 4), centred together vertically |
| gap | 12 | |
| Transport | 52 | Shuffle key, transport bar, repeat key |
| gap | 14 | |
| Function keys | 34 | MUTE, SLEEP, ROOMS, SOUND |
| bottom margin | 18 | |

* **Dial diameter:** `D = clamp(min(W − 32, H − 254), 200, 360)`. Compute it in `render()`
  from `window.viewport_size()`; every row except the display is fixed. That gives 308 at
  the default size, 246 at the minimum and 360 at the maximum.
* The horizontal margin is 16 everywhere. Keys and rows never touch the window edge.
* The transport bar width is `B = clamp(W − 128, 184, 236)`, centred. Its segments are
  0.29 B, 0.42 B and 0.29 B wide. The side keys are 38 round with a 10 gap.
* The function row is four keys with `flex_1`, a gap of 8 and padding 0 16.
* Put `flex_shrink_0()` on every fixed row (GPUI shrinks flex children by default).

### 2.2 Pages (Rooms, Sound)

| Row | Height | Content |
|---|---|---|
| Title strip | 38 | Traffic lights, the page title centred (10 pt caps), and a **DONE** key at the right (22 tall, 12 from the edge, 8 from the top) |
| Body | flex | Padding 4 16 0, a column, `overflow_y_scroll` if taller than the window |
| Footer (Rooms only) | 34 + 16 bottom | GROUP ALL, UNGROUP ALL, PAUSE ALL |

* A section header is 26 tall with a 10 margin above (0 for the first one). It holds a
  9 pt caps label in `ink-3`, an 8 gap, then a 0.5 pt rule in `rule` filling the width, then an
  optional caps note on the right.
* The Sound page puts a flexible gap (`flex_1`, max 16) between its blocks. The gaps collapse
  at the minimum height, so the Living Room page fits 312 x 500 without scrolling.

## 3. Type

The font is the system font (`.SystemUIFont`, SF Pro) throughout. Every number uses `tnum`
(`FontFeatures(vec![("tnum", 1)])`), so values don't jiggle while they change.

| Role | Size / weight | Colour | Where |
|---|---|---|---|
| Readout XL | 42 / 200 (EXTRA_LIGHT), lh 42 | `ink` | Dial volume |
| Readout M | 26 / 300 | `ink` | Volume on the Sound page header |
| Title | 15 / 600 | `ink` | Room name on the Sound page header |
| Name | 13 / 600, lh 18 | `ink` | Now-playing title, room names on the Rooms page |
| Row label | 12.5 / 400 | `ink` | Surrounds, Crossfade, Sleep |
| Value | 12 / 500 tnum | `ink` | Fader and knob values |
| Subtitle | 11.5 / 400, lh 16 | `ink-2` | Now-playing second line |
| Status | 11 / 400 | `ink-2` | Room status, hints ("Not available for TV") |
| Segment | 10.5 / 500 tnum (selected 600) | `ink-2` / `ink` | Sleep presets |
| Caps L | 10 / 600, caps, tracked | `ink-2` (selected `ink`) | Room selector, page titles |
| Caps M | 9.5 / 600, caps, tracked | `ink` | Key labels |
| Caps S | 9 / 600, caps, tracked | `ink-3` | Section headers, knob labels, dial state label |
| Scale numerals | 8.5 / 500 tnum | `ink-3` | 0 20 40 60 80 100 around the dial |
| Tag | 8.5 / 700, caps, tracked | `ink-3` | "THIS ROOM" |

**Tracking.** Caps labels are tracked +0.08 em. GPUI 0.3 has no letter-spacing, so put
U+2009 THIN SPACE between every pair of adjacent characters, on both sides of a word space too,
when the label string is built (`fn tracked(s: &str) -> SharedString`, computed once). In SF,
a thin space advances 0.0875 em. In Chrome, `LIVING ROOM` with thin spaces was 142.5 px wide
against 142.6 px with `letter-spacing: 0.08em`. The mockups use the CSS property as a stand-in
for that.

Text never wraps. Every text element is single-line with `text_ellipsis()`.

## 4. Colour

The light panel is warm ivory, like printed aluminium. The dark panel is graphite. There is one
accent, a signal vermilion. It is used only for things that are live: lit scale ticks, lit
lamps, the glow under a playing speaker, and active values.

| Token | Light | Dark | Use |
|---|---|---|---|
| `bg` | `#F2F1EC` | `#141413` | Window, pointer fill |
| `bg-deep` | `#E9E7E1` | `#0D0D0C` | Segmented-control well |
| `ink` | `#1A1917` (15.5:1) | `#ECEAE4` (15.3:1) | Primary text, knob indicators, selected mark |
| `ink-2` | `#67645D` (5.2:1) | `#9A968D` (6.3:1) | Secondary text, unselected rooms, neutral fills |
| `ink-3` | `#8F8B82` (3.0:1) | `#6F6C65` (3.5:1) | Captions, section headers, numerals |
| `ink-4` | `#CBC7BE` | `#353431` | Unlit ticks, fader tracks, disabled glyphs |
| `rule` | `#1A1917` @ 11 % | `#ECEAE4` @ 10 % | Hairlines, dial track, bar dividers |
| `rule-2` | `#1A1917` @ 6 % | `#ECEAE4` @ 5 % | Row separators, hover halo |
| `key-top` / `key-bot` | `#FDFCFA` / `#F5F4F0` | `#252524` / `#1E1E1D` | Key face, two-stop gradient top to bottom |
| `key-hover` | `#FFFFFF` / `#FAF9F6` | `#2C2C2B` / `#252524` | Key face on hover |
| `key-press` | `#E8E6E0` | `#161615` | Key face while pressed (flat) |
| `key-edge` | `#1A1917` @ 13 % | `#ECEAE4` @ 7 % | 0.5 pt key border |
| key shadow | `(0,1) blur 1.5 #1A1917 @ 7 %` + `(0,0.5) blur 0 @ 5 %` | `(0,1) blur 2 #000 @ 55 %` + inset `(0,0.5) #FFF @ 5 %` | Raised keys |
| `accent` | `#E0531C` (3.4:1) | `#FF6A2B` (6.5:1) | Lit ticks, lamps, fills, the group rail and bus |
| `accent-text` | `#C2420F` (4.6:1) | `#FF6A2B` | Accent used as text: MUTED, the sleep countdown, key values |
| `accent-soft` | `#E0531C` @ 14 % | `#FF6A2B` @ 16 % | Drag halos, anchor ring |
| `glow` | `#EA6024` @ 42 % | `#FF6E30` @ 50 % | The floor glow under a playing speaker, lamp glow |
| `lamp-off` | `#D9D5CC` | `#3A3936` | An unlit lamp |
| Fader cap (dark) | `#3A3A38` / `#2A2A29` | | Dark-mode fader caps are lighter than the keys so they read |

The ratios are WCAG contrast against `bg`. Follow the system appearance. Initialise from
`cx.window_appearance()` and switch in `cx.observe_window_appearance`. The theme is one
`struct Theme` with two `const` instances. Switching only swaps the struct and calls `notify`.
The pictures are the same files in both themes.

## 5. Components

### 5.1 Dial (main panel)

One `canvas` draws the scale; divs draw the text, the picture and the glow. The geometry is
defined on a 320-unit square and scaled by `s = D/320`. Stroke widths are in points and do
**not** scale.

| Part | Geometry | Style |
|---|---|---|
| Sweep | 270°. Value v (0..100) sits at angle θ(v) = 135° + 2.7°·v. Screen angles: 0° points right, clockwise, so 0 is lower left and 100 lower right | |
| Ticks | 51 ticks, one every 2 units. Minor: r 126 to 133. Major (every 10): r 121 to 135 | 1 pt minor, 1.25 pt major, round caps. A tick is lit when v_tick ≤ v. Unlit ticks are `ink-4` |
| Lit colour | `accent` while playing and not muted. `ink-2` when paused, stopped or muted. No ticks are lit while offline, discovering or when no speakers were found | |
| Numerals | 0, 20, 40, 60, 80, 100 at r 147, centred on the point | Scale numerals style |
| Track | An arc at r 113 over the full sweep | 1 pt `rule` |
| Pointer | A circle on the track at θ(v), radius 3.6·max(s, 0.9) | Fill `bg`, 1.5 pt stroke in the lit colour. **Hover:** a halo of radius r+5 in `rule-2`, stroke 1.75. **Drag:** a halo of radius r+5 in `accent-soft`, the pointer filled with the lit colour |
| Picture | A box of 176 s, centred at (c, c − 10 s) | `img(RenderImage)` rasterised at exact device pixels (see 7) |
| Glow | An ellipse at the drawing's `floor` from `layout.json`: (fx, fy, rx+6, ry+4) times k = box/160 | A transparent `rounded_full` div with `BoxShadow { blur: 18k, spread: 2k, color: glow }`. Opacity is 0.35 + 0.5·v/100, so it doubles as a quiet level meter. It is drawn only while playing and not muted. GPUI draws the whole blurred shape, so it pools under the speaker |
| Readout | Top at c + 84 s, centred in the open bottom of the sweep | Readout XL. While muted the number is `ink-3` |
| State label | 3 pt under the number, only when there is a state to show | Caps S: `GROUP · 2 ROOMS`, `MUTED` (`accent-text`), `OFFLINE` |

**Grouped rooms**: The picture box shows up to three members. The selected room's own
picture is drawn in front at 0.92 of the box size, at (c − 14 s, c + 2 s), or at c when two
members stand behind it. The next members, in selector order, stand behind at 0.66 of the box
size, at (c + 58 s, c − 32 s) and then (c − 58 s, c − 32 s). Glows are drawn for every member. A
group of four or more shows three pictures, and the label gives the count.

**Interaction**:
* **Drag** anywhere on the dial (the picture and the ring). The value follows the *angle*
  swept around the centre, relative to where the press started, at 2.7° per unit. Pressing
  never jumps the volume, so a stray click can't blast the room. ⌥-drag runs at half rate for
  fine work. Keep the drag state in `window.use_keyed_state` and listen with window-level
  mouse listeners registered in the canvas (gpui.md §4.2-4.3).
* **Scroll**: one unit per wheel notch. On a trackpad, one unit per 6 pt of accumulated delta.
* Use `cursor_grab`, and `cursor_grabbing` while dragging.
* Values update optimistically on every event. Writes go through the coalescer
  (sonos.md §10).

### 5.2 Room selector

* The names sit in a centred row with a 22 gap. Each item is a column:
  - a lamp 5 (2 from the top);
  - a 6 gap;
  - the name in Caps L;
  - for the selected room, a mark: `ink`, 14 x 1.5, radius 1, 7 under the name.
* Name colours: `ink-2`, `ink` when selected, `ink-4` when the room is offline.
* Lamps: **lit** is `accent` with a `glow` shadow (blur 5, spread 0.5), meaning playing.
  **idle** is a hollow 1 pt ring in `ink-3`, meaning paused or stopped. **dead** is a hollow
  ring in `ink-4`, meaning offline.
* **Group rail**: a 1 pt line in `accent` at 70 %, drawn from the first to the last lamp of a
  multi-room group, behind the lamps.
* **Order**: alphabetical by room name, except that the members of a multi-room group are
  pulled next to their alphabetically first member, so every group is contiguous. Number keys
  follow this visible order.
* **Compact mode**: use it when the names don't fit in `W − 32` (measure them with
  `window.text_system().shape_line`), or with more than four rooms. The top row becomes the
  lamps only: 11 pt cells, a 6 gap, and the current cell ringed in 1 pt `ink-2`. Under it go
  the current name in Caps L between two 12 pt chevrons in `ink-3`, 10 apart.
  Clicking a lamp or a chevron switches rooms, and hovering a lamp shows the room's name as a
  tooltip. See `05-state-many-rooms-*`.

### 5.3 Keys

A key is a raised, machined button. It is used for the transport bar, the side keys, the
function keys, lamp keys, lamp buttons, the link keys, DONE and the footer keys.

| State | Face | Edge and shadow |
|---|---|---|
| rest | `linear_gradient(180., key-top, key-bot)` (180° runs top to bottom, as in CSS) | 0.5 `key-edge`, key shadow |
| hover | `key-hover` gradient | same |
| pressed (`.active`) | flat `key-press` | inset `(0,1) blur 2 #000 @ 10 %` |
| focused (`focus_visible`) | rest | adds `0 0 0 2 bg` + `0 0 0 3.5 accent` (two spread shadows) |
| disabled | transparent, no shadow | 0.5 `key-edge`, glyph and label `ink-4` |

| Key | Size | Radius | Content |
|---|---|---|---|
| Transport bar | B x 52 | 12 | Three segments with 0.5 `rule` dividers. Glyphs: 20 (prev, next), 24 (centre) |
| Side key | 38 round | 19 | An 18 glyph in `ink-2`, `accent` when on. Repeat-one adds a 7.5/700 "1" badge at the top right |
| Function key | flex x 34 | 8 | A lamp 5, a 6 gap, then the label in Caps M and an optional value in `accent-text`, 9.5/600 tnum |
| Lamp key | flex x 32 | 8 | Padding 0 12. A lamp 5 and a 7 gap, then the label, left-aligned |
| Lamp button | 34 round | 17 | A lamp 6, centred. Used as the on/off switch of a row |
| Link key | 32 round | 16 | An 18 link glyph in `ink-3`, `accent` when linked |
| DONE | auto x 22 | 6 | Caps M, padding 0 10 |
| Footer key | flex x 34 | 8 | Caps M |

All keys need `.id()`, `.tab_index(0)` and a `tooltip` naming the action and its keyboard
shortcut ("Mute — M"). Lamp transitions fade over 120 ms.

### 5.4 Fader (room volume, centre-detent levels)

* The fader is 22 tall and the width of its row.
* Track: 2 tall at y 10, radius 1, `ink-4`.
* Fill: from 0 (or from the centre when the fader is bipolar) to the value. `accent` when the
  room is playing, `ink-2` otherwise.
* Ticks: 0.5 x 3 at y 15, every 10 %. A bipolar fader has 7 ticks, with the centre one
  0.5 x 5 in `ink-2`.
* Cap: 12 x 18, radius 3.5, with the key gradient (dark: `#3A3A38` to `#2A2A29`), a 0.5 edge,
  and a shadow `(0,1) blur 2 #000 @ 16 %`. An index line 1 x 9 in `ink-2` runs down its middle.
* Dragging adds a 4 spread `accent-soft` halo to the cap.
* Like the dial, a fader **never jumps**. A press anywhere on it starts a drag relative to
  the press point, at one unit per (width / range) pt. A click that doesn't move steps the
  value toward the click: 5 for volume, 1 for a bipolar level. Scroll adjusts by 1. A bipolar
  fader snaps to 0 within ±1 step, and a double-click resets it to 0.
* The value sits right of the fader in a 26-wide column: Value style, right-aligned.

### 5.5 Knob (bass, treble, balance)

* Face 58. A 34 disc is centred on it, with the key gradient (dark: `#2E2E2D` to `#222221`),
  a 0.5 edge and a shadow `(0,1.5) blur 3 @ 12 %`.
* Ring: 21 ticks over the same 270° sweep, r 25 to 28, 1 pt. The ends and the centre are majors,
  r 23.5 to 28, 1.25 pt, in `ink-3`. The ticks between the centre and the value are lit in
  `accent`.
* Indicator: a line in `ink`, 1.6 pt, from r 7 to r 14.5 at the value's angle.
* Below: the value, then the label in Caps S `ink-2`. Values read +2, 0, −3; balance reads
  L4, C, R4.
* Interaction: vertical drag at 6 pt per step (gpui.md §4.3), scroll ±1, double-click resets
  to 0. Use `cursor_ns_resize`. Dragging adds the `accent-soft` halo to the disc.

### 5.6 Segmented control (sleep presets)

* A 28-tall well in `bg-deep`, radius 8, padding 2, with an inset shadow `(0,0.5) blur 1.5
  #000 @ 10 %` (dark: 60 %).
* The options share the width equally, radius 6, in the Segment style.
* The selected option is a raised face with the key gradient, `ink` and 600, and a shadow
  `(0,0.5) blur 1.5 @ 14 %` plus a 0.5 `key-edge` ring.
* The selection moves without a slide animation (GPUI cannot move a div smoothly without
  relayout; a 120 ms opacity cross-fade is enough).

### 5.7 Lamps

A lamp is a 5 pt circle (6 inside a lamp button). Off is `lamp-off`. Lit is `accent` with a
`glow` shadow (blur 5, spread 0.5). Idle and dead are hollow rings (see 5.2). A lamp means
*this thing is engaged*. It never means *selected*.

### 5.8 Pictures

The pictures come from the `render` set in `docs/research/art/` (see §7 for the redraw brief).
The picture is the main way to tell rooms apart. It changes with state, but the SVG itself
never changes:

| State | Treatment |
|---|---|
| Playing | Full strength, with the glow underneath (5.1) |
| Paused or stopped | `opacity(0.55)`, no glow. 180 ms fade |
| Muted | Full strength, no glow. The ticks turn neutral |
| Offline or not found | `grayscale(true)`, `opacity(0.28)` |

## 6. Screens

### 6.1 Main panel (`01-main-*`)

The selector, the dial, now playing, transport and function keys, as in 2.1.

**Now playing** (read-only) is two centred lines with padding 0 28:

| Source (`AVTransportURI` prefix) | Line 1 | Line 2 |
|---|---|---|
| Track (queue, stream, Spotify with metadata) | `dc:title` | `dc:creator · <source>` |
| `x-sonos-htastream:` | `TV` | `Optical input` (`spdif`) or `HDMI` |
| `x-rincon-stream:` | `Line-In` | Transport state when not playing ("Paused") |
| `x-sonos-vli:` with no metadata | `Spotify` / `AirPlay` | Transport state |
| Grouped | as above | `Living Room + Kitchen · …` |
| Nothing | `Nothing playing` | none |

Line 2 may append the engaged evening modes: "Speech on", "Night sound on".

**Transport gating.** The controls follow `CurrentTransportActions` and
`CurrentValidPlayModes`. Nothing is hard-coded.

| Key | Enabled when | Glyph |
|---|---|---|
| Centre | always, except offline | **Pause** if PLAYING and `Pause` is listed. **Stop** if PLAYING, `Stop` is listed and `Pause` isn't. **Play** if not playing. If PLAYING with neither Pause nor Stop (TV): it becomes **mute**, with a speaker glyph that turns to speaker-mute in `accent` while muted. Space follows the same rule |
| Prev / Next | `Previous` / `Next` is listed | |
| Shuffle | `SHUFFLE` is among the valid play modes | lit while on |
| Repeat | `REPEAT` is among the valid play modes | Cycles off, all, then one (one only if `REPEATONE` is listed). A "1" badge shows on one |

**Function keys**:

| Key | Lamp lit when | Value | Click |
|---|---|---|---|
| MUTE | Muted (group mute when grouped) | – | Toggle mute |
| SLEEP | A timer is set | Whole minutes left, e.g. `28′` | Steps to the next preset above the time left: 15, 30, 45, 60, 90, then Off. The key shows the pending value at once, and one `ConfigureSleepTimer` goes out after 700 ms with no further press |
| ROOMS | The room is in a multi-room group | The member count | Open the Rooms page |
| SOUND | Night sound or speech enhancement is on | – | Open the Sound page |

### 6.2 Rooms page (`02-rooms-*`)

* **Group block** (only when the selected room's group has two or more rooms). It has a
  section header "GROUP · n ROOMS" and one 66-tall row:
  - a composite thumbnail of the members (56 box, the selected room in front);
  - the name "Living Room + Kitchen" (or "Living Room + 2");
  - the group-volume fader and its value.
* **Rooms block**: one 74-tall row per room, in selector order, separated by 0.5 `rule-2`
  lines:
  - a thumbnail (56 box, picture drawn at 64 pt, offset −4, −6, at 55 % while paused);
  - the name in the Name style, plus a "THIS ROOM" tag on the selected room;
  - the status: "Playing · TV", "Paused · Line-In", "Playing with Living Room", "Offline";
  - the room-volume fader with its value. The value cell doubles as that room's mute toggle:
    click it and it shows the mute glyph;
  - on the right, a 32 slot:
    - for the selected room: the **anchor**, a 9 accent dot with a 3 `accent-soft` ring;
    - for every other room: a **link key**, lit while the room is in the selected room's
      group.
* **Bus**: a 1.5 accent line at 85 % runs down from the anchor to the last linked key, so the
  group reads as one patched unit.
* Link a room: `SetAVTransportURI x-rincon:<coordinator>` to that room. Unlink:
  `BecomeCoordinatorOfStandaloneGroup` to that room. The anchor isn't clickable. To break the
  group, unlink the others, or use UNGROUP ALL. After any grouping write, wait for the
  topology event before redrawing; until it arrives, the link key shows a pressed state with
  its lamp blinking at 2 Hz for at most 3 s.
* Clicking a row's picture or name selects that room and returns to the main panel.
* **Footer**: GROUP ALL (join every room to the selected room), UNGROUP ALL, PAUSE ALL.
* At the minimum height, three rooms fit without scrolling. With more rooms, the rooms block
  scrolls; the group block and the footer stay put.

### 6.3 Sound page (`03-sound-living-room-*`, `06-sound-bedroom-*`)

These are the settings for the selected room, or for its group where the setting belongs to
the group. The page title is "SOUND".

1. **Header**, 76 tall:
   - the room's picture (104 x 76 box, drawn at 112 pt, offset −6, −18);
   - the room name in the Title style, and under it the composition in the Status style
     ("Playbar + 2 Play:1", "2 Five + Sub", "One SL");
   - the room volume on the right: Readout M, with "VOLUME" in Caps S below it. Scroll on it
     to adjust.
2. **TONE**: a row of 76-wide knob columns, spaced evenly. **Bass** and **Treble** knobs,
   −10..10. **Balance** (stereo pairs only), L10..R10, mapped to the LF/RF channel volumes
   (centre is 100/100; Ln sets RF to 100 − 10n). Last comes **Loudness**: a lamp button with
   "On" or "Off" in the value line and "LOUDNESS" as its label, so all the labels share one
   baseline.
3. **HOME THEATRE** (rooms whose RenderingControl reports `NightMode`):
   - A row of two lamp keys, **NIGHT SOUND** and **SPEECH**. On soundbars that report a
     maximum dialog level above 1, SPEECH becomes a five-option segmented control
     (Off 1 2 3 4).
   - One **channel row** per bonded satellite type, 58 tall:
     - a mini picture (44 box, drawn at 52 pt);
     - the name and a tag ("Surrounds · TV level" or "Music level", whichever applies to
       the current source), with the value on the right;
     - a bipolar fader, −15..15;
     - a lamp button for on/off. The fader is neutral (`ink-2`) while the channel is off.
   - **Surrounds** shows `play1.svg` (or the actual satellite model) and writes
     `SurroundEnable` with `SurroundLevel` or `MusicSurroundLevel`.
4. **SUB** (rooms with `:SW` in their channel map; here the Bedroom): the same channel row
   with `sub.svg`, writing `SubEnable` and `SubGain`. In a home-theatre room with a sub it
   joins that section, with no header of its own.
5. **PLAYBACK** (applies to the group):
   - A **Crossfade** row: the label, a hint, and a lamp button. When `CROSSFADE` is not among
     the valid play modes, the button is disabled and the hint says why ("Not available for
     TV" or "for Line-In").
   - A **Sleep** row: a 58 label column holding "Sleep" and, under it, the countdown
     (`27:42`, `accent-text`, 600, tnum), then the presets Off 15 30 45 60 90. The
     countdown ticks locally once a second, but only while the page is visible: the main
     SLEEP key changes only once a minute.

Shuffle and repeat are not repeated here. They live on the main panel, next to transport,
where they belong.

### 6.4 States (`05-state-*`)

| State | When | Treatment |
|---|---|---|
| **Discovering** | From launch until the first room resolves (97-302 ms measured, often too short to notice) | Selector empty. All ticks unlit, with a "comet": a head in `ink` and a 10-tick tail fading to `ink-4`, moving one tick per 33 ms (`with_max_fps(30)`). The centre says "Looking for speakers" (Name style). Transport and function keys at 35 % opacity, not interactive. After 5 s, go to *none found* |
| **None found** | No player after 5 s | The generic picture at greyscale 28 %. "No speakers found" / "Is this Mac on the same network as your speakers?" in the now-playing block. A **TRY AGAIN** key (refresh glyph, ⌘R) replaces the transport bar. Function keys dimmed |
| **Room offline** | A request to the room times out (1.5 s connect), or it leaves the topology | Its selector lamp goes hollow `ink-4` and its name `ink-4`. Picture at greyscale 28 %, readout `–`, label OFFLINE. "Kitchen isn't responding" / "Trying again…". Controls at 35 %. Retry quietly every 5 s with rediscovery; when the room answers, everything snaps back with a 180 ms fade. Other rooms stay usable |
| **Grouped** | The selected room's group has 2+ rooms | Rail in the selector. Composite picture. The dial controls the **group volume**, labelled `GROUP · n ROOMS`. ROOMS key lit, with the count |
| **Home theatre** | TV input playing | Centre key becomes mute (6.1). Prev, next, shuffle and repeat disabled. SOUND lit when night or speech is on |
| **Paused / stopped** | Transport not PLAYING | Picture at 55 %, no glow, ticks and pointer in `ink-2`, centre key shows Play, lamps idle |
| **Muted** | Mute on | Ticks neutral, no glow, readout `ink-3` with MUTED in `accent-text`, MUTE lamp lit |
| **Write failed** | A SOAP fault or timeout on a write | The control snaps back to the confirmed value and flashes its edge in `accent` twice (2 x 120 ms) |
| **Events blocked** | No NOTIFY within 3 s (firewall) | No visible change. The app polls as in sonos.md §8.7. Every control still works |

## 7. Art brief (for the redraw)

Use the `render` set's construction: the same 26°/15° camera, the 160 x 160 viewBox, no text,
paths and gradients only, and one file for both themes thanks to the two hairlines. The
changes for dial:

1. **Warm the shell** to sit on the ivory panel: top `#ECE9E2`, sides `#DCD9D1`, rim highlight
   `#F7F5F0`. Keep the charcoal grille (`#34363B` to `#2E2F34`) and the 8 % outline and inner
   rim light. Regenerate through `tools/gen.py` (`MATS_A`); don't edit the SVGs by hand.
2. **The hero picture is the room's front speakers only.** Bedroom is `five-pair`, Kitchen
   `one-sl`, Living Room `playbar`. Satellites and subs appear next to their own controls on
   the Sound page (`play1`, `sub`). `group.svg` is not used in the hero: groups are composed
   from the members' own pictures at runtime (5.1). Keep it only as the fallback thumbnail for
   groups of four or more on the Rooms page.
3. **Model to picture:** `S24` five (a stereo pair of them: five-pair), `S22` one-sl, `S9`
   playbar, `S1` play1, `Sub` sub, anything else generic. Read the model once per UUID from
   `device_description.xml`.
4. **Visual centre:** each drawing must stay centred in its box, with its floor ellipse in
   `layout.json`. The dial centres the box, and the glow uses `floor`.
5. **Sizes used** (pt): hero 141-158 (176 s at D 246-360; 169 at the default), page header
   112, row thumbnail 64, channel mini 52, group thumbnails 46 and 62. Rasterise each once per
   (art, size, scale) with `svg_renderer().render_parsed(SvgSize::Size(device px))` and draw it
   with `img(Arc<RenderImage>)`. That way it is crisp, and present in the first frame. While
   a window resize is in progress, draw the cached raster scaled and re-rasterise 150 ms after
   the size settles.

**Icons** (`icons/`): a 20 x 20 grid, 1.5 pt strokes with round caps and joins, filled glyphs
for transport. The set: play, pause, stop, prev, next, shuffle, repeat, speaker, mute, link,
back, refresh. Draw them with `svg().path(..).text_color(..)`.

## 8. Motion

There is no continuous animation in a settled state. The display link pauses and the window
uses 0 % CPU (gpui.md §6). Every animation respects `cx.reduce_motion()`.

| What | How | Duration / easing |
|---|---|---|
| Your own drags (dial, fader, knob) | Immediate, every mouse event | – |
| External value change (an event from the phone or the TV remote) | Pointer and lit ticks animate from old to new | 160 ms `ease_out_quint()` |
| Room switch | Picture cross-fades; dial value animates | 120 ms / 160 ms |
| Page open / close | The new page fades in over the panel | 140 ms `ease_out_quint()` |
| Lamp on / off, glow on / off | Opacity | 120 ms / 240 ms |
| Paused / playing | Picture opacity 1 ↔ 0.55 | 180 ms |
| Discovering comet | 1 tick per 33 ms, `with_max_fps(30)`, stops at the first room or after 5 s | – |
| Grouping pending | Link lamp blinks at 2 Hz | at most 3 s |
| Write failed | Edge flash | 2 x 120 ms |

To replay an animation when state changes, key it by the state, e.g. `("lamp", id, on as u64)`.

## 9. Keyboard (calculator-style)

The root holds focus in the `Dial` key context. The pages add `Rooms` and `Sound` contexts.
A focused knob or fader adds a `Control` context, which takes the arrow keys for itself.

| Key | Main panel | Rooms page | Sound page |
|---|---|---|---|
| Space | Play / pause (TV: mute; per 6.1) | same | same |
| ⇧ Space | Pause all | Pause all | Pause all |
| ↑ ↓, + − (also =) | Volume ±1 (group volume when grouped) | Group volume ±1 | Room volume ±1 |
| ⇧ with the above | ±5 | ±5 | ±5 |
| ← → | Previous / next room | – | – |
| 1-9 | Select room n (selector order) | Link / unlink room n | – |
| , . | Previous / next track | – | – |
| M | Mute | Mute | Mute |
| S | Shuffle | – | – |
| R | Repeat: off, all, one | – | – |
| X | Crossfade | – | Crossfade |
| Z | Sleep: next preset (as the SLEEP key) | – | Sleep: next preset |
| N, D | Night sound, speech (home-theatre rooms) | – | same |
| L | – | – | Loudness |
| G | Open Rooms | Close Rooms | Open Rooms |
| E | Open Sound | Open Sound | Close Sound |
| Esc | – | Back to main | Back to main |
| ⌘G / ⇧⌘G | Group all / ungroup all | same | same |
| ⌘R | Rediscover (TRY AGAIN) | same | same |
| Tab / ⇧Tab | Move focus (`focus_next` / `focus_prev`) | same | same |
| ← → ↑ ↓ on a focused knob or fader | Adjust it ±1 (⇧ ±5); Return or Space on a focused key presses it | | |
| ⌘W, ⌘Q | Close window (quits: one window), quit | | |

Every key's tooltip shows its shortcut. That is the only keyboard cheat sheet; there is no
overlay.

## 10. Where each in-scope control lives

| Control | Where (clicks from the main panel) | Keyboard | Protocol (sonos.md) |
|---|---|---|---|
| Play / pause | Transport centre (0) | Space | `Play` / `Pause` / `Stop`, coordinator |
| Previous / next | Transport (0) | , . | `Previous` / `Next` |
| What is playing | Now-playing lines (0) | – | `GetMediaInfo`, `GetPositionInfo`, AVT events |
| Room volume, fine steps | Dial (0). Rooms faders (1). Sound header (1) | ↑ ↓ ± 1, ⇧ ±5 | `SetVolume` coalesced; `SetRelativeVolume` for steps |
| Mute | MUTE key (0). TV centre key (0). Rooms value cell (1) | M | `SetMute` / `SetGroupMute` |
| Group volume | Dial when grouped (0). Rooms group fader (1) | ↑ ↓ | `SnapshotGroupVolume` at drag start, `SetGroupVolume`; `SetRelativeGroupVolume` |
| Member volumes | Rooms faders (1) | – | `SetVolume` per room |
| Shuffle | Left side key (0) | S | `SetPlayMode` |
| Repeat off / all / one | Right side key (0) | R | `SetPlayMode` |
| Crossfade | Sound › Playback (1) | X | `SetCrossfadeMode` |
| Bass, treble | Sound › Tone knobs (1) | Tab + arrows | `SetBass`, `SetTreble` |
| Loudness | Sound › Tone lamp button (1) | L | `SetLoudness` |
| Balance (pairs) | Sound › Tone knob (1) | Tab + arrows | `SetVolume` on the LF and RF channels |
| Night sound | Sound › Home theatre (1) | N | `SetEQ NightMode` |
| Speech enhancement | Sound › Home theatre (1) | D | `SetEQ DialogLevel` |
| Surround on/off + level | Sound › Home theatre channel row (1) | Tab + arrows | `SetEQ SurroundEnable`, `SurroundLevel` / `MusicSurroundLevel` |
| Sub on/off + level | Sound › Sub channel row (1), rooms with `:SW` | Tab + arrows | `SetEQ SubEnable`, `SubGain` |
| Sleep timer | SLEEP key cycles and shows the time left (0). Sound › Sleep presets (1) | Z | `ConfigureSleepTimer`, `GetRemainingSleepTimerDuration` |
| Switch room | Selector (0). Rooms row (1) | ← →, 1-9 | – |
| Add / remove a room | Rooms link keys (1) | 1-9 on Rooms | `SetAVTransportURI x-rincon:` / `BecomeCoordinatorOfStandaloneGroup` |
| Group all, ungroup all | Rooms footer (1) | ⌘G, ⇧⌘G | same |
| Pause all | Rooms footer (1) | ⇧Space | `Pause` (or `Stop`) per playing coordinator |

The three most frequent actions are one action away: volume (the dial, or ↑ ↓), play/pause
(the centre key, or Space) and switching rooms (the selector, ← →, or a number key). The rest
are one click into a page, or a single letter key.

## 11. Implementation notes for GPUI 0.3

* **Views:** `Root` owns the theme, the household model and the current page (`Main`,
  `Rooms`, `Sound`). Each page is a plain `render` function over the model; only `Root` is an
  entity. Components are functions returning `impl IntoElement`: `dial`, `selector`, `key`,
  `lamp`, `lamp_key`, `lamp_button`, `fader`, `knob`, `segmented`, `section`.
* **Dial canvas:** build one `PathBuilder::stroke` path per colour per frame (unlit minor,
  unlit major, lit minor, lit major). That is 51 `move_to`/`line_to` pairs spread over four
  `paint_path` calls. The track is one `arc_to`; the pointer is two half-circle arcs, filled
  then stroked. Put the numerals, readout, picture and glow in absolutely positioned divs,
  computed from `D` in `render()`. The canvas only handles hit testing and mouse listeners.
* **Shadows as glow:** the floor glow and lamp glows are `BoxShadow`s on transparent
  `rounded_full` divs. Draw the glow before the `img`.
* **Text measuring** for the compact selector: `window.text_system().shape_line(..)`.
* **Hairlines:** 0.5 pt borders and 0.5 pt rule divs (`h(px(0.5))`) give 1 device pixel at 2x.
* **Pages** replace the main panel's body; the title strip stays. Page state (scroll
  position, pending writes) lives in `Root`, so going back is instant.
* **Mockups:** DIAL_SHOT plus `force_draw` (gpui.md §8) should reproduce `01-main-*` closely
  enough to compare side by side. Where they differ, this spec wins over the PNGs.
