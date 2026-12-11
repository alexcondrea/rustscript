//! `std/url`: URLs taken apart and put together, query strings with every
//! value of a repeated key, and percent escapes for a query value or a path
//! segment.

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, MapEntries, StructVal, Value};

pub fn make_url_handler() -> HostCapabilityHandler {
    Arc::new(handle_url)
}

fn handle_url(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`url::{}` expects a `String`", ctx.method)),
    };
    match ctx.method {
        "escape" => Ok(string(escape(text(0)?, Component::Query))),
        "escape_path" => Ok(string(escape(text(0)?, Component::PathSegment))),
        "unescape" => Ok(text_result(unescape(text(0)?, true))),
        "unescape_path" => Ok(text_result(unescape(text(0)?, false))),
        "parse_query" => Ok(Value::Map(Arc::new(query_lists(text(0)?)))),
        "build_query" => match args.first() {
            Some(Value::Map(query)) => Ok(string(build_query(query))),
            _ => Err("`url::build_query` expects `Map<String, List<String>>`".into()),
        },
        "parse" => Ok(match parse(text(0)?) {
            Ok(url) => Value::Result {
                is_ok: true,
                val: Box::new(url),
            },
            Err(message) => invalid(message),
        }),
        "build" => match args.first() {
            Some(Value::Struct(url)) => Ok(string(build(url))),
            _ => Err("`url::build` expects `Url`".into()),
        },
        other => Err(format!("unknown function `url::{other}`")),
    }
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}

fn invalid(message: String) -> Value {
    crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID)
}

fn text_result(decoded: Result<String, String>) -> Value {
    match decoded {
        Ok(text) => Value::Result {
            is_ok: true,
            val: Box::new(string(text)),
        },
        Err(message) => invalid(message),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Component {
    /// A key or value of a query: a space is `+`.
    Query,
    /// One segment of a path: `/` is escaped, a space is `%20`.
    PathSegment,
    /// A whole path as written: only what would end it or cannot stand in
    /// a URL is escaped.
    Path,
    /// A fragment as written: like a path, but `?` stays.
    Fragment,
}

fn keeps(byte: u8, component: Component) -> bool {
    if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
        return true;
    }
    match component {
        Component::Query => false,
        Component::PathSegment => matches!(byte, b'$' | b'&' | b'+' | b':' | b'=' | b'@'),
        Component::Path => byte.is_ascii_graphic() && !matches!(byte, b'?' | b'#'),
        Component::Fragment => byte.is_ascii_graphic() && byte != b'#',
    }
}

fn escape(text: &str, component: Component) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if keeps(byte, component) {
            out.push(byte as char);
        } else if byte == b' ' && component == Component::Query {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A query value (`plus_is_space`) or a path segment with its escapes
/// read; an escape that is not `%` and two hex digits, or bytes that are
/// not UTF-8, are an error.
fn unescape(text: &str, plus_is_space: bool) -> Result<String, String> {
    let out = unescape_bytes(text, plus_is_space)?;
    String::from_utf8(out).map_err(|_| format!("{text:?} escapes bytes that are not UTF-8"))
}

fn unescape_bytes(text: &str, plus_is_space: bool) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'%' => {
                let byte = text
                    .get(at + 1..at + 3)
                    .filter(|hex| hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                    .ok_or_else(|| {
                        let found: String = text[at..].chars().take(3).collect();
                        format!(
                            "`{found}` is not an escape: `%` is followed by two hex digits, as in `%20`"
                        )
                    })?;
                out.push(byte);
                at += 3;
            }
            b'+' if plus_is_space => {
                out.push(b' ');
                at += 1;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    Ok(out)
}

/// Every value of every key of a query (`a=1&a=2&b`), keys in the order
/// they first come. An escape that cannot be read stays as written, as in
/// `Request.query`.
pub(crate) fn query_lists(raw: &str) -> MapEntries {
    let mut entries = MapEntries::new();
    for pair in raw.split('&').filter(|pair| !pair.is_empty()) {
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = crate::http::decode_query_component(raw_key);
        if key.is_empty() {
            continue;
        }
        let value = string(crate::http::decode_query_component(raw_value));
        let values = entries
            .entry(string(key))
            .or_insert_with(|| Value::List(Arc::new(Vec::new())));
        if let Value::List(list) = values {
            Arc::make_mut(list).push(value);
        }
    }
    entries
}

pub(crate) fn build_query(query: &MapEntries) -> String {
    let mut pairs: Vec<String> = Vec::new();
    for (key, values) in query {
        let (Value::String(key), Value::List(values)) = (key, values) else {
            continue;
        };
        for value in values.iter() {
            if let Value::String(value) = value {
                pairs.push(format!(
                    "{}={}",
                    escape(key, Component::Query),
                    escape(value, Component::Query)
                ));
            }
        }
    }
    pairs.join("&")
}

/// The parts of a URL (RFC 3986): `scheme://user@host:port/path?query#fragment`.
/// A reference without a scheme (`/items?page=2`) has an empty `scheme`.
fn parse(text: &str) -> Result<Value, String> {
    if let Some(bad) = text.chars().find(|c| c.is_control()) {
        return Err(format!(
            "{text:?} holds the control character {bad:?}, which a URL cannot hold"
        ));
    }
    let (rest, fragment) = text.split_once('#').unwrap_or((text, ""));
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (scheme, rest) = match rest.find(':') {
        Some(at) if is_scheme(&rest[..at]) => (rest[..at].to_ascii_lowercase(), &rest[at + 1..]),
        Some(at) if !rest[..at].contains('/') => {
            return Err(format!(
                "{text:?} has no valid scheme before `:`; a scheme is a letter followed by letters, digits, `+`, `-` or `.`, as in `https`"
            ));
        }
        _ => (String::new(), rest),
    };
    let (authority, path) = match rest.strip_prefix("//") {
        Some(after) => {
            let end = after.find('/').unwrap_or(after.len());
            (Some(&after[..end]), &after[end..])
        }
        None => (None, rest),
    };
    let (user, host, port) = match authority {
        Some(authority) => split_authority(authority, text)?,
        None => (String::new(), String::new(), None),
    };
    for (part, written) in [("path", path), ("fragment", fragment)] {
        unescape_bytes(written, false)
            .map_err(|message| format!("the {part} of {text:?}: {message}"))?;
    }
    Ok(url_value(
        scheme,
        user,
        host,
        port,
        path.to_string(),
        query_lists(query),
        fragment.to_string(),
    ))
}

fn is_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn split_authority(authority: &str, text: &str) -> Result<(String, String, Option<i64>), String> {
    let (user, host_port) = match authority.rsplit_once('@') {
        Some((user, host_port)) => (user.to_string(), host_port),
        None => (String::new(), authority),
    };
    let (host, port_text) = if host_port.starts_with('[') {
        match host_port.find(']') {
            Some(end) => host_port.split_at(end + 1),
            None => {
                return Err(format!(
                    "{text:?} opens an IPv6 host with `[` and never closes it"
                ));
            }
        }
    } else {
        host_port.split_at(host_port.rfind(':').unwrap_or(host_port.len()))
    };
    let port = match port_text {
        "" | ":" => None,
        _ => {
            let digits = port_text.strip_prefix(':').unwrap_or(port_text);
            let port = digits
                .parse::<u16>()
                .ok()
                .filter(|_| {
                    port_text.starts_with(':') && digits.bytes().all(|d| d.is_ascii_digit())
                })
                .ok_or_else(|| {
                    format!("{text:?} has the port `{digits}`; a port is a number from 0 to 65535")
                })?;
            Some(i64::from(port))
        }
    };
    if let Some(bad) = host.chars().find(|c| {
        c.is_whitespace() || matches!(c, '<' | '>' | '"' | '{' | '}' | '|' | '\\' | '^' | '`')
    }) {
        return Err(format!(
            "{text:?} has the host `{host}`, which cannot hold {bad:?}"
        ));
    }
    Ok((user, host.to_string(), port))
}

fn url_value(
    scheme: String,
    user: String,
    host: String,
    port: Option<i64>,
    path: String,
    query: MapEntries,
    fragment: String,
) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Url".to_string(),
        fields: vec![
            ("scheme".to_string(), string(scheme)),
            ("user".to_string(), string(user)),
            ("host".to_string(), string(host)),
            (
                "port".to_string(),
                Value::Option(port.map(|port| Box::new(Value::Int(port)))),
            ),
            ("path".to_string(), string(path)),
            ("query".to_string(), Value::Map(Arc::new(query))),
            ("fragment".to_string(), string(fragment)),
        ],
    }))
}

fn build(url: &StructVal) -> String {
    let field = |name: &str| {
        url.fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v)
    };
    let text = |name: &str| match field(name) {
        Some(Value::String(text)) => text.as_str().to_string(),
        _ => String::new(),
    };
    let mut out = String::new();
    let scheme = text("scheme");
    if !scheme.is_empty() {
        out.push_str(&scheme);
        out.push(':');
    }
    let (user, host) = (text("user"), text("host"));
    let port = match field("port") {
        Some(Value::Option(Some(port))) => match **port {
            Value::Int(port) => Some(port),
            _ => None,
        },
        _ => None,
    };
    let path = text("path");
    let has_authority = !host.is_empty() || !user.is_empty() || port.is_some();
    // `file:///etc/hosts` has an empty host, which `//` still announces.
    if has_authority || (!scheme.is_empty() && path.starts_with('/')) {
        out.push_str("//");
        if !user.is_empty() {
            out.push_str(&user);
            out.push('@');
        }
        out.push_str(&host);
        if let Some(port) = port {
            out.push_str(&format!(":{port}"));
        }
    }
    if has_authority && !path.is_empty() && !path.starts_with('/') {
        out.push('/');
    }
    out.push_str(&escape(&path, Component::Path));
    if let Some(Value::Map(query)) = field("query")
        && !query.is_empty()
    {
        out.push('?');
        out.push_str(&build_query(query));
    }
    let fragment = text("fragment");
    if !fragment.is_empty() {
        out.push('#');
        out.push_str(&escape(&fragment, Component::Fragment));
    }
    out
}
