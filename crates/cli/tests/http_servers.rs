//! A server of `Http.serve` is started by `main` and runs until the program
//! is told to stop: SIGTERM stops every server of the program, `Http.serve`
//! and `Net.serve_tcp` alike, and the program goes on after the call.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};

const LIMIT: Duration = Duration::from_secs(30);

/// A running `rsc run`, ended when the test is over, however it ends.
struct Running {
    child: Child,
    stdout: BufReader<ChildStdout>,
    stderr: BufReader<ChildStderr>,
    dir: PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// `rsc run` of `source`, started.
fn start(name: &str, source: &str) -> Running {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_http_servers_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("server.rsx");
    fs::write(&file, source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .env_remove("RSC_LOG_LEVEL")
        .env_remove("RSC_LOG_FORMAT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let stderr = BufReader::new(child.stderr.take().unwrap());
    Running {
        child,
        stdout,
        stderr,
        dir,
    }
}

impl Running {
    /// The next line of the standard error that has `part`, without the
    /// lines before it.
    fn line_with(&mut self, part: &str) -> String {
        let mut line = String::new();
        loop {
            line.clear();
            let read = self.stderr.read_line(&mut line).unwrap();
            assert!(read > 0, "the program ended before it printed `{part}`");
            if line.contains(part) {
                return line.trim().to_string();
            }
        }
    }

    /// The address the next `Http.serve` logged that it serves on.
    fn http_address(&mut self) -> String {
        let line = self.line_with("serving HTTP");
        line.rsplit("address=http://").next().unwrap().to_string()
    }

    /// Sends SIGTERM; what the program printed, the rest of its standard
    /// error and its exit code.
    fn stop(mut self) -> (String, String, Option<i32>) {
        let status = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        let started = Instant::now();
        let exit = loop {
            if let Some(exit) = self.child.try_wait().unwrap() {
                break exit;
            }
            assert!(started.elapsed() < LIMIT, "the program did not stop");
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut printed = String::new();
        self.stdout.read_to_string(&mut printed).unwrap();
        let mut rest = String::new();
        self.stderr.read_to_string(&mut rest).unwrap();
        (printed.trim().to_string(), rest, exit.code())
    }
}

/// The status line and the body of a GET of `path`.
fn get(address: &str, path: &str) -> (String, String) {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    let status = response.lines().next().unwrap_or("").to_string();
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    (status, body)
}

const SERVED_FROM_MAIN: &str = r#"use std/http::{Http, HttpServer, Method, Request, Response, Error}
use std/sql::{Sql}

struct Visit { id: Int }

fn routes(req: Request) -> Result<Response, Error> !Sql, !Http {
    match (req.method, req.segments) {
        (Method::Get, ["count"]) => {
            let visits = Sql.query<Visit>("SELECT id FROM visit")?
            Ok(http::text("${visits.len()}"))
        }
        (Method::Get, ["nested"]) => {
            let _ = Http.serve(fn(_req: Request) -> Result<Response, Error> { Ok(http::text("inner")) })
            Ok(http::text("served"))
        }
        _ => Ok(http::not_found()),
    }
}

pub fn main() -> Result<(), Error> !Http, !Sql {
    Sql.execute("CREATE TABLE visit (id INTEGER PRIMARY KEY)")?
    Sql.execute("INSERT INTO visit DEFAULT VALUES")?
    Sql.execute("INSERT INTO visit DEFAULT VALUES")?
    let served = Http.serve(routes, HttpServer { address: "127.0.0.1:0" })
    println("stopped ${served}")
    println("main goes on")
    Ok(())
}
"#;

#[test]
fn main_serves_through_http_serve_and_goes_on_after_sigterm() {
    let mut running = start("main", SERVED_FROM_MAIN);
    let address = running.http_address();
    let answers = [get(&address, "/count"), get(&address, "/missing")];

    let (printed, _, code) = running.stop();

    assert_eq!(
        (answers, printed, code),
        (
            [
                ("HTTP/1.1 200 OK".to_string(), "2".to_string()),
                (
                    "HTTP/1.1 404 Not Found".to_string(),
                    "{\"error\":\"Not found\"}".to_string()
                ),
            ],
            "stopped Ok(())\nmain goes on".to_string(),
            Some(0)
        )
    );
}

#[test]
fn http_serve_inside_a_request_is_a_runtime_error_of_that_request() {
    let mut running = start("nested", SERVED_FROM_MAIN);
    let address = running.http_address();
    let answer = get(&address, "/nested");
    let logged = running.line_with("[ERROR]");

    let (_, _, code) = running.stop();

    assert_eq!(
        (
            answer.0.as_str(),
            logged.contains("`Http.serve` is called while a request of `Http.serve` is answered"),
            logged.contains("server.rsx:"),
            code
        ),
        ("HTTP/1.1 500 Internal Server Error", true, true, Some(0))
    );
}

const HTTP_AND_TCP: &str = r#"use std/http::{Http, HttpServer, Request, Response, Error}
use std/net::{Net, Connection}

fn hello(req: Request) -> Result<Response, Error> {
    Ok(http::text("hello ${req.path}"))
}

fn echo(connection: Connection) -> Result<(), Error> !Net {
    let data = Net.read(connection, 1024, 5000)?
    Net.write(connection, data)
}

pub fn main() -> Result<(), Error> !Http, !Net {
    let listener = Net.listen("127.0.0.1:0")?
    println(listener.address)
    let (http, tcp) = concurrent(
        fn() !Http { Http.serve(hello, HttpServer { address: "127.0.0.1:0" }) },
        fn() !Net { Net.serve_tcp(listener, echo) },
    )
    println("http ${http}")
    println("tcp ${tcp}")
    Ok(())
}
"#;

#[test]
fn one_sigterm_stops_an_http_and_a_tcp_server_running_next_to_each_other() {
    let mut running = start("both", HTTP_AND_TCP);
    let mut tcp = String::new();
    running.stdout.read_line(&mut tcp).unwrap();
    let tcp = tcp.trim().to_string();
    let http = running.http_address();
    let web = get(&http, "/a");
    let mut stream = TcpStream::connect(&tcp).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    stream.write_all(b"ping").unwrap();
    let mut echoed = String::new();
    stream.read_to_string(&mut echoed).unwrap();

    let (printed, _, code) = running.stop();

    assert_eq!(
        (web.1, echoed, printed, code),
        (
            "hello /a".to_string(),
            "ping".to_string(),
            "http Ok(())\ntcp Ok(())".to_string(),
            Some(0)
        )
    );
}

const WORKER_NEXT_TO_SERVER: &str = r#"use std/http::{Http, HttpServer, Request, Response, Error}
use std/state::{State}
use std/clock::{Clock}

fn progress(req: Request) -> Result<Response, Error> !State {
    let done: Int = State.get<Int>("done") ?? 0
    Ok(http::text("${done}"))
}

fn work() !State, !Clock {
    for step in 1..6 {
        Clock.sleep_ms(20)
        State.set("done", step)
    }
}

pub fn main() -> Result<(), Error> !Http, !State, !Clock {
    let (served, _) = concurrent(
        fn() !Http, !State { Http.serve(progress, HttpServer { address: "127.0.0.1:0" }) },
        fn() !State, !Clock { work() },
    )
    println("stopped ${served}")
    Ok(())
}
"#;

#[test]
fn a_worker_runs_next_to_the_http_server() {
    let mut running = start("worker", WORKER_NEXT_TO_SERVER);
    let address = running.http_address();
    let started = Instant::now();
    let mut done = get(&address, "/").1;
    while done != "5" && started.elapsed() < LIMIT {
        std::thread::sleep(Duration::from_millis(20));
        done = get(&address, "/").1;
    }

    let (printed, _, code) = running.stop();

    assert_eq!(
        (done.as_str(), printed.as_str(), code),
        ("5", "stopped Ok(())", Some(0))
    );
}

#[test]
fn an_address_that_cannot_be_held_is_an_err_of_http_serve() {
    let mut running = start(
        "address",
        r#"use std/http::{Http, HttpServer, Request, Response, Error}

pub fn main() !Http {
    let served = Http.serve(fn(_req: Request) -> Result<Response, Error> { Ok(http::text("")) }, HttpServer { address: "127.0.0.1:99999" })
    println("${served}")
    let limited = Http.serve(fn(_req: Request) -> Result<Response, Error> { Ok(http::text("")) }, HttpServer { address: "127.0.0.1:0", body_limit: 0 })
    println("${limited}")
}
"#,
    );
    let started = Instant::now();
    while running.child.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < LIMIT, "the program did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut printed = String::new();
    running.stdout.read_to_string(&mut printed).unwrap();

    let lines: Vec<&str> = printed.lines().collect();

    assert_eq!(
        (
            lines[0].starts_with("Err(Error { message: \"cannot hold `127.0.0.1:99999`"),
            lines[1]
        ),
        (
            true,
            "Err(Error { message: \"`body_limit` is the largest request body in bytes, 1 or more; found 0\", kind: ErrorKind::Invalid, cause: None })"
        )
    );
}

#[test]
fn settings_out_of_range_and_missing_tls_files_are_an_err_of_http_serve() {
    let mut running = start(
        "settings",
        r#"use std/http::{Http, HttpServer, HttpTls, Request, Response, Error}

fn answer(_req: Request) -> Result<Response, Error> {
    Ok(http::text(""))
}

pub fn main() !Http {
    let timeout = Http.serve(answer, HttpServer { address: "127.0.0.1:0", request_timeout_ms: Some(0) })
    println("${timeout}")
    let tls = Http.serve(answer, HttpServer { address: "127.0.0.1:0", tls: Some(HttpTls { certificate: "missing-cert.pem", key: "missing-key.pem" }) })
    match tls {
        Err(error) => println("${error.kind}"),
        Ok(_) => println("served"),
    }
}
"#,
    );
    let started = Instant::now();
    while running.child.try_wait().unwrap().is_none() {
        assert!(started.elapsed() < LIMIT, "the program did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut printed = String::new();
    running.stdout.read_to_string(&mut printed).unwrap();

    let lines: Vec<&str> = printed.lines().collect();

    assert_eq!(
        (
            lines[0].contains("`request_timeout_ms`"),
            lines.get(1).copied()
        ),
        (true, Some("ErrorKind::Invalid")),
        "{printed}"
    );
}

const LIMITED: &str = r#"use std/http::{Http, HttpServer, Method, Request, Response, Error}
use std/clock::{Clock}

fn routes(req: Request) -> Result<Response, Error> !Clock {
    match (req.method, req.segments) {
        (Method::Get, ["slow"]) => {
            Clock.sleep_ms(1000)
            Ok(http::text("late"))
        }
        _ => Ok(http::text("${req.body.len()}")),
    }
}

pub fn main() !Http, !Clock {
    let served = Http.serve(routes, HttpServer { address: "127.0.0.1:0", body_limit: 8, request_timeout_ms: Some(200) })
    println("stopped ${served}")
}
"#;

/// The status line of a POST of `body`.
fn post(address: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    write!(
        stream,
        "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response.lines().next().unwrap_or("").to_string()
}

#[test]
fn http_server_answers_a_body_over_its_limit_400_and_a_request_over_its_time_503() {
    let mut running = start("limited", LIMITED);
    let address = running.http_address();
    let answers = [
        post(&address, "short"),
        post(&address, "far too long"),
        get(&address, "/slow").0,
    ];

    let (printed, _, _) = running.stop();

    assert_eq!(
        (answers, printed.as_str()),
        (
            [
                "HTTP/1.1 200 OK".to_string(),
                "HTTP/1.1 400 Bad Request".to_string(),
                "HTTP/1.1 503 Service Unavailable".to_string()
            ],
            "stopped Ok(())"
        )
    );
}

fn testdata(name: &str) -> String {
    format!(
        "{}/../leafs/testdata/tls/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

const OVER_TLS: &str = r#"use std/http::{Http, HttpServer, HttpTls, ClientRequest, Tls, Request, Response, Error}
use std/fs::{Fs}
use std/clock::{Clock}

fn hello(req: Request) -> Result<Response, Error> {
    Ok(http::text("secure ${req.secure}"))
}

fn ask(root: String) !Http, !Clock {
    var answer = "no answer"
    for _ in 0..100 {
        match Http.send(ClientRequest { url: "https://localhost:PORT/", tls: Tls { root_certificates: root }, timeout_ms: 5000 }) {
            Ok(res) => {
                answer = res.body
                break
            }
            Err(_) => Clock.sleep_ms(50),
        }
    }
    println(answer)
}

pub fn main() -> Result<(), Error> !Http, !Fs, !Clock {
    let root = Fs.read_text("CA")?
    let tls = HttpTls { certificate: "CERT", key: "KEY" }
    let (served, _) = concurrent(
        fn() !Http { Http.serve(hello, HttpServer { address: "127.0.0.1:PORT", tls: Some(tls) }) },
        fn() !Http, !Clock { ask(root) },
    )
    println("stopped ${served}")
    Ok(())
}
"#;

#[test]
fn http_server_with_tls_files_answers_https() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let source = OVER_TLS
        .replace("PORT", &port.to_string())
        .replace("CA", &testdata("ca.pem"))
        .replace("CERT", &testdata("server.pem"))
        .replace("KEY", &testdata("server.key"));
    let mut running = start("tls", &source);
    let mut answer = String::new();
    running.stdout.read_line(&mut answer).unwrap();

    let (printed, _, _) = running.stop();

    assert_eq!(
        (answer.trim(), printed.as_str()),
        ("secure true", "stopped Ok(())")
    );
}
