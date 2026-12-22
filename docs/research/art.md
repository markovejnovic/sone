# Pictures of the speakers

**Recommendation: use style (a), `render`.** It is a soft-lit three-quarter view: white shell, charcoal grille,
a soft contact shadow. Of the three styles it looks most like a picture of the actual product. The same files work
on light and dark windows, stay legible at 96 pt, and cost a few kilobytes each. Show state with simple overlays
drawn in GPUI around the picture (see "Showing state"). Do not make variant files for each state.

All three sets are in `docs/research/art/`, 8 drawings each:

| file | what | used for |
|---|---|---|
| `five.svg` | Sonos Five (S24): wide box, grille face wrapping the front corners | a single Five |
| `five-pair.svg` | two Fives | **Bedroom** (stereo pair) |
| `one-sl.svg` | One SL (S22): squarish upright, grille wraps front and sides, flat top with touch panel | **Kitchen** |
| `play1.svg` | Play:1 (S1): rounder upright, grille band, tall light top cap with two buttons, dark foot | surround satellites |
| `playbar.svg` | Playbar (S9): long low bar, grille front, light top, aluminium end caps | **Living Room** |
| `sub.svg` | Sub (model `Sub`): glossy rounded square with a see-through slot | Sub level/on-off controls |
| `group.svg` | a Five with a One SL and a Play:1 in front | a room playing with others |
| `generic.svg` | a two-way bookshelf box (woofer + tweeter) | any model not listed above |

Pick a picture from `modelNumber` in `http://<ip>:1400/xml/device_description.xml`. The sample device descriptions use
`S24` for Five, `S22` for One SL, `S9` for Playbar, `S1` for Play:1 and `Sub` for Sub.
A bonded Sub can report its own `roomName` of "Sub".

Each set also has `layout.json`. For every drawing it gives the bounds of the drawing and the floor ellipse
under it, as `[cx, cy, rx, ry]`, in viewBox units. These let the app place a glow or a badge correctly for any
drawing.

Contact sheets show each set at 160 pt and 96 pt @2x on `#F5F5F2` and `#151517`:
`render-light.png`, `render-dark.png`, `flat-light.png`, `flat-dark.png`, `line-light.png`, `line-dark.png`.
Two more sheets: `states-light.png` / `states-dark.png` (state overlays) and `line-tints.png` (the line set used
as a tinted mask).

![render, light](art/render-light.png)
![render, dark](art/render-dark.png)

## How they were made

The drawings are original. None are traced, and none contain logos or text. Each product is built from one to
three *rounded-rectangle prisms*: a rounded profile extruded along one axis, sized from the products' published
dimensions in millimetres (approximate):

| product | W x H x D (mm) | how it is built |
|---|---|---|
| Five | 388 x 203 x 154 | upright prism, corner radius 26; grille over front and front corners, shell band at top and bottom |
| One SL | 120 x 161 x 120 | upright prism, radius 30; grille wraps 250° of the profile; thin top rim |
| Play:1 | 120 x 161 x 120 | upright prism, radius 44 (rounder); grille band up to 80 %, shell cap above, inset dark foot |
| Playbar | 900 x 85 x 140 | prism extruded along its length; grille over front and front corners; aluminium end-cap prisms |
| Sub | 402 x 389 x 158 | prism extruded front to back, radius 52, with a 262 x 92 slot through the body |

`tools/gen.py` projects the prisms orthographically. `render` and `line` use a camera turned 26° and raised 15°;
the Playbar gets 36°/24° so it is not a sliver. `flat` uses 0°/11°. The script then writes plain SVG 1.1. Shading
is computed per surface normal with a key light (upper left, front), a fill light and a little sky light, and is
baked into linear gradients across each curved face, so curved corners shade correctly.
Regenerate with `python3 tools/gen.py docs/research/art`, then `tools/sheet.sh docs/research/art render
docs/research/art/render` (and the same for `flat` and `line`). Colours, radii, camera and framing are constants at
the top of each section of the script.

Every file has a 160 x 160 viewBox and `width="160" height="160"`. Each drawing is centred in a per-product box so
the sets look equally heavy. The files use only `path`, `circle` (inside a pattern), `linearGradient`,
`radialGradient`, `pattern`, `clipPath` and `filter`/`feGaussianBlur`. There is no CSS, `<text>`, `<mask>`,
`<image>` or `href`. I rendered all 24 files with resvg 0.49 (the CLI, built offline from the cargo cache, the
same crate GPUI uses) and with rsvg-convert. The two agree to within 1 % RMSE on every file.

## The three styles

### (a) `render`: soft-lit three-quarter view

Light shell, charcoal grille with a very faint perforation texture (8 % white dots), a rim highlight where the
top meets the sides, gloss streaks on the Sub, aluminium end caps on the Playbar, and two soft blurred contact
shadows. Two hairlines make the same file work on both themes:

- a black 8 % outline, which gives a white shell an edge against `#F5F5F2` and disappears on dark;
- a white inner rim light that fades from top to bottom, which lifts charcoal grilles off `#151517` and
  disappears on the white shell.

- **At small sizes:** best at 120–160 pt. At 96 pt (192 px) every product still reads; the touch panel, status
  LED and perforation are no longer visible, which does no harm. The perforation can shimmer faintly if the GPU
  shrinks a 320 px raster to 192 px, so its contrast is kept very low (see "In GPUI"). The One SL and Play:1 have
  identical real dimensions. At 96 pt they are told apart by the Play:1's light cap band and rounder corners.
- **Cost:** 10–44 KB per SVG, 110 KB for the set. Decoded, a picture is one 320 x 320 RGBA texture (400 KB). The
  resvg CLI renders 40 of these at 320 px in 0.32 s, including starting the process 40 times.
- **Limits:** the palette is fixed (white shell, charcoal grille), so it cannot pick up the accent colour.
  Each real colourway is all-white or all-black. This two-tone version is not real, but it reads best on both
  backgrounds. An all-black version means changing `MATS_A` in `gen.py`. The household's actual colours are
  unknown.

### (b) `flat`: front-on, faceted

Straight-on view from slightly above, so a thin strip of the top shows. Flat colours only, no gradients:
- each surface gets one of three tones by how squarely it faces the viewer, so curved corners become one or
  two darker planes;
- top surfaces get a fourth tone;
- an inner rim light, a 12 % outline and a flat floor ellipse.

![flat, light](art/flat-light.png)

- **At small sizes:** the cleanest silhouettes, and the easiest to read at 96 pt. There is no perspective to
  decode, and the files are 4–15 KB.
- **Limits:**
  - Without depth, the One SL and Play:1 differ only by the cap band.
  - The Playbar seen from the front is a thin strip. It is the weakest drawing in all three sets.
  - White shells on a light window lean on the outline.
  - The Sub's slot is drawn dark rather than see-through, because a see-through slot reads as a white label from
    the front.
  - It looks like an icon set rather than pictures of your speakers.

### (c) `line`: three-quarter, single ink

Same geometry and camera as (a), drawn as a line illustration in one colour:
- 1.4-unit silhouette strokes and 1.0-unit inner lines;
- the same colour at different opacities makes the tones: grille about 50 %, shell 5–22 %, top 5 %.

Every paint is `currentColor`, and the root sets `color="#5B7CFA"`. Because there is no opaque paint, any part in
front cuts out the parts behind it with even-odd clip paths, so lines don't show through.

![line, light](art/line-light.png)
![line tinted to four accents](art/line-tints.png)

- **At small sizes:** it scales cleanly at any size and follows the theme for free. Because everything is one
  colour, the file works as an alpha mask. GPUI's `svg()` element draws exactly that: it keeps only the alpha
  channel and fills it with `text_color` (`render_alpha_mask` in gpui 0.3 `svg_renderer.rs`). It is rendered at
  the exact device size, and the cache holds one channel instead of four. `line-tints.png` was made that way:
  alpha mask plus fill.
- **Limits:**
  - At 96 pt the strokes are about 0.85 pt and the 5 % shells nearly disappear on dark.
  - It looks like a diagram, not a picture. The brief asks for "pictures of the things you're controlling",
    and this is the furthest of the three from that.

### Side by side

| | (a) render | (b) flat | (c) line |
|---|---|---|---|
| looks like the real product | best | fair | schematic |
| legible at 96 pt | good | best | good (thin lines) |
| one file for both themes | yes (two hairlines) | yes (outline + rim light) | yes, tinted |
| follows the accent colour | no | no | yes (`svg()` + `text_color`) |
| SVG size (set) | 110 KB | 56 KB | 63 KB |
| cached raster | 320 x 320 RGBA | 320 x 320 RGBA | exact size, alpha only |
| weakest drawing | Sub slot is busy at 96 pt | Playbar | shells on dark |

## Why (a)

The app is a small control window, and the picture is the one thing in it that says *which* speaker you are
controlling. The user asked for "really beautiful" and "pictures of the things you're controlling". (a) is the
only set that reads as a photograph of real hardware: the Five's wide grille, the Play:1's cap, the Playbar's
end caps and the see-through slot of the Sub. It stays legible at 96 pt. It needs no per-theme assets. Its
costs are negligible: one or two pictures are on screen at a time, so a few hundred KB of texture, rendered
once.

(c) is the fallback if the design later wants the art to take the accent colour, or if pictures are needed at
icon size (under 48 pt). It uses the same geometry, so a room keeps the same silhouette in both styles.

## In GPUI

- **Full-colour SVG goes through `img()`.** Give it `Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!(…).to_vec()))`.
  The `svg()` element is a one-colour mask, so it would flatten (a) into a single-colour silhouette.
- **`img()` renders an SVG at twice its declared size,** whatever the screen scale (`render_single_frame(bytes,
  1.0)` × `SMOOTH_SVG_SCALE_FACTOR = 2`). These files declare 160 x 160, so they become 320 px textures: exactly
  1:1 at 160 pt on Retina. At other sizes the GPU rescales.
  - To keep 96–120 pt pixel-exact, rewrite `width`/`height` in the bytes to the display size in points before
    building the `Image`, and cache one image per size.
  - Or rasterize with `resvg` (already a GPUI dependency) to a `RenderImage` at the exact device size.
  - Either is a one-off few-millisecond job when the window size or scale changes.
- **Embed the SVGs in the binary.** That avoids any asset I/O at startup and adds about 110 KB.
- **Don't animate the pictures.** The glow and fades below are static, or short transitions on a state change,
  so the app doesn't redraw continuously while idle.

## Showing state

Draw state around the picture in GPUI and keep the SVG itself unchanged. That way it is rasterized once and
cached. `layout.json` gives the anchor points. Multiply them by `display_size / 160`.

![states](art/states-light.png)
![states on dark](art/states-dark.png)

| state | treatment | GPUI |
|---|---|---|
| playing | full strength, plus a soft pool of accent light on the floor under the speaker. Optionally tie its strength to volume (e.g. opacity 0.25 + 0.5 · vol/100) so it doubles as a quiet level meter that only changes when volume does | an ellipse `div` at `floor` (cx, cy, rx+5, ry+4) with a blurred accent `BoxShadow`, behind the `img` |
| paused / stopped | the picture steps back to 50 % opacity; no glow | `.opacity(0.5)` on the wrapper, with a 150 ms fade on change |
| muted | as playing, but the glow turns neutral grey, plus a small mute badge at the bottom right of `bounds` | same `div`, grey colour |
| grouped | an accent badge with the member count at the top-right corner of `bounds`. The group header uses `group.svg` | small rounded `div` + text |
| stereo pair | use `five-pair.svg` for the Bedroom rather than a badge | — |
| home theatre | Living Room shows `playbar.svg`. Put small `sub.svg` and `play1.svg` (about 40 pt) next to the Sub and surround controls, so each control shows the part it drives | `img` at small size |
| unreachable | greyscale at 28 % | `img().grayscale(true)` + `.opacity(0.28)` |

The `states-*.png` demo shows the playing, paused, grouped and unreachable rows for the One SL and the Five pair.
The status LED drawn on top of each speaker is too small to carry state below 160 pt, so it is not used for
that.
