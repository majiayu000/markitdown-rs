use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CSV: &str = "Region,Value\n西区,\"North | Block\"\n";
const EXPECTED: &str = "| Region | Value |\n| --- | --- |\n| 西区 | North \\| Block |\n";

fn convert_stdin(args: &[&str], cwd: Option<&Path>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_markitdown"));
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(CSV.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn csv_from_stdin_accepts_attached_value_options() {
    for args in [
        &["-x", "csv"][..],
        &["--extension=csv"],
        &["-xcsv"],
        &["-x=csv"],
        &["-mtext/csv"],
        &["-m=text/csv"],
        &["-x", "csv", "-cUTF-8"],
        &["-x", "csv", "-c=UTF-8"],
    ] {
        let result = convert_stdin(args, None);
        assert_success(&result);
        assert_eq!(result.stdout, EXPECTED.as_bytes(), "{args:?}");
    }
}

struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "markitdown-cli-argv-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn csv_file_after_terminator_and_attached_output_options() {
    let temp = TempDir::new();
    let cwd = &temp.0;
    std::fs::write(cwd.join("-sales.csv"), CSV).unwrap();
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_markitdown"))
            .args(args)
            .current_dir(cwd)
            .output()
            .unwrap()
    };
    let direct = invoke(&["./-sales.csv"]);
    assert_success(&direct);
    assert_eq!(direct.stdout, EXPECTED.as_bytes());

    let escaped = invoke(&["--", "-sales.csv"]);
    assert_success(&escaped);
    assert_eq!(escaped.stdout, direct.stdout);
    for arg in ["-owritten.md", "-o=written.md"] {
        let written = convert_stdin(&[arg, "-x", "csv", "--"], Some(cwd));
        assert_success(&written);
        assert!(written.stdout.is_empty());
        assert_eq!(
            std::fs::read(cwd.join("written.md")).unwrap(),
            EXPECTED.trim_end_matches('\n').as_bytes()
        );
        std::fs::remove_file(cwd.join("written.md")).unwrap();
    }
    let excess = invoke(&["--", "-sales.csv", "other.csv"]);
    assert!(!excess.status.success());
    assert!(excess.stdout.is_empty());
}
