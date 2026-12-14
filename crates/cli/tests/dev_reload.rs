//! `rsc dev` runs `main` in a process of its own and runs it afresh when a
//! source file changes: a program that still checks replaces the running
//! one, a program that does not leaves it running, and the program ends
//! with `rsc dev`.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};

const LIMIT: Duration = Duration::from_secs(30);

/// A program whose server answers every request with `answer`.
fn program(answer: &str) -> String {
    format!(
        r#"use std/http::{{Http, HttpServer, Request, Response, Error}}

fn routes(req: Request) -> Result<Response, Error> {{
    Ok(http::text("{answer}"))
}}

pub fn main() -> Result<(), Error> !Http {{
    Http.serve(routes, HttpServer {{ address: "127.0.0.1:0" }})
}}
"#
    )
}

/// A running `rsc dev`, ended when the test is over, however it ends.
struct Dev {
    child: Child,
    stdout: BufReader<ChildStdout>,
    stderr: BufReader<ChildStderr>,
    file: PathBuf,
    dir: PathBuf,
}

impl Drop for Dev {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// `rsc dev` of a program that answers `answer`, started.
fn start(name: &str, answer: &str) -> Dev {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_dev_reload_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.rsx");
    fs::write(&file, program(answer)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .args(["dev", "app.rsx", "--db", ":memory:"])
        .current_dir(&dir)
        .env_remove("RSC_LOG_LEVEL")
        .env_remove("RSC_LOG_FORMAT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let stderr = BufReader::new(child.stderr.take().unwrap());
    Dev {
        child,
        stdout,
        stderr,
        file,
        dir,
    }
}

/// The next line of `reader` that has `part`, without the lines before it.
fn line_with(reader: &mut impl BufRead, part: &str) -> String {
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line).unwrap();
        assert!(read > 0, "`rsc dev` ended before it printed `{part}`");
        if line.contains(part) {
            return line.trim().to_string();
        }
    }
}

impl Dev {
    /// The address the next server of the program logged that it serves on.
    fn http_address(&mut self) -> String {
        let line = line_with(&mut self.stderr, "serving HTTP");
        line.rsplit("address=http://").next().unwrap().to_string()
    }

    /// Writes `source` as the program; a moment later, so that its time of
    /// change differs from the one before.
    fn change_to(&self, source: &str) {
        std::thread::sleep(Duration::from_millis(50));
        fs::write(&self.file, source).unwrap();
    }
}

/// The body of a GET of `/`, or `None` when nothing answers.
fn get(address: &str) -> Option<String> {
    let mut stream = TcpStream::connect(address).ok()?;
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    write!(
        stream,
        "GET / HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    Some(response.split_once("\r\n\r\n")?.1.to_string())
}

#[test]
fn a_changed_program_is_run_afresh() {
    let mut dev = start("changed", "first");
    let first = dev.http_address();
    let before = get(&first);

    dev.change_to(&program("second"));
    line_with(&mut dev.stdout, "reloaded");
    let second = dev.http_address();

    assert_eq!(
        (before, get(&second)),
        (Some("first".to_string()), Some("second".to_string()))
    );
}

#[test]
fn a_change_that_does_not_check_leaves_the_running_program() {
    let mut dev = start("broken", "first");
    let address = dev.http_address();

    dev.change_to("pub fn main() -> Result<(), Error> !Http {\n    Http.serve(nothing)\n}\n");
    line_with(&mut dev.stderr, "error");

    assert_eq!(get(&address), Some("first".to_string()));
}

#[test]
fn the_program_ends_with_rsc_dev() {
    let mut dev = start("ends", "first");
    let address = dev.http_address();

    dev.child.kill().unwrap();
    dev.child.wait().unwrap();
    let started = Instant::now();
    while get(&address).is_some() && started.elapsed() < LIMIT {
        std::thread::sleep(Duration::from_millis(20));
    }

    assert_eq!(get(&address), None);
}
