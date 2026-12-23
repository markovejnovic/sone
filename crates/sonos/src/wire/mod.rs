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

    use std::path::PathBuf;

    fn path(relative: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(relative)
    }

    pub fn fixture_text(relative: &str) -> String {
        std::fs::read_to_string(path(relative)).unwrap()
    }

    pub fn notify_body(number: &str) -> String {
        let raw = fixture_text(&format!("gena/{number}.txt"));
        raw.split_once("\n\n")
            .map(|(_, body)| body.to_owned())
            .unwrap()
    }

    pub fn read_json_response(player: &str, read: &str) -> (u16, String) {
        let reads: serde_json::Value = serde_json::from_str(&fixture_text("reads.json")).unwrap();
        let entry = &reads[player][read];
        let status = u16::try_from(entry[0].as_u64().unwrap()).unwrap();
        (status, entry[1].as_str().unwrap().to_owned())
    }
}
