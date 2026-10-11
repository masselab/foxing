use domain::PluginInstaller;
use infrastructure::plugins::FsPluginInstaller;
use std::io::{Cursor, Write};
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn create_valid_plugin_zip(id: &str, in_subfolder: bool) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut buf));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

        let manifest_json = format!(
            r#"{{
                "id": "{id}",
                "name": "Custom Test Plugin",
                "version": "1.0.0",
                "description": "A custom test plugin",
                "author": "Tester",
                "type": "preprocessor",
                "formats": ["epub"],
                "entrypoint": "main.sh"
            }}"#
        );

        let prefix = if in_subfolder {
            format!("{id}/")
        } else {
            String::new()
        };

        writer
            .start_file(format!("{prefix}plugin.json"), options)
            .unwrap();
        writer.write_all(manifest_json.as_bytes()).unwrap();

        writer
            .start_file(format!("{prefix}main.sh"), options)
            .unwrap();
        writer
            .write_all(b"#!/bin/sh\necho UNTOUCHED\nexit 0\n")
            .unwrap();

        writer.finish().unwrap();
    }
    buf
}

#[tokio::test]
async fn test_install_valid_plugin_archive() {
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());

    let zip_bytes = create_valid_plugin_zip("custom_one", false);
    let plugin = installer.install_from_archive(zip_bytes.clone()).await.unwrap();

    assert_eq!(plugin.id(), "custom_one");
    assert_eq!(plugin.metadata().name, "Custom Test Plugin");
    assert!(dir.path().join("custom_one/plugin.json").is_file());
    assert!(dir.path().join("custom_one/main.sh").is_file());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::metadata(dir.path().join("custom_one/main.sh"))
            .unwrap()
            .permissions();
        assert_eq!(perms.mode() & 0o111, 0o111);
    }
}

#[tokio::test]
async fn test_install_valid_plugin_in_subfolder() {
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());

    let zip_bytes = create_valid_plugin_zip("custom_nested", true);
    let plugin = installer.install_from_archive(zip_bytes.clone()).await.unwrap();

    assert_eq!(plugin.id(), "custom_nested");
    assert!(dir.path().join("custom_nested/plugin.json").is_file());
    assert!(dir.path().join("custom_nested/main.sh").is_file());
}

#[tokio::test]
async fn test_install_empty_archive_fails() {
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());
    let err = installer.install_from_archive(Vec::new()).await;
    assert!(err.is_err());
}

#[tokio::test]
async fn test_install_zip_slip_rejected() {
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());

    let mut buf = Vec::new();
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut buf));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file("../evil.sh", options).unwrap();
        writer.write_all(b"malicious").unwrap();
        writer.finish().unwrap();
    }

    let err = installer.install_from_archive(buf.clone()).await;
    assert!(err.is_err());
}

#[tokio::test]
async fn test_install_cannot_overwrite_builtin() {
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());

    let zip_bytes = create_valid_plugin_zip("builtin", false);
    let err = installer.install_from_archive(zip_bytes.clone()).await;
    assert!(err.is_err());
}

#[tokio::test]
async fn test_uninstall_plugin_lifecycle() {
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());

    let zip_bytes = create_valid_plugin_zip("custom_to_delete", false);
    installer.install_from_archive(zip_bytes.clone()).await.unwrap();
    assert!(dir.path().join("custom_to_delete").is_dir());

    installer.uninstall_plugin("custom_to_delete").await.unwrap();
    assert!(!dir.path().join("custom_to_delete").exists());

    let builtin_err = installer.uninstall_plugin("builtin").await;
    assert!(builtin_err.is_err());
}

#[tokio::test]
async fn archive_extraction_is_handed_off_instead_of_running_on_the_async_worker() {
    use futures_util::FutureExt;
    let dir = tempdir().unwrap();
    let installer = FsPluginInstaller::new(dir.path());

    assert!(installer.install_from_archive(Vec::new()).now_or_never().is_none());
    assert!(installer.uninstall_plugin("absent_plugin").now_or_never().is_none());
}
