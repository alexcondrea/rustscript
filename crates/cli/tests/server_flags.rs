//! A server is a call of `main`: `rsc dev` takes no server flag, and a
//! program with `routes` but no `main` is told how to serve it.

use std::{fs, path::PathBuf, process::Command};

const ROUTES: &str = r#"use std/http::{Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    Ok(Response { status: 200, body: req.path })
}
"#;

/// The standard error of `rsc <command> <flags> app.rsx` for [`ROUTES`],
/// and whether it failed.
fn rsc_with(name: &str, command: &str, flags: &[&str]) -> (String, bool) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_server_flags_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.rsx");
    fs::write(&file, ROUTES).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg(command)
        .args(flags)
        .arg(&file)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
        !output.status.success(),
    )
}

#[test]
fn rsc_dev_refuses_a_server_flag_and_names_the_field_of_main_instead() {
    let (stderr, failed) = rsc_with("port", "dev", &["--port", "8080"]);

    assert!(
        failed
            && stderr.starts_with(
                "error: `rsc dev` has no flag `--port`; the program sets up its server in `main`"
            )
            && stderr.contains("HttpServer { address:"),
        "{stderr}"
    );
}

#[test]
fn rsc_dev_refuses_every_server_flag_it_had() {
    for flag in [
        "--tls-cert",
        "--tls-key",
        "--tls-client-ca",
        "--body-limit",
        "--request-timeout",
    ] {
        let (stderr, failed) = rsc_with(&flag[2..], "dev", &[flag, "1"]);
        assert!(
            failed && stderr.contains(&format!("has no flag `{flag}`")),
            "{flag}: {stderr}"
        );
    }
}

#[test]
fn rsc_dev_of_routes_without_main_shows_the_main_that_serves_it() {
    let (stderr, failed) = rsc_with("no_main", "dev", &[]);

    assert!(
        failed
            && stderr.contains("has no `pub fn main()`; a server is started by `main`")
            && stderr.contains(
                "pub fn main() -> Result<(), Error> !Http {\n        Http.serve(routes)\n    }"
            ),
        "{stderr}"
    );
}

#[test]
fn rsc_run_of_routes_without_main_shows_the_main_that_serves_it() {
    let (stderr, failed) = rsc_with("run_no_main", "run", &[]);

    assert!(failed && stderr.contains("Http.serve(routes)"), "{stderr}");
}

#[test]
fn rsc_build_of_routes_without_main_shows_the_main_that_serves_it() {
    let (stderr, failed) = rsc_with("build_no_main", "build", &[]);

    assert!(failed && stderr.contains("Http.serve(routes)"), "{stderr}");
}
