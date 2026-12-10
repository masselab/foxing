use domain::{BookFormat, BookPreprocessorResult, PluginConfig};
use infrastructure::plugins::{discover_external_plugins, PluginManifest};
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use tempfile::tempdir;

#[tokio::test]
async fn test_discover_external_plugins_empty_and_created() {
    let dir = tempdir().unwrap();
    let plugins_path = dir.path().join("non_existent_sub");
    let discovered = discover_external_plugins(&plugins_path).unwrap();
    assert!(discovered.is_empty());
    assert!(plugins_path.is_dir());
}

#[tokio::test]
async fn test_external_plugin_execution_flow() {
    let dir = tempdir().unwrap();
    let plugin_dir = dir.path().join("mock_plugin");
    fs::create_dir_all(&plugin_dir).unwrap();

    let script_path = plugin_dir.join("run.sh");
    {
        let mut script_file = File::create(&script_path).unwrap();
        writeln!(
            script_file,
            "#!/usr/bin/env bash\n\
            set -euo pipefail\n\
            FORMAT=\"$1\"\n\
            INPUT=\"$2\"\n\
            OUTPUT=\"$3\"\n\
            if [ \"$FORMAT\" = \"epub\" ]; then\n\
                echo \"MODIFIED\" > \"$OUTPUT\"\n\
                exit 0\n\
            else\n\
                echo \"UNTOUCHED\"\n\
                exit 0\n\
            fi"
        )
        .unwrap();
    }
    let mut perms = fs::metadata(&script_path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script_path, perms).unwrap();

    let manifest = PluginManifest {
        id: "mock".to_string(),
        name: "Mock Plugin".to_string(),
        version: "0.1.0".to_string(),
        description: "Test mock plugin".to_string(),
        author: "Tester".to_string(),
        r#type: "preprocessor".to_string(),
        formats: vec!["epub".to_string(), "pdf".to_string()],
        entrypoint: Some("run.sh".to_string()),
        config_schema: None,
        output_format: None,
        timeout_secs: 30,
    };

    let manifest_json = serde_json::to_string(&manifest).unwrap();
    fs::write(plugin_dir.join("plugin.json"), manifest_json).unwrap();

    let discovered = discover_external_plugins(dir.path()).unwrap();
    assert_eq!(discovered.len(), 1);
    let plugin = &discovered[0];
    assert_eq!(plugin.id(), "mock");
    assert_eq!(plugin.metadata().name, "Mock Plugin");

    let input_path = dir.path().join("input.epub");
    fs::write(&input_path, b"dummy epub content").unwrap();
    let output_path = dir.path().join("output.epub");

    let config = PluginConfig::default();
    let result = plugin
        .process(BookFormat::Epub, &input_path, &output_path, &config)
        .await
        .unwrap();

    match result {
        BookPreprocessorResult::Processed(p) => {
            assert_eq!(p, output_path);
            let content = fs::read_to_string(&output_path).unwrap();
            assert_eq!(content.trim(), "MODIFIED");
        }
        other => panic!("Expected processed result, got {other:?}"),
    }

    let pdf_output = dir.path().join("output.pdf");
    let untouched_res = plugin
        .process(BookFormat::Pdf, &input_path, &pdf_output, &config)
        .await
        .unwrap();
    assert_eq!(untouched_res, BookPreprocessorResult::Untouched);
}

#[tokio::test]
async fn external_plugin_runs_with_cleared_environment_outside_its_directory() {
    let dir = tempdir().unwrap();
    let plugin_dir = dir.path().join("probe_plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    let script_path = plugin_dir.join("run.sh");
    fs::write(&script_path, "#!/bin/sh\n{ pwd; env; } > \"$3\"\n").unwrap();
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();

    let manifest = PluginManifest {
        id: "probe".to_string(),
        name: "Probe".to_string(),
        version: "0.1.0".to_string(),
        description: "Reports its execution context".to_string(),
        author: "Tester".to_string(),
        r#type: "preprocessor".to_string(),
        formats: vec![],
        entrypoint: Some("run.sh".to_string()),
        config_schema: None,
        output_format: None,
        timeout_secs: 30,
    };
    fs::write(
        plugin_dir.join("plugin.json"),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();
    let plugin = discover_external_plugins(dir.path()).unwrap().remove(0);

    let input_path = dir.path().join("input.epub");
    fs::write(&input_path, b"payload").unwrap();
    let output_path = dir.path().join("report.txt");
    plugin
        .process(
            BookFormat::Epub,
            &input_path,
            &output_path,
            &PluginConfig::default(),
        )
        .await
        .unwrap();

    let report = fs::read_to_string(&output_path).unwrap();
    let working_dir = report.lines().next().unwrap();
    let canonical_plugin_dir = fs::canonicalize(&plugin_dir).unwrap();
    assert_ne!(
        std::path::Path::new(working_dir),
        canonical_plugin_dir.as_path()
    );
    assert!(
        !report.contains("CARGO_PKG_NAME"),
        "server environment leaked:\n{report}"
    );
    assert!(report.contains("FOXING_PLUGIN_FORMAT=epub"));
    assert!(report.contains(&format!(
        "FOXING_PLUGIN_DIR={}",
        canonical_plugin_dir.display()
    )));
}

#[tokio::test]
async fn external_plugin_entrypoint_cannot_escape_its_directory() {
    let dir = tempdir().unwrap();
    let plugin_dir = dir.path().join("escaping_plugin");
    fs::create_dir_all(&plugin_dir).unwrap();
    let outside_script = dir.path().join("outside.sh");
    fs::write(&outside_script, "#!/bin/sh\ntouch \"$3\"\n").unwrap();
    fs::set_permissions(&outside_script, fs::Permissions::from_mode(0o755)).unwrap();

    let manifest = PluginManifest {
        id: "escaping".to_string(),
        name: "Escaping".to_string(),
        version: "0.1.0".to_string(),
        description: "Points outside its folder".to_string(),
        author: "Tester".to_string(),
        r#type: "preprocessor".to_string(),
        formats: vec![],
        entrypoint: Some("../outside.sh".to_string()),
        config_schema: None,
        output_format: None,
        timeout_secs: 30,
    };
    fs::write(
        plugin_dir.join("plugin.json"),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();
    let plugin = discover_external_plugins(dir.path()).unwrap().remove(0);

    let input_path = dir.path().join("input.epub");
    fs::write(&input_path, b"payload").unwrap();
    let outcome = plugin
        .process(
            BookFormat::Epub,
            &input_path,
            &dir.path().join("out.epub"),
            &PluginConfig::default(),
        )
        .await;

    assert!(
        matches!(outcome, Err(domain::DomainError::SecurityError(_))),
        "{outcome:?}"
    );
    assert!(!dir.path().join("out.epub").exists());
}

fn write_plugin(root: &std::path::Path, id: &str, script: &str, manifest_fields: &str) {
    let plugin_dir = root.join(id);
    fs::create_dir_all(&plugin_dir).unwrap();
    let script_path = plugin_dir.join("run.sh");
    fs::write(&script_path, script).unwrap();
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();
    let manifest = format!(
        r#"{{"id": "{id}", "name": "{id}", "version": "0.1.0", "description": "test", "author": "Tester", "formats": ["pdf"], "entrypoint": "run.sh"{manifest_fields}}}"#
    );
    fs::write(plugin_dir.join("plugin.json"), manifest).unwrap();
}

#[tokio::test]
async fn converter_plugin_reports_the_format_it_wrote() {
    let dir = tempdir().unwrap();
    write_plugin(
        dir.path(),
        "converter",
        "#!/bin/sh\nprintf converted > \"$3\"\n",
        r#", "output_format": "epub""#,
    );
    let plugin = discover_external_plugins(dir.path()).unwrap().remove(0);

    let input_path = dir.path().join("scan.pdf");
    fs::write(&input_path, b"%PDF-1.7").unwrap();
    let output_path = dir.path().join("scan.out");
    let result = plugin
        .process(
            BookFormat::Pdf,
            &input_path,
            &output_path,
            &PluginConfig::default(),
        )
        .await
        .unwrap();

    assert_eq!(
        result,
        BookPreprocessorResult::Converted(output_path, BookFormat::Epub)
    );
}

#[tokio::test]
async fn converter_plugin_that_writes_nothing_leaves_the_upload_untouched() {
    let dir = tempdir().unwrap();
    write_plugin(
        dir.path(),
        "converter",
        "#!/bin/sh\necho UNTOUCHED\n",
        r#", "output_format": "epub""#,
    );
    let plugin = discover_external_plugins(dir.path()).unwrap().remove(0);

    let input_path = dir.path().join("scan.pdf");
    fs::write(&input_path, b"%PDF-1.7").unwrap();
    let result = plugin
        .process(
            BookFormat::Pdf,
            &input_path,
            &dir.path().join("scan.out"),
            &PluginConfig::default(),
        )
        .await
        .unwrap();

    assert_eq!(result, BookPreprocessorResult::Untouched);
}

#[tokio::test]
async fn plugin_is_stopped_at_its_own_timeout() {
    let dir = tempdir().unwrap();
    write_plugin(
        dir.path(),
        "sleeper",
        "#!/bin/sh\nsleep 5\nprintf late > \"$3\"\n",
        r#", "timeout_secs": 1"#,
    );
    let plugin = discover_external_plugins(dir.path()).unwrap().remove(0);

    let input_path = dir.path().join("scan.pdf");
    fs::write(&input_path, b"%PDF-1.7").unwrap();
    let started = std::time::Instant::now();
    let outcome = plugin
        .process(
            BookFormat::Pdf,
            &input_path,
            &dir.path().join("scan.out"),
            &PluginConfig::default(),
        )
        .await;

    assert!(
        matches!(&outcome, Err(domain::DomainError::StorageError(message)) if message.contains("1 seconds")),
        "{outcome:?}"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
}

#[tokio::test]
async fn discovery_skips_a_plugin_whose_timeout_is_out_of_range() {
    let dir = tempdir().unwrap();
    write_plugin(dir.path(), "zero", "#!/bin/sh\n", r#", "timeout_secs": 0"#);
    write_plugin(
        dir.path(),
        "huge",
        "#!/bin/sh\n",
        r#", "timeout_secs": 3601"#,
    );
    write_plugin(
        dir.path(),
        "fine",
        "#!/bin/sh\n",
        r#", "timeout_secs": 3600"#,
    );

    let ids: Vec<String> = discover_external_plugins(dir.path())
        .unwrap()
        .iter()
        .map(|plugin| plugin.id().to_string())
        .collect();

    assert_eq!(ids, vec!["fine".to_string()]);
}

#[tokio::test]
async fn plugin_runs_once_its_entrypoint_is_no_longer_open_for_writing() {
    let dir = tempdir().unwrap();
    write_plugin(dir.path(), "busy", "#!/bin/sh\ncp \"$2\" \"$3\"\n", "");
    let plugin = discover_external_plugins(dir.path()).unwrap().remove(0);
    let input_path = dir.path().join("scan.pdf");
    fs::write(&input_path, b"%PDF-1.7").unwrap();
    let output_path = dir.path().join("scan.out");

    let writer = fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join("busy").join("run.sh"))
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(writer);
    });
    let outcome = plugin
        .process(
            BookFormat::Pdf,
            &input_path,
            &output_path,
            &PluginConfig::default(),
        )
        .await;
    release.join().unwrap();

    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(fs::read(&output_path).unwrap(), b"%PDF-1.7");
}
