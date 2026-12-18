//! Value-less CLI switches must never interpret an explicit value as "on".
use std::process::Command;

#[test]
fn switches_reject_explicit_values() {
    for flag in ["--keep-data-uris", "--help", "--version"] {
        for value in ["false", ""] {
            let output = Command::new(env!("CARGO_BIN_EXE_markitdown"))
                .arg(format!("{flag}={value}"))
                .arg("data:text/plain,example")
                .output()
                .unwrap();
            assert!(!output.status.success(), "{flag}={value}");
            assert!(output.stdout.is_empty());
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains(flag), "{stderr}");
        }
    }
}

#[test]
fn bare_switch_and_value_taking_options_still_work() {
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_markitdown"))
            .args(args)
            .arg("--extension=txt")
            .arg("data:text/plain,example")
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(run(&["--keep-data-uris"]), "example\n");
    assert!(run(&["--help"]).contains("usage: markitdown"));
    assert!(run(&["--version"]).contains("markitdown-rs"));
}
