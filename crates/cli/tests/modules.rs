//! A project with modules works through every way `rsc` runs a program:
//! `rsc check`, `rsc run`, `rsc test`, a request to `rsc dev`, the types it
//! writes for a frontend, and a binary built by `rsc build`.

use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(60);

const MANIFEST: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

const MAIN: &str = r#"use std/http::{Method, Request, Response, Error}
use billing::{Invoice}
use shipping

pub fn main() {
    let invoice = billing::first()
    println("${invoice} ${billing::total([invoice])} ${shipping::total([2, 3])}")
}

pub fn routes(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Get, ["invoice"]) => Ok(http::json(billing::first())),
        (Method::Get, ["deep"]) => Ok(http::text("${shipping::depth(0)}")),
        _ => Ok(http::not_found()),
    }
}

test "totals of both modules" {
    assert_eq(billing::total([billing::first()]) + shipping::total([1]), 15)
}
"#;

const BILLING: &str = r#"use std/list

pub struct Invoice {
    pub id: Int,
    pub amount: Int,
}

pub struct Row {
    pub position: Int,
}

pub fn first() -> Invoice {
    Invoice { id: 1, amount: 12 }
}

pub fn total(invoices: List<Invoice>) -> Int {
    let amounts = for invoice in invoices {
        invoice.amount
    }
    amounts.sum() + fee()
}

fn fee() -> Int {
    1
}

test "fee of the billing module" {
    assert_eq(fee(), 1)
}
"#;

const SHIPPING: &str = r#"use std/list

pub struct Row {
    pub weight: Int,
}

pub fn total(weights: List<Int>) -> Int {
    weights.sum() * 2
}

pub fn depth(n: Int) -> Int {
    depth(n + 1)
}
"#;

struct Project {
    dir: PathBuf,
}

impl Project {
    /// The shop with the modules `billing` and `shipping`.
    fn new(name: &str) -> Self {
        Self::with_files(
            name,
            &[
                ("rsc.toml", MANIFEST),
                ("src/main.rsx", MAIN),
                ("src/billing/invoice.rsx", BILLING),
                ("src/shipping/parcel.rsx", SHIPPING),
            ],
        )
    }

    fn with_files(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("rsc_modules_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, content) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        Self { dir }
    }

    /// The shop with a `main` that serves `routes` on a free port, for
    /// `rsc dev`.
    fn serving_from_main(&self) -> &Self {
        let main = MAIN
            .replace("use std/http::{Method,", "use std/http::{Http, HttpServer, Method,")
            .replace(
                "pub fn main() {\n    let invoice = billing::first()\n    println(\"${invoice} ${billing::total([invoice])} ${shipping::total([2, 3])}\")\n}",
                "pub fn main() -> Result<(), Error> !Http {\n    Http.serve(routes, HttpServer { address: \"127.0.0.1:0\" })\n}",
            );
        assert_ne!(main, MAIN);
        fs::write(self.dir.join("src/main.rsx"), main).unwrap();
        self
    }

    /// What the binary `name` in the project directory prints. `rsc build`
    /// unpacks a binary below the home directory, so that is the project.
    fn run_binary(&self, name: &str) -> String {
        let binary = self.dir.join(name);
        if !binary.is_file() {
            return String::new();
        }
        let mut command = Command::new(&binary);
        command
            .current_dir(&self.dir)
            .env("HOME", &self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        output_of(command)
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

/// What the command printed, with the directory of the project cut out.
fn output_of(mut command: Command) -> String {
    let mut running = Running(command.spawn().unwrap());
    let started = Instant::now();
    while running.0.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < LIMIT,
            "the command did not end within {LIMIT:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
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
    printed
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

#[test]
fn rsc_run_prints_values_of_module_types_as_written() {
    let project = Project::new("run");

    let printed = output_of(project.rsc(&["run", "."]));

    assert_eq!(printed.trim(), "Invoice { id: 1, amount: 12 } 13 10");
}

#[test]
fn rsc_test_runs_the_tests_of_every_module() {
    let project = Project::new("test");

    let printed = output_of(project.rsc(&["test", "."]));

    assert!(
        printed.contains("PASS  totals of both modules")
            && printed.contains("PASS  fee of the billing module")
            && printed.contains("2 passed; 0 failed"),
        "{printed}"
    );
}

#[test]
fn rsc_check_json_names_a_private_function_as_written() {
    let project = Project::new("check_json");
    fs::write(
        project.dir.join("src/main.rsx"),
        MAIN.replace("shipping::total([2, 3])", "billing::fee()"),
    )
    .unwrap();

    let printed = output_of(project.rsc(&["check", ".", "--json"]));

    assert!(
        printed.contains("\"message\":\"function `fee` is private to module `billing`\""),
        "{printed}"
    );
}

#[test]
fn rsc_dev_serves_a_type_of_a_module_and_names_functions_as_written() {
    let project = Project::new("dev");
    let database = project.dir.join("dev.sqlite").display().to_string();
    let (_server, address) = serving(
        &mut project
            .serving_from_main()
            .rsc(&["dev", ".", "--db", &database]),
        &project.dir,
    );

    let (invoice, deep) = (get(&address, "/invoice"), get(&address, "/deep"));
    let log = fs::read_to_string(project.dir.join("server.log")).unwrap_or_default();

    assert!(
        invoice.ends_with("{\"id\":1,\"amount\":12}")
            && deep.ends_with("{\"error\":\"internal error\"}")
            && log.contains("call depth exceeded 1000 nested calls in `depth`"),
        "invoice: {invoice}\ndeep: {deep}\nlog: {log}"
    );
}

#[test]
fn rsc_dev_writes_the_types_of_modules_under_the_names_they_are_written_with() {
    let project = Project::new("dts");
    let database = project.dir.join("dev.sqlite").display().to_string();
    let (_server, _address) = serving(
        &mut project
            .serving_from_main()
            .rsc(&["dev", ".", "--db", &database]),
        &project.dir,
    );

    let types = fs::read_to_string(project.dir.join(".rsc/types.d.ts")).unwrap_or_default();

    assert!(
        types.contains("export interface Invoice {\n  id: number;\n  amount: number;\n}")
            && types.matches("export interface Row {").count() == 1
            && types.is_ascii(),
        "{types}"
    );
}

#[test]
fn binary_built_by_rsc_build_runs_a_project_with_modules() {
    let project = Project::new("build");

    let built = output_of(project.rsc(&["build", ".", "-o", "shop-bin"]));
    let printed = project.run_binary("shop-bin");

    assert_eq!(
        printed.trim(),
        "Invoice { id: 1, amount: 12 } 13 10",
        "build said: {built}"
    );
}

#[test]
fn binary_built_by_rsc_build_serves_from_main_with_functions_of_standard_modules() {
    let project = Project::with_files(
        "serve",
        &[
            ("rsc.toml", MANIFEST),
            (
                "src/main.rsx",
                r#"use std/http::{Http, HttpServer, Method, Request, Response, Error}
use std/json
use std/crypto

struct Degree {
    id: Int,
    title: String,
}

pub fn main() -> Result<(), Error> !Http {
    Http.serve(routes, HttpServer { address: "127.0.0.1:0" })
}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    match (req.method, req.segments) {
        (Method::Get, ["degree"]) => {
            let raw = json::encode(Degree { id: 7, title: req.query["title"] ?? "none" })
            match json::decode<Degree>(raw) {
                Ok(degree) => Ok(http::json(degree, 201)),
                Err(error) => Ok(http::bad_request(error.message)),
            }
        }
        (Method::Get, ["digest"]) => Ok(http::text("${crypto::hash(Bytes.from_utf8("a")).to_hex().len()}")),
        _ => Ok(Http.static_file("web/dist", req) ?? http::not_found()),
    }
}
"#,
            ),
            ("web/dist/index.html", "<h1>shop</h1>"),
            ("web/dist/app.js", "run()"),
        ],
    );
    let built = output_of(project.rsc(&["build", ".", "-o", "shop-bin", "--static", "web/dist"]));
    fs::remove_dir_all(project.dir.join("web")).unwrap();
    let (_server, address) = serving(
        Command::new(project.dir.join("shop-bin"))
            .current_dir(&project.dir)
            .env("HOME", &project.dir),
        &project.dir,
    );

    let (degree, digest, script, page) = (
        get(&address, "/degree?title=Law"),
        get(&address, "/digest"),
        get(&address, "/app.js"),
        get(&address, "/orders/7"),
    );

    assert!(
        degree.starts_with("HTTP/1.1 201")
            && degree.ends_with("{\"id\":7,\"title\":\"Law\"}")
            && digest.ends_with("64")
            && script.ends_with("run()")
            && page.ends_with("<h1>shop</h1>"),
        "build said: {built}\ndegree: {degree}\ndigest: {digest}\nscript: {script}\npage: {page}"
    );
}

#[test]
fn binary_built_by_rsc_build_keeps_the_modules_of_a_package() {
    let project = Project::with_files(
        "build_package",
        &[
            (
                "app/rsc.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ntags = { path = \"../labels\" }\n",
            ),
            (
                "app/src/main.rsx",
                "use tags\nuse tags/render::{Badge}\n\npub fn main() {\n    let badge: Badge = render::badge(\"ok\")\n    println(\"${tags::shown(\"ok\")} ${badge}\")\n}\n",
            ),
            (
                "labels/rsc.toml",
                "[package]\nname = \"labels\"\nversion = \"0.1.0\"\nkind = \"pure\"\n",
            ),
            (
                "labels/src/labels.rsx",
                "pub fn shown(text: String) -> String {\n    \"[${text}]\"\n}\n",
            ),
            (
                "labels/src/render/badge.rsx",
                "pub struct Badge {\n    pub label: String,\n}\n\npub fn badge(text: String) -> Badge {\n    Badge { label: text }\n}\n",
            ),
        ],
    );

    let built = output_of(project.rsc(&["build", "app", "-o", "tags-bin"]));
    let printed = project.run_binary("tags-bin");

    assert_eq!(
        printed.trim(),
        "[ok] Badge { label: \"ok\" }",
        "build said: {built}"
    );
}

#[test]
fn rsc_symbols_lists_a_name_that_two_modules_have_with_each_module() {
    let project = Project::new("symbols");

    let printed = output_of(project.rsc(&["symbols", "--json", "."]));

    assert!(
        printed.contains("\"name\":\"total\",\"module\":\"billing\"")
            && printed.contains("\"name\":\"total\",\"module\":\"shipping\"")
            && printed.contains("\"name\":\"main\",\"module\":\"\""),
        "{printed}"
    );
}

const READ_STATIC: &str = r#"use std/fs::{Fs, Error, ErrorKind}

pub fn main() -> Result<(), Error> !Fs {
    let text = Fs.read_static("mail/welcome.txt")?.to_utf8()
    let missing = match Fs.read_static("mail/gone.txt") {
        Ok(_) => "found",
        Err(e) => if e.kind == ErrorKind::NotFound { "missing" } else { "other" },
    }
    let outside = match Fs.read_static("../rsc.toml") {
        Ok(_) => "read",
        Err(e) => if e.kind == ErrorKind::Invalid { "refused" } else { "other" },
    }
    println("${text} ${missing} ${outside}")
    Ok(())
}
"#;

#[test]
fn binary_built_with_a_static_folder_reads_its_files() {
    let project = Project::with_files(
        "read_static",
        &[
            ("rsc.toml", MANIFEST),
            ("src/main.rsx", READ_STATIC),
            ("assets/mail/welcome.txt", "hello"),
        ],
    );

    let built = output_of(project.rsc(&["build", ".", "-o", "static-bin", "--static", "assets"]));
    let printed = project.run_binary("static-bin");

    assert_eq!(
        printed.trim(),
        "hello missing refused",
        "build said: {built}"
    );
}

#[test]
fn a_program_without_a_static_folder_finds_no_static_file() {
    let project = Project::with_files(
        "no_static",
        &[("rsc.toml", MANIFEST), ("src/main.rsx", READ_STATIC)],
    );

    let printed = output_of(project.rsc(&["run", "."]));

    assert!(printed.contains("has no static folder"), "{printed}");
}
