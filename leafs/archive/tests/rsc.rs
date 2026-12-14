//! The leaf as an app sees it: `rsc` builds it, loads it and runs the
//! `test` blocks of `tests/app` against it.
//!
//! `rsc` is the one in `RSC`, else the one `cargo build` left in the
//! repository's `target/`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn rsc() -> PathBuf {
    if let Some(path) = std::env::var_os("RSC") {
        return PathBuf::from(path);
    }
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    ["release", "debug"]
        .iter()
        .map(|profile| repository.join("target").join(profile).join("rsc"))
        .find(|path| path.is_file())
        .expect("no `rsc`: run `cargo build --bin rsc` at the repository root or set `RSC`")
}

fn rsc_in(project: &str, args: &[&str]) -> Output {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(project);
    Command::new(rsc())
        .args(args)
        .arg(&dir)
        .output()
        .expect("`rsc` runs")
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn the_tests_of_an_app_that_uses_the_leaf_pass() {
    let output = rsc_in("app", &["test"]);

    assert!(output.status.success(), "{}", text(&output));
}

#[test]
fn a_level_outside_zero_to_nine_is_a_compile_error() {
    let output = rsc_in("level_out_of_range", &["check"]);

    assert!(
        !output.status.success() && text(&output).contains("the level runs from 0"),
        "{}",
        text(&output)
    );
}
