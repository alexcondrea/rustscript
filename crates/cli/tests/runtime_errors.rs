//! A run-time error names the place in the source of the expression that
//! failed, as `file:line:col` at the end of the `runtime error:` line.

use std::{fs, path::PathBuf, process::Command};

fn run(name: &str, source: &str) -> String {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_runtime_errors_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .rfind(|line| line.starts_with("runtime error:"))
        .unwrap_or("")
        .replace(dir.to_str().unwrap(), "")
}

#[test]
fn division_by_zero_names_the_division() {
    let line = run(
        "div",
        "fn half(n: Int) -> Int {\n    10 / n\n}\n\nfn main() {\n    println(\"${half(0)}\")\n}\n",
    );

    assert!(
        line.ends_with("division by zero at /main.rsx:2:5"),
        "{line}"
    );
}

#[test]
fn index_out_of_bounds_names_the_assignment() {
    let line = run(
        "index",
        "fn main() {\n    var v = [1, 2]\n    v[5] = 3\n}\n",
    );

    assert!(
        line.ends_with("index 5 is out of bounds for a list of length 2 at /main.rsx:3:5"),
        "{line}"
    );
}

#[test]
fn failed_assert_names_the_assert() {
    let line = run(
        "assert",
        "fn main() {\n    let a = 5\n    assert(a == 6)\n}\n",
    );

    assert!(line.ends_with("at /main.rsx:3:5"), "{line}");
}

#[test]
fn failed_requires_names_the_line_of_the_condition() {
    let line = run(
        "requires",
        "fn f(n: Int) -> Int\nrequires n > 0 else \"n must be positive\"\n{\n    n\n}\n\nfn main() {\n    var z = 0\n    z += 0\n    println(\"${f(z)}\")\n}\n",
    );

    assert!(
        line.ends_with("n must be positive at /main.rsx:2:1"),
        "{line}"
    );
}

#[test]
fn overflow_names_the_operation() {
    let line = run(
        "overflow",
        "fn main() {\n    let a = 9223372036854775807\n    println(\"${a + 1}\")\n}\n",
    );

    assert!(
        line.ends_with("Int overflow in `+` at /main.rsx:3:16"),
        "{line}"
    );
}

#[test]
fn a_missing_index_on_the_way_of_a_write_names_the_assignment() {
    let line = run(
        "nested_index",
        "struct C {\n    n: Int,\n}\n\nfn main() {\n    var cs = [C { n: 1 }]\n    cs[5].n = 2\n}\n",
    );

    assert!(
        line.ends_with("index 5 is out of bounds for a list of length 1 at /main.rsx:7:5"),
        "{line}"
    );
}

#[test]
fn a_missing_key_on_the_way_of_a_write_names_the_assignment() {
    let line = run(
        "nested_key",
        "fn main() {\n    var m: Map<String, List<Int>> = {}\n    m[\"a\"][0] = 1\n}\n",
    );

    assert!(
        line.ends_with("key \"a\" is not in the map at /main.rsx:3:5"),
        "{line}"
    );
}

#[test]
fn a_missing_index_in_a_mut_self_call_names_the_call() {
    let line = run(
        "nested_call",
        "struct C {\n    n: Int,\n}\n\nimpl C {\n    fn inc(mut self) {\n        self.n += 1\n    }\n}\n\nfn main() {\n    var cs = [C { n: 1 }]\n    cs[3].inc()\n}\n",
    );

    assert!(
        line.ends_with("index 3 is out of bounds for a list of length 1 at /main.rsx:13:5"),
        "{line}"
    );
}

#[test]
fn failed_assert_shows_the_call_as_written() {
    let line = run(
        "assert_call",
        "fn main() {\n    let n = 2\n    assert(n > 3 && n < 10)\n}\n",
    );

    assert_eq!(
        line,
        "runtime error: assertion failed: `assert(n > 3 && n < 10)` at /main.rsx:3:5"
    );
}

#[test]
fn failed_assert_in_rsc_test_shows_the_call_as_written() {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "rsc_runtime_errors_{}_test_assert",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(
        &file,
        "fn double(x: Int) -> Int { x * 2 }\n\ntest \"doubles\" {\n    assert(double(1) == 3)\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("test")
        .arg(&file)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);

    assert!(
        String::from_utf8_lossy(&output.stdout)
            .contains("assertion failed: `assert(double(1) == 3)`"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn response_with_a_bad_status_names_the_literal() {
    let line = run(
        "response_status",
        "use std/http::{Response}\n\nfn main() {\n    let r = Response { status: 999, body: \"x\" }\n    println(\"${r.status}\")\n}\n",
    );

    assert_eq!(
        line,
        "runtime error: 999 is not an HTTP status; use one from 100 to 599, such as 200, 404 or 500 at /main.rsx:4:13"
    );
}
