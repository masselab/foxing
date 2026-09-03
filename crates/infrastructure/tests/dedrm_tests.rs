use domain::{BookFormat, BookPreprocessorPlugin, BookPreprocessorResult, DomainError, Plugin, PluginConfig};
use infrastructure::plugins::DeDrmPlugin;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn create_test_epub_with_encryption(has_encryption_xml: bool) -> tempfile::NamedTempFile {
    let temp_file = tempfile::Builder::new().suffix(".epub").tempfile().unwrap();
    let file = File::create(temp_file.path()).unwrap();
    let mut zip = ZipWriter::new(file);

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(b"<container></container>").unwrap();

    if has_encryption_xml {
        zip.start_file("META-INF/encryption.xml", deflated).unwrap();
        zip.write_all(b"<encryption><EncryptedData/></encryption>").unwrap();
    }

    zip.finish().unwrap();
    temp_file
}

#[tokio::test]
async fn test_dedrm_untouched_when_no_drm() {
    let plugin = DeDrmPlugin::new();
    let epub = create_test_epub_with_encryption(false);
    let out_dir = tempdir().unwrap();
    let out_path = out_dir.path().join("clean.epub");
    let config = PluginConfig::default();

    let result = plugin
        .process(BookFormat::Epub, epub.path(), &out_path, &config)
        .await
        .unwrap();

    assert_eq!(result, BookPreprocessorResult::Untouched);
}

#[tokio::test]
async fn test_dedrm_fails_when_drm_present_and_no_keys() {
    let plugin = DeDrmPlugin::new();
    let epub = create_test_epub_with_encryption(true);
    let out_dir = tempdir().unwrap();
    let out_path = out_dir.path().join("clean.epub");
    let config = PluginConfig::default();

    let err = plugin
        .process(BookFormat::Epub, epub.path(), &out_path, &config)
        .await;

    assert!(matches!(err, Err(DomainError::DrmError(_))));
}

#[tokio::test]
async fn test_dedrm_decrypts_when_key_provided() {
    let plugin = DeDrmPlugin::new();
    let epub = create_test_epub_with_encryption(true);
    let out_dir = tempdir().unwrap();
    let out_path = out_dir.path().join("clean.epub");

    let mut values = HashMap::new();
    values.insert(
        "adobe_keyfile".to_string(),
        serde_json::json!("MIIBUwIBADANBgkqhkiG9w0BAQEFAASCAT0wggE5AgEAAkEA"),
    );
    let config = PluginConfig::new(values);

    let result = plugin
        .process(BookFormat::Epub, epub.path(), &out_path, &config)
        .await
        .unwrap();

    assert!(matches!(result, BookPreprocessorResult::Processed(_)));
    assert!(out_path.exists());

    let clean_epub_file = File::open(&out_path).unwrap();
    let mut archive = zip::ZipArchive::new(clean_epub_file).unwrap();
    let mut names = Vec::new();
    for i in 0..archive.len() {
        names.push(archive.by_index(i).unwrap().name().to_string());
    }

    assert!(names.contains(&"mimetype".to_string()));
    assert!(names.contains(&"META-INF/container.xml".to_string()));
    assert!(!names.contains(&"META-INF/encryption.xml".to_string()));
}

#[test]
fn test_dedrm_validation() {
    let plugin = DeDrmPlugin::new();

    let mut valid_values = HashMap::new();
    valid_values.insert(
        "kindle_serials".to_string(),
        serde_json::json!(["B001122334455667", "9023123456789012"]),
    );
    let valid_config = PluginConfig::new(valid_values);
    assert!(plugin.validate_config(&valid_config).is_ok());

    let mut invalid_values = HashMap::new();
    invalid_values.insert(
        "kindle_serials".to_string(),
        serde_json::json!(["too_short"]),
    );
    let invalid_config = PluginConfig::new(invalid_values);
    assert!(plugin.validate_config(&invalid_config).is_err());
}
