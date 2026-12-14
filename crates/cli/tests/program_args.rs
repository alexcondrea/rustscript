//! `Env.args()` is the arguments of the program: what follows the file in
//! `rsc run app.rsx a b`, without `rsc`, `run` or the file.

use std::{fs, path::PathBuf, process::Command};

const PRINT_ARGS: &str = r#"use std/env::{Env}

pub fn main() !Env {
    println("${Env.args()}")
}
"#;

fn printed_by_rsc_run(name: &str, program_args: &[&str]) -> String {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_program_args_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, PRINT_ARGS).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .args(program_args)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn env_args_are_the_arguments_after_the_file() {
    assert_eq!(printed_by_rsc_run("two", &["a", "--b"]), r#"["a", "--b"]"#);
}

#[test]
fn env_args_are_empty_without_arguments_after_the_file() {
    assert_eq!(printed_by_rsc_run("none", &[]), "[]");
}

const ECHO_LINES: &str = r#"use std/env::{Env, Error}

pub fn main() -> Result<(), Error> !Env {
    let first = Env.read_line() ?? "-"
    println("1:${first}|")
    let rest = Env.read_input()?
    println("2:${rest}|")
    println("3:${Env.read_line() == None}|")
    Ok(())
}
"#;

fn run_with_input(name: &str, source: &str, input: &[u8]) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_read_input_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn read_line_gives_one_line_without_its_break_and_read_input_the_rest() {
    assert_eq!(
        run_with_input("lines", ECHO_LINES, b"a\r\nb\nlast"),
        "1:a|\n2:b\nlast|\n3:true|\n"
    );
}

#[test]
fn input_that_is_not_utf8_is_invalid() {
    let source = r#"use std/env::{Env, ErrorKind}

pub fn main() !Env {
    match Env.read_input() {
        Ok(_) => println("read"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }
}
"#;

    assert_eq!(run_with_input("invalid", source, &[0xff, 0xfe]), "true\n");
}

const PARSE_ARGS: &str = r#"use std/env::{Env, Error}

pub fn main() -> Result<(), Error> !Env {
    let args = env::parse_args(Env.args())?
    let port = args.flags["port"] ?? "8080"
    println("${port} ${args.flags["verbose"] ?? "false"} ${args.positional}")
    Ok(())
}
"#;

fn rsc_run_parse_args(name: &str, program_args: &[&str]) -> (String, String) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_parse_args_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, PARSE_ARGS).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .args(program_args)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    )
}

#[test]
fn parse_args_reads_flags_and_positional_arguments() {
    let (stdout, _) = rsc_run_parse_args(
        "flags",
        &["in.txt", "--port=9000", "--verbose", "--", "--x"],
    );

    assert_eq!(stdout, r#"9000 true ["in.txt", "--x"]"#);
}

#[test]
fn parse_args_refuses_a_flag_given_twice() {
    let (_, stderr) = rsc_run_parse_args("twice", &["--port=1", "--port=2"]);

    assert!(stderr.contains("`--port` is given twice"), "{stderr}");
}

#[test]
fn env_names_the_user_their_home_and_the_machine() {
    let dir: PathBuf = std::env::temp_dir().join(format!("rsc_env_user_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(
        &file,
        r#"use std/env::{Env, Error}

pub fn main() -> Result<(), Error> !Env {
    println("${Env.home_dir()?.len() > 0} ${Env.user_name()?.len() > 0} ${Env.hostname()?.len() > 0}")
    Ok(())
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "true true true"
    );
}
