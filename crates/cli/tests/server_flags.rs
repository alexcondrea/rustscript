//! A server setting that cannot be read stops `rsc dev` before it serves:
//! the error names the flag and the form it takes.

use std::{fs, path::PathBuf, process::Command};

const ROUTES: &str = r#"use std/http::{Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    Ok(Response { status: 200, body: req.path })
}
"#;

/// The standard error of `rsc dev` with `flags`, and whether it failed.
fn dev_with(name: &str, flags: &[&str]) -> (String, bool) {
    dev_with_env(name, flags, None)
}

/// [`dev_with`] with `RSC_REQUEST_TIMEOUT` set to `timeout`, or unset.
fn dev_with_env(name: &str, flags: &[&str], timeout: Option<&str>) -> (String, bool) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_server_flags_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.rsx");
    fs::write(&file, ROUTES).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rsc"));
    command.arg("dev").args(flags).arg(&file);
    match timeout {
        Some(value) => command.env("RSC_REQUEST_TIMEOUT", value),
        None => command.env_remove("RSC_REQUEST_TIMEOUT"),
    };
    let output = command.output().unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
        !output.status.success(),
    )
}

#[test]
fn request_timeout_of_zero_stops_rsc_dev() {
    assert_eq!(
        dev_with("zero", &["--request-timeout", "0"]),
        (
            "error: `--request-timeout` is a number of milliseconds above zero, as in `--request-timeout 30000`; leave it out for no limit; found `0`".to_string(),
            true
        )
    );
}

#[test]
fn request_timeout_without_a_value_stops_rsc_dev() {
    assert_eq!(
        dev_with("missing", &["--request-timeout", "--port", "0"]),
        (
            "error: `--request-timeout` needs a value after it".to_string(),
            true
        )
    );
}

#[test]
fn request_timeout_from_the_environment_is_checked_as_the_flag_is() {
    assert_eq!(
        dev_with_env("environment", &[], Some("abc")),
        (
            "error: `--request-timeout` is a number of milliseconds above zero, as in `--request-timeout 30000`; leave it out for no limit; found `abc`".to_string(),
            true
        )
    );
}
