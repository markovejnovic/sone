use std::{
    fs,
    path::{Path, PathBuf},
};

use rstest::rstest;
use walkdir::WalkDir;

#[rstest]
fn no_source_holds_a_middle_dot() {
    let dot = char::from_u32(0xB7).expect("U+00B7 is a char");
    let escape = format!("\\u{{{}}}", "b7");
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let files: Vec<PathBuf> = WalkDir::new(&crates)
        .into_iter()
        .filter_map(Result::ok)
        .map(walkdir::DirEntry::into_path)
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect();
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
