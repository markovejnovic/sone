mod generated;

pub use generated::ART;

#[derive(Clone, Copy, Debug)]
pub struct ArtFile {
    pub stem: &'static str,
    pub svg: &'static [u8],
    pub small_svg: &'static [u8],
    pub bounds: [f32; 4],
    pub floor: [f32; 4],
}

#[must_use]
pub fn by_stem(stem: &str) -> Option<&'static ArtFile> {
    ART.iter().find(|art| art.stem == stem)
}

pub const VIEWBOX: f32 = 160.0;

pub const SMALL_BELOW_PT: f32 = 96.0;
