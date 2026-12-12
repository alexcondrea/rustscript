//! `rsc test --cover` prints, after the results, the share of the project's
//! statements that the tests ran, per file, and the lines of those that did
//! not run.

use std::{fs, path::PathBuf, process::Command};

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

const MAIN: &str = r#"use shapes

pub fn sign(n: Int) -> String {
    if n < 0 {
        let word = "negative"
        return word
    }
    "positive"
}

pub fn kind(n: Int) -> String {
    match n {
        0 => "zero",
        _ => "other",
    }
}

test "positive sign" {
    assert_eq(sign(3), "positive")
    assert_eq(kind(0), "zero")
}

test "area" {
    assert_eq(shapes::area(2), 4)
}
"#;

const SHAPES: &str = "pub fn area(side: Int) -> Int {\n    side * side\n}\n";

const RICH: &str = r#"use std/clock::{Clock}

pub struct Counter { pub count: Int }

impl Counter {
    pub fn add(mut self, n: Int) {
        self.count = self.count + n
    }
}

pub enum Shape {
    Circle(Int),
    Square(Int),
}

pub fn size(shape: Shape) -> String {
    match shape {
        Shape::Circle(r) if r > 10 => "big circle",
        Shape::Circle(_) => "circle",
        Shape::Square(s) => {
            let label = "square ${s}"
            label
        }
    }
}

pub fn odd_sum(limit: Int) -> Int {
    var total = 0
    for i in 0..100 {
        if i >= limit {
            break
        }
        if i % 2 == 0 {
            continue
        }
        total = total + i
    }
    total
}

pub fn doubled(xs: List<Int>) -> List<Int> {
    for x in xs {
        x * 2
    }
}

pub fn parse_or_zero(raw: String) -> Int {
    let Some(n) = Int.parse(raw) else {
        return 0
    }
    n
}

pub fn halve(n: Int) -> Result<Int, String> {
    if n % 2 == 1 {
        return Err("odd")
    }
    Ok(n / 2)
}

pub fn quarter(n: Int) -> Result<Int, String> {
    let half = halve(n)?
    halve(half)
}

pub fn stamp() -> Int !Clock {
    Clock.unix_ms() + 1
}

pub fn apply(f: fn(Int) -> Int, n: Int) -> Int {
    f(n)
}

test "methods change their receiver" {
    var counter = Counter { count: 1 }
    counter.add(2)
    assert_eq(counter.count, 3)
}

test "match arms with a guard" {
    assert_eq(size(Shape::Circle(20)), "big circle")
    assert_eq(size(Shape::Circle(2)), "circle")
    assert_eq(size(Shape::Square(3)), "square 3")
}

test "loops break and continue" {
    assert_eq(odd_sum(6), 9)
    assert_eq(doubled([1, 2]), [2, 4])
}

test "let else and try" {
    assert_eq(parse_or_zero("x"), 0)
    assert_eq(parse_or_zero("7"), 7)
    assert_eq(quarter(8), Ok(2))
    assert_eq(quarter(6), Err("odd"))
}

test "closures and mocks" {
    let add_one = fn(n: Int) -> Int { n + 1 }
    assert_eq(apply(add_one, 1), 2)
    mock Clock { unix_ms() => 41 } in {
        assert_eq(stamp(), 42)
    }
}

test "a failing test" {
    assert_eq(odd_sum(4), 5)
}
"#;

/// Writes `files` into a fresh folder, runs `rsc test <folder> <args>` and
/// returns its stdout with the time of the run left out.
fn rsc_test(name: &str, files: &[(&str, &str)], args: &[&str]) -> String {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_test_cover_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (path, content) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("test")
        .arg(&dir)
        .args(args)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| match line.find(" (") {
            Some(at) if line.starts_with("test result") => &line[..at],
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn project() -> [(&'static str, &'static str); 3] {
    [
        ("rsc.toml", MANIFEST),
        ("src/main.rsx", MAIN),
        ("src/shapes/shapes.rsx", SHAPES),
    ]
}

/// The part of the output from the `coverage:` line on.
fn coverage(stdout: &str) -> &str {
    &stdout[stdout.find("coverage:").expect("a coverage report")..]
}

#[test]
fn cover_reports_the_share_of_statements_run_and_the_lines_not_run() {
    let stdout = rsc_test("project", &project(), &["--cover"]);

    assert_eq!(
        coverage(&stdout),
        "coverage:\n  \
           src/main.rsx            57.1%  (4/7)  uncovered: 5-6, 14\n  \
           src/shapes/shapes.rsx  100.0%  (1/1)\n  \
           total                   62.5%  (5/8)"
    );
}

#[test]
fn cover_with_filter_counts_only_what_the_selected_tests_ran() {
    let stdout = rsc_test("filter", &project(), &["--filter", "sign", "--cover"]);

    assert_eq!(
        coverage(&stdout),
        "coverage:\n  \
           src/main.rsx            57.1%  (4/7)  uncovered: 5-6, 14\n  \
           src/shapes/shapes.rsx    0.0%  (0/1)  uncovered: 2\n  \
           total                   50.0%  (4/8)"
    );
}

#[test]
fn test_without_cover_prints_no_coverage() {
    let stdout = rsc_test("plain", &project(), &[]);

    assert_eq!(
        stdout,
        "  PASS  positive sign\n  PASS  area\n\ntest result: ok. 2 passed; 0 failed"
    );
}

#[test]
fn cover_does_not_change_what_the_tests_do() {
    let files = [("rich.rsx", RICH)];
    let plain = rsc_test("rich", &files, &[]);
    let covered = rsc_test("rich", &files, &["--cover"]);

    assert_eq!(covered.split("\n\ncoverage:").next(), Some(plain.as_str()));
}

#[test]
fn cover_counts_no_statement_of_a_test_block() {
    let files = [(
        "checks.rsx",
        "test \"only a test\" {\n    assert_eq(1, 1)\n}\n",
    )];
    let stdout = rsc_test("tests_only", &files, &["--cover"]);

    assert_eq!(
        coverage(&stdout),
        "coverage: no statements outside `test` blocks"
    );
}
