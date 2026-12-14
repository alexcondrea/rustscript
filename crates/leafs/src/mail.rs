//! `std/mail`: addresses and received header blocks read from text, pure,
//! and the `Mail` capability, which sends a message over SMTP.

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, Mailboxes, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::Tls;
use lettre::{SmtpTransport, Transport};
use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, MapEntries, StructVal, Value};

use crate::{make_ok_result, std_error_result_of_kind};

pub fn make_mail_functions_handler() -> HostCapabilityHandler {
    Arc::new(handle_mail_functions)
}

pub fn make_mail_handler() -> HostCapabilityHandler {
    Arc::new(handle_mail)
}

fn handle_mail_functions(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`mail::{}` expects a `String`", ctx.method)),
    };
    match ctx.method {
        "parse_address" => Ok(answer(mailbox(text(0)?).map(|m| address_value(&m)))),
        "parse_address_list" => Ok(answer(
            Mailboxes::from_str(text(0)?)
                .map_err(|_| {
                    format!(
                        "`{}` is not a list of email addresses",
                        text(0).unwrap_or("")
                    )
                })
                .map(|list| Value::List(Arc::new(list.iter().map(address_value).collect()))),
        )),
        "format_address" => match args.first() {
            Some(Value::Struct(address)) => Ok(string(format_address(address))),
            _ => Err("`mail::format_address` expects `Address`".into()),
        },
        "parse_message" => Ok(answer(parse_message(text(0)?))),
        other => Err(format!("unknown function `mail::{other}`")),
    }
}

fn handle_mail(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "send" => {
            let (Some(Value::Struct(server)), Some(Value::Struct(message))) =
                (args.first(), args.get(1))
            else {
                return Err(
                    "`Mail.send` expects `server: SmtpServer` and `message: Message`".into(),
                );
            };
            Ok(send(server, message))
        }
        other => Err(format!("unknown method `Mail.{other}`")),
    }
}

fn answer(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(value) => make_ok_result(value),
        Err(message) => invalid(message),
    }
}

fn invalid(message: String) -> Value {
    std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID)
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}

fn field<'a>(s: &'a StructVal, name: &str) -> Option<&'a Value> {
    s.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn text_field(s: &StructVal, name: &str) -> String {
    match field(s, name) {
        Some(Value::String(text)) => text.to_string(),
        _ => String::new(),
    }
}

fn mailbox(text: &str) -> Result<Mailbox, String> {
    Mailbox::from_str(text).map_err(|_| format!("`{text}` is not an email address"))
}

fn address_value(mailbox: &Mailbox) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Address".to_string(),
        fields: vec![
            (
                "name".to_string(),
                string(mailbox.name.clone().unwrap_or_default()),
            ),
            ("email".to_string(), string(mailbox.email.to_string())),
        ],
    }))
}

/// The `Mailbox` of an `Address` value, or why it is none.
fn mailbox_of(address: &Value) -> Result<Mailbox, String> {
    let Value::Struct(address) = address else {
        return Err("expected an `Address`".to_string());
    };
    let email = text_field(address, "email");
    let parsed = email
        .parse()
        .map_err(|_| format!("`{email}` is not an email address"))?;
    let name = text_field(address, "name");
    Ok(Mailbox::new((!name.is_empty()).then_some(name), parsed))
}

fn format_address(address: &StructVal) -> String {
    match mailbox_of(&Value::Struct(Arc::new(address.clone()))) {
        Ok(mailbox) => mailbox.to_string(),
        Err(_) => {
            let (name, email) = (text_field(address, "name"), text_field(address, "email"));
            if name.is_empty() {
                email
            } else {
                format!("{name} <{email}>")
            }
        }
    }
}

/// The headers and the body of a mail as it was received.
fn parse_message(text: &str) -> Result<Value, String> {
    let (head, body) = match text.find("\r\n\r\n") {
        Some(at) => (&text[..at], &text[at + 4..]),
        None => match text.find("\n\n") {
            Some(at) => (&text[..at], &text[at + 2..]),
            None => (text, ""),
        },
    };
    let mut headers: Vec<(String, Vec<String>)> = Vec::new();
    let mut last: Option<usize> = None;
    for (number, line) in head.lines().enumerate() {
        if line.starts_with([' ', '\t']) {
            let Some(at) = last else {
                return Err(format!(
                    "line {} of the header continues a header that is not there",
                    number + 1
                ));
            };
            if let Some(value) = headers[at].1.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
            continue;
        }
        let Some((name, value)) = line
            .split_once(':')
            .filter(|(name, _)| !name.is_empty() && !name.contains(|c: char| c.is_whitespace()))
        else {
            return Err(format!(
                "line {} of the header is not `Name: value`: `{line}`",
                number + 1
            ));
        };
        let name = name.to_ascii_lowercase();
        let at = match headers.iter().position(|(seen, _)| *seen == name) {
            Some(at) => at,
            None => {
                headers.push((name, Vec::new()));
                headers.len() - 1
            }
        };
        headers[at].1.push(value.trim().to_string());
        last = Some(at);
    }
    let mut map = MapEntries::with_capacity(headers.len());
    for (name, values) in headers {
        map.insert(
            string(name),
            Value::List(Arc::new(values.into_iter().map(string).collect())),
        );
    }
    Ok(Value::Struct(Arc::new(StructVal {
        name: "Received".to_string(),
        fields: vec![
            ("headers".to_string(), Value::Map(Arc::new(map))),
            ("body".to_string(), string(body.to_string())),
        ],
    })))
}

fn addresses(message: &StructVal, name: &str) -> Result<Vec<Mailbox>, String> {
    match field(message, name) {
        Some(Value::List(list)) => list.iter().map(mailbox_of).collect(),
        _ => Ok(Vec::new()),
    }
}

/// The message as lettre builds it: the parts of `text`, `html` and the
/// attachments, the addresses checked.
fn build(message: &StructVal) -> Result<lettre::Message, String> {
    let from = mailbox_of(field(message, "from").unwrap_or(&Value::Unit))?;
    let mut builder = lettre::Message::builder()
        .from(from)
        .subject(text_field(message, "subject"));
    for to in addresses(message, "to")? {
        builder = builder.to(to);
    }
    for cc in addresses(message, "cc")? {
        builder = builder.cc(cc);
    }
    for bcc in addresses(message, "bcc")? {
        builder = builder.bcc(bcc);
    }
    for reply_to in addresses(message, "reply_to")? {
        builder = builder.reply_to(reply_to);
    }
    let (text, html) = (text_field(message, "text"), text_field(message, "html"));
    let attachments = match field(message, "attachments") {
        Some(Value::List(list)) => list.to_vec(),
        _ => Vec::new(),
    };
    let built = if attachments.is_empty() {
        match (text.is_empty(), html.is_empty()) {
            (_, true) => builder.singlepart(SinglePart::plain(text)),
            (true, false) => builder.singlepart(SinglePart::html(html)),
            (false, false) => builder.multipart(MultiPart::alternative_plain_html(text, html)),
        }
    } else {
        let mut content = match (text.is_empty(), html.is_empty()) {
            (_, true) => MultiPart::mixed().singlepart(SinglePart::plain(text)),
            (true, false) => MultiPart::mixed().singlepart(SinglePart::html(html)),
            (false, false) => {
                MultiPart::mixed().multipart(MultiPart::alternative_plain_html(text, html))
            }
        };
        for attachment in &attachments {
            let Value::Struct(attachment) = attachment else {
                continue;
            };
            let content_type = text_field(attachment, "content_type");
            let content_type = ContentType::parse(&content_type)
                .map_err(|_| format!("`{content_type}` is not a content type"))?;
            let data = match field(attachment, "data") {
                Some(Value::Bytes(data)) => data.to_vec(),
                _ => Vec::new(),
            };
            content = content.singlepart(
                Attachment::new(text_field(attachment, "filename")).body(data, content_type),
            );
        }
        builder.multipart(content)
    };
    built.map_err(|e| format!("the message cannot be built: {e}"))
}

fn send(server: &StructVal, message: &StructVal) -> Value {
    let built = match build(message) {
        Ok(built) => built,
        Err(problem) => return invalid(problem),
    };
    let host = text_field(server, "host");
    let port = match field(server, "port") {
        Some(Value::Int(port)) => u16::try_from(*port).ok(),
        _ => None,
    };
    let Some(port) = port else {
        return invalid("`port` is a port from 0 to 65535".to_string());
    };
    let security = match field(server, "security") {
        Some(Value::Enum(security)) => security.variant.clone(),
        _ => "StartTls".to_string(),
    };
    let builder = match security.as_str() {
        "Tls" => SmtpTransport::relay(&host),
        "Plain" => Ok(SmtpTransport::builder_dangerous(&host)),
        _ => SmtpTransport::starttls_relay(&host),
    };
    let mut builder = match builder {
        Ok(builder) => builder.port(port),
        Err(e) => return internal(format!("the SMTP server `{host}` cannot be used: {e}")),
    };
    let tls = crate::tls::TlsOptions::from_value(field(server, "tls"));
    if security != "Plain" && !tls.is_default() {
        let parameters = match tls.smtp_parameters(&host) {
            Ok(parameters) => parameters,
            Err(message) => return invalid(message),
        };
        builder = builder.tls(if security == "Tls" {
            Tls::Wrapper(parameters)
        } else {
            Tls::Required(parameters)
        });
    }
    let timeout_ms = match field(server, "timeout_ms") {
        Some(Value::Int(ms)) => u64::try_from(*ms).unwrap_or(30_000),
        _ => 30_000,
    };
    builder = builder.timeout(Some(Duration::from_millis(timeout_ms)));
    let user = text_field(server, "user");
    if !user.is_empty() {
        builder = builder.credentials(Credentials::new(user, text_field(server, "password")));
    }
    match builder.build().send(&built) {
        Ok(_) => make_ok_result(Value::Unit),
        Err(e) => internal(format!("sending through `{host}:{port}` failed: {e}")),
    }
}

fn internal(message: String) -> Value {
    std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INTERNAL)
}
