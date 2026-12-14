//! `fuzz(seeds, check)`: plain `rsc test` calls `check` with every seed;
//! `rsc test --fuzz <name>` changes the inputs until one fails.

use std::{fs, path::PathBuf, process::Command};

const TESTS: &str = r#"use std/text
use std/clock::{Clock}

fn stamp(text: String) -> String !Clock {
    "${Clock.unix_ms()}:${text}"
}

fn shout(text: String) -> String {
    if text.contains("!!") {
        return "boom"
    }
    text
}

fn checksum(data: Bytes) -> Int {
    let marker = Bytes.from_hex("ff") ?? Bytes.from_utf8("")
    if data.contains(marker) {
        return -1
    }
    data.len()
}

test "seeds" {
    fuzz(["a", "bc", ""], fn(text) {
        println("seed `${text}`")
    })
}

test "shout keeps text" {
    fuzz(["hello", "a!b"], fn(text) {
        assert_eq(shout(text), text)
    })
}

test "stamp under a mock" {
    mock Clock {
        unix_ms() => 7
    } in {
        fuzz(["x"], fn(text) {
            assert(stamp(text).starts_with("7:"))
        })
    }
}

test "checksum counts bytes" {
    fuzz([Bytes.from_utf8("abc")], fn(data) {
        assert(checksum(data) >= 0)
    })
}
"#;

fn rsc_test(name: &str, args: &[&str]) -> (String, bool) {
    let (stdout, _, passed) = rsc_test_with_errors(name, args);
    (stdout, passed)
}

fn rsc_test_with_errors(name: &str, args: &[&str]) -> (String, String, bool) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_test_fuzz_{name}_{}", std::process::id()));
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
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.success(),
    )
}

#[test]
fn plain_rsc_test_calls_check_once_with_every_seed() {
    let (stdout, passed) = rsc_test("seeds", &["--filter", "seeds"]);
    let lines: Vec<&str> = stdout.lines().take(4).collect();

    assert_eq!(
        (lines, passed),
        (
            vec!["seed `a`", "seed `bc`", "seed ``", "  PASS  seeds"],
            true
        )
    );
}

#[test]
fn fuzzing_finds_a_string_that_breaks_the_check_and_shows_it() {
    let (stdout, passed) = rsc_test(
        "text",
        &["--fuzz", "shout", "--fuzz-time", "60s", "--fuzz-seed", "1"],
    );
    let input = stdout
        .lines()
        .find(|line| line.contains("input:"))
        .map(str::trim);
    let located = stdout
        .lines()
        .any(|line| line.trim().starts_with("at ") && line.contains("main.rsx:"));

    assert_eq!(
        (input, located, passed),
        (Some("input: \"!!\" (2 characters)"), true, false)
    );
}

#[test]
fn fuzzing_finds_a_byte_that_breaks_the_check() {
    let (stdout, passed) = rsc_test(
        "bytes",
        &[
            "--fuzz",
            "checksum",
            "--fuzz-time",
            "60s",
            "--fuzz-seed",
            "1",
        ],
    );
    let input = stdout
        .lines()
        .find(|line| line.contains("input:"))
        .map(str::trim);

    assert_eq!(
        (input, passed),
        (Some("input: \"\\xff\" (1 byte, hex \"ff\")"), false)
    );
}

#[test]
fn a_mock_around_fuzz_answers_every_changed_input() {
    let (stdout, passed) = rsc_test("mock", &["--fuzz", "stamp", "--fuzz-time", "1s"]);
    let line = stdout
        .lines()
        .find(|line| line.starts_with("  ") && line.contains("stamp under a mock"))
        .map(|line| line.split(" (").next().unwrap_or(line));

    assert_eq!((line, passed), (Some("  PASS  stamp under a mock"), true));
}

#[test]
fn fuzz_names_the_tests_to_choose_from_when_several_match() {
    let (_, stderr, passed) =
        rsc_test_with_errors("several", &["--fuzz", "s", "--fuzz-time", "1s"]);
    let listed: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("  "))
        .collect();

    assert_eq!(
        (listed, passed),
        (
            vec![
                "  seeds",
                "  shout keeps text",
                "  stamp under a mock",
                "  checksum counts bytes"
            ],
            false
        )
    );
}

#[test]
fn fuzz_says_when_no_test_that_calls_fuzz_matches() {
    let (_, stderr, passed) = rsc_test_with_errors("none", &["--fuzz", "zz"]);

    assert_eq!(
        (stderr.lines().next(), passed),
        (
            Some("error: no test whose name contains `zz` calls `fuzz`"),
            false
        )
    );
}
