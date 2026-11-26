//! 실제 `server` 프로세스를 띄워 기동, 종료 신호, 잘못된 설정을 확인한다.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};

const SERVER: &str = env!("CARGO_BIN_EXE_server");

fn config(text: &str) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), text).unwrap();
    file
}

#[test]
fn sigterm_calls_shutdown_and_exits_zero() {
    let file = config("[host]\nname = \"probe\"\n\n[service]\n");
    let mut child = Command::new(SERVER)
        .arg(file.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    let mut startup = String::new();
    stdout.read_line(&mut startup).unwrap();
    assert!(startup.starts_with("[probe] "), "{startup:?}");
    assert!(startup.contains("기동한다"), "{startup:?}");

    let killed = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());

    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0), "{rest}");
    assert!(rest.contains("shutdown을 부른다"), "{rest}");
    assert!(
        rest.lines().all(|line| line.starts_with("[probe] ")),
        "{rest}"
    );
}

#[test]
fn invalid_config_stops_before_startup_with_reason() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.toml");
    let malformed = config("[host\nname = ");
    let unknown_key = config("[host]\nname = \"probe\"\n\n[service]\nport = 1\n");

    for path in [missing.as_path(), malformed.path(), unknown_key.path()] {
        let output = Command::new(SERVER).arg(path).output().unwrap();

        assert_ne!(output.status.code(), Some(0), "{}", path.display());
        assert!(output.stdout.is_empty(), "started anyway: {path:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(&path.display().to_string()), "{stderr}");
    }
}
