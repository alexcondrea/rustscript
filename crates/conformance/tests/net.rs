//! `std/net`: IP addresses and prefixes read from text and asked what they
//! are, and the `Net` capability for name lookups and connections.

use rsc_conformance::{ProjectFixture, run_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/net::{{IpAddress, IpPrefix, Error}}\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn ipv4_address_is_read_with_its_bytes() {
    let output = printed(
        r#"    let ip = net::parse_ip("192.168.1.20")?
    println("${ip.text} ${ip.version} ${ip.bytes.to_hex()} ${ip.is_private} ${ip.is_loopback}")"#,
    );

    assert_eq!(output, "192.168.1.20 4 c0a80114 true false");
}

#[test]
fn ipv6_address_is_written_the_short_way() {
    let output = printed(
        r#"    let ip = net::parse_ip("2001:0db8:0000:0000:0000:0000:0000:0001")?
    println("${ip.text} ${ip.version} ${ip.bytes.len()}")"#,
    );

    assert_eq!(output, "2001:db8::1 6 16");
}

#[test]
fn loopback_and_link_local_addresses_say_so() {
    let output = printed(
        r#"    let a = net::parse_ip("::1")?
    let b = net::parse_ip("fe80::1")?
    let c = net::parse_ip("fd00::5")?
    let d = net::parse_ip("8.8.8.8")?
    println("${a.is_loopback} ${b.is_link_local} ${c.is_private} ${d.is_private} ${d.is_loopback}")"#,
    );

    assert_eq!(output, "true true true false false");
}

#[test]
fn text_that_is_no_address_is_invalid() {
    let output = printed(r#"    let _ = net::parse_ip("300.1.1.1")?"#);

    assert_eq!(
        output,
        "error: `300.1.1.1` is not an IP address, such as `192.168.1.20` or `2001:db8::1` ErrorKind::Invalid"
    );
}

#[test]
fn prefix_contains_the_addresses_inside_it() {
    let output = printed(
        r#"    let lan = net::parse_prefix("10.1.0.0/16")?
    let inside = net::parse_ip("10.1.200.3")?
    let outside = net::parse_ip("10.2.0.1")?
    println("${lan.text} ${lan.bits} ${net::contains(lan, inside)} ${net::contains(lan, outside)}")"#,
    );

    assert_eq!(output, "10.1.0.0/16 16 true false");
}

#[test]
fn prefix_keeps_only_its_network_bits() {
    let output = printed(
        r#"    let p = net::parse_prefix("2001:db8::77/32")?
    println("${p.text} ${p.address.text}")"#,
    );

    assert_eq!(output, "2001:db8::/32 2001:db8::");
}

#[test]
fn prefix_of_one_family_does_not_contain_an_address_of_the_other() {
    let output = printed(
        r#"    let all_v4 = net::parse_prefix("0.0.0.0/0")?
    println("${net::contains(all_v4, net::parse_ip("::1")?)}")"#,
    );

    assert_eq!(output, "false");
}

#[test]
fn prefix_longer_than_its_address_is_invalid() {
    let output = printed(r#"    let _ = net::parse_prefix("10.0.0.0/33")?"#);

    assert_eq!(
        output,
        "error: `10.0.0.0/33` has 33 prefix bits; an IPv4 prefix has 0 to 32 ErrorKind::Invalid"
    );
}

#[test]
fn mocked_net_answers_without_a_network() {
    let source = r#"
use std/net::{Net, Connection, Error}
use std/text

fn greeting(address: String) -> Result<String, Error> !Net {
    let connection = Net.connect(address)?
    let answer = Net.read(connection)?
    Net.close(connection)
    Ok(answer.to_utf8().trim())
}

test "reads the greeting" {
    let got = mock Net {
        connect(address, _t, _tls) => Ok(Connection { id: 7, address: address }),
        read(_c, _m, _t) => Ok(Bytes.from_utf8("220 mail.example.com\r\n")),
        close(_c) => (),
    } in { greeting("mail.example.com:25") }
    println("${got}")
}
"#;

    assert_eq!(
        rsc_conformance::run_test_source(source),
        Ok("Ok(\"220 mail.example.com\")".into())
    );
}

#[test]
fn read_of_no_bytes_is_refused() {
    let source = r#"
use std/net::{Net, Connection, Error}

test "refused" {
    let got = mock Net { read(_c, _m, _t) => Ok(Bytes.from_utf8("")) } in {
        Net.read(Connection { id: 1, address: "x:1" }, 0)
    }
    println("${got}")
}
"#;

    assert_eq!(
        rsc_conformance::run_test_source(source),
        Err("`Net.read` requires `max > 0`".into())
    );
}

#[test]
fn lookup_of_an_unknown_name_is_not_found() {
    let output = run_source(
        "use std/net::{Net, Error, ErrorKind}\n\nfn main() !Net {\n    match Net.lookup(\"rsc-no-such-host.invalid\") {\n        Ok(_) => println(\"found\"),\n        Err(e) => println(\"${e.kind == ErrorKind::NotFound}\"),\n    }\n}\n",
    );

    assert_eq!(output, Ok("true".into()));
}

#[test]
fn zone_of_an_ipv6_address_is_kept() {
    let output = printed(
        r#"    let ip = net::parse_ip("fe80::1%eth0")?
    let plain = net::parse_ip("fe80::1")?
    println("${ip.text} ${ip.zone} ${ip.is_link_local} ${plain.zone}")"#,
    );

    assert_eq!(output, "fe80::1%eth0 Some(\"eth0\") true None");
}

#[test]
fn zone_of_an_ipv4_address_is_invalid() {
    let output = printed(r#"    let _ = net::parse_ip("10.0.0.1%eth0")?"#);

    assert_eq!(
        output,
        "error: `10.0.0.1%eth0` gives an IPv4 address a zone; only an IPv6 address has one, such as `fe80::1%eth0` ErrorKind::Invalid"
    );
}

/// The output of `main` of a program that imports `std/net` and runs
/// `body` in a function that may fail.
fn served(body: &str) -> String {
    run_source(&format!(
        "use std/net::{{Net, Connection, Listener, Datagram, DatagramSocket, ServerTls, Tls, Error}}\nuse std/fs::{{Fs}}\nuse std/text\n\n{body}\n\npub fn main() !Net, !Fs {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

const ECHO: &str = r#"fn echo(connection: Connection) -> Result<(), Error> !Net {
    let data = Net.read(connection, 1024, 5000)?
    if data.to_utf8() == "fail" {
        return Err(Error { message: "asked to fail" })
    }
    Net.write(connection, data)
}

fn ask(address: String, text: String, tls: Tls?) -> Result<String, Error> !Net {
    let connection = Net.connect(address, 5000, tls)?
    Net.write(connection, Bytes.from_utf8(text))?
    let answer = Net.read(connection, 1024, 5000)?
    Net.close(connection)
    Ok(answer.to_utf8())
}"#;

#[test]
fn tcp_server_answers_each_connection_and_goes_on_after_an_err() {
    let output = served(&format!(
        r#"{ECHO}

fn client(listener: Listener) -> String !Net {{
    let a = ask(listener.address, "hello", None)
    let b = ask(listener.address, "fail", None)
    let c = ask(listener.address, "again", None)
    Net.close_listener(listener)
    "${{a}} ${{b}} ${{c}}"
}}

fn run() -> Result<(), Error> !Net {{
    let listener = Net.listen("127.0.0.1:0")?
    let (served, got) = concurrent(
        fn() !Net {{ Net.serve_tcp(listener, echo, 2) }},
        fn() !Net {{ client(listener) }},
    )
    println("${{served}} ${{got}}")
    Ok(())
}}"#
    ));

    assert_eq!(output, "Ok(()) Ok(\"hello\") Ok(\"\") Ok(\"again\")");
}

#[test]
fn tcp_server_goes_on_after_a_runtime_error_of_its_handler() {
    let output = served(&format!(
        r#"{ECHO}

fn crash_on_crash(connection: Connection) -> Result<(), Error> !Net {{
    let data = Net.read(connection, 1024, 5000)?
    if data.to_utf8() == "crash" {{
        let _ = Net.read(connection, data.len() - 5, 10)
    }}
    Net.write(connection, data)
}}

fn client(listener: Listener) -> String !Net {{
    let a = ask(listener.address, "crash", None)
    let b = ask(listener.address, "after", None)
    Net.close_listener(listener)
    "${{a}} ${{b}}"
}}

fn run() -> Result<(), Error> !Net {{
    let listener = Net.listen("127.0.0.1:0")?
    let (served, got) = concurrent(
        fn() !Net {{ Net.serve_tcp(listener, crash_on_crash, 1) }},
        fn() !Net {{ client(listener) }},
    )
    println("${{served}} ${{got}}")
    Ok(())
}}"#
    ));

    assert_eq!(output, "Ok(()) Ok(\"\") Ok(\"after\")");
}

#[test]
fn listen_on_an_address_in_use_is_a_conflict() {
    let output = served(
        r#"fn run() -> Result<(), Error> !Net {
    let first = Net.listen("127.0.0.1:0")?
    let second = Net.listen(first.address)
    Net.close_listener(first)
    match second {
        Ok(_) => println("held twice"),
        Err(e) => println("${e.kind}"),
    }
    Ok(())
}"#,
    );

    assert_eq!(output, "ErrorKind::Conflict");
}

#[test]
fn serving_a_closed_listener_is_invalid() {
    let output = served(
        r#"fn run() -> Result<(), Error> !Net {
    let listener = Net.listen("127.0.0.1:0")?
    Net.close_listener(listener)
    Net.serve_tcp(listener, fn(_c) { Ok(()) })
}"#,
    );

    assert!(
        output.ends_with("is not open; it was closed or never opened ErrorKind::Invalid"),
        "{output}"
    );
}

#[test]
fn udp_server_answers_what_its_handler_returns() {
    let output = served(
        r#"fn shout(datagram: Datagram) -> Bytes? {
    let text = datagram.data.to_utf8()
    if text == "quiet" {
        return None
    }
    Some(Bytes.from_utf8(text.to_upper()))
}

fn client(server: DatagramSocket) -> Result<String, Error> !Net {
    let socket = Net.bind("127.0.0.1:0")?
    Net.send_datagram(socket, server.address, Bytes.from_utf8("hi"))?
    let loud = Net.receive_datagram(socket, 5000)?
    Net.send_datagram(socket, server.address, Bytes.from_utf8("quiet"))?
    let quiet = Net.receive_datagram(socket, 300)?
    let once = Net.exchange_datagram(server.address, Bytes.from_utf8("once"), 5000)?
    Net.close_socket(socket)
    Net.close_socket(server)
    let a = match loud { Some(d) => d.data.to_utf8(), None => "nothing" }
    let b = match quiet { Some(d) => d.data.to_utf8(), None => "nothing" }
    Ok("${a} ${b} ${once.to_utf8()}")
}

fn run() -> Result<(), Error> !Net {
    let server = Net.bind("127.0.0.1:0")?
    let (served, got) = concurrent(
        fn() !Net { Net.serve_udp(server, shout, 2) },
        fn() !Net { client(server) },
    )
    println("${served} ${got}")
    Ok(())
}"#,
    );

    assert_eq!(output, "Ok(()) Ok(\"HI nothing ONCE\")");
}

#[test]
fn datagram_names_its_sender() {
    let output = served(
        r#"fn run() -> Result<(), Error> !Net {
    let a = Net.bind("127.0.0.1:0")?
    let b = Net.bind("127.0.0.1:0")?
    Net.send_datagram(a, b.address, Bytes.from_utf8("x"))?
    let got = Net.receive_datagram(b, 5000)?
    Net.close_socket(a)
    Net.close_socket(b)
    match got {
        Some(d) => println("${d.from == a.address}"),
        None => println("nothing"),
    }
    Ok(())
}"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn closed_socket_is_invalid() {
    let output = served(
        r#"fn run() -> Result<(), Error> !Net {
    let socket = Net.bind("127.0.0.1:0")?
    Net.close_socket(socket)
    let _ = Net.receive_datagram(socket, 10)?
    Ok(())
}"#,
    );

    assert!(
        output.ends_with("is not open; it was closed or never bound ErrorKind::Invalid"),
        "{output}"
    );
}

fn tls_file(name: &str) -> String {
    format!(
        "{}/../leafs/testdata/tls/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn tls_server_answers_a_client_that_trusts_its_certificate() {
    let output = served(&format!(
        r#"{ECHO}

fn client(listener: Listener, root: String) -> String !Net {{
    let port = listener.address.split(":")[1] ?? ""
    let trusted = ask("localhost:${{port}}", "secret", Some(Tls {{ root_certificates: root }}))
    let untrusted = match ask(listener.address, "secret", Some(Tls {{}})) {{
        Ok(_) => "accepted",
        Err(e) => if e.message.contains("UnknownIssuer") {{ "refused" }} else {{ e.message }},
    }}
    Net.close_listener(listener)
    "${{trusted}} ${{untrusted}}"
}}

fn run() -> Result<(), Error> !Net, !Fs {{
    let tls = ServerTls {{ certificate: Fs.read_text("{cert}")?, key: Fs.read_text("{key}")? }}
    let root = Fs.read_text("{ca}")?
    let listener = Net.listen("127.0.0.1:0", Some(tls))?
    let (served, got) = concurrent(
        fn() !Net {{ Net.serve_tcp(listener, echo, 2) }},
        fn() !Net {{ client(listener, root) }},
    )
    println("${{served}} ${{got}}")
    Ok(())
}}"#,
        cert = tls_file("server.pem"),
        key = tls_file("server.key"),
        ca = tls_file("ca.pem"),
    ));

    assert_eq!(output, "Ok(()) Ok(\"secret\") refused");
}

#[test]
fn listen_with_a_certificate_that_is_no_pem_is_invalid() {
    let output = served(
        r#"fn run() -> Result<(), Error> !Net {
    let _ = Net.listen("127.0.0.1:0", Some(ServerTls { certificate: "x", key: "y" }))?
    Ok(())
}"#,
    );

    assert_eq!(
        output,
        "error: `certificate` holds no PEM certificate (`-----BEGIN CERTIFICATE-----`) ErrorKind::Invalid"
    );
}

#[test]
fn mocked_tcp_server_runs_the_handler_on_what_the_mock_accepts() {
    let source = r#"
use std/net::{Net, Connection, Listener, Error}

fn echo(connection: Connection) -> Result<(), Error> !Net {
    let data = Net.read(connection)?
    Net.write(connection, data)
}

test "serves" {
    let got = mock Net {
        listen(address, _tls) => Ok(Listener { id: 1, address: address }),
        serve_tcp(_l, handle, _limit) => handle(Connection { id: 2, address: "10.0.0.9:4000" }),
        read(_c, _m, _t) => Ok(Bytes.from_utf8("ping")),
        write(_c, data, _t) => if data == Bytes.from_utf8("ping") { Ok(()) } else { Err(Error { message: "wrong" }) },
    } in {
        let listener = Net.listen("0.0.0.0:7")?
        Net.serve_tcp(listener, echo)
    }
    println("${got}")
}
"#;

    assert_eq!(
        rsc_conformance::run_test_source(source),
        Ok("Ok(())".into())
    );
}

#[test]
fn mocked_udp_server_and_socket_answer_without_a_network() {
    let source = r#"
use std/net::{Net, Datagram, DatagramSocket, Error}

fn pong(datagram: Datagram) -> Bytes? {
    Some(datagram.data)
}

test "serves" {
    let socket = DatagramSocket { id: 1, address: "0.0.0.0:53" }
    let answer = mock Net {
        serve_udp(_s, handle, _limit) => {
            println("${handle(Datagram { from: "10.0.0.2:999", data: Bytes.from_utf8("ping") })}")
            Ok(())
        },
        receive_datagram(_s, _t) => Ok(None),
    } in {
        let _ = Net.serve_udp(socket, pong)
        Net.receive_datagram(socket)
    }
    println("${answer}")
}
"#;

    assert_eq!(
        rsc_conformance::run_test_source(source),
        Ok("Some(<Bytes len=4>)\nOk(None)".into())
    );
}

#[test]
fn server_of_no_tasks_is_refused() {
    let source = r#"
use std/net::{Net, Listener, Error}

test "refused" {
    let got = mock Net { serve_tcp(_l, _h, _limit) => Ok(()) } in {
        Net.serve_tcp(Listener { id: 1, address: "x:1" }, fn(_c) { Ok(()) }, 0)
    }
    println("${got}")
}
"#;

    assert_eq!(
        rsc_conformance::run_test_source(source),
        Err("`Net.serve_tcp` requires `limit > 0`".into())
    );
}

#[test]
fn mocked_dns_records_answer_without_a_network() {
    let source = r#"
use std/net::{Net, MailServer, ServiceServer, IpAddress, Error}

fn first_mail_host(domain: String) -> Result<String, Error> !Net {
    let servers = Net.lookup_mail(domain)?
    match servers[0] {
        Some(server) => Ok(server.host),
        None => Err(Error { message: "no mail server" }),
    }
}

test "records" {
    let got = mock Net {
        lookup_mail(_d) => Ok([MailServer { host: "mx1.example.com", preference: 10 }]),
        lookup_text(_d) => Ok(["v=spf1 -all"]),
        lookup_service(s, p, d) => Ok([ServiceServer { host: "${s}.${p}.${d}", port: 5269, priority: 0, weight: 5 }]),
        lookup_canonical(h) => Ok(h),
        lookup_name_servers(_d) => Ok(["ns1.example.com"]),
        lookup_names(_a) => Ok(["host.example.com"]),
    } in {
        let ip = net::parse_ip("192.0.2.1")?
        let mail = first_mail_host("example.com")?
        let text = Net.lookup_text("example.com")?
        let service = Net.lookup_service("xmpp", "tcp", "example.com")?
        let canonical = Net.lookup_canonical("www.example.com")?
        let servers = Net.lookup_name_servers("example.com")?
        let names = Net.lookup_names(ip)?
        Ok("${mail} ${text} ${service[0]?.host} ${service[0]?.port} ${canonical} ${servers} ${names}")
    }
    println("${got}")
}
"#;

    assert_eq!(
        rsc_conformance::run_test_source(source),
        Ok("Ok(\"mx1.example.com [\\\"v=spf1 -all\\\"] Some(\\\"xmpp.tcp.example.com\\\") Some(5269) www.example.com [\\\"ns1.example.com\\\"] [\\\"host.example.com\\\"]\")".into())
    );
}

#[test]
fn reverse_lookup_of_no_address_is_invalid() {
    let output = run_source(
        r#"use std/net::{Net, IpAddress, Error}

pub fn main() !Net {
    let odd = IpAddress { text: "x", version: 4, bytes: Bytes.from_utf8("abc"), is_loopback: false, is_private: false, is_link_local: false, is_multicast: false, is_unspecified: false }
    match Net.lookup_names(odd) {
        Ok(_) => println("found"),
        Err(e) => println("${e.message} ${e.kind}"),
    }
}
"#,
    );

    assert_eq!(
        output,
        Ok(
            "`Net.lookup_names` expects an `IpAddress` from `net::parse_ip` ErrorKind::Invalid"
                .into()
        )
    );
}

#[test]
fn tls_of_std_http_and_of_std_net_is_one_type_across_modules() {
    let project = ProjectFixture::new(&[
        (
            "app/src/main.rsx",
            "use std/http::{Tls}\nuse dial\n\nfn main() {\n    println(\"${dial::checks(Tls { root_certificates: \"pem\" })}\")\n}\n",
        ),
        (
            "app/src/dial/dial.rsx",
            "use std/net::{Tls}\n\npub fn checks(tls: Tls) -> Bool {\n    tls.root_certificates != \"\" && !tls.insecure_accept_any_certificate\n}\n",
        ),
    ]);

    assert_eq!(project.run(), Ok("true".into()));
}
