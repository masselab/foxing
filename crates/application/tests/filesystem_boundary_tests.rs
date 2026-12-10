use std::path::{Path, PathBuf};

const FILESYSTEM_MODULE: &str = "fs";

fn rust_sources_under(directory: &Path) -> Vec<PathBuf> {
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources.extend(rust_sources_under(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            sources.push(path);
        }
    }
    sources
}

fn names_the_filesystem_module(line: &str) -> bool {
    line.split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .any(|identifier| identifier == FILESYSTEM_MODULE)
}

#[test]
fn the_filesystem_module_check_catches_every_import_form() {
    for line in [
        "tokio::fs::read(path)",
        "std::fs::File::open(path)",
        "use std::{fs, io};",
        "use tokio::fs;",
        "fs::write(path, data)",
    ] {
        assert!(names_the_filesystem_module(line), "{line}");
    }
    for line in [
        "let offsets = Vec::new();",
        "use std::sync::Arc;",
        "file_storage.open_file(path)",
    ] {
        assert!(!names_the_filesystem_module(line), "{line}");
    }
}

#[test]
fn the_application_layer_reaches_files_only_through_the_storage_port() {
    let source_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let sources = rust_sources_under(&source_root);
    assert!(
        !sources.is_empty(),
        "no sources found under {}",
        source_root.display()
    );

    let violations: Vec<String> = sources
        .iter()
        .flat_map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            text.lines()
                .enumerate()
                .filter(|(_, line)| names_the_filesystem_module(line))
                .map(|(index, line)| format!("{}:{}: {}", path.display(), index + 1, line.trim()))
                .collect::<Vec<_>>()
        })
        .collect();

    assert!(
        violations.is_empty(),
        "filesystem access outside the storage port:\n{}",
        violations.join("\n")
    );
}
