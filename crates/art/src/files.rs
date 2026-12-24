use crate::{Art, ArtBounds, ArtFile};

impl Art {
    #[must_use]
    pub const fn file(self) -> &'static ArtFile {
        macro_rules! files {
            ($($art:ident => $name:literal, $bounds:expr;)*) => {
                match self {
                    $(Self::$art => {
                        const FILE: ArtFile = ArtFile {
                            svg: include_bytes!(concat!("../assets/", $name, ".svg")),
                            small_svg: include_bytes!(concat!("../assets/", $name, "-small.svg")),
                            bounds: $bounds,
                        };
                        &FILE
                    })*
                }
            };
        }
        files! {
            Five => "five", ArtBounds::new(16.0, 34.1, 144.0, 121.9);
            FivePair => "five-pair", ArtBounds::new(8.0, 49.4, 152.0, 106.6);
            OneSl => "one-sl", ArtBounds::new(42.6, 26.0, 117.4, 130.0);
            OneSlPair => "one-sl-pair", ArtBounds::new(9.8, 28.0, 150.2, 128.0);
            Play1 => "play1", ArtBounds::new(44.5, 26.0, 115.5, 130.0);
            Play1Pair => "play1-pair", ArtBounds::new(12.7, 28.0, 147.3, 128.0);
            Playbar => "playbar", ArtBounds::new(9.0, 49.4, 151.0, 106.6);
            Sub => "sub", ArtBounds::new(33.1, 28.0, 126.9, 128.0);
            Generic => "generic", ArtBounds::new(48.8, 28.0, 111.2, 128.0);
            GenericPair => "generic-pair", ArtBounds::new(17.8, 28.0, 142.2, 128.0);
        }
    }
}
