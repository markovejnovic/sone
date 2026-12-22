//! DIDL-Lite track metadata, read by local tag name since it mixes `dc:`, `upnp:` and `r:`.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Didl {
    pub title: Option<String>,
    pub creator: Option<String>,
    pub album: Option<String>,
    pub class: Option<String>,
    /// `r:streamContent`: what a radio station is playing.
    pub stream_content: Option<String>,
}

/// Parse a DIDL-Lite document. `NOT_IMPLEMENTED` and the empty string carry no metadata.
pub fn parse(xml: &str) -> Result<Option<Didl>, roxmltree::Error> {
    let xml = xml.trim();
    if xml.is_empty() || xml == "NOT_IMPLEMENTED" {
        return Ok(None);
    }
    let doc = roxmltree::Document::parse(xml)?;
    let text_of = |name: &str| {
        super::xml::descendant(doc.root(), name)
            .and_then(super::xml::text)
            .map(str::to_owned)
    };
    Ok(Some(Didl {
        title: text_of("title"),
        creator: text_of("creator"),
        album: text_of("album"),
        class: text_of("class"),
        stream_content: text_of("streamContent"),
    }))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::wire::lastchange;
    use crate::wire::tests::{notify_body, read_json_response};

    /// The third level of decoding: the DIDL inside an attribute inside `LastChange`.
    #[rstest]
    #[case::gallery_track(
        "010",
        "CurrentTrackMetaData",
        Some("Audio Component"),
        Some("object.item")
    )]
    #[case::gallery_source(
        "010",
        "AVTransportURIMetaData",
        Some("Line-In"),
        Some("object.item.audioItem.linein")
    )]
    #[case::library_source(
        "008",
        "AVTransportURIMetaData",
        Some("Spotify"),
        Some("object.item.audioItem.linein")
    )]
    #[case::library_blank_title("008", "CurrentTrackMetaData", None, Some("object.item"))]
    #[case::tv_title_is_the_player(
        "002",
        "AVTransportURIMetaData",
        Some("RINCON_02AABBCC311101400"),
        Some("object.item.audioItem.linein.homeTheater")
    )]
    fn decodes_event_metadata(
        #[case] capture: &str,
        #[case] variable: &str,
        #[case] title: Option<&str>,
        #[case] class: Option<&str>,
    ) {
        let vars = lastchange::parse_last_change(&notify_body(capture)).unwrap();
        let value = &vars.iter().find(|var| var.name == variable).unwrap().val;
        let didl = parse(value).unwrap().unwrap();
        assert_eq!(
            (didl.title.as_deref(), didl.class.as_deref()),
            (title, class)
        );
    }

    #[test]
    fn decodes_soap_metadata() {
        let (_, body) =
            read_json_response("Gallery(.15 Five L, coord)", "AVTransport.GetMediaInfo");
        let args = crate::wire::soap::parse_response(200, &body, "GetMediaInfo").unwrap();
        let didl = parse(args.get("CurrentURIMetaData").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(didl.title.as_deref(), Some("Line-In"));
    }

    #[rstest]
    #[case::empty("")]
    #[case::not_implemented("NOT_IMPLEMENTED")]
    fn no_metadata(#[case] xml: &str) {
        assert_eq!(parse(xml), Ok(None));
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse("<DIDL-Lite><item>").is_err());
    }
}
