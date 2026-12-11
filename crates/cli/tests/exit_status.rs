//! `Env.exit(status)` ends the program with `status`; nothing after the
//! call runs.

use std::{fs, path::PathBuf, process::Command};

fn rsc_run(name: &str, source: &str) -> (Option<i32>, String) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_exit_status_{}_{name}", std::process::id()));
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
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
    )
}

#[test]
fn env_exit_ends_the_program_with_its_status() {
    let source = r#"use std/env::{Env}

fn stop() !Env {
    Env.exit(3)
}

pub fn main() !Env {
    println("before")
    stop()
    println("after")
}
"#;

    assert_eq!(rsc_run("three", source), (Some(3), "before".to_string()));
}

#[test]
fn env_exit_with_a_status_out_of_range_is_a_runtime_error() {
    let source = r#"use std/env::{Env}

pub fn main() !Env {
    Env.exit(Int.parse("300") ?? 0)
}
"#;

    assert_eq!(rsc_run("range", source).0, Some(1));
}
