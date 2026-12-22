# GPUI 0.3 on this Mac: how to build dial

What works, what to avoid, and the numbers to expect, all established by building and running
probes on this Mac (M4, macOS 27.0.1, 2x display, rustc 1.100.0) on 2026-12-20.

The probes are kept, and can be rerun:

| Path | What it is |
|---|---|
| `$TMPDIR/dial-wf1/gpui/` | Probe crate. `src/bin/{window,pictures,controls,concurrency,drawing,shotprobe,svgtext,docsnippets}.rs`; `src/mac.rs` (NSWindow helpers); `src/lib.rs` (`force_draw`, `shot`). `docsnippets.rs` holds this document's §4.1 and §8 snippets exactly as printed, and runs (`DIAL_SHOT=out.png cargo run --features shot --bin docsnippets`) |
| `$TMPDIR/dial-wf1/real/` | A realistic one-room screen, built with plain GPUI or (`--features component`) with gpui-component, in five profiles. Used for every size, memory, CPU and launch number |
| `$TMPDIR/dial-wf1/tools/measure.py` | Measures launch time, idle CPU and RSS for one binary |
| `.../dial-wf1/gpui/tools/{winid,session}.swift` | Look up a window's CGWindowID; report screen lock, display sleep and capture access |
| `.../dial-wf1/gpui/*.png` | Every screenshot this document refers to |

> **The screen was locked and the display asleep for the whole session.** `CGSSessionScreenIsLocked = 1`,
> `CGDisplayIsAsleep = 1`. This changes what can be tested. macOS marks every window occluded, GPUI
> stops its display link, and **GPUI draws no frames**: no animations, no redraws, nothing for
> `screencapture`. Everything below was verified another way: forced draws plus offscreen Metal
> renders (see [Screenshots](#8-screenshots)), synthetic input, and reading the source. Three things still need
> a visible window to confirm, and are marked **(needs a visible window)** where they come up:
> on-screen animation playback, idle CPU while visible, and clamping during a real mouse resize.

---

## 0. Decisions

1. **Plain `gpui` 0.3.0 + `gpui_platform` 0.3.0 (`font-kit`, `runtime_shaders`). Don't use
   gpui-component.** Every control dial needs took fewer than 100 lines to hand-make, and all of
   them worked in the probe. gpui-component more than doubles cold build time (104 s against 44 s),
   adds 90 crates, and adds 5.4 MB to a release binary. In return it gives no runtime benefit (§4.7).
2. **Toolchain: pin `1.100.0` (stable) in `rust-toolchain.toml`.** The default nightly
   (`1.100.0-nightly 2026-09-04`) cannot build `gpui-macros`: `trim_prefix` is unstable there (E0658).
3. **Window:** a fixed default size, `window_min_size`, and a maximum through
   `-[NSWindow setContentMaxSize:]` (typed `objc2-app-kit`). Turn off full screen
   (`FullScreenNone`) so the green button zooms only as far as the maximum. Optionally lock the
   aspect ratio (`setContentAspectRatio:`) or grey out the zoom button.
4. **Pictures: rasterise each SVG yourself, once, at exact device pixels**
   (`cx.svg_renderer().render_parsed(.., SvgSize::Size(..))`), then draw the resulting
   `Arc<RenderImage>` with `img()`. It is full colour, crisp, and present in the very first
   frame. `svg()` draws only a one-colour mask. `img("file.svg")` and `img(Arc<Image>)` load
   asynchronously (the first frame is blank), and they blur when shown larger than the SVG's own
   size.
5. **Controls:** keep drag state in `window.use_keyed_state` and use window-level mouse
   listeners registered in a `canvas`. **Do not** rely on `Window::capture_pointer`: the capture
   is lost on the next re-render.
6. **Networking without tokio:** run blocking `std::net` SOAP calls on
   `cx.background_executor().spawn(..)` (GCD threads), await them from `cx.spawn`, and write back
   with `WeakEntity::update`. Run the GENA listener on a `std::thread` and feed the UI through
   `async_channel`. Coalesce volume drags with a latest-value mailbox (one request in flight).
7. **Release profile:** `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`,
   `strip = true`. This gives a 6.4 MB binary. Launch time, memory and idle CPU are the same as
   with the default profile.
8. **Screenshots for agents:** a dev-only cargo feature that enables `gpui_platform/test-support`,
   then `force_draw` and `Window::render_to_image()` to a PNG. This needs no permission and works
   with the screen locked. When someone is at the Mac, `screencapture -l <CGWindowID>` also works:
   Screen Recording access is granted.

---

## 1. Project setup (verified)

`rust-toolchain.toml` (required, see above):

```toml
[toolchain]
channel = "1.100.0"
profile = "minimal"
```

`Cargo.toml`:

```toml
[dependencies]
gpui = "0.3.0"
# font-kit: macOS renders no text without it.
# runtime_shaders: compile Metal shaders at launch, so building needs no Xcode Metal toolchain.
gpui_platform = { version = "0.3.0", features = ["font-kit", "runtime_shaders"] }
async-channel = "2.5.0"
raw-window-handle = "0.6.2"
objc2 = "0.6.5"
# Typed AppKit. Already in the tree through gpui_platform_macos, so it costs no build time.
objc2-app-kit = { version = "0.3.2", default-features = false, features = ["NSWindow", "NSResponder", "NSButton", "NSControl", "NSView", "NSGraphics", "NSAppearance", "objc2-core-foundation"] }
objc2-foundation = { version = "0.3.2", default-features = false, features = ["NSGeometry", "NSString", "objc2-core-foundation", "std"] }

[features]
# Dev only: permission-free screenshots via Window::render_to_image (offscreen Metal render).
shot = ["gpui_platform/test-support"]

[profile.dev]
package."*".opt-level = 2          # keeps a debug build of the window responsive

[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

* `shot` pulls about 20 extra crates (criterion, proptest, postage...) that were **not in the
  cargo cache**. The first `--features shot` build needs the network; normal builds work
  `--offline`.
* Seed `Cargo.lock` from `~/sloparness/Cargo.lock`. Cargo then picks the
  versions already in the cache and resolves offline.
* `open_window` returns a `Task<Result<WindowHandle<_>>>` in 0.3. Use
  `.detach_and_log_err(cx)` (`use gpui::TaskExt as _`), not `.unwrap()`.

## 2. App bootstrap and the window (verified)

```rust
use gpui::{App, AppContext as _, Bounds, KeyBinding, TaskExt as _, TitlebarOptions, WindowBounds,
           WindowOptions, actions, point, px, size};
use gpui_platform::application;

actions!(dial, [Quit]);

fn main() {
    application().run(|cx: &mut App| {
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        let bounds = Bounds::centered(None, size(px(320.), px(520.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),   // content size, points
                window_min_size: Some(size(px(300.), px(480.))),      // -> setContentMinSize:
                titlebar: Some(TitlebarOptions {
                    title: Some("dial".into()),
                    appears_transparent: true,                         // full-size content view, title hidden
                    traffic_light_position: Some(point(px(14.), px(14.))),
                }),
                ..Default::default()
            },
            |window, cx| {
                mac::limit_window(window, (380., 640.));   // max size + no full screen, see below
                cx.new(|cx| Root::new(window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
```

Results read back from the NSWindow (`window` probe):

| What was checked | Result |
|---|---|
| Frame and content after open | `320x520` and `320x520` (titlebar transparent, content fills the window). Style mask `0x800f` = titled, closable, miniaturizable, resizable, full-size content |
| `contentMinSize` / `contentMaxSize` | `300x480` / `380x640` after `limit_window` |
| `traffic_light_position: (14,14)` | close button frame `(14,14) 14x14`; titlebar height 32 pt |
| `collectionBehavior` | `0x200` = `FullScreenNone` |
| `zoom:` (what the green button does) | **window becomes `380x640`: the maximum took effect** |
| `Window::resize(900x900)` (`setContentSize:`) and `setFrame:display:` 1000x1000 | **Not clamped.** AppKit applies min and max only to user resizing and zoom, so the app must clamp its own programmatic resizes |
| `Window::resize(100x100)`, below the minimum | Not clamped either |
| `setContentAspectRatio:(320,520)` | Reads back `320x520`. It applies to user live resize only **(needs a visible window)** |
| Zoom button `setEnabled(false)` | Reads back `false`, and stays false after later resizes |

Clamping during a real mouse drag could not be tried: the screen was locked, and the shell has
no Accessibility trust (`AXIsProcessTrusted() = false`). Zoom honouring the maximum exercises
the same AppKit constraint.

`src/mac.rs` (compiles and runs; `unsafe` is confined to the pointer cast):

```rust
use gpui::Window;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow, NSWindowButton, NSWindowCollectionBehavior};
use objc2_foundation::NSSize;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else { return None };
    // SAFETY: `ns_view` is the window's live GPUIView; GPUI keeps it alive while `window` is
    // borrowed, and GPUI callbacks run on the main thread.
    let view: &NSView = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
    view.window()
}

/// Caps user resizing and zoom at `max`; the green button zooms instead of entering full screen.
pub fn limit_window(window: &Window, max: (f64, f64)) {
    let Some(w) = ns_window(window) else { return };
    w.setContentMaxSize(NSSize::new(max.0, max.1));
    let mut behavior = w.collectionBehavior();
    behavior.remove(NSWindowCollectionBehavior::FullScreenPrimary);
    behavior.insert(NSWindowCollectionBehavior::FullScreenNone);
    w.setCollectionBehavior(behavior);
}

pub fn keep_aspect(window: &Window, ratio: (f64, f64)) {
    if let Some(w) = ns_window(window) { w.setContentAspectRatio(NSSize::new(ratio.0, ratio.1)); }
}

pub fn disable_zoom_button(window: &Window) {
    if let Some(w) = ns_window(window)
        && let Some(b) = w.standardWindowButton(NSWindowButton::ZoomButton)
    {
        b.setEnabled(false);
    }
}
```

With these, the window cannot go into full screen at all. For a calculator-style window, either
keep zoom (it jumps to the maximum) or disable the button. Setting `is_resizable: false` removes
resizing altogether.

**Moving the window.** With `appears_transparent` the content covers the titlebar strip. Give the
header `.window_control_area(WindowControlArea::Drag)`, or call `window.start_window_move()` in
its `on_mouse_down`, so users can drag the window by it. (Both are APIs that exist; not tried
with a real drag.)

Other `WindowOptions` worth knowing: `inactive_frame_interval` (default 33 ms, so an inactive
window draws at no more than 30 fps), `low_power_frame_interval`,
`window_background: Blurred` (NSVisualEffectView behind transparent content), `use_display_p3`,
and `kind: Floating`.

## 3. Light and dark (verified)

```rust
// App level: correct from the first instant.
let dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);

// Per window, in a view's constructor; fires on every change.
let sub = cx.observe_window_appearance(window, |this, window, cx| {
    this.dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    cx.notify();
});   // keep `sub: Subscription` in the view
```

* The observer fires on each change. The probe forced Dark, then Light, then the system setting
  (`cx.set_window_appearance(Some(..))`, then `None`). That goes through the same AppKit path
  (`viewDidChangeEffectiveAppearance`) as the user toggling the system setting.
* **Gotcha:** while the view is being constructed, `window.appearance()` can still be the default
  `Light` even though the system is dark. The probe's first frame said "Light" while
  `cx.window_appearance()` said "Dark". The observer corrects it about 10 ms later. Initialise
  from `cx.window_appearance()`.
* This Mac switches appearance automatically: it was Light at 16:40 and Dark by 17:10. Expect a
  live change while the app runs.
* `cx.set_window_appearance(Some(..))` forces the appearance of every window, chrome included.
  While it is set, windows stop following the system.

## 4. Building blocks

### 4.1 Pictures: full-colour vector art (verified, with screenshots)

The same SVG, with linear and radial gradients, opacity, a stroke and an `feGaussianBlur` shadow,
was drawn five ways (screenshot `gpui/pictures.png`, first frame in `gpui/pictures-first.png`):

| Element | Colour | At 2x | First frame |
|---|---|---|---|
| `svg().path(..)` / `.data(..)` with `.text_color(c)` | **One-colour mask.** The alpha channel is tinted with `text_color`; without `text_color` nothing is drawn | crisp at any size (rasterised at the element size times 2) | present |
| `img(Arc::new(Image::from_bytes(ImageFormat::Svg, bytes)))` | full colour; gradients, opacity and blur all correct | crisp only up to the SVG's own `width`/`height` in points (rasterised at that size times 2); **soft when shown larger** | **blank** (decoded asynchronously) |
| `img("speaker.svg")` through an `AssetSource` | same | same | **blank** |
| **`img(Arc<RenderImage>)`, pre-rasterised** | full colour | **crisp at any size**: you choose the pixels | **present** |

Recommended path:

```rust
use gpui::{DevicePixels, RenderImage, SvgSize, img, px, size};
use std::sync::Arc;

/// Rasterise once for `points` at `scale` (window.scale_factor(), 2.0 here). Cache the result
/// per (picture, points, scale). The SVG must contain no <text> (see below).
fn picture(cx: &App, svg: &[u8], points: f32, scale: f32) -> anyhow::Result<Arc<RenderImage>> {
    let r = cx.svg_renderer();
    let parsed = r.parse_svg(svg)?;
    let px_ = (points * scale).round() as i32;
    Ok(r.render_parsed(&parsed, SvgSize::Size(size(DevicePixels(px_), DevicePixels(px_))))?)
}
// render:  img(self.picture.clone()).size(px(160.))       // ObjectFit::Contain by default
```

`SvgSize::Size` sets the width and keeps the aspect ratio; `SvgSize::ExactSize` sets both
dimensions. Rasterise again if `window.scale_factor()` changes (`cx.observe_window_display`).

Costs, release build, 120x120 viewBox art:

| Step | Time | Memory |
|---|---|---|
| `parse_svg` | 1.8 ms | – |
| `render_parsed` 240x240 / 480x480 / 960x960 device px | 1.8 / 2.3 / 8.1 ms | 225 KB / 900 KB / 3.6 MB of BGRA per image |
| Drawing five pictures (atlas upload) | 0.1–0.3 ms per frame | +4.4 MB RSS |
| **An SVG with a `<text>` element** | **363 ms the first time** (usvg loads the whole system font database), then 0.15 ms | **+4.8 MB** |

**Designers: convert all text in the art to paths.** For dark mode, ship two SVGs (or two
palettes) and rasterise each; `img()` cannot recolour a full-colour image. `img().grayscale(true)`
and `img().rounded(px(r))` both work.

### 4.2 Horizontal slider (verified with synthetic input)

Pressing at 25% set the value to 25. Dragging to 75% gave 75. Dragging to 60% while 150 px
*below* the slider gave 60. Dragging past the right end, still outside, gave 100. After release,
hovering at 10% left it at 100. The drag state must outlive a single frame (see §4.6):

```rust
type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;

fn slider(id: &'static str, value: f32, window: &mut Window, cx: &mut App, on_change: OnChange)
    -> impl IntoElement
{
    let dragging = window.use_keyed_state(id, cx, |_, _| false);   // survives re-renders
    div()
        .relative().flex_shrink_0().h(px(28.)).w_full().flex().items_center().cursor_pointer()
        .child(div().h(px(6.)).w_full().rounded_full().bg(rgba(0x7878801f))
            .child(div().h_full().w(relative(value)).rounded_full().bg(rgb(0x0a84ff))))
        .child(div().absolute().top(px(3.)).left(relative(value)).ml(px(-11.)).size(px(22.))
            .rounded_full().bg(rgb(0xffffff)).shadow_md())
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    let at = move |x: Pixels| ((x - bounds.left()) / bounds.size.width).clamp(0., 1.);
                    window.on_mouse_event({
                        let (dragging, on_change) = (dragging.clone(), on_change.clone());
                        move |e: &MouseDownEvent, phase, window, cx| {
                            if phase.bubble() && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                                dragging.update(cx, |d, _| *d = true);
                                on_change(at(e.position.x), window, cx);
                                cx.stop_propagation();
                            }
                        }
                    });
                    window.on_mouse_event({
                        let dragging = dragging.clone();
                        move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase.bubble() && *dragging.read(cx) && e.pressed_button == Some(MouseButton::Left) {
                                on_change(at(e.position.x), window, cx);
                            }
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && *dragging.read(cx) { dragging.update(cx, |d, _| *d = false); }
                    });
                },
            )
            .absolute().top_0().left_0().size_full(),
        )
}
// The owner's on_change: weak.update(cx, |this, cx| { this.volume = v; cx.notify(); })
```

Listeners registered with `window.on_mouse_event` in a canvas's paint closure see *every* mouse
event in the window, which is what makes the drag continue outside the slider. AppKit keeps
sending drag events to the window that got the mouse-down, even outside it.

### 4.3 Rotary knob (verified)

The knob uses the same pattern, with the start stored in keyed state:
`use_keyed_state(id, cx, |_, _| None::<(Pixels, f32)>)`. On mouse-down store
`(e.position.y, value)`. On move, `v = (v0 + (y0 - y) / px(6.)).round().clamp(-10., 10.)`.
Dragging up 30 px gave +5; dragging 200 px down and away clamped at -10. Draw it with paths in
the canvas paint:

```rust
let mut p = PathBuilder::stroke(px(5.));
p.move_to(pt(from));
p.arc_to(point(r, r), px(0.), (to - from).abs() > PI, to > from, pt(to));   // large_arc, sweep
if let Ok(p) = p.build() { window.paint_path(p, rgb(0xff9f0a)); }
```

The arcs are anti-aliased (screenshot `gpui/controls.png`). Use `.cursor_ns_resize()` on the
knob. For bass and treble (-10..10), the same knob, or a slider with a centre detent.

### 4.4 Switch, segmented control, buttons, hover and pressed states (verified)

```rust
// Switch: a click toggles it; the thumb slide replays because the animation id includes the state.
div().id(id).tab_index(0).w(px(42.)).h(px(24.)).p(px(2.)).rounded_full()
    .bg(if on { rgb(0x34c759) } else { rgb(0xd1d1d6) })
    .focus_visible(|s| s.border_2().border_color(rgb(0x0a84ff)))
    .on_click(cx.listener(move |this, _, _, cx| { toggle(this); cx.notify(); }))
    .child(div().size(px(20.)).rounded_full().bg(rgb(0xffffff)).shadow_sm()
        .with_animation((id, on as u64),
            Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
            move |knob, t| knob.ml(px(if on { 18. * t } else { 18. * (1. - t) }))));

// Segment i of a segmented control:
div().id(("repeat", i)).flex_1().py_1().flex().justify_center().rounded_md()
    .when(selected, |d| d.bg(rgb(0xffffff)).shadow_sm())
    .when(!selected, |d| d.hover(|s| s.bg(rgba(0x0000000d))))
    .active(|s| s.opacity(0.6))
    .on_click(cx.listener(move |this, _, _, cx| { this.repeat = i; cx.notify(); }))
```

* `.hover(..)` and `.active(..)` (pressed) both drew correctly: the pressed Play button is darker
  in `gpui/controls.png`. `.active` and `.on_click` need an `.id(..)`.
* Easing functions are constructors: `ease_out_quint()`, not `ease_out_quint`. `ease_in_out` and
  `linear` are plain functions.

### 4.5 Keyboard actions, key bindings and focus (verified)

```rust
actions!(dial, [VolumeUp, VolumeDown, ToggleMute, PlayPause, FocusNext, FocusPrev]);
cx.bind_keys([
    KeyBinding::new("up", VolumeUp, Some("Dial")),
    KeyBinding::new("down", VolumeDown, Some("Dial")),
    KeyBinding::new("m", ToggleMute, Some("Dial")),
    KeyBinding::new("space", PlayPause, Some("Dial")),
    KeyBinding::new("tab", FocusNext, None),          // Tab does nothing until you bind it
    KeyBinding::new("shift-tab", FocusPrev, None),
]);
// root element:
div().key_context("Dial").track_focus(&self.focus)
    .on_action(cx.listener(|this, _: &VolumeUp, _, cx| { this.volume = (this.volume + 0.01).min(1.); cx.notify(); }))
    .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
    .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
// focus at startup: let f = view.read(cx).focus.clone(); f.focus(window, cx);
```

The root view must hold focus (`track_focus` plus `focus`), or no binding in the "Dial" context
fires. In the probe, down pressed three times took the volume from 100 to 97, `m` toggled mute,
`space` toggled play, and Tab walked focus through the `tab_index(0)` elements. Clickable focused
elements activate on **key-up** of `enter` or `space`. A `space` binding in an enclosing context
wins over that activation (the key-down is consumed, so it toggles once, not twice). Enter on the
focused button clicked it. `focus_visible(..)` shows only after keyboard input, not after clicks.

### 4.6 Gotchas found while building the controls

* **`Window::capture_pointer(hitbox.id)` does not survive a re-render.** Hitbox ids increase
  every frame (`next_hitbox_id` is never reset). After the first `on_change`, `notify` and
  re-render, the captured id no longer matches and the drag stops. Nothing in gpui,
  gpui-base or gpui-component calls it. Use keyed state as in §4.2.
* **Flex children shrink by default (`flex-shrink: 1`, as in CSS).** In a column taller than the
  window, the 28 pt slider collapsed to 6 pt. Put `.flex_shrink_0()` on fixed-height rows.
* Overlays with `.absolute().size_full()` need `.top_0().left_0()` too, or they start after the
  parent's padding.
* `FocusHandle`'s id is private; compare handles, or use `{:?}`.
* Synthetic input works on a real window: `window.dispatch_event(PlatformInput::MouseDown(..), cx)`
  and `window.dispatch_keystroke(Keystroke::parse("down")?, cx)` (key-down only; send
  `PlatformInput::KeyUp` yourself). Hit testing uses the *last drawn* frame, so `force_draw`
  first when the window is not on screen. This is how the probes and any UI tests can drive the
  app.

### 4.7 gpui-component 1.0.0 against plain gpui

gpui-component (built on gpui-base 1.0.0) has `Slider` (range, vertical, step, keyboard, touch),
`Switch`, `Button` and `ButtonGroup`, `ToggleGroup` (segmented), `Tooltip`, `Popover`, a theme,
spring motion tokens, and much more for code editors and docks. It has no knob.
`gpui_component::init(cx)` registers input, dock, date-picker and similar globals. It needs its
`Root` view at the top of each window. Its tree-sitter grammars are optional, but these heavy
dependencies are not: `lsp-types`, `markdown`, `ropey`, `rust-i18n`, `notify` and `similar`
(gpui-component), plus `html5ever` (gpui-base).

The same one-room screen, built both ways (`real/`, cold builds with plain `~/.cargo/bin/cargo`,
no build cache):

| | plain gpui | gpui-component |
|---|---|---|
| Crates compiled | 296 | 386 |
| Cold `--release` build | **44 s** | 104 s |
| Cold build, `small` profile (fat LTO) | 71 s | 115 s |
| Binary, default release | 14.5 MB | 19.9 MB |
| Binary, `small` profile | **6.4 MB** | 7.9 MB |
| Idle RSS / phys_footprint | 55 MB / 44 MB | 54 MB / 45 MB |
| Launch to first frame | ~93 ms | ~93 ms |

**Recommendation: plain gpui.** The costs are build time and binary size; the benefit is
components dial would restyle anyway. Read `gpui-base/src/slider.rs` for ideas (it uses
`on_drag` plus `on_drag_move` with a typed payload, a second way to do drags).

## 5. Concurrency without tokio (verified against the live speakers, read-only)

Only `GetVolume` (RenderingControl) was sent. It read Living Room 40 and Kitchen 25.

```rust
// Blocking std::net I/O on the background executor (GCD global queues), awaited from the UI.
cx.spawn(async move |this: WeakEntity<Room>, cx: &mut AsyncApp| {
    let volume = cx.background_executor().spawn(async move { get_volume(ip) }).await;  // blocking call
    this.update(cx, |room, cx| { room.volume = volume.ok(); cx.notify(); }).ok();
}).detach();
```

| Check | Result |
|---|---|
| Two `GetVolume` calls spawned together | 56 ms and 34 ms, both off the main thread; total 56 ms (parallel) |
| Main thread during those calls | A 10 ms foreground ticker kept running |
| `std::thread` to `async_channel::unbounded` to a foreground `while let Ok(m) = rx.recv().await` loop | 5 of 5 messages handled on the main thread, 20–35 µs from send to handling |
| `background_executor().timer(d)` | 16 ms took 16.5 ms; 250 ms took 258 ms; 1 s took 1.05 s. Timers have slack, and a backgrounded app gets App Nap coalescing, so never count ticks to measure time |
| Dropping a `Task` | cancels it (used for the ticker and for debouncing) |
| **Coalescing**: 100 slider positions in about 1 s, each request a real 30 ms round trip | **34 requests**, the last one carrying the final value (1.0). No queue builds up |
| Trailing debounce: 20 calls 10 ms apart, each replacing `self.debounce = Some(cx.spawn(timer(100 ms) ...))` | fired **once** |

Latest-value mailbox (the code from the probe):

```rust
#[derive(Default)]
struct Coalescer { wanted: Arc<Mutex<Option<f32>>>, worker: Option<Task<()>> }

fn set_volume(&mut self, v: f32, cx: &mut Context<Self>) {
    *self.coalescer.wanted.lock().unwrap() = Some(v);
    if self.coalescer.worker.is_some() { return; }          // the running worker picks it up
    let wanted = self.coalescer.wanted.clone();
    self.coalescer.worker = Some(cx.spawn(async move |this, cx| {
        while let Some(v) = wanted.lock().unwrap().take() {
            cx.background_executor().spawn(async move { set_volume_blocking(v) }).await;
        }
        this.update(cx, |this, _| this.coalescer.worker = None).ok();
    }));
}
```

Notes:

* `Context::spawn` takes an `async move |this: WeakEntity<T>, cx: &mut AsyncApp|` closure.
  `window.spawn(cx, async move |cx: &mut AsyncWindowContext| ..)` gives window access
  (`cx.update(|window, cx| ..)`). `AsyncApp::update` returns the value directly. `WeakEntity::update`
  and `AsyncWindowContext::update` return `Result`.
* In an async block, clone the executor before taking `&mut cx`:
  `let ex = cx.background_executor().clone();`. Otherwise the borrow checker rejects any later
  `cx.update`.
* The background executor is GCD (`DispatchQueue::global_queue`). A short blocking call is fine
  there. Long-lived blocking loops, such as a GENA `TcpListener` accepting NOTIFYs, belong on a
  dedicated `std::thread` feeding a channel.
* Show the user's intent at once (update the model and `notify` on every drag event, which costs
  0.1–0.3 ms per frame). Send to the speaker through the coalescer, and let GENA events correct
  the model afterwards.

## 6. Animation and redraw

* `element.with_animation(id, Animation::new(dur).with_easing(..), |el, t| ..)` runs once by
  default. `.repeat()`, `.with_max_fps(30.)` (caps re-renders, good for spinners) and
  `.with_steps(n)` also exist. To replay on a state change, put the state in the id:
  `(id, on as u64)`.
* `element.with_spring(id, SpringAnimation::new(SpringConfig::new(300., 30., 1.)).to(px(x)), |el, x| el.ml(x))`
  is a transition you can retarget: it keeps its velocity when the target changes mid-flight.
  Compiled in the probe.
* `svg().with_timed_transformation(..)` animates an SVG sprite *without re-rendering the view*:
  the window moves it in the existing scene before each present. It is the cheapest way to make
  something spin. `Transformation::rotate(radians(..)).with_scaling(..)` works for static
  rotations (verified, `gpui/drawing.png`).
* All of these respect `cx.reduce_motion()` (the end state for one-shot animations, the start
  state for repeating ones).
* **Does the window stop drawing when nothing animates?** From the source (gpui 0.3,
  gpui_platform_apple `display_link.rs`): on macOS 14+ each window has a demand-driven
  `CADisplayLink` that **pauses after any tick in which GPUI neither presented nor asked for
  another frame**. `AnimationElement` calls `request_animation_frame()` only while not `done`. So
  a window with no animation gets no callbacks at all. Measured (with the window occluded):
  **0 renders and 0 paints over 3 s idle, 0.000% CPU over 15 s, 4 idle wakeups in 15 s**.
  Seeing an animation play and then stop on screen **(needs a visible window)**: run
  `cargo run --bin window` in the probe crate when the screen is unlocked. It prints the render
  and paint counts during and after a 1 s animation.
* An occluded window (covered, minimised, display asleep, screen locked) has its display link
  stopped and draws nothing. An inactive window is capped at 30 fps (`inactive_frame_interval`).

## 7. Measurements of a realistic screen

`real/src/main.rs`: a 320x560 window with a transparent titlebar, semibold and regular text, a
160 pt pre-rasterised full-colour SVG, three mono `svg()` icon buttons with hover and pressed
states, a hand-made slider and a switch. Each measurement is the median of 8 launches; idle was
sampled over 15 s, 3 s after launch. The window was occluded the whole time (see the top of this
document).

| Profile | Settings | Cold build | Binary | Launch to first frame (in process) | Process start to exit (`PROBE_QUIT_AFTER_MS=0`) | Idle RSS | Idle CPU over 15 s |
|---|---|---|---|---|---|---|---|
| `release` (default) | opt 3, no LTO, cgu 16, unwind, symbols | 44 s | 14.5 MB | 97 ms | 113 ms | 56.6 MB | 0.000% |
| `thin` | opt 3, thin LTO, strip | 42 s | 11.5 MB | 97 ms | 112 ms | 56.7 MB | 0.000% |
| `fast` | opt 3, fat LTO, cgu 1, abort, strip | 86 s | 7.8 MB | 90 ms | 104 ms | 55.4 MB | 0.000% |
| **`small`** | **opt "s", fat LTO, cgu 1, abort, strip** | 71 s | **6.4 MB** | 93 ms | 108 ms | 55.1 MB | 0.000% |
| component `release` | as `release` | 104 s | 19.9 MB | 96 ms | 111 ms | 57.6 MB | 0.065% |
| component `small` | as `small` | 115 s | 7.9 MB | 93 ms | 108 ms | 54.2 MB | 0.000% |

* `phys_footprint` (from `footprint -p`, the number Activity Monitor shows) is **44 MB**
  (plain `small`), with a **peak of 81 MB during launch**. That peak is not shader compiling:
  compiling GPUI's stitched shaders and nine pipelines at runtime adds 1-2 MB (209 ms cold,
  1 ms cached). It is the Metal driver's own pool, a fixed cost of any Metal draw on this Mac:
  a process that only clears one 760 x 1320 render target once peaks at 64-65 MB and falls back
  to 11-12 MB (`tools/metal-floor.swift`). In dial's footprint the graphics part is 49 MB at both
  300 x 480 and 380 x 660. `top`'s MEM column read 28–39 MB. There are 5–6 threads.
* Where the launch time goes (plain release): about 41 ms from `main` to the `run` callback
  (NSApplication, Metal device, fonts); about 31 ms to build the window (renderer, runtime shader
  compile, the 160 pt SVG raster); about 10–15 ms to the first frame. The first launch after a
  build took 123 ms to build the window. The profile barely matters: launch is dominated by
  platform and Metal setup, not our code. A truly cold launch (after `purge`, which needs sudo)
  was not measured.
* An incremental rebuild of only the app crate takes **33–43 s under fat LTO** and **2 s under
  the default release profile**. Develop in dev or default release; use `small` for builds people
  will use.
* Rendering cost: a forced full draw of the pictures screen took 0.1–0.4 ms. Five rasterised
  pictures added about 4.4 MB of RSS.

## 8. Screenshots

**What failed, exactly:** `screencapture -x -o -l <id> out.png` printed
`could not create image from window`. `screencapture -R x,y,w,h` printed
`could not create image from rect`. A full-screen `screencapture -x` wrote an all-black
3600x2338 PNG. **The cause is the locked screen and sleeping display, not permission:**
`CGPreflightScreenCaptureAccess()` returns `true`, so Screen Recording access is granted.

**Way 1, always works (locked screen, occluded window, no permission): an offscreen render inside
the app.** Build with the dev-only `shot` feature (`gpui_platform/test-support`). It enables
`Window::render_to_image()`, which renders the current scene into a Metal texture the app owns
and reads it back at device resolution (640x1040 for a 320x520 window). It shows GPUI's content
only: no traffic lights, window shadow or rounded window corners. **Force a draw first.**
Otherwise you get whatever was drawn last, which for an occluded window is the frame drawn at
open.

```rust
/// Draw now, as the display link would. Needed whenever the window is not visible on screen.
pub fn force_draw(window: &mut Window, cx: &mut App) {
    window.refresh();
    let arena = window.draw(cx);   // public; returns ArenaClearNeeded
    arena.clear(cx);
}

#[cfg(feature = "shot")]
pub fn shot(window: &mut Window, cx: &mut App, path: &std::path::Path) -> anyhow::Result<()> {
    force_draw(window, cx);
    window.render_to_image()?.save(path)?;   // image::RgbaImage; gpui builds `image` with png
    Ok(())
}

// e.g. at startup, behind an env var, so an agent can run: DIAL_SHOT=/tmp/x.png cargo run --features shot
if let Ok(path) = std::env::var("DIAL_SHOT") {
    window.spawn(cx, async move |cx| {
        cx.background_executor().timer(Duration::from_millis(300)).await;   // let async work land
        cx.update(|window, cx| { shot(window, cx, std::path::Path::new(&path)).ok(); cx.quit(); }).ok();
    }).detach();
}
```

Measured: `force_draw` took 0.1 ms and `render_to_image` plus the PNG write took 7 ms. To show
the UI in a given state (pressed, hovered, a slider mid-drag), drive it first with
`window.dispatch_event(..)` as in §4.6. Every PNG in the probe directory was made this way.

**Way 2, when the screen is unlocked: `screencapture` of the real window**, which includes the
traffic lights and the window shadow. Find the CGWindowID with this Swift (a 0.7 s `swiftc`
build):

```swift
// winid.swift — usage: winid <pid>   prints "<id> x y w h ..." per window
import CoreGraphics
import Foundation
let arg = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ""
guard let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] else { exit(1) }
for w in list where String(w[kCGWindowOwnerPID as String] as? Int ?? -1) == arg || (w[kCGWindowOwnerName as String] as? String) == arg {
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    print("\(w[kCGWindowNumber as String] ?? 0) \(b["X"] ?? 0) \(b["Y"] ?? 0) \(b["Width"] ?? 0) \(b["Height"] ?? 0) onscreen=\(w[kCGWindowIsOnscreen as String] ?? false)")
}
```

```sh
./dial & PID=$!; sleep 1
WID=$(./winid $PID | awk '/onscreen=1|onscreen=true/{print $1; exit}')
screencapture -x -o -l "$WID" shot.png      # -o: no shadow
```

Before relying on this, check that the screen is unlocked and the display awake
(`CGSessionCopyCurrentDictionary()["CGSSessionScreenIsLocked"]`, `CGDisplayIsAsleep`), or every
capture comes back black. While the screen was locked, CG reported a 320x520 window as 288x469,
so don't crop full-screen shots by CG bounds; use `-l <id>`.

## 9. What GPUI 0.3 can and cannot draw (verified in `gpui/drawing.png`)

| Feature | Can GPUI draw it? | How |
|---|---|---|
| Solid fills, alpha | yes | `.bg(rgb(..))`, `rgba(..)`, `hsla(..)` |
| Linear gradient | **two stops only**, any angle | `.bg(linear_gradient(135., linear_color_stop(a, 0.), linear_color_stop(b, 1.)))`; also as a path fill |
| Radial or conic gradient on elements | **no** | put it in a pre-rasterised SVG |
| Box shadows: blur, spread, offset, several, coloured glow | yes | `.shadow(vec![BoxShadow::new(x, y, color).blur_radius(..).spread_radius(..)])`, `.shadow_sm/md/lg()` |
| Inset shadow | yes | `BoxShadow::new(..).inset()` |
| Blurring an element, or the backdrop behind it | **no** (only the box-shadow blur) | blurred art goes in the SVG (feGaussianBlur works there); window-level vibrancy through `WindowBackgroundAppearance::Blurred` |
| Rounded corners, per corner | yes | `.rounded(px)`, `.rounded_full()`, `.rounded_tl(..)` and so on |
| Borders, per side, dashed | yes | `.border_l(px(6.))`, `.border_color(..)`, `.border_dashed()` |
| Clipping | **rectangles only**: `overflow_hidden()` does *not* clip children to the parent's rounded corners | give the child the same radius; `img().rounded(..)` clips images properly |
| Opacity on a whole subtree | yes | `.opacity(0.4)` |
| Transforms on divs or text (rotate, scale) | **no** | none for layout elements |
| Transforms on `svg()` | yes: rotate, scale, translate, alpha, and animated | `.with_transformation(Transformation::rotate(radians(..)))`, `with_timed_transformation` |
| Vector paths | yes: fill, stroke, dashes, béziers, arcs, gradient fill, anti-aliased | `PathBuilder::fill()` / `stroke(w).dash_array(..)`, `window.paint_path(path, colour_or_gradient)` in a `canvas` |
| Patterns | diagonal stripes, checkerboard | `pattern_slash(..)`, `checkerboard(..)` |
| Raster images | yes; also rounded, grayscale, object-fit | `img(..)`, `.rounded(..)`, `.grayscale(true)`, `.object_fit(..)` |
| Full-colour SVG | yes, through `img()` (see §4.1) | |
| One-colour SVG icons | yes, through `svg()` tinted by `text_color` | |
| Text: system font, weights, sizes, ellipsis, line clamp, font features | yes | `.font_weight(FontWeight::SEMIBOLD)`, `.text_ellipsis()`, `.line_clamp(1)`, `.font_features(..)` (e.g. `tnum` so volume numbers don't jiggle) |
| Text shadow, text gradient, text on a path | **no** | |
| Display P3 colour | yes, as a window option | `use_display_p3: true` |

## 10. Gotchas, collected

1. The nightly toolchain cannot build `gpui-macros`; pin stable `1.100.0`.
2. `svg()` draws nothing without `.text_color(..)`, and is always one colour.
3. `img()` with SVG or asset sources is blank in the first frame and blurry above the SVG's
   intrinsic size; pre-rasterise instead (§4.1).
4. An SVG `<text>` costs 363 ms and 4.8 MB the first time. Ship text as paths.
5. `capture_pointer` is lost on re-render; keep drag state in keyed state (§4.6).
6. Flex children shrink: use `.flex_shrink_0()` on fixed rows.
7. Programmatic `Window::resize` ignores the min and max sizes, so clamp it yourself. The user's
   resizes and zoom are limited by AppKit.
8. Full screen ignores `contentMaxSize`; set `FullScreenNone`.
9. `window.appearance()` can be stale (`Light`) while the view is constructed; initialise from
   `cx.window_appearance()`.
10. An occluded window draws nothing: no frames, no animations, hit testing against the last frame.
    Tests and screenshots must `force_draw`.
11. `overflow_hidden` clips to a rectangle, not to rounded corners.
12. Linear gradients have two stops only; there are no radial gradients, element blur or div
    transforms.
13. Clickable elements activate on key-up of enter or space; Tab focus needs an explicit binding to
    `window.focus_next`.
14. `ease_out_quint()` is a constructor; `ease_in_out` is a function.
15. Fat LTO makes every incremental release rebuild take about 40 s; keep it out of the dev loop.
16. The `shot` feature needs the network for its first build (crates not cached).
17. Timers have slack and are coalesced when the app is in the background; don't measure time by
    counting them.
