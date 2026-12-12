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
    let answers = [ask_tcp(&address, "ping"), ask_tcp(&address, "fail")];

    let (rest, stderr, clean) = stop(child, stdout);

    assert_eq!(
        (answers, rest, stderr.contains("asked to fail"), clean),
        (
            ["ping".to_string(), String::new()],
            "stopped Ok(())".to_string(),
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
