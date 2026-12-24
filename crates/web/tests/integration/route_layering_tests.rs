use std::fs;
use std::path::Path;

const STORAGE_REACHES: [&str; 2] = ["file_storage", ".open_file("];

fn route_sources() -> Vec<(String, String)> {
    let routes = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/routes");
    let mut sources: Vec<(String, String)> = fs::read_dir(&routes)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .map(|path| {
            (
                path.display().to_string(),
                fs::read_to_string(&path).unwrap(),
            )
        })
        .collect();
    sources.sort();
    sources
}

#[test]
fn route_handlers_reach_stored_files_only_through_application_use_cases() {
    let sources = route_sources();
    assert!(
        sources.iter().any(|(path, _)| path.ends_with("page.rs")),
        "{sources:?}"
    );
    for (path, source) in &sources {
        for reach in STORAGE_REACHES {
            assert!(
                !source.contains(reach),
                "{path} reaches file storage directly through `{reach}`"
            );
        }
    }
}
