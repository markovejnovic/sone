//! dial prints no middle dot (U+00B7): not between a title and its artist, not in a message, not
//! in a label (design.md 6.3). This holds every source file in the workspace to it, escapes
//! included, so one cannot come back in a string.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Every `.rs` file under `dir`, recursively.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_source_holds_a_middle_dot() {
    let dot = char::from_u32(0xB7).expect("U+00B7 is a char");
    let escape = format!("\\u{{{}}}", "b7");
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    sources(&crates, &mut files);
    let found: Vec<String> = files
        .iter()
        .filter_map(|path| {
            let text = fs::read_to_string(path).ok()?;
            (text.contains(dot) || text.to_lowercase().contains(&escape))
                .then(|| path.display().to_string())
        })
        .collect();
    assert!(!files.is_empty(), "no sources under {}", crates.display());
    assert!(found.is_empty(), "middle dots in {found:?}");
}
