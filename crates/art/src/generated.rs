use crate::ArtFile;

pub static ART: &[ArtFile] = &[
    ArtFile {
        stem: "five",
        svg: include_bytes!("../assets/five.svg"),
        small_svg: include_bytes!("../assets/five-small.svg"),
        bounds: [16.0, 34.1, 144.0, 121.9],
        floor: [80.0, 109.2, 52.4, 8.9],
    },
    ArtFile {
        stem: "five-pair",
        svg: include_bytes!("../assets/five-pair.svg"),
        small_svg: include_bytes!("../assets/five-pair-small.svg"),
        bounds: [8.0, 49.4, 152.0, 106.6],
        floor: [80.0, 95.1, 65.7, 9.5],
    },
    ArtFile {
        stem: "one-sl",
        svg: include_bytes!("../assets/one-sl.svg"),
        small_svg: include_bytes!("../assets/one-sl-small.svg"),
        bounds: [42.6, 26.0, 117.4, 130.0],
        floor: [80.0, 119.3, 31.7, 7.8],
    },
    ArtFile {
        stem: "play1",
        svg: include_bytes!("../assets/play1.svg"),
        small_svg: include_bytes!("../assets/play1-small.svg"),
        bounds: [44.5, 26.0, 115.5, 130.0],
        floor: [80.0, 120.5, 30.9, 7.6],
    },
    ArtFile {
        stem: "playbar",
        svg: include_bytes!("../assets/playbar.svg"),
        small_svg: include_bytes!("../assets/playbar-small.svg"),
        bounds: [9.0, 49.4, 151.0, 106.6],
        floor: [80.0, 84.6, 65.8, 20.5],
    },
    ArtFile {
        stem: "sub",
        svg: include_bytes!("../assets/sub.svg"),
        small_svg: include_bytes!("../assets/sub-small.svg"),
        bounds: [33.1, 28.0, 126.9, 128.0],
        floor: [80.0, 117.5, 40.5, 9.1],
    },
    ArtFile {
        stem: "generic",
        svg: include_bytes!("../assets/generic.svg"),
        small_svg: include_bytes!("../assets/generic-small.svg"),
        bounds: [48.8, 28.0, 111.2, 128.0],
        floor: [80.0, 118.6, 29.7, 7.3],
    },
    ArtFile {
        stem: "one-sl-pair",
        svg: include_bytes!("../assets/one-sl-pair.svg"),
        small_svg: include_bytes!("../assets/one-sl-pair-small.svg"),
        bounds: [9.8, 28.0, 150.2, 128.0],
        floor: [80.0, 114.0, 65.2, 11.5],
    },
    ArtFile {
        stem: "play1-pair",
        svg: include_bytes!("../assets/play1-pair.svg"),
        small_svg: include_bytes!("../assets/play1-pair-small.svg"),
        bounds: [12.7, 28.0, 147.3, 128.0],
        floor: [80.0, 115.1, 63.3, 11.2],
    },
    ArtFile {
        stem: "generic-pair",
        svg: include_bytes!("../assets/generic-pair.svg"),
        small_svg: include_bytes!("../assets/generic-pair-small.svg"),
        bounds: [17.8, 28.0, 142.2, 128.0],
        floor: [80.0, 115.2, 60.9, 11.0],
    },
];
