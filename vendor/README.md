# Vendored crates

Forks of upstream crates, patched in through `[patch.crates-io]` in the root `Cargo.toml`. They
are excluded from the workspace, so `cargo clippy --workspace` and `cargo test --workspace` do
not lint or test them. Every change is marked with a `// sone:` comment.

| Crate | Upstream | Why |
|---|---|---|
| `gpui` | crates.io 0.3.0 (zed `531fd5df`, `crates/gpui`), `examples/` dropped | memory |
| `gpui_platform_apple` | crates.io 0.3.0 | memory |

## Changes

All for memory; none changes a pixel (the README screenshots compare equal, 0 pixels differ).

- `gpui_platform_apple/src/metal_atlas.rs`: atlas pages are 512 px, not 1024 px (a BGRA page
  is 1 MB, not 4 MB; a glyph page 256 KB, not 1 MB), and a sprite over 256 px, not 512 px, gets
  a texture of its own size. The display's speaker picture (336 px at the default size) used to
  sit in a 4 MB page by itself.
- `gpui_platform_apple/src/metal_renderer.rs`: the instance buffer starts at 128 KB, not 2 MB.
  The renderer already doubles it for a frame that needs more.
- `gpui_platform_apple/src/metal_renderer.rs`: the `CAMetalLayer` keeps 2 drawables, not 3. Sone
  used to set this from outside through the window's `NSView`.
- `gpui/src/window.rs`: images that are alive but not drawn leave the atlas once they pass 1 MB,
  not 64 MB. Sone's picture cache keeps a few sizes of each drawing; drawing one again uploads it
  again from its CPU copy.

## Measured

Settled footprint (`phys_footprint`) of the demo `main` screen at 320 x 470 on a 2x display,
15 s after launch, median of 5 runs, release build:

| Build | Footprint |
|---|---|
| upstream gpui 0.3.0 | 36.4 MB |
| this fork | 31.2 MB |

`footprint -p` puts the difference in `IOAccelerator (graphics)`, which falls from 8.4 MB to
2.5 MB. The rest of the 31 MB is the malloc heap (about 14 MB, 11 MB of it live, mostly AppKit
and CoreText), the two drawables (4.8 MB) and system libraries.

Tried and not kept:

- Element and event arenas of 256 KB instead of 1 MB: 31.26 MB against 31.23 MB. A chunk's pages
  count only once touched, and a frame touches the same few.

Not GPUI's to fix:

- While the GPU works, Metal holds 42-55 MB of driver memory for the process, and frees it 1-2 s
  after the GPU goes idle. A bare Swift program that commits one empty render pass goes from 4 MB
  to 62 MB; an AppKit window drawn with CoreGraphics, no Metal of its own, reads 88 MB while it
  animates and 25 MB once idle. So Sone reads about 80 MB while being used and 31 MB at rest,
  like any AppKit app, and a CPU renderer would not change it.

## Updating

Copy the new release from `~/.cargo/registry/src/*/` over the directory, drop
`Cargo.toml.orig`, `Cargo.lock`, `.cargo-ok` (and `gpui/examples`, with its `[[example]]`
entries), then reapply the `// sone:` changes and measure again.
