//! A server of `Net.serve_tcp` or `Net.serve_udp` runs until the program is
//! told to stop: SIGTERM ends the serve call, and the program goes on after
//! it.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::{fs, path::PathBuf};

const TCP_SERVER: &str = r#"use std/net::{Net, Connection, Error}
use std/text

fn echo(connection: Connection) -> Result<(), Error> !Net {
    let data = Net.read(connection, 1024, 5000)?
    if data.to_utf8() == "fail" {
        return Err(Error { message: "asked to fail" })
    }
    if data.to_utf8() == "crash" {
        let _ = Net.read(connection, data.len() - 5, 10)
    }
    Net.write(connection, data)
}

pub fn main() !Net {
    match Net.listen("127.0.0.1:0") {
        Ok(listener) => {
            println(listener.address)
            let served = Net.serve_tcp(listener, echo, 4)
            println("stopped ${served}")
        }
        Err(e) => println("listen: ${e}"),
    }
}
"#;

const UDP_SERVER: &str = r#"use std/net::{Net, Datagram, Error}

fn echo(datagram: Datagram) -> Bytes? {
    Some(datagram.data)
}

pub fn main() !Net {
    match Net.bind("127.0.0.1:0") {
        Ok(socket) => {
            println(socket.address)
            let served = Net.serve_udp(socket, echo)
            println("stopped ${served}")
        }
        Err(e) => println("bind: ${e}"),
    }
}
"#;

/// `rsc run` of `source`, started, and the first line it printed: the
/// address it serves on.
fn start(name: &str, source: &str) -> (Child, BufReader<std::process::ChildStdout>, String) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("rsc_net_servers_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("server.rsx");
    fs::write(&file, source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .arg("run")
        .arg(&file)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut address = String::new();
    stdout.read_line(&mut address).unwrap();
    let _ = fs::remove_dir_all(&dir);
    (child, stdout, address.trim().to_string())
}

/// Sends SIGTERM and answers with what was printed after the address, what
/// went to the standard error and whether the program exited cleanly.
fn stop(
    mut child: Child,
    mut stdout: BufReader<std::process::ChildStdout>,
) -> (String, String, bool) {
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let exit = child.wait().unwrap();
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (rest.trim().to_string(), stderr, exit.success())
}

fn ask_tcp(address: &str, text: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(text.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn sigterm_stops_a_tcp_server_and_the_program_goes_on() {
    let (child, stdout, address) = start("tcp", TCP_SERVER);
    let answers = [
        ask_tcp(&address, "ping"),
        ask_tcp(&address, "fail"),
        ask_tcp(&address, "crash"),
    ];

    let (rest, stderr, clean) = stop(child, stdout);

    assert_eq!(
        (
            answers,
            rest,
            stderr.contains("asked to fail"),
            stderr.contains("runtime error: `Net.read` requires `max > 0`"),
            clean
        ),
        (
            ["ping".to_string(), String::new(), String::new()],
            "stopped Ok(())".to_string(),
            true,
            true,
            true
        )
    );
}

#[test]
fn sigterm_stops_a_udp_server() {
    let (child, stdout, address) = start("udp", UDP_SERVER);
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    socket.send_to(b"ping", &address).unwrap();
    let mut buf = [0u8; 16];
    let n = socket.recv(&mut buf).unwrap();

    let (rest, _, clean) = stop(child, stdout);

    assert_eq!(
        (&buf[..n], rest.as_str(), clean),
        (&b"ping"[..], "stopped Ok(())", true)
    );
}

const SERVED_THEN_WAITING: &str = r#"use std/net::{Net, Connection, Listener, Error}

fn echo(connection: Connection) -> Result<(), Error> !Net {
    let data = Net.read(connection, 1024, 5000)?
    Net.write(connection, data)
}

fn ask_then_close(listener: Listener) -> Result<(), Error> !Net {
    let connection = Net.connect(listener.address, 5000)?
    Net.write(connection, Bytes.from_utf8("ping"))?
    let _ = Net.read(connection, 1024, 5000)?
    Net.close(connection)
    Net.close_listener(listener)
    Ok(())
}

fn wait() -> Result<(), Error> !Net {
    let idle = Net.listen("127.0.0.1:0")?
    let connection = Net.connect(idle.address, 5000)?
    let _ = Net.read(connection, 10, 20000)
    Ok(())
}

pub fn main() !Net {
    match Net.listen("127.0.0.1:0") {
        Ok(listener) => {
            let (served, _) = concurrent(
                fn() !Net { Net.serve_tcp(listener, echo) },
                fn() !Net { ask_then_close(listener) },
            )
            println("${served}")
            let _ = wait()
            println("waited")
        }
        Err(e) => println("listen: ${e}"),
    }
}
"#;

#[test]
fn sigterm_when_no_server_runs_ends_the_program() {
    let (mut child, _stdout, served) = start("after", SERVED_THEN_WAITING);
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());

    let exit = child.wait().unwrap();

    assert_eq!((served.as_str(), exit.code()), ("Ok(())", Some(143)));
}
