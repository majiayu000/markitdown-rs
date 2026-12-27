//! CP850 must be honored when explicitly requested, even for valid UTF-8 bytes.
use std::io::Write;
use std::process::{Command, Stdio};

fn csv(data: &[u8], charset: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_markitdown"))
        .args(["-x", "csv", "-c", charset])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn explicit_cp850_csv_preserves_accents() {
    for label in ["cp850", "850", "ibm850", "CP850", "cspc850multilingual"] {
        assert_eq!(
            csv(b"name,city\ncaf\x82,S\xc6o Paulo\n", label),
            "| name | city |\n| --- | --- |\n| café | São Paulo |\n",
            "{label}"
        );
    }
}

#[test]
fn explicit_cp850_wins_over_utf8_guessing() {
    let data = b"name\r\n\xc3\x82\r\n";
    assert_eq!(csv(data, "cp850"), "| name |\n| --- |\n| ├é |\n");
    assert_eq!(csv(data, "utf-8"), "| name |\n| --- |\n| Â |\n");
}
