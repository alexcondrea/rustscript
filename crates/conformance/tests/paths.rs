//! `std/path`: paths taken apart, cleaned, joined, made relative and
//! matched against a pattern, as text.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/path::{{ErrorKind}}\n\nfn main() {{\n{body}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn a_path_is_taken_apart_into_folder_name_and_ending() {
    let output = printed(
        r#"    let file = "/srv/app/report.tar.gz"
    println("${path::dir(file)} ${path::base(file)} ${path::ext(file)} ${path::ext("a.d/b")} ${path::base("/")} ${path::dir("x")}")"#,
    );

    assert_eq!(output, "/srv/app report.tar.gz .gz  / .");
}

#[test]
fn join_leaves_out_empty_parts_and_cleans() {
    let output = printed(
        r#"    println("${path::join(["a", "", "b/../c", "d.txt"])} ${path::join(["/", "x"])} ${path::join([])} ${path::clean("../a//./b/..")}")"#,
    );

    assert_eq!(output, "a/c/d.txt /x  ../a");
}

#[test]
fn relative_is_the_way_from_one_path_to_another() {
    let output = printed(
        r#"    println("${path::relative("/srv/app", "/srv/data/x.csv")} ${path::is_abs("/srv")} ${path::is_abs("srv")}")"#,
    );

    assert_eq!(output, r#"Ok("../data/x.csv") true false"#);
}

#[test]
fn relative_between_an_absolute_and_a_relative_path_is_invalid() {
    let output = printed(
        r#"    match path::relative("/srv", "app") {
        Ok(_) => println("made"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn a_pattern_matches_within_one_folder_level() {
    let output = printed(
        r#"    println("${path::matches("src/*.rsx", "src/main.rsx")} ${path::matches("src/*.rsx", "src/a/main.rsx")} ${path::matches("log-[0-9]?.txt", "log-42.txt")} ${path::matches("[^.]*", ".hidden")}")"#,
    );

    assert_eq!(output, "true false true false");
}

#[test]
fn a_pattern_with_an_open_class_is_a_runtime_error() {
    let output = printed(r#"    println("${path::matches("[a", "a")}")"#);

    assert!(output.contains("has a `[` without its `]`"), "{output}");
}

#[test]
fn a_path_function_needs_its_use_line() {
    let errors = check_source("fn main() {\n    println(path::base(\"a/b\"))\n}\n");

    assert!(!errors.is_empty());
}
