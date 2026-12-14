//! Runaway recursion ends in a "call depth exceeded" error on every way into
//! a program: `rsc run`, `rsc test` and a request to a server of `rsc dev`. None of them
//! may end with the process overflowing its stack.

use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(30);

const RUNAWAY: &str = r#"use std/http::{Http, Method, Request, Response, Error}

fn depth(n: Int) -> Int {
    if n == 0 { 0 } else { 1 + depth(n - 1) }
}

pub fn main() {
    let _ = depth(1000000)
}

pub fn routes(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Get, ["deep"]) => Ok(http::text("${depth(1000000)}")),
        _ => Ok(http::text("fine")),
    }
}

test "deep" {
    assert_eq(depth(1000000), 0)
}
"#;

/// The `main` of [`RUNAWAY`] for `rsc dev`: it serves `routes` on a free port.
const SERVING_MAIN: &str = "pub fn main() -> Result<(), Error> !Http {\n    Http.serve(routes, HttpServer { address: \"127.0.0.1:0\" })\n}";

struct Project {
    dir: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rsc_recursion_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("app.rsx"), RUNAWAY).unwrap();
        let serving = RUNAWAY
            .replace(
                "pub fn main() {\n    let _ = depth(1000000)\n}",
                SERVING_MAIN,
            )
            .replace("{Http, Method,", "{Http, HttpServer, Method,");
        fs::write(dir.join("serve.rsx"), serving).unwrap();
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
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Ends the process when the test is over, however it ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What the command printed and whether it ended by itself (not by a signal).
fn output_of(mut command: Command) -> (String, bool) {
    let mut running = Running(command.spawn().unwrap());
    let started = Instant::now();
    let status = loop {
        if let Some(status) = running.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            started.elapsed() < LIMIT,
            "`rsc` did not end within {LIMIT:?}"
        );
        thread::sleep(Duration::from_millis(20));
    };
    let mut printed = String::new();
    running
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut printed)
        .unwrap();
    running
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut printed)
        .unwrap();
    (printed, status.code().is_some())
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

/// Starts a server on a port the system picks and returns it with the address
/// it announced. When the server ends or stays silent, the failure shows what
/// it printed.
fn serving(command: &mut Command, dir: &Path) -> (Running, String) {
    let log = dir.join("server.log");
    let output = fs::File::create(&log).unwrap();
    let mut running = Running(
        command
            .stdin(Stdio::null())
            .stdout(output.try_clone().unwrap())
            .stderr(output)
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    loop {
        let printed = fs::read_to_string(&log).unwrap_or_default();
        if let Some(port) = announced_port(&printed) {
            return (running, format!("127.0.0.1:{port}"));
        }
        let ended = running.0.try_wait().unwrap();
        assert!(
            ended.is_none(),
            "the server ended ({ended:?}) and printed:\n{printed}"
        );
        assert!(
            started.elapsed() < LIMIT,
            "the server announced no address within {LIMIT:?} and printed:\n{printed}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// The port in the first `http://host:port` of what a server printed, once
/// the address is followed by something, so that it is complete.
fn announced_port(printed: &str) -> Option<u16> {
    let after = printed.split_once("http://")?.1;
    let end = after.find(|c: char| c.is_whitespace())?;
    after[..end].rsplit(':').next()?.parse().ok()
}

fn database_in(dir: &Path) -> String {
    dir.join("dev.sqlite").display().to_string()
}

#[test]
fn rsc_run_ends_runaway_recursion_with_an_error() {
    let project = Project::new("run");

    let (printed, ended_by_itself) = output_of(project.rsc(&["run", "app.rsx"]));

    assert!(
        ended_by_itself && printed.contains("call depth exceeded"),
        "{printed}"
    );
}

#[test]
fn rsc_test_ends_runaway_recursion_with_a_failed_test() {
    let project = Project::new("test");

    let (printed, ended_by_itself) = output_of(project.rsc(&["test", "app.rsx"]));

    assert!(
        ended_by_itself && printed.contains("call depth exceeded"),
        "{printed}"
    );
}

#[test]
fn rsc_dev_answers_runaway_recursion_with_an_error_and_keeps_serving() {
    let project = Project::new("dev");
    let database = database_in(&project.dir);
    let (_server, address) = serving(
        &mut project.rsc(&["dev", "serve.rsx", "--db", &database]),
        &project.dir,
    );

    let (deep, after) = (get(&address, "/deep"), get(&address, "/other"));
    let log = fs::read_to_string(project.dir.join("server.log")).unwrap_or_default();

    assert!(
        deep.starts_with("HTTP/1.1 500")
            && log.contains("call depth exceeded")
            && after.ends_with("fine"),
        "deep: {deep}\nafter: {after}\nlog: {log}"
    );
}
