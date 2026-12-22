//! A player's `/xml/device_description.xml`: its model and firmware.

use crate::model::{Model, PlayerId};

pub const PATH: &str = "/xml/device_description.xml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub id: PlayerId,
    pub model: Model,
    pub software: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DescriptionError {
    #[error("unparsable device description: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("no <device> in the device description")]
    NoDevice,
    #[error("the device description's UDN is not a player id: {0}")]
    Udn(#[from] crate::model::InvalidPlayerId),
}

/// Read the root device's `UDN`, `modelNumber`, `displayName` and `softwareVersion`.
pub fn parse(xml: &str) -> Result<Description, DescriptionError> {
    let doc = roxmltree::Document::parse(xml)?;
    let device =
        super::xml::child(doc.root_element(), "device").ok_or(DescriptionError::NoDevice)?;
    let field = |name| {
        super::xml::child(device, name)
            .and_then(super::xml::text)
            .unwrap_or_default()
    };
    let udn = field("UDN");
    let id = PlayerId::new(udn.strip_prefix("uuid:").unwrap_or(udn))?;
    Ok(Description {
        id,
        model: Model::from_description(field("modelNumber"), field("displayName")),
        software: field("softwareVersion").to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::wire::tests::fixture_text;

    #[rstest]
    #[case::playbar("dd_11.xml", "RINCON_02AABBCC311101400", Model::Playbar, "86.12-00001")]
    #[case::play1_right_rear("dd_12.xml", "RINCON_02AABBCC321201400", Model::Play1, "86.12-00001")]
    #[case::one_sl("dd_13.xml", "RINCON_02AABBCC211301400", Model::OneSl, "98.1-00002")]
    #[case::sub("dd_14.xml", "RINCON_02AABBCC131401400", Model::Sub, "86.12-00001")]
    #[case::five_left("dd_15.xml", "RINCON_02AABBCC111501400", Model::Five, "98.1-00002")]
    #[case::five_right("dd_16.xml", "RINCON_02AABBCC121601400", Model::Five, "98.1-00002")]
    #[case::play1_left_rear("dd_17.xml", "RINCON_02AABBCC331701400", Model::Play1, "86.12-00001")]
    fn descriptions_name_the_model(
        #[case] file: &str,
        #[case] id: &str,
        #[case] model: Model,
        #[case] software: &str,
    ) {
        let description = parse(&fixture_text(&format!("device_description/{file}"))).unwrap();
        assert_eq!(
            description,
            Description {
                id: PlayerId::new(id).unwrap(),
                model,
                software: software.to_owned()
            }
        );
    }

    #[test]
    fn an_unknown_model_keeps_its_names() {
        let xml = "<root><device><UDN>uuid:RINCON_A1</UDN><modelNumber>S38</modelNumber><displayName>Era 100</displayName></device></root>";
        assert_eq!(
            parse(xml).unwrap().model,
            Model::Other {
                number: "S38".into(),
                name: "Era 100".into()
            }
        );
    }

    #[rstest]
    #[case::not_xml("<root")]
    #[case::no_device("<root/>")]
    #[case::bad_udn("<root><device><UDN>uuid:nope</UDN></device></root>")]
    fn malformed_descriptions_are_errors(#[case] xml: &str) {
        assert!(parse(xml).is_err());
    }
}
