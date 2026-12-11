//! `std/mail`: addresses and received headers read from text, and the
//! `Mail` capability that sends a message over SMTP.

use rsc_conformance::{run_source, run_test_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/mail::{{Address, Received, Error}}\nuse std/text\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.kind}} ${{e.message}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn address_with_a_name_is_read_into_its_parts() {
    let output = printed(
        r#"    let a = mail::parse_address("Ada Lovelace <ada@example.com>")?
    println("${a.name}|${a.email}")"#,
    );

    assert_eq!(output, "Ada Lovelace|ada@example.com");
}

#[test]
fn quoted_name_with_a_comma_is_one_address() {
    let output = printed(
        r#"    let list = mail::parse_address_list("\"Lovelace, Ada\" <ada@example.com>, bob@example.org")?
    println("${list.len()} ${list[0]?.name ?? "-"} ${list[1]?.email ?? "-"}")"#,
    );

    assert_eq!(output, "2 Lovelace, Ada bob@example.org");
}

#[test]
fn text_that_is_no_address_is_invalid() {
    let output = printed(r#"    let _ = mail::parse_address("Ada <not an address>")?"#);

    assert!(output.starts_with("error: ErrorKind::Invalid "), "{output}");
}

#[test]
fn address_is_written_with_its_name_quoted_where_needed() {
    let output = printed(
        r#"    println(mail::format_address(Address { name: "Lovelace, Ada", email: "ada@example.com" }))
    println(mail::format_address(Address { email: "bob@example.org" }))"#,
    );

    assert_eq!(
        output,
        "\"Lovelace, Ada\" <ada@example.com>\nbob@example.org"
    );
}

#[test]
fn received_headers_are_unfolded_and_keep_every_value() {
    let output = printed(
        r#"    let m = mail::parse_message("Subject: Quarterly\r\n report\r\nReceived: a\r\nReceived: b\r\n\r\nHello\r\n")?
    println("${m.headers["subject"] ?? []} ${m.headers["received"] ?? []} ${m.body.trim()}")"#,
    );

    assert_eq!(output, r#"["Quarterly report"] ["a", "b"] Hello"#);
}

#[test]
fn header_block_without_a_body_is_read_under_lowercase_names() {
    let output = printed(
        r#"    let m = mail::parse_message("Content-Type: text/plain;\r\n\tcharset=utf-8\r\nX-Tag: a\r\nx-tag: b\r\n")?
    println("${m.headers} ${m.body.quote()}")"#,
    );

    assert_eq!(
        output,
        r#"{"content-type": ["text/plain; charset=utf-8"], "x-tag": ["a", "b"]} """#
    );
}

#[test]
fn header_line_without_a_colon_is_invalid() {
    let output = printed(r#"    let _ = mail::parse_message("Subject Quarterly\r\n\r\nHello")?"#);

    assert_eq!(
        output,
        "error: ErrorKind::Invalid line 1 of the header is not `Name: value`: `Subject Quarterly`"
    );
}

#[test]
fn mocked_mail_receives_the_message_instead_of_a_server() {
    let source = r#"
use std/mail::{Mail, Message, Address, SmtpServer, Error}

fn welcome(email: String) -> Result<(), Error> !Mail {
    let server = SmtpServer { host: "smtp.example.com", user: "app", password: "secret" }
    Mail.send(server, Message { from: Address { email: "noreply@example.com" }, to: [Address { email: email }], subject: "Welcome" })
}

test "sends to the new user" {
    let sent = mock Mail { send(server, message) => {
        println("${server.port} ${message.to[0]?.email ?? "-"} ${message.subject}")
        Ok(())
    } } in { welcome("ada@example.com") }
    println("${sent}")
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok("587 ada@example.com Welcome\nOk(())".into())
    );
}

#[test]
fn send_with_a_sender_that_is_no_address_is_invalid() {
    let output = run_source(
        "use std/mail::{Mail, Message, Address, SmtpServer, Security, Error}\n\nfn main() !Mail {\n    let message = Message { from: Address { email: \"not an address\" }, to: [], subject: \"x\" }\n    match Mail.send(SmtpServer { host: \"127.0.0.1\", port: 9, security: Security::Plain }, message) {\n        Ok(_) => println(\"sent\"),\n        Err(e) => println(\"${e.kind} ${e.message}\"),\n    }\n}\n",
    );

    assert_eq!(
        output,
        Ok("ErrorKind::Invalid `not an address` is not an email address".into())
    );
}
