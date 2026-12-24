use std::net::SocketAddrV4;

use ureq::http::StatusCode;

use super::actions::Action;
use super::http::{self, HttpError, Method, Timeouts};
use super::xml;
use crate::command::UpnpCode;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args(Vec<(String, String)>);

impl Args {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SoapError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("{status}, UPnP error {code:?}")]
    Fault {
        status: StatusCode,
        code: Option<UpnpCode>,
    },
    #[error("unparsable SOAP body: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("no <{action}Response> in the body")]
    NoResponse { action: &'static str },
}

pub fn envelope(action: &Action) -> String {
    let urn = action.service.urn();
    let name = action.name;
    let args = action
        .args
        .iter()
        .map(|(arg, value)| {
            format!(
                "<{arg}>{}</{arg}>",
                quick_xml::escape::escape(value.as_str())
            )
        })
        .collect::<Vec<_>>()
        .concat();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{name} xmlns:u="{urn}">{args}</u:{name}></s:Body></s:Envelope>"#
    )
}

pub fn call(addr: SocketAddrV4, action: &Action, timeouts: Timeouts) -> Result<Args, SoapError> {
    let soap_action = format!("\"{}#{}\"", action.service.urn(), action.name);
    let response = http::send(
        addr,
        http::Request {
            method: Method::Post,
            path: action.service.control_path(),
            headers: &[
                ("CONTENT-TYPE", "text/xml; charset=\"utf-8\""),
                ("SOAPACTION", &soap_action),
            ],
            body: &envelope(action),
        },
        timeouts,
    )?;
    parse_response(response.status, &response.body, action.name)
}

pub fn parse_response(
    status: StatusCode,
    body: &str,
    action: &'static str,
) -> Result<Args, SoapError> {
    if status != StatusCode::OK {
        return Err(SoapError::Fault {
            status,
            code: fault_code(body),
        });
    }
    let doc = roxmltree::Document::parse(body)?;
    let response_name = format!("{action}Response");
    let response = doc
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == response_name)
        .ok_or(SoapError::NoResponse { action })?;
    Ok(Args(
        response
            .children()
            .filter(roxmltree::Node::is_element)
            .map(|node| {
                (
                    node.tag_name().name().to_owned(),
                    node.text().unwrap_or_default().to_owned(),
                )
            })
            .collect(),
    ))
}

fn fault_code(body: &str) -> Option<UpnpCode> {
    let doc = roxmltree::Document::parse(body).ok()?;
    xml::descendant(doc.root(), "errorCode")
        .and_then(xml::text)
        .and_then(|code| code.parse().ok())
        .map(UpnpCode)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::Volume;
    use crate::wire::actions::{self, Access, Channel};
    use crate::wire::services::Service;
    use crate::wire::tests::read_json_response;

    #[rstest]
    fn markup_in_an_argument_reaches_the_player_as_text() {
        let value = "x-rincon:RINCON_1 <&> \"q\" 'r'";
        let envelope = envelope(&Action {
            service: Service::AvTransport,
            access: Access::Write,
            name: "SetAVTransportURI",
            args: vec![("CurrentURI", value.to_owned())],
        });
        let doc = roxmltree::Document::parse(&envelope).unwrap();
        let sent = xml::descendant(doc.root(), "CurrentURI").and_then(|node| node.text());
        assert_eq!(sent, Some(value));
    }

    #[rstest]
    fn get_volume_envelope_matches_the_capture() {
        assert_eq!(
            envelope(&actions::get_volume(Channel::Master)),
            r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:GetVolume xmlns:u="urn:schemas-upnp-org:service:RenderingControl:1"><InstanceID>0</InstanceID><Channel>Master</Channel></u:GetVolume></s:Body></s:Envelope>"#
        );
    }

    #[rstest]
    fn set_volume_writes_arguments_in_scpd_order() {
        let body = envelope(&actions::set_volume(
            Channel::Lf,
            Volume::try_new(90).unwrap(),
        ));
        assert!(body.contains(
            "<InstanceID>0</InstanceID><Channel>LF</Channel><DesiredVolume>90</DesiredVolume>"
        ));
    }

    #[rstest]
    #[case::studio_loft_volume(
        "StudioLoft(.11 Playbar)",
        "RenderingControl.GetVolume(Master)",
        "GetVolume",
        "CurrentVolume",
        "32"
    )]
    #[case::gallery_volume(
        "Gallery(.15 Five L, coord)",
        "RenderingControl.GetVolume(Master)",
        "GetVolume",
        "CurrentVolume",
        "24"
    )]
    #[case::library_volume(
        "Library(.13 One SL)",
        "RenderingControl.GetVolume(Master)",
        "GetVolume",
        "CurrentVolume",
        "18"
    )]
    #[case::library_loudness(
        "Library(.13 One SL)",
        "RenderingControl.GetLoudness(Master)",
        "GetLoudness",
        "CurrentLoudness",
        "1"
    )]
    #[case::night_mode(
        "StudioLoft(.11 Playbar)",
        "RenderingControl.GetEQ(NightMode)",
        "GetEQ",
        "CurrentValue",
        "0"
    )]
    #[case::surround_on(
        "StudioLoft(.11 Playbar)",
        "RenderingControl.GetEQ(SurroundEnable)",
        "GetEQ",
        "CurrentValue",
        "1"
    )]
    #[case::tv_actions(
        "StudioLoft(.11 Playbar)",
        "AVTransport.GetCurrentTransportActions",
        "GetCurrentTransportActions",
        "Actions",
        "Set, Play"
    )]
    #[case::paused(
        "Library(.13 One SL)",
        "AVTransport.GetTransportInfo",
        "GetTransportInfo",
        "CurrentTransportState",
        "PAUSED_PLAYBACK"
    )]
    #[case::no_sleep_timer(
        "Library(.13 One SL)",
        "AVTransport.GetRemainingSleepTimerDuration",
        "GetRemainingSleepTimerDuration",
        "RemainingSleepTimerDuration",
        ""
    )]
    #[case::group_volume(
        "Gallery(.15 Five L, coord)",
        "GroupRenderingControl.GetGroupVolume",
        "GetGroupVolume",
        "CurrentVolume",
        "24"
    )]
    fn responses_parse_against_the_captures(
        #[case] player: &str,
        #[case] read: &str,
        #[case] action: &'static str,
        #[case] arg: &str,
        #[case] value: &str,
    ) {
        let (status, body) = read_json_response(player, read);
        assert_eq!(
            parse_response(status, &body, action).unwrap().get(arg),
            Some(value)
        );
    }

    #[rstest]
    #[case::no_night_mode_on_a_five(
        "Gallery(.15 Five L, coord)",
        "RenderingControl.GetEQ(NightMode)",
        500,
        Some(402)
    )]
    #[case::group_volume_on_a_member(
        "Gallery(.16 Five R, hidden)",
        "GroupRenderingControl.GetGroupVolume",
        500,
        Some(701)
    )]
    #[case::sleep_on_a_member(
        "Sub(.14)",
        "AVTransport.GetRemainingSleepTimerDuration",
        500,
        Some(800)
    )]
    #[case::bass_on_a_satellite(
        "Loft sat(.17 Play:1 LR)",
        "RenderingControl.GetBass",
        500,
        Some(803)
    )]
    #[case::no_avtransport_on_a_satellite(
        "Loft sat(.17 Play:1 LR)",
        "AVTransport.GetTransportInfo",
        500,
        None
    )]
    fn faults_carry_the_upnp_code(
        #[case] player: &str,
        #[case] read: &str,
        #[case] status: u16,
        #[case] code: Option<u16>,
    ) {
        let (captured, body) = read_json_response(player, read);
        let answer = parse_response(captured, &body, "GetX");
        assert!(
            matches!(
                &answer,
                Err(SoapError::Fault { status: found, code: named })
                    if *found == status && *named == code.map(UpnpCode)
            ),
            "{answer:?}"
        );
    }

    #[rstest]
    #[case::not_xml("<s:Envelope", "GetVolume")]
    #[case::wrong_action(
        "<a><u:GetMuteResponse><CurrentMute>0</CurrentMute></u:GetMuteResponse></a>",
        "GetVolume"
    )]
    fn bad_bodies_are_errors_not_panics(#[case] body: &str, #[case] action: &'static str) {
        assert!(parse_response(StatusCode::OK, body, action).is_err());
    }
}
