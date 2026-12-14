//! A warning is advice about a program that is valid: every way `rsc` checks
//! or runs a program prints it and goes on, and `rsc fix` applies its fix.

use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(60);

const MANIFEST: &str = "[package]\nname = \"advice\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

const MAIN: &str = r#"use std/http::{Request, Response, Error}

pub fn main() {
    let done = true
    if done == true {
        println("finished")
    }
}

pub fn routes(req: Request) -> Result<Response, Error> {
    Ok(http::text("served"))
}

test "still runs" {
    assert_eq(1, 1)
}
"#;

const WARNING: &str = "warning[lint]: a comparison with `true` or `false` is written without it";

struct Project {
    dir: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rsc_warnings_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("rsc.toml"), MANIFEST).unwrap();
        fs::write(dir.join("src/main.rsx"), MAIN).unwrap();
        Self { dir }
    }

    fn rsc(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rsc"));
        command
            .args(args)
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// The outcome of `rsc <args>`: whether it succeeded, what it printed to
    /// stdout and what to stderr.
    fn outcome(&self, args: &[&str]) -> (bool, String, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = self.rsc(args).output().unwrap();
        (
            status.success(),
            String::from_utf8_lossy(&stdout).into_owned(),
            String::from_utf8_lossy(&stderr).into_owned(),
        )
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn rsc_check_prints_the_warning_and_succeeds() {
    let project = Project::new("check");

    let (succeeded, stdout, stderr) = project.outcome(&["check", "."]);

    assert!(
        succeeded && stdout.starts_with("ok: checked") && stderr.contains(WARNING),
        "{stdout}\n{stderr}"
    );
}

#[test]
fn rsc_check_json_gives_the_warning_a_severity_and_is_ok() {
    let project = Project::new("json");

    let (succeeded, stdout, _) = project.outcome(&["check", ".", "--json"]);

    assert!(
        succeeded
            && stdout.contains("\"ok\":true")
            && stdout.contains("\"severity\":\"warning\",\"phase\":\"lint\""),
        "{stdout}"
    );
}

#[test]
fn rsc_run_prints_the_warning_and_runs_the_program() {
    let project = Project::new("run");

    let (succeeded, stdout, stderr) = project.outcome(&["run", "."]);

    assert!(
        succeeded && stdout.trim() == "finished" && stderr.contains(WARNING),
        "{stdout}\n{stderr}"
    );
}

#[test]
fn rsc_test_prints_the_warning_and_runs_the_tests() {
    let project = Project::new("test");

    let (succeeded, stdout, stderr) = project.outcome(&["test", "."]);

    assert!(
        succeeded && stdout.contains("PASS  still runs") && stderr.contains(WARNING),
        "{stdout}\n{stderr}"
    );
}

#[test]
fn rsc_build_prints_the_warning_and_builds() {
    let project = Project::new("build");

    let (succeeded, _, stderr) = project.outcome(&["build", ".", "-o", "advice-bin"]);

    assert!(
        succeeded && project.dir.join("advice-bin").is_file() && stderr.contains(WARNING),
        "{stderr}"
    );
}

#[test]
fn rsc_dev_prints_the_warning_and_serves() {
    let project = Project::new("dev");
    fs::write(
        project.dir.join("src/main.rsx"),
        MAIN.replace("use std/http::{Request,", "use std/http::{Http, HttpServer, Request,")
            .replace(
                "pub fn main() {",
                "pub fn main() -> Result<(), Error> !Http {",
            )
            .replace(
                "        println(\"finished\")\n    }\n}",
                "        println(\"finished\")\n    }\n    Http.serve(routes, HttpServer { address: \"127.0.0.1:0\" })\n}",
            ),
    )
    .unwrap();
    let database = project.dir.join("dev.sqlite").display().to_string();
    let log = project.dir.join("server.log");
    let output = fs::File::create(&log).unwrap();
    let _server = Running(
        project
            .rsc(&["dev", ".", "--db", &database])
            .stdout(output.try_clone().unwrap())
            .stderr(output)
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    let address = loop {
        let printed = fs::read_to_string(&log).unwrap_or_default();
        if let Some(address) = announced_address(&printed) {
            break address;
        }
        assert!(started.elapsed() < LIMIT, "the server printed:\n{printed}");
        thread::sleep(Duration::from_millis(20));
    };

    let served = get(&address, "/anything");

    assert!(
        served.ends_with("served")
            && fs::read_to_string(&log).unwrap().matches(WARNING).count() == 1,
        "{served}"
    );
}

#[test]
fn rsc_fix_applies_the_fix_of_a_warning() {
    let project = Project::new("fix");
    let main = project.dir.join("src/main.rsx");
    fs::write(
        &main,
        "pub fn main() {\n    var count = 1\n    println(\"${count}\")\n}\n",
    )
    .unwrap();

    let (succeeded, _, _) = project.outcome(&["fix", "."]);
    let fixed = fs::read_to_string(&main).unwrap();

    assert!(
        succeeded && fixed.contains("    let count = 1") && !fixed.contains("var"),
        "{fixed}"
    );
}

fn announced_address(printed: &str) -> Option<String> {
    let after = printed.split_once("http://")?.1;
    let end = after.find(|c: char| c.is_whitespace())?;
    Some(after[..end].to_string())
}

fn get(address: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}
