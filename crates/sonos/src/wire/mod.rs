//! The Sonos wire formats: HTTP, SOAP envelopes and faults, GENA bodies, topology, DIDL and
//! device descriptions. Pure parsing and building; the only I/O is [`http::send`] and
//! [`http::read_request`].
//!
//! Every parser returns a typed error or skips the bad element with a `warn!`; nothing here
//! panics on input.

pub mod actions;
pub mod description;
pub mod didl;
pub mod http;
pub mod lastchange;
pub mod services;
pub mod soap;
pub mod topology;
pub mod values;
pub mod xml;

#[cfg(test)]
pub mod tests {
    //! The captures in `tests/fixtures/`, shared by the parser tests.

    use std::path::PathBuf;

    fn path(relative: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(relative)
    }

    pub fn fixture_text(relative: &str) -> String {
        std::fs::read_to_string(path(relative)).unwrap()
    }

    /// The body of `gena/<number>.txt`: a `# from` line, the headers, a blank line, the body.
    pub fn notify_body(number: &str) -> String {
        let raw = fixture_text(&format!("gena/{number}.txt"));
        raw.split_once("\n\n")
            .map(|(_, body)| body.to_owned())
            .unwrap()
    }

    /// `(status, body)` of one read in `reads.json`.
    pub fn read_json_response(player: &str, read: &str) -> (u16, String) {
        let reads: serde_json::Value = serde_json::from_str(&fixture_text("reads.json")).unwrap();
        let entry = &reads[player][read];
        let status = u16::try_from(entry[0].as_u64().unwrap()).unwrap();
        (status, entry[1].as_str().unwrap().to_owned())
    }
}
