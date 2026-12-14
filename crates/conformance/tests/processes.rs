//! Other programs run through `Proc.run`: arguments handed over as they
//! are, input, folder, variables, a timeout, and what a missing program
//! gives. The tests run `sh`, `cat` and `pwd`, which every Unix has.
#![cfg(unix)]

use rsc_conformance::{run_source, run_test_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/proc::{{Proc, Error, ErrorKind}}\nuse std/text\n\nfn main() -> Result<(), Error> !Proc {{\n{body}\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn arguments_are_handed_over_without_a_shell() {
    let output = printed(
        r#"    let out = Proc.run("sh", ["-c", "printf '%s|' \"$@\"", "sh", "a b", "$HOME", "*"])?
    println(out.stdout)"#,
    );

    assert_eq!(output, "a b|$HOME|*|");
}

#[test]
fn input_folder_and_variables_reach_the_program() {
    let output = printed(
        r#"    let cat = Proc.run("cat", [], "from stdin")?
    let pwd = Proc.run("pwd", [], "", "/")?
    let env = Proc.run("sh", ["-c", "printf %s \"$GREETING\""], "", ".", {"GREETING": "hi"})?
    println("${cat.stdout} ${pwd.stdout.trim()} ${env.stdout}")"#,
    );

    assert_eq!(output, "from stdin / hi");
}

#[test]
fn a_failing_status_is_ok_with_its_status_and_stderr() {
    let output = printed(
        r#"    let out = Proc.run("sh", ["-c", "echo oops >&2; exit 3"])?
    println("${out.status} ${out.stderr.trim()}")"#,
    );

    assert_eq!(output, "3 oops");
}

#[test]
fn a_program_past_its_timeout_is_stopped_and_an_error() {
    let output = printed(
        r#"    match Proc.run("sleep", ["5"], "", ".", {}, Some(50)) {
        Ok(_) => println("finished"),
        Err(e) => println("${e.kind == ErrorKind::Internal} ${e.message}"),
    }"#,
    );

    assert_eq!(
        output,
        "true `sleep` did not finish within 50 ms and was stopped"
    );
}

#[test]
fn a_missing_program_is_not_found() {
    let output = printed(
        r#"    match Proc.run("rsc-no-such-program") {
        Ok(_) => println("ran"),
        Err(e) => println("${e.kind == ErrorKind::NotFound} ${e.message}"),
    }"#,
    );

    assert_eq!(output, "true program `rsc-no-such-program` not found");
}

#[test]
fn a_mocked_proc_answers_without_running_anything() {
    let output = run_test_source(
        r#"use std/proc::{Proc, ProcOutput, Error}

fn version() -> String !Proc {
    match Proc.run("git", ["--version"]) {
        Ok(out) => out.stdout,
        Err(e) => e.message,
    }
}

test "version" {
    let shown = mock Proc {
        run(_program, _args, _stdin, _dir, _env, _timeout) => Ok(ProcOutput { status: 0, stdout: "git 9", stderr: "" }),
    } in { version() }
    println(shown)
}
"#,
    )
    .unwrap_or_else(|error| error);

    assert_eq!(output, "git 9");
}
