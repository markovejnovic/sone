//! One-colour icons (design.md section 5.3).
//!
//! Each icon is a 24-unit SVG under `assets/icons/`, drawn in black: `svg()` keeps only the
//! alpha channel and paints it in the element's text colour, so the file's own colour never
//! shows. The path data comes from the mockup renderer's `const I`.

use gpui::{Hsla, Pixels, Styled as _, Svg, svg};

/// An icon from the set of design.md section 5.3.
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
    /// Three slider tracks with their caps: the Sound page's button on the display.
    Equalizer,
    /// [`Icon::Equalizer`]'s tracks alone, for caps drawn over them in another colour.
    EqualizerTracks,
    /// [`Icon::Equalizer`]'s caps alone.
    EqualizerCaps,
    /// Spotify's mark: three bars cut out of a disc. The now-playing line's source tag.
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

    /// The file stem under `assets/icons/` (`speaker-mute` for [`Icon::SpeakerMute`]).
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.file().0
    }

    /// The SVG file's bytes.
    #[must_use]
    pub const fn svg(self) -> &'static [u8] {
        self.file().1
    }

    /// The stem and bytes, from one table so the two cannot disagree.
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

/// `icon` as a `size`-square element in `colour`.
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

    /// Every icon is a 24-unit, text-free SVG whose file is named after it.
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

    /// The asset folder holds exactly the set, so a stray or missing file fails here.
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
