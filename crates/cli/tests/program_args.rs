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
