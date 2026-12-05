use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const STARTUP_DEADLINE: Duration = Duration::from_secs(60);
const TEST_APP_SECRET: &str = "startup-test-secret-0123456789abcdef0123";

enum Startup {
    Listening,
    Exited { success: bool, stderr: String },
}

fn server_command(dir: &Path, username: Option<&str>, password: Option<&str>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_web"));
    command
        .current_dir(dir)
        .env(
            "DATABASE_URL",
            format!("sqlite://{}?mode=rwc", dir.join("library.db").display()),
        )
        .env("LIBRARY_PATH", dir.join("library"))
        .env("PLUGINS_PATH", dir.join("plugins"))
        .env("ISLANDS_PATH", dir.join("islands-pkg"))
        .env("PORT", "0")
        .env("APP_SECRET", TEST_APP_SECRET)
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .env_remove("ADMIN_USERNAME")
        .env_remove("ADMIN_PASSWORD")
        .env_remove("IMPORT_ROOT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(username) = username {
        command.env("ADMIN_USERNAME", username);
    }
    if let Some(password) = password {
        command.env("ADMIN_PASSWORD", password);
    }
    command
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn start(dir: &Path, username: Option<&str>, password: Option<&str>) -> Startup {
    let mut child = server_command(dir, username, password)
        .spawn()
        .expect("start the server binary");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let (listening_tx, listening_rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains("listening on") {
                let _ = listening_tx.send(());
            }
        }
    });
    let stderr_reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + STARTUP_DEADLINE;
    while Instant::now() < deadline {
        if listening_rx.try_recv().is_ok() {
            stop(child);
            return Startup::Listening;
        }
        if let Some(status) = child.try_wait().expect("poll the server process") {
            let stderr = stderr_reader.join().expect("read stderr");
            return Startup::Exited {
                success: status.success(),
                stderr,
            };
        }
        thread::sleep(Duration::from_millis(50));
    }
    stop(child);
    panic!("the server neither listened nor exited within {STARTUP_DEADLINE:?}");
}

fn assert_refused_naming_both_variables(startup: Startup, detail: &str) {
    match startup {
        Startup::Listening => panic!("the server started on an empty database ({detail})"),
        Startup::Exited { success, stderr } => {
            assert!(!success, "exit status was success ({detail}): {stderr}");
            let lines: Vec<&str> = stderr
                .lines()
                .filter(|line| !line.trim().is_empty())
                .collect();
            assert_eq!(
                lines.len(),
                1,
                "expected one error line ({detail}): {stderr}"
            );
            let line = lines[0];
            for expected in [
                "ADMIN_USERNAME",
                "ADMIN_PASSWORD",
                "3 to 50 characters",
                "6 to 128 characters",
                detail,
            ] {
                assert!(line.contains(expected), "missing '{expected}' in: {line}");
            }
        }
    }
}

#[test]
fn a_fresh_database_without_a_complete_admin_pair_refuses_to_start() {
    let cases: [(Option<&str>, Option<&str>, &str); 5] = [
        (None, None, "both are empty"),
        (Some("admin"), Some(""), "ADMIN_PASSWORD is empty"),
        (
            None,
            Some("long-enough-password"),
            "ADMIN_USERNAME is empty",
        ),
        (Some("admin"), Some("short"), "at least 6 characters"),
        (
            Some("no spaces allowed"),
            Some("long-enough-password"),
            "alphanumeric",
        ),
    ];
    for (username, password, detail) in cases {
        let dir = TempDir::new().expect("temp dir");
        assert_refused_naming_both_variables(start(dir.path(), username, password), detail);
    }
}

#[test]
fn an_instance_with_accounts_restarts_without_admin_credentials() {
    let dir = TempDir::new().expect("temp dir");
    assert!(matches!(
        start(
            dir.path(),
            Some("first_admin"),
            Some("first-admin-password")
        ),
        Startup::Listening
    ));
    for (username, password) in [(None, None), (Some("admin"), Some(""))] {
        match start(dir.path(), username, password) {
            Startup::Listening => {}
            Startup::Exited { stderr, .. } => panic!("restart with accounts refused: {stderr}"),
        }
    }
}
