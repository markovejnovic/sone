use gpui::{Hsla, Pixels, Styled as _, Svg, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Prev,
    Next,
    Minus,
    Plus,
    Speaker,
    SpeakerMute,
    Moon,
    Speech,
    Surround,
    Loudness,
    Sub,
    Link,
    Retry,
    Tv,
    Equalizer,
    EqualizerTracks,
    EqualizerCaps,
    Spotify,
}

impl Icon {
    pub const ALL: [Self; 21] = [
        Self::Play,
        Self::Pause,
        Self::Stop,
        Self::Prev,
        Self::Next,
        Self::Minus,
        Self::Plus,
        Self::Speaker,
        Self::SpeakerMute,
        Self::Moon,
        Self::Speech,
        Self::Surround,
        Self::Loudness,
        Self::Sub,
        Self::Link,
        Self::Retry,
        Self::Tv,
        Self::Equalizer,
        Self::EqualizerTracks,
        Self::EqualizerCaps,
        Self::Spotify,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.file().0
    }

    #[must_use]
    pub const fn svg(self) -> &'static [u8] {
        self.file().1
    }

    const fn file(self) -> (&'static str, &'static [u8]) {
        macro_rules! files {
            ($($variant:ident => $name:literal,)*) => {
                match self {
                    $(Self::$variant => (
                        $name,
                        include_bytes!(concat!("../assets/icons/", $name, ".svg")),
                    ),)*
                }
            };
        }
        files! {
            Play => "play",
            Pause => "pause",
            Stop => "stop",
            Prev => "prev",
            Next => "next",
            Minus => "minus",
            Plus => "plus",
            Speaker => "speaker",
            SpeakerMute => "speaker-mute",
            Moon => "moon",
            Speech => "speech",
            Surround => "surround",
            Loudness => "loudness",
            Sub => "sub",
            Link => "link",
            Retry => "retry",
            Tv => "tv",
            Equalizer => "equalizer",
            EqualizerTracks => "equalizer-tracks",
            EqualizerCaps => "equalizer-caps",
            Spotify => "spotify",
        }
    }
}

#[must_use]
pub fn icon(icon: Icon, size: Pixels, colour: Hsla) -> Svg {
    svg()
        .data(icon.svg())
        .flex_none()
        .size(size)
        .text_color(colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_24_unit_svg() {
        for icon in Icon::ALL {
            let text = std::str::from_utf8(icon.svg()).expect("icons are UTF-8");
            assert!(
                text.starts_with("<svg") && text.contains(r#"viewBox="0 0 24 24""#),
                "{} is not a 24-unit SVG",
                icon.name()
            );
            assert!(!text.contains("<text"), "{} has <text>", icon.name());
            assert!(
                !text.contains("currentColor"),
                "{} relies on currentColor, which svg() ignores",
                icon.name()
            );
        }
    }

    #[test]
    fn asset_folder_matches_the_set() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons");
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .expect("the icon folder exists")
            .map(|entry| {
                entry
                    .expect("readable entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        files.sort();
        let mut names: Vec<String> = Icon::ALL
            .iter()
            .map(|i| format!("{}.svg", i.name()))
            .collect();
        names.sort();
        assert_eq!(files, names);
    }
}
