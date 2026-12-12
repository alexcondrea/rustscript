//! `std/net`: IP addresses and prefixes read from text and asked what they
//! are, and the `Net` capability for name lookups and connections.

use rsc_conformance::run_source;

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
        connect(address, _t) => Ok(Connection { id: 7, address: address }),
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
