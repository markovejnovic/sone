use gpui::{Hsla, Pixels, Styled as _, Svg, svg};
use strum::{IntoStaticStr, VariantArray};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr, VariantArray)]
#[strum(serialize_all = "kebab-case", const_into_str)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Prev,
    Next,
    Minus,
    Plus,
    Close,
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
    Power,
    Settings,
    SettingsClose,
    Privacy,
    Back,
    MenuBar,
    Equalizer,
    EqualizerTracks,
    EqualizerCaps,
    Spotify,
    Github,
}

impl Icon {
    #[must_use]
    pub const fn svg(self) -> &'static [u8] {
        macro_rules! files {
            ($($variant:ident => $name:literal,)*) => {
                match self {
                    $(Self::$variant => {
                        include_bytes!(concat!("../assets/icons/", $name, ".svg"))
                    })*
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
            Close => "close",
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
            Power => "power",
            Settings => "settings",
            SettingsClose => "settings-close",
            Privacy => "privacy",
            Back => "back",
            MenuBar => "menu-bar",
            Equalizer => "equalizer",
            EqualizerTracks => "equalizer-tracks",
            EqualizerCaps => "equalizer-caps",
            Spotify => "spotify",
            Github => "github",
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
    use rstest::rstest;

    use super::*;

    #[rstest]
    fn every_icon_is_a_24_unit_svg() {
        for icon in Icon::VARIANTS {
            let text = std::str::from_utf8(icon.svg()).expect("icons are UTF-8");
            assert!(
                text.starts_with("<svg") && text.contains(r#"viewBox="0 0 24 24""#),
                "{} is not a 24-unit SVG",
                icon.into_str()
            );
            assert!(!text.contains("<text"), "{} has <text>", icon.into_str());
            assert!(
                !text.contains("currentColor"),
                "{} relies on currentColor, which svg() ignores",
                icon.into_str()
            );
        }
    }

    #[rstest]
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
        let mut names: Vec<String> = Icon::VARIANTS
            .iter()
            .map(|i| format!("{}.svg", i.into_str()))
            .collect();
        names.sort();
        assert_eq!(files, names);
    }
}
