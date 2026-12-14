//! `rsc test --filter <text>` runs the tests whose name contains the text.

use std::{fs, path::PathBuf, process::Command};

const TESTS: &str = r#"test "login works" { assert_eq(1, 1) }

test "logout works" { assert_eq(2, 2) }

test "signup works" { assert_eq(3, 3) }
"#;

fn rsc_test(name: &str, args: &[&str]) -> (String, String) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_test_filter_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, TESTS).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("test")
        .arg(&file)
        .args(args)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    )
}

#[test]
fn filter_runs_the_tests_whose_name_contains_it() {
    let (stdout, _) = rsc_test("some", &["--filter", "log"]);
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("  PASS") || line.starts_with("test result"))
        .map(|line| line.split(" (").next().unwrap_or(line))
        .collect();

    assert_eq!(
        lines,
        [
            "  PASS  login works",
            "  PASS  logout works",
            "test result: ok. 2 passed; 0 failed; 1 filtered out"
        ]
    );
}

#[test]
fn filter_without_its_text_is_an_error() {
    let (_, stderr) = rsc_test("missing", &["--filter"]);

    assert_eq!(
        stderr,
        "error: `--filter` needs a part of a test name, as in `rsc test --filter login`"
    );
}
