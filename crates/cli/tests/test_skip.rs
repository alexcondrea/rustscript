//! `skip(reason)` ends a test that cannot run here without failing it.

use std::{fs, path::PathBuf, process::Command};

const TESTS: &str = r#"fn has_network() -> Bool {
    false
}

test "adds" { assert_eq(1 + 1, 2) }

test "downloads" {
    if !has_network() {
        skip("needs a network")
    }
    assert(false)
}
"#;

#[test]
fn a_skipped_test_is_reported_and_does_not_fail_the_run() {
    let dir: PathBuf = std::env::temp_dir().join(format!("rsc_test_skip_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, TESTS).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("test")
        .arg(&file)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.split(" (").next().unwrap_or(line))
        .collect();

    assert_eq!(
        (lines, output.status.success()),
        (
            vec![
                "  PASS  adds",
                "  SKIP  downloads",
                "test result: ok. 1 passed; 0 failed; 1 skipped"
            ],
            true
        )
    );
}
