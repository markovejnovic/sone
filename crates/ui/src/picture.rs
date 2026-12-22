//! Speaker pictures: the raster cache and the picture with its treatments (design.md 5.2).
//!
//! Each drawing in `dial-art` is a full-colour SVG, which `svg()` cannot draw (it keeps only
//! alpha) and `img()` draws blank in the first frame and soft above its own size. So
//! [`Pictures`], a GPUI global, rasterises each (drawing, variant, device px) once with the
//! window's SVG renderer and hands out `Arc<RenderImage>`s: crisp, and present in the first
//! frame. Squares are rounded up to a multiple of [`QUANTUM_PT`] before rasterising, so a
//! window resize makes a handful of rasters, not one per point:
//!
//! - a drawing's first raster is made in the frame that needs it, so a picture is never missing;
//!   a later size (a page, a scale-factor change, a settled resize) borrows the nearest raster of
//!   the same drawing, scaled, while the right one rasterises on the background executor, and
//!   the picture re-renders when it lands;
//! - a caller that knows what it will show next ([`Picture::prepare`], [`Pictures::prepare`])
//!   has it rasterised on the background executor ahead of that frame, which then rasterises
//!   nothing; a frame that needs it before it lands rasterises it itself;
//! - while the viewport keeps changing (a live resize) the borrowing goes on, and the right size
//!   is rasterised only once the viewport has been still for [`SETTLE`];
//! - at the end of each frame that drew a picture, the cache drops the least recently drawn
//!   rasters while it holds more than [`MAX_RASTERS`] or [`MAX_BYTES`]. The caps are soft: a
//!   raster the frame drew is on screen and never dropped, so a screen that needs more does not
//!   re-rasterise every frame.
//!
//! The cache logs its size and byte total at debug level after every new or dropped raster, with
//! where each new one was made and how long it took: `in the frame` is time the frame spent.
//!
//! A [`Picture`] is placed by its visible bounds (`dial_kit::layout::Placement`) and draws
//! the room's state around the art, never in it: the halo behind a playing speaker (its own
//! silhouette blurred and tinted, its strength following the volume), the muted halo, the paused step back,
//! the offline grey, and a grouped member's picture behind the leader.

use std::{
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

use dial_art::{ArtFile, SMALL_BELOW_PT, VIEWBOX, by_stem};
use dial_kit::{
    layout::{Drawing, Placement, behind, fit, place},
    theme::Theme,
    vm::{Art, PictureState},
};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, DevicePixels, ElementId, EntityId, Global, Hsla, Img,
    IntoElement, ParentElement as _, Pixels, Point, RenderImage, RenderOnce, Rgba, Size,
    Styled as _, StyledImage as _, SvgRenderer, SvgSize, Task, Window, div, img, point, px, size,
};

use crate::motion::{self, child_id};

/// Squares are rasterised at the next multiple of this many points.
pub const QUANTUM_PT: f32 = 8.;
/// How long the viewport must hold still before a resize counts as finished.
pub const SETTLE: Duration = Duration::from_millis(150);
/// Rasters kept, at most (design.md 5.2).
pub const MAX_RASTERS: usize = 16;
/// The rasters' total size kept, at most: the textures budget (architecture.md section 10).
pub const MAX_BYTES: usize = 2_500_000;
/// A raster drawn this recently is presumed on screen and never dropped.
#[deprecated(note = "a raster is in use while the frame being drawn draws it; nothing reads this")]
pub const IN_USE: Duration = Duration::from_millis(500);

/// Which of a drawing's two SVGs to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Variant {
    Regular,
    /// No perforation, thicker hairlines: for canvases under [`SMALL_BELOW_PT`].
    Small,
}

impl Variant {
    /// The variant a canvas drawn `square` points wide needs.
    #[must_use]
    pub fn for_square(square: Pixels) -> Self {
        if f32::from(square) < SMALL_BELOW_PT {
            Self::Small
        } else {
            Self::Regular
        }
    }

    const fn svg(self, file: &ArtFile) -> &'static [u8] {
        match self {
            Self::Regular => file.svg,
            Self::Small => file.small_svg,
        }
    }
}

/// One raster in the cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RasterKey {
    pub stem: &'static str,
    pub variant: Variant,
    /// The raster's side in device pixels.
    pub px: u32,
}

impl RasterKey {
    /// The raster a `square`-point canvas needs at `scale` device pixels per point.
    #[must_use]
    pub fn new(stem: &'static str, square: Pixels, scale: f32) -> Option<Self> {
        let square = f32::from(square);
        if !square.is_finite() || square <= 0. || !scale.is_finite() || scale <= 0. {
            return None;
        }
        let quantised = (square / QUANTUM_PT).ceil() * QUANTUM_PT;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "positive, finite and capped far below u32::MAX"
        )]
        let side = (quantised * scale).round().min(f32::from(u16::MAX)) as u32;
        Some(Self {
            stem,
            variant: Variant::for_square(px(square)),
            px: side,
        })
    }
}

struct Raster {
    key: RasterKey,
    image: Arc<RenderImage>,
    /// The frame that last drew it.
    drawn: u64,
}

/// A raster being made on the background executor.
struct Job {
    key: RasterKey,
    /// The views that drew a stand-in meanwhile, re-rendered when the raster lands.
    views: Vec<EntityId>,
    _task: Task<()>,
}

/// The speaker-picture rasters; see the module docs.
#[derive(Default)]
pub struct Pictures {
    rasters: Vec<Raster>,
    jobs: Vec<Job>,
    viewport: Option<Size<Pixels>>,
    resized: Option<Instant>,
    /// The frame being drawn, counting only frames that draw a picture.
    frame: u64,
    /// Whether the frame being drawn has looked a picture up, which schedules its end.
    drawing: bool,
}

impl Global for Pictures {}

impl fmt::Debug for Pictures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pictures")
            .field(
                "rasters",
                &self.rasters.iter().map(|r| r.key).collect::<Vec<_>>(),
            )
            .field("bytes", &self.bytes())
            .field(
                "rasterising",
                &self.jobs.iter().map(|job| job.key).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

/// A raster to draw, and whether it is a stand-in for the right size.
#[derive(Clone, Debug)]
pub struct Lookup {
    pub image: Arc<RenderImage>,
    /// When the right size will be rasterised, if this is the nearest one scaled meanwhile.
    pub settles_at: Option<Instant>,
}

/// What a frame does for a raster.
#[derive(Debug)]
enum Need {
    /// Draw this: the raster itself, or the nearest one while a live resize runs.
    Draw(Lookup),
    /// Draw this stand-in while the right size rasterises in the background.
    Borrow(Lookup),
    /// Nothing of the drawing is cached: rasterise it in this frame, so it is never missing.
    Rasterise,
}

/// Where a raster was made and how long it took, for the cache's log.
#[derive(Clone, Copy, Debug)]
enum Made {
    /// On the main thread, inside the frame that needed it.
    InFrame(Duration),
    /// On the background executor.
    InBackground(Duration),
}

impl fmt::Display for Made {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (place, took) = match self {
            Self::InFrame(took) => ("in the frame", took),
            Self::InBackground(took) => ("in the background", took),
        };
        write!(f, "{place} in {:.1} ms", took.as_secs_f64() * 1e3)
    }
}

impl Pictures {
    /// The raster for `art`'s canvas drawn `square` points wide in `window`: cached, rasterised
    /// now when nothing of the drawing is cached, else the nearest size while the right one is
    /// rasterised off the main thread.
    pub fn raster(art: Art, square: Pixels, window: &Window, cx: &mut App) -> Option<Lookup> {
        let file = art_file(art)?;
        let key = RasterKey::new(file.stem, square, window.scale_factor())?;
        let (viewport, now) = (window.viewport_size(), motion::now(cx));
        Self::note_frame(cx);
        match cx.default_global::<Self>().lookup(key, viewport, now) {
            Need::Draw(lookup) => Some(lookup),
            Need::Borrow(lookup) => {
                Self::rasterise_later(file, key, Some(window.current_view()), cx);
                Some(lookup)
            }
            Need::Rasterise => {
                let started = Instant::now();
                let image = rasterise(&cx.svg_renderer(), key.variant.svg(file), key.px)
                    .inspect_err(|err| {
                        log::warn!("pictures: cannot rasterise {}: {err}", file.stem);
                    })
                    .ok()?;
                let made = Made::InFrame(started.elapsed());
                cx.default_global::<Self>().insert(key, image.clone(), made);
                Some(Lookup {
                    image,
                    settles_at: None,
                })
            }
        }
    }

    /// Rasterises `art`'s canvas drawn `square` points wide in `window` on the background
    /// executor, so the frame that shows it later rasterises nothing.
    ///
    /// A prepared raster counts toward [`MAX_BYTES`] like any other, so prepare what the next
    /// frames show rather than everything they might.
    pub fn prepare(art: Art, square: Pixels, window: &Window, cx: &mut App) {
        let Some(file) = art_file(art) else { return };
        let Some(key) = RasterKey::new(file.stem, square, window.scale_factor()) else {
            return;
        };
        if cx.default_global::<Self>().holds(key) {
            return;
        }
        Self::rasterise_later(file, key, None, cx);
    }

    /// Schedules the end of the frame being drawn, the first time it looks a picture up.
    fn note_frame(cx: &mut App) {
        if std::mem::replace(&mut cx.default_global::<Self>().drawing, true) {
            return;
        }
        // A frame is drawn inside one update, and deferred work runs when that update returns:
        // after every lookup of the frame.
        cx.defer(|cx| cx.default_global::<Self>().end_frame());
    }

    fn lookup(&mut self, key: RasterKey, viewport: Size<Pixels>, now: Instant) -> Need {
        if self.viewport.is_some_and(|seen| seen != viewport) {
            self.resized = Some(now);
        }
        self.viewport = Some(viewport);
        let frame = self.frame;
        if let Some(raster) = self.rasters.iter_mut().find(|raster| raster.key == key) {
            raster.drawn = frame;
            return Need::Draw(Lookup {
                image: raster.image.clone(),
                settles_at: None,
            });
        }
        let settles_at = self.resized.map(|at| at + SETTLE).filter(|at| *at > now);
        let Some(near) = self.nearest(key) else {
            return Need::Rasterise;
        };
        near.drawn = frame;
        let image = near.image.clone();
        match settles_at {
            Some(_) => Need::Draw(Lookup { image, settles_at }),
            None => Need::Borrow(Lookup { image, settles_at }),
        }
    }

    fn nearest(&mut self, key: RasterKey) -> Option<&mut Raster> {
        self.rasters
            .iter_mut()
            .filter(|raster| raster.key.stem == key.stem)
            .min_by_key(|raster| raster.key.px.abs_diff(key.px))
    }

    fn holds(&self, key: RasterKey) -> bool {
        self.rasters.iter().any(|raster| raster.key == key)
    }

    /// Rasterises `key` on the background executor, then re-renders `view`, if any.
    fn rasterise_later(
        file: &'static ArtFile,
        key: RasterKey,
        view: Option<EntityId>,
        cx: &mut App,
    ) {
        let pictures = cx.default_global::<Self>();
        if let Some(job) = pictures.jobs.iter_mut().find(|job| job.key == key) {
            job.views
                .extend(view.filter(|view| !job.views.contains(view)));
            return;
        }
        let renderer = cx.svg_renderer();
        let svg = key.variant.svg(file);
        let rasterising = cx.background_spawn(async move {
            let started = Instant::now();
            rasterise(&renderer, svg, key.px).map(|image| (image, started.elapsed()))
        });
        let task = cx.spawn(async move |cx| {
            let image = rasterising.await;
            cx.update(|cx| Self::land(key, image, cx));
        });
        cx.default_global::<Self>().jobs.push(Job {
            key,
            views: view.into_iter().collect(),
            _task: task,
        });
    }

    /// Caches a raster made in the background and re-renders the views waiting for it.
    fn land(
        key: RasterKey,
        image: Result<(Arc<RenderImage>, Duration), RasteriseError>,
        cx: &mut App,
    ) {
        let pictures = cx.default_global::<Self>();
        // Dropping the job drops the task running this; it is cancelled only between polls, and
        // this is its last.
        let views = pictures
            .jobs
            .iter()
            .position(|job| job.key == key)
            .map_or_else(Vec::new, |at| pictures.jobs.swap_remove(at).views);
        let (image, took) = match image {
            Ok(made) => made,
            Err(err) => {
                log::warn!("pictures: cannot rasterise {}: {err}", key.stem);
                return;
            }
        };
        pictures.insert(key, image, Made::InBackground(took));
        for view in views {
            cx.notify(view);
        }
    }

    fn insert(&mut self, key: RasterKey, image: Arc<RenderImage>, made: Made) {
        // A frame that needed the raster before its background job landed made its own.
        if self.holds(key) {
            return;
        }
        self.rasters.push(Raster {
            key,
            image,
            drawn: self.frame,
        });
        log::debug!(
            "pictures: rasterised {} {:?} at {} px {made}; {} rasters, {} bytes",
            key.stem,
            key.variant,
            key.px,
            self.rasters.len(),
            self.bytes()
        );
    }

    /// Retires the least recently drawn rasters while the cache is over [`MAX_RASTERS`] or
    /// [`MAX_BYTES`], keeping every one this frame drew, then starts the next frame.
    fn end_frame(&mut self) {
        while self.rasters.len() > MAX_RASTERS || self.bytes() > MAX_BYTES {
            let idle = self
                .rasters
                .iter()
                .enumerate()
                .filter(|(_, raster)| raster.drawn < self.frame)
                .min_by_key(|(_, raster)| raster.drawn)
                .map(|(i, _)| i);
            let Some(idle) = idle else { break };
            let retired = self.rasters.swap_remove(idle).key;
            log::debug!(
                "pictures: retired {} {:?} at {} px; {} rasters, {} bytes",
                retired.stem,
                retired.variant,
                retired.px,
                self.rasters.len(),
                self.bytes()
            );
        }
        self.frame += 1;
        self.drawing = false;
    }

    /// The rasters' total size in bytes (BGRA).
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.rasters
            .iter()
            .map(|raster| image_bytes(&raster.image))
            .sum()
    }

    /// How many rasters the cache holds.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.rasters.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.rasters.is_empty()
    }
}

fn image_bytes(image: &RenderImage) -> usize {
    let side = image.size(0);
    let (w, h) = (side.width.0, side.height.0);
    usize::try_from(w)
        .unwrap_or(0)
        .saturating_mul(usize::try_from(h).unwrap_or(0))
        .saturating_mul(4)
}

/// Why a drawing could not be rasterised.
type RasteriseError = Box<dyn std::error::Error + Send + Sync>;

fn rasterise(
    renderer: &SvgRenderer,
    svg: &[u8],
    px: u32,
) -> Result<Arc<RenderImage>, RasteriseError> {
    let side = DevicePixels(i32::try_from(px)?);
    let parsed = renderer.parse_svg(svg)?;
    Ok(renderer.render_parsed(&parsed, SvgSize::Size(size(side, side)))?)
}

/// The drawing for `art` in `dial-art`.
fn art_file(art: Art) -> Option<&'static ArtFile> {
    let file = by_stem(art.stem());
    if file.is_none() {
        log::error!("dial-art has no drawing {:?}", art.stem());
    }
    file
}

/// `art` with its visible bounds, for `dial_kit::layout`.
///
/// Every [`Art`] has a drawing; were one missing, the whole canvas stands in as its bounds.
#[must_use]
pub fn drawing(art: Art) -> Drawing {
    let bounds = art_file(art).map_or([0., 0., VIEWBOX, VIEWBOX], |file| file.bounds);
    Drawing {
        art,
        bounds: bounds.into(),
    }
}

/// The halo behind a playing or muted speaker (design.md 5.2), in viewBox units: the drawing's
/// silhouette blurred by `HALO_BLUR`, its alpha lifted `HALO_GAIN` times so it reaches past the
/// edge, and dropped `HALO_DROP` toward the floor. `HALO_MARGIN` holds the blur's tail.
const HALO_BLUR: f32 = 12.;
const HALO_GAIN: f32 = 2.;
const HALO_DROP: f32 = 6.;
const HALO_MARGIN: f32 = 48.;
/// The halo raster's side in device pixels, whatever the picture's size: it is all blur, so it
/// scales up without showing its pixels.
const HALO_PX: u32 = 128;
/// The muted pool's strength; it has no volume to follow.
const MUTED_POOL: f32 = 0.7;
const POOL_FADE: Duration = Duration::from_millis(200);
const STEP_BACK: Duration = Duration::from_millis(150);

/// Which pool a picture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pool {
    None,
    Glow,
    Muted,
}

/// A speaker picture; see the module docs.
#[derive(IntoElement)]
pub struct Picture {
    id: ElementId,
    art: Art,
    placement: Placement,
    state: Option<PictureState>,
    member: Option<Art>,
}

impl Picture {
    /// `art` drawn at `placement`, in the coordinates of the parent element.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, art: Art, placement: Placement) -> Self {
        Self {
            id: id.into(),
            art,
            placement,
            state: None,
            member: None,
        }
    }

    /// `art`'s canvas drawn `square` wide with its visible top-left at `visible_at`.
    #[must_use]
    pub fn place(
        id: impl Into<ElementId>,
        art: Art,
        square: Pixels,
        visible_at: Point<Pixels>,
    ) -> Self {
        Self::new(id, art, place(drawing(art).bounds, square, visible_at))
    }

    /// `art` as large as its visible drawing fits `area`, centred in it, its square capped.
    #[must_use]
    pub fn fit(
        id: impl Into<ElementId>,
        art: Art,
        area: Bounds<Pixels>,
        cap: Option<Pixels>,
    ) -> Self {
        Self::new(id, art, fit(drawing(art).bounds, area, cap))
    }

    /// Draws the room's state around the picture: pool, step back or grey. Without a state the
    /// picture is drawn plain.
    #[must_use]
    pub const fn state(mut self, state: PictureState) -> Self {
        self.state = Some(state);
        self
    }

    /// Draws a grouped member's picture behind this one, at `0.52 S` up and to the right.
    #[must_use]
    pub const fn member(mut self, member: Option<Art>) -> Self {
        self.member = member;
        self
    }

    /// Where the picture sits.
    #[must_use]
    pub const fn placement(&self) -> Placement {
        self.placement
    }

    /// Rasterises what this picture draws, its art and a grouped member's, on the background
    /// executor ahead of the frame that shows it ([`Pictures::prepare`]).
    pub fn prepare(&self, window: &Window, cx: &mut App) {
        Pictures::prepare(self.art, self.placement.square, window, cx);
        if let Some(member) = self.member {
            let placement = behind(&self.placement, drawing(member).bounds);
            Pictures::prepare(member, placement.square, window, cx);
        }
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Picture")
            .field("id", &self.id)
            .field("art", &self.art)
            .field("placement", &self.placement)
            .field("state", &self.state)
            .field("member", &self.member)
            .finish()
    }
}

impl RenderOnce for Picture {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let scale = window.scale_factor();
        let pool = match self.state {
            Some(PictureState::Playing { .. }) => Pool::Glow,
            Some(PictureState::Muted) => Pool::Muted,
            Some(PictureState::Paused | PictureState::Offline) | None => Pool::None,
        };
        let pool_watch = motion::watch(child_id(&self.id, "pool"), pool, window, cx);
        let pool_t = pool_watch.progress(POOL_FADE, window, cx);
        let dim = image_opacity(self.state);
        let dim_watch = motion::watch(child_id(&self.id, "dim"), dim.to_bits(), window, cx);
        let dim_t = dim_watch.progress(STEP_BACK, window, cx);
        let opacity = motion::mix(f32::from_bits(dim_watch.from), dim, dim_t);
        let grey = self.state == Some(PictureState::Offline);
        let volume = match self.state {
            Some(PictureState::Playing { volume }) => volume,
            Some(PictureState::Muted | PictureState::Paused | PictureState::Offline) | None => 0,
        };
        let mut layers: Vec<AnyElement> = Vec::new();
        if let Some(member) = self.member {
            let placement = behind(&self.placement, drawing(member).bounds);
            let member = image(
                member,
                placement,
                scale,
                child_id(&self.id, "member"),
                window,
                cx,
            );
            layers.extend(member.map(|i| i.opacity(opacity).grayscale(grey).into_any_element()));
        }
        if let Some(file) = art_file(self.art) {
            for (pool, share) in [(pool_watch.from, 1. - pool_t), (pool_watch.to, pool_t)] {
                let Some(colour) = pool_colour(pool, &theme).filter(|_| share > 0.) else {
                    continue;
                };
                let Some(halo) = Halos::halo(file, colour, cx) else {
                    continue;
                };
                let strength = glow_strength(pool, volume) * share;
                layers.push(
                    halo_image(halo, &self.placement)
                        .opacity(strength)
                        .into_any_element(),
                );
            }
        }
        let own = image(
            self.art,
            self.placement,
            scale,
            child_id(&self.id, "leader"),
            window,
            cx,
        );
        layers.extend(own.map(|i| i.opacity(opacity).grayscale(grey).into_any_element()));
        div().absolute().top_0().left_0().children(layers)
    }
}

/// The image's opacity in `state` (design.md 5.2): paused steps back, offline nearly vanishes.
const fn image_opacity(state: Option<PictureState>) -> f32 {
    match state {
        Some(PictureState::Paused) => 0.70,
        Some(PictureState::Offline) => 0.36,
        Some(PictureState::Playing { .. } | PictureState::Muted) | None => 1.,
    }
}

/// How strongly `pool` shines: `0.35 + 0.65 v / 100` for a playing room, so it doubles as a
/// quiet level meter.
fn glow_strength(pool: Pool, volume: u8) -> f32 {
    match pool {
        Pool::None => 0.,
        Pool::Glow => 0.65f32.mul_add(f32::from(volume.min(100)) / 100., 0.35),
        Pool::Muted => MUTED_POOL,
    }
}

/// The colour `pool` shines in, if any.
const fn pool_colour(pool: Pool, theme: &Theme) -> Option<Hsla> {
    match pool {
        Pool::None => None,
        Pool::Glow => Some(theme.glow),
        Pool::Muted => Some(theme.glow_mute),
    }
}

/// The halos, one per drawing and colour, each [`HALO_PX`] square (64 KB); a handful at most.
#[derive(Default)]
struct Halos(Vec<(HaloKey, Arc<RenderImage>)>);

impl Global for Halos {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HaloKey {
    stem: &'static str,
    /// The colour as `0xRRGGBBAA`.
    colour: u32,
}

impl Halos {
    /// `file`'s halo in `colour`: cached, else rasterised now, which takes about a millisecond.
    fn halo(file: &'static ArtFile, colour: Hsla, cx: &mut App) -> Option<Arc<RenderImage>> {
        let key = HaloKey {
            stem: file.stem,
            colour: rgba_hex(colour),
        };
        let halos = cx.default_global::<Self>();
        if let Some((_, image)) = halos.0.iter().find(|(held, _)| *held == key) {
            return Some(image.clone());
        }
        let svg = halo_svg(file.small_svg, colour)?;
        let image = rasterise(&cx.svg_renderer(), svg.as_bytes(), HALO_PX)
            .inspect_err(|err| log::warn!("pictures: cannot draw {}'s halo: {err}", file.stem))
            .ok()?;
        cx.default_global::<Self>().0.push((key, image.clone()));
        Some(image)
    }
}

/// `svg` wrapped in a filter that keeps only its silhouette, blurred and filled with `colour`,
/// on a canvas [`HALO_MARGIN`] wider on every side.
fn halo_svg(svg: &[u8], colour: Hsla) -> Option<String> {
    let svg = std::str::from_utf8(svg).ok()?;
    let drawing = &svg[svg.find("<svg")?..];
    let side = 2f32.mul_add(HALO_MARGIN, VIEWBOX);
    let rgba = Rgba::from(colour);
    let [r, g, b] = [rgba.r, rgba.g, rgba.b].map(|c| (c * 255.).round().clamp(0., 255.));
    let opacity = rgba.a;
    let canvas = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="-{HALO_MARGIN} -{HALO_MARGIN} {side} {side}">"#
    );
    let filter = [
        r#"<filter id="sone-halo" x="-50%" y="-50%" width="200%" height="200%" color-interpolation-filters="sRGB">"#.to_owned(),
        format!(r#"<feGaussianBlur in="SourceAlpha" stdDeviation="{HALO_BLUR}" result="soft"/>"#),
        format!(r#"<feComponentTransfer in="soft" result="lifted"><feFuncA type="linear" slope="{HALO_GAIN}"/></feComponentTransfer>"#),
        format!(r#"<feFlood flood-color="rgb({r},{g},{b})" flood-opacity="{opacity}"/>"#),
        r#"<feComposite in2="lifted" operator="in"/></filter>"#.to_owned(),
    ]
    .concat();
    let body = format!(
        r#"<g filter="url(#sone-halo)" transform="translate(0 {HALO_DROP})">{drawing}</g></svg>"#
    );
    Some(format!("{canvas}<defs>{filter}</defs>{body}"))
}

/// `colour` as `0xRRGGBBAA`.
fn rgba_hex(colour: Hsla) -> u32 {
    let rgba = Rgba::from(colour);
    [rgba.r, rgba.g, rgba.b, rgba.a]
        .into_iter()
        .fold(0, |acc, channel| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "rounded and clamped to 0..=255 first"
            )]
            let byte = (channel * 255.).round().clamp(0., 255.) as u32;
            (acc << 8) | byte
        })
}

/// The halo image laid behind the picture at `placement`, reaching [`HALO_MARGIN`] past it.
fn halo_image(halo: Arc<RenderImage>, placement: &Placement) -> Img {
    let margin = px(HALO_MARGIN * f32::from(placement.square) / VIEWBOX);
    img(halo)
        .absolute()
        .left(placement.origin.x - margin)
        .top(placement.origin.y - margin)
        .size(placement.square + margin * 2.)
}

/// `at` on the device pixel grid, so a raster drawn at its own size stays sharp.
fn snap(at: Point<Pixels>, scale: f32) -> Point<Pixels> {
    let snap = |v: Pixels| px((f32::from(v) * scale).round() / scale);
    point(snap(at.x), snap(at.y))
}

/// The image at `placement`, snapped to device pixels; re-renders when a stand-in settles.
fn image(
    art: Art,
    placement: Placement,
    scale: f32,
    id: ElementId,
    window: &mut Window,
    cx: &mut App,
) -> Option<Img> {
    let lookup = Pictures::raster(art, placement.square, window, cx)?;
    if let Some(at) = lookup.settles_at {
        motion::wake_at(id, at, window, cx);
    }
    let origin = snap(placement.origin, scale);
    Some(
        img(lookup.image)
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .size(placement.square),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use std::time::Duration;

    fn file(art: Art) -> &'static ArtFile {
        art_file(art).expect("every drawing exists")
    }

    fn key(art: Art, square: f32, scale: f32) -> RasterKey {
        RasterKey::new(file(art).stem, px(square), scale).expect("a positive size")
    }

    fn viewport(w: f32) -> Size<Pixels> {
        size(px(w), px(540.))
    }

    /// Rasterises `key` into the cache, as the frame or a background job does.
    fn land(pictures: &mut Pictures, art: Art, key: RasterKey) -> Arc<RenderImage> {
        let renderer = SvgRenderer::new(Arc::new(()));
        let image = rasterise(&renderer, key.variant.svg(file(art)), key.px).expect("rasterised");
        pictures.insert(key, image.clone(), Made::InBackground(Duration::ZERO));
        image
    }

    /// One frame drawing `pictures` at `width` and `now`; what it lacks lands before the next.
    fn frame(cache: &mut Pictures, width: f32, now: Instant, pictures: &[(Art, RasterKey)]) {
        for &(art, key) in pictures {
            match cache.lookup(key, viewport(width), now) {
                Need::Draw(_) => {}
                Need::Borrow(_) | Need::Rasterise => {
                    land(cache, art, key);
                }
            }
        }
        cache.end_frame();
    }

    #[test]
    fn every_art_has_a_drawing() {
        for art in Art::ALL {
            assert!(art_file(art).is_some(), "{} has no drawing", art.stem());
        }
    }

    #[rstest]
    #[case::display(180., 2., Some((368, Variant::Regular)))]
    #[case::exact_multiple(96., 2., Some((192, Variant::Regular)))]
    #[case::just_under_96(95.9, 2., Some((192, Variant::Small)))]
    #[case::tray(53.8, 2., Some((112, Variant::Small)))]
    #[case::one_x(180., 1., Some((184, Variant::Regular)))]
    #[case::zero(0., 2., None)]
    #[case::negative(-4., 2., None)]
    #[case::not_a_number(f32::NAN, 2., None)]
    #[case::no_scale(180., 0., None)]
    fn squares_round_up_to_eight_points(
        #[case] square: f32,
        #[case] scale: f32,
        #[case] expected: Option<(u32, Variant)>,
    ) {
        let raster = RasterKey::new("playbar", px(square), scale);
        assert_eq!(raster.map(|key| (key.px, key.variant)), expected);
    }

    /// A drawing's first raster is made in the frame that needs it, then drawn from the cache.
    #[test]
    fn rasterises_once_per_key() {
        let (mut pictures, now) = (Pictures::default(), Instant::now());
        let playbar = key(Art::Playbar, 180., 2.);
        let first = pictures.lookup(playbar, viewport(320.), now);
        assert!(matches!(first, Need::Rasterise));
        let image = land(&mut pictures, Art::Playbar, playbar);
        let again = pictures.lookup(playbar, viewport(320.), now);
        assert!(
            matches!(&again, Need::Draw(Lookup { image: cached, settles_at: None }) if Arc::ptr_eq(cached, &image))
        );
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures.bytes(), 368 * 368 * 4);
    }

    /// With nothing of the drawing cached there is nothing to borrow: the frame rasterises it,
    /// even mid-resize, so the picture is never missing.
    #[rstest]
    fn a_first_drawing_rasterises_in_the_frame(#[values(320., 330.)] width: f32) {
        let (mut pictures, now) = (Pictures::default(), Instant::now());
        frame(
            &mut pictures,
            320.,
            now,
            &[(Art::Five, key(Art::Five, 200., 2.))],
        );
        let sub = pictures.lookup(key(Art::Sub, 200., 2.), viewport(width), now);
        assert!(matches!(sub, Need::Rasterise));
    }

    /// While the window is being resized a new size borrows the nearest raster; once the viewport
    /// has held still for SETTLE it still borrows, while the right size rasterises off the frame.
    #[test]
    fn live_resize_borrows_then_settles() {
        let (mut pictures, start) = (Pictures::default(), Instant::now());
        let (before, after) = (key(Art::OneSl, 200., 2.), key(Art::OneSl, 216., 2.));
        pictures.lookup(before, viewport(320.), start);
        let drawn = land(&mut pictures, Art::OneSl, before);
        let resizing = start + Duration::from_millis(10);
        let borrowed = pictures.lookup(after, viewport(330.), resizing);
        assert!(matches!(
            &borrowed,
            Need::Draw(Lookup { image, settles_at: Some(at) })
                if Arc::ptr_eq(image, &drawn) && *at == resizing + SETTLE
        ));
        let settled = pictures.lookup(after, viewport(330.), resizing + SETTLE);
        assert!(matches!(
            &settled,
            Need::Borrow(Lookup { image, settles_at: None }) if Arc::ptr_eq(image, &drawn)
        ));
        assert_eq!(pictures.len(), 1, "the frame rasterises nothing");
    }

    /// A page opening or a scale-factor change needs a new size of a cached drawing: the frame
    /// borrows the nearest raster and the new size rasterises in the background.
    #[rstest]
    #[case::page(key(Art::Five, 120., 2.))]
    #[case::scale(key(Art::Five, 200., 1.))]
    fn a_new_size_borrows_while_it_rasterises(#[case] wanted: RasterKey) {
        let (mut pictures, now) = (Pictures::default(), Instant::now());
        let shown = key(Art::Five, 200., 2.);
        pictures.lookup(shown, viewport(320.), now);
        let drawn = land(&mut pictures, Art::Five, shown);
        let need = pictures.lookup(wanted, viewport(320.), now);
        assert!(matches!(
            &need,
            Need::Borrow(Lookup { image, settles_at: None }) if Arc::ptr_eq(image, &drawn)
        ));
        assert_eq!(pictures.len(), 1);
    }

    /// A prepared raster the frame needed before it landed was made by the frame too; the late
    /// one is dropped, and the frame's stays the one drawn.
    #[test]
    fn a_late_background_raster_is_not_kept_twice() {
        let (mut pictures, now) = (Pictures::default(), Instant::now());
        let shown = key(Art::Sub, 120., 2.);
        assert!(matches!(
            pictures.lookup(shown, viewport(320.), now),
            Need::Rasterise
        ));
        let drawn = land(&mut pictures, Art::Sub, shown);
        land(&mut pictures, Art::Sub, shown);
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures.bytes(), 240 * 240 * 4);
        assert!(matches!(
            pictures.lookup(shown, viewport(320.), now),
            Need::Draw(Lookup { image, .. }) if Arc::ptr_eq(&image, &drawn)
        ));
    }

    /// Draws the Play:1 at `count` sizes, each in a frame of its own or all in one.
    fn filled(count: u16, frames: bool) -> (Pictures, Vec<RasterKey>) {
        let (mut pictures, now) = (Pictures::default(), Instant::now());
        let keys: Vec<RasterKey> = (1..=count)
            .map(|i| key(Art::Play1, f32::from(i) * 8., 1.))
            .collect();
        for &raster in &keys {
            pictures.lookup(raster, viewport(320.), now);
            land(&mut pictures, Art::Play1, raster);
            if frames {
                pictures.end_frame();
            }
        }
        pictures.end_frame();
        (pictures, keys)
    }

    #[test]
    fn keeps_the_sixteen_most_recently_drawn() {
        let (pictures, keys) = filled(20, true);
        assert_eq!(pictures.len(), MAX_RASTERS);
        for dropped in &keys[..4] {
            assert!(!pictures.holds(*dropped), "{dropped:?} should be dropped");
        }
    }

    /// Rasters one frame drew are all on screen; dropping one would re-rasterise it in the next
    /// frame, so the caps give way.
    #[test]
    fn never_drops_a_raster_in_use() {
        let (pictures, _) = filled(20, false);
        assert_eq!(pictures.len(), 20);
    }

    /// Display-sized rasters of four drawings, shown one after another: the fourth takes the
    /// cache past `MAX_BYTES`, so the first, drawn longest ago, goes.
    #[test]
    fn keeps_within_the_byte_budget() {
        let (mut pictures, now) = (Pictures::default(), Instant::now());
        let shown = [Art::Playbar, Art::FivePair, Art::OneSl, Art::Five]
            .map(|art| (art, key(art, 224., 2.)));
        for picture in shown {
            frame(&mut pictures, 380., now, &[picture]);
        }
        assert!(!pictures.holds(shown[0].1));
        assert_eq!(pictures.len(), 3);
        assert!(pictures.bytes() <= MAX_BYTES, "{} bytes", pictures.bytes());
    }

    /// A resize from 300 to 380 wide in settled steps, drawing the main screen's display and
    /// three tray pictures (sizes from the shots at 2x): the sizes passed through come to 4.8 MB,
    /// but the cache never holds more than `MAX_BYTES`, nor drops a picture on screen.
    #[test]
    fn a_resize_session_stays_within_the_byte_budget() {
        let (mut pictures, start) = (Pictures::default(), Instant::now());
        let steps = [
            (300., [200., 80., 56., 80.]),
            (320., [184., 88., 64., 88.]),
            (340., [200., 96., 80., 96.]),
            (360., [216., 104., 96., 104.]),
            (380., [224., 112., 104., 112.]),
        ];
        let arts = [Art::Playbar, Art::FivePair, Art::OneSl, Art::Playbar];
        let mut made: Vec<RasterKey> = Vec::new();
        for (step, (width, squares)) in (0u64..).zip(steps) {
            let shown: Vec<(Art, RasterKey)> = arts
                .into_iter()
                .zip(squares)
                .map(|(art, square)| (art, key(art, square, 2.)))
                .collect();
            let resized = start + Duration::from_secs(2 * step);
            frame(&mut pictures, width, resized, &shown);
            frame(&mut pictures, width, resized + SETTLE, &shown);
            frame(&mut pictures, width, resized + SETTLE, &shown);
            assert!(pictures.bytes() <= MAX_BYTES, "{} bytes", pictures.bytes());
            for &(_, raster) in &shown {
                assert!(pictures.holds(raster), "{raster:?} is on screen");
                if !made.contains(&raster) {
                    made.push(raster);
                }
            }
        }
        let made_bytes: usize = made
            .iter()
            .map(|raster| 4 * (raster.px as usize).pow(2))
            .sum();
        assert!(
            made_bytes > MAX_BYTES,
            "the session must outgrow the budget"
        );
    }

    #[rstest]
    #[case::silent(Pool::Glow, 0, 0.35)]
    #[case::forty(Pool::Glow, 40, 0.61)]
    #[case::full(Pool::Glow, 100, 1.)]
    #[case::over(Pool::Glow, 140, 1.)]
    #[case::muted(Pool::Muted, 40, 0.7)]
    #[case::none(Pool::None, 40, 0.)]
    fn pool_strength_follows_the_volume(
        #[case] pool: Pool,
        #[case] volume: u8,
        #[case] expected: f32,
    ) {
        assert!((glow_strength(pool, volume) - expected).abs() < 1e-6);
    }

    #[rstest]
    #[case::playing(Some(PictureState::Playing { volume: 40 }), 1.)]
    #[case::paused(Some(PictureState::Paused), 0.70)]
    #[case::offline(Some(PictureState::Offline), 0.36)]
    #[case::plain(None, 1.)]
    fn steps_back_by_state(#[case] state: Option<PictureState>, #[case] expected: f32) {
        assert!((image_opacity(state) - expected).abs() < 1e-6);
    }
}
