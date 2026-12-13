//! `http::store_cookies` and `http::cookie_header`: a cookie jar as a value,
//! with the storage and matching rules of RFC 6265 (domain, path, expiry,
//! `Secure`), as Go's `net/http/cookiejar` keeps them without a public
//! suffix list.

use std::sync::Arc;

use rsc_vm::{StructVal, Value};

/// One cookie of a jar, as the `Cookie` record of `std/http` holds it.
#[derive(Clone, Debug, PartialEq)]
struct Cookie {
    name: String,
    value: String,
    domain: String,
    host_only: bool,
    path: String,
    expires_ms: Option<i64>,
    secure: bool,
    created_ms: i64,
}

/// The scheme, host and path of a URL, as cookies are matched against it.
struct Target {
    secure: bool,
    host: String,
    path: String,
}

/// The jar `jar` with the cookies the `set_cookies` of `response` set for
/// a request to `url` at `now_ms`; `jar` itself for a URL without a host.
pub(crate) fn store_cookies(jar: &Value, url: &str, response: &Value, now_ms: i64) -> Value {
    let Some(target) = target(url) else {
        return jar.clone();
    };
    let mut cookies = jar_cookies(jar);
    let set_cookies = match struct_field(response, "set_cookies") {
        Some(Value::List(list)) => list
            .iter()
            .filter_map(|value| match value {
                Value::String(text) => Some(text.to_string()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    for line in set_cookies {
        let Some(cookie) = parse_set_cookie(&line, &target, now_ms) else {
            continue;
        };
        let same = cookies.iter().position(|kept| {
            kept.name == cookie.name && kept.domain == cookie.domain && kept.path == cookie.path
        });
        let created_ms = same.map_or(now_ms, |at| cookies[at].created_ms);
        if let Some(at) = same {
            cookies.remove(at);
        }
        if cookie.expires_ms.is_none_or(|expires| expires > now_ms) {
            cookies.push(Cookie {
                created_ms,
                ..cookie
            });
        }
    }
    cookies.retain(|cookie| cookie.expires_ms.is_none_or(|expires| expires > now_ms));
    jar_value(&cookies)
}

/// The value of the `cookie` header a request to `url` sends at `now_ms`:
/// the matching cookies, longer paths first, then the older ones first;
/// empty when none matches or `url` has no host.
pub(crate) fn cookie_header(jar: &Value, url: &str, now_ms: i64) -> String {
    let Some(target) = target(url) else {
        return String::new();
    };
    let mut matching: Vec<Cookie> = jar_cookies(jar)
        .into_iter()
        .filter(|cookie| {
            cookie.expires_ms.is_none_or(|expires| expires > now_ms)
                && (!cookie.secure || target.secure)
                && if cookie.host_only {
                    target.host == cookie.domain
                } else {
                    domain_matches(&target.host, &cookie.domain)
                }
                && path_matches(&target.path, &cookie.path)
        })
        .collect();
    matching.sort_by(|a, b| {
        b.path
            .len()
            .cmp(&a.path.len())
            .then(a.created_ms.cmp(&b.created_ms))
    });
    matching
        .iter()
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The cookie one `set-cookie` value sets for a request to `target`;
/// `None` when it sets none: no `=`, an empty name, or a `Domain` the host
/// is not in.
fn parse_set_cookie(line: &str, target: &Target, now_ms: i64) -> Option<Cookie> {
    let mut parts = line.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value = &value[1..value.len() - 1];
    }
    let mut domain: Option<String> = None;
    let mut path: Option<String> = None;
    let mut max_age: Option<i64> = None;
    let mut expires: Option<i64> = None;
    let mut secure = false;
    for attribute in parts {
        let (key, text) = attribute.split_once('=').unwrap_or((attribute, ""));
        let text = text.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "domain" => {
                let text = text.trim_start_matches('.').to_ascii_lowercase();
                if !text.is_empty() {
                    domain = Some(text);
                }
            }
            "path" if text.starts_with('/') => path = Some(text.to_string()),
            "path" => path = None,
            "max-age" => {
                let digits = text.strip_prefix('-').unwrap_or(text);
                if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                    max_age = Some(text.parse::<i64>().unwrap_or(if text.starts_with('-') {
                        i64::MIN
                    } else {
                        i64::MAX
                    }));
                }
            }
            "expires" => expires = parse_cookie_date(text),
            "secure" => secure = true,
            _ => {}
        }
    }
    let (domain, host_only) = match domain {
        Some(domain) if domain == target.host => (domain, false),
        Some(domain) if domain_matches(&target.host, &domain) => (domain, false),
        Some(_) => return None,
        None => (target.host.clone(), true),
    };
    let expires_ms = match (max_age, expires) {
        (Some(seconds), _) if seconds <= 0 => Some(i64::MIN),
        (Some(seconds), _) => Some(now_ms.saturating_add(seconds.saturating_mul(1000))),
        (None, Some(at)) => Some(at),
        (None, None) => None,
    };
    Some(Cookie {
        name: name.to_string(),
        value: value.to_string(),
        domain,
        host_only,
        path: path.unwrap_or_else(|| default_path(&target.path)),
        expires_ms,
        secure,
        created_ms: now_ms,
    })
}

/// Whether `host` is `domain` or a name below it; an IP address only
/// matches itself.
fn domain_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.ends_with(domain)
            && host[..host.len() - domain.len()].ends_with('.')
            && host.parse::<std::net::IpAddr>().is_err())
}

/// Whether a request for `path` sends a cookie of `cookie_path`.
fn path_matches(path: &str, cookie_path: &str) -> bool {
    path == cookie_path
        || (path.starts_with(cookie_path)
            && (cookie_path.ends_with('/') || path[cookie_path.len()..].starts_with('/')))
}

/// The path a cookie without `Path` gets: the request path up to its last
/// `/`, or `/`.
fn default_path(path: &str) -> String {
    match path.rfind('/') {
        Some(at) if at > 0 && path.starts_with('/') => path[..at].to_string(),
        _ => "/".to_string(),
    }
}

/// The scheme, lowercase host and path of `url`; `None` for a URL
/// without `scheme://host`.
fn target(url: &str) -> Option<Target> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(inside) = host_port.strip_prefix('[') {
        inside.split(']').next().unwrap_or(inside)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() {
        return None;
    }
    let path = rest[end..].split(['?', '#']).next().unwrap_or("");
    Some(Target {
        secure: scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("wss"),
        host: host.trim_end_matches('.').to_ascii_lowercase(),
        path: if path.is_empty() {
            "/".to_string()
        } else {
            path.to_string()
        },
    })
}

/// The Unix time in milliseconds of a cookie date (RFC 6265 5.1.1), which
/// takes the date forms servers send (`Wed, 09 Jun 2021 10:18:14 GMT`,
/// `Wednesday, 09-Jun-21 10:18:14 GMT`, `Wed Jun  9 10:18:14 2021`);
/// `None` for a text that is no date.
fn parse_cookie_date(text: &str) -> Option<i64> {
    let (mut time, mut day, mut month, mut year) = (None, None, None, None);
    let is_delimiter = |c: char| {
        c == '\t'
            || (' '..='/').contains(&c)
            || (';'..='@').contains(&c)
            || ('['..='`').contains(&c)
            || ('{'..='~').contains(&c)
    };
    for token in text.split(is_delimiter).filter(|token| !token.is_empty()) {
        if time.is_none()
            && let Some(found) = parse_time(token)
        {
            time = Some(found);
            continue;
        }
        let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
        if day.is_none() && (1..=2).contains(&digits.len()) {
            day = digits.parse::<i64>().ok();
            continue;
        }
        if month.is_none() && token.len() >= 3 {
            const MONTHS: [&str; 12] = [
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ];
            let prefix = token[..3].to_ascii_lowercase();
            if let Some(at) = MONTHS.iter().position(|name| *name == prefix) {
                month = Some(at as i64 + 1);
                continue;
            }
        }
        if year.is_none() && (2..=4).contains(&digits.len()) {
            year = digits.parse::<i64>().ok();
        }
    }
    let (hour, minute, second) = time?;
    let (day, month, mut year) = (day?, month?, year?);
    if (70..=99).contains(&year) {
        year += 1900;
    } else if (0..=69).contains(&year) {
        year += 2000;
    }
    if !(1..=31).contains(&day) || year < 1601 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000)
}

/// `hh:mm:ss`, each one or two digits, at the start of `token`.
fn parse_time(token: &str) -> Option<(i64, i64, i64)> {
    let mut fields = token.splitn(3, ':');
    let mut next = || -> Option<i64> {
        let digits: String = fields
            .next()?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if (1..=2).contains(&digits.len()) {
            digits.parse().ok()
        } else {
            None
        }
    };
    Some((next()?, next()?, next()?))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn struct_field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    match value {
        Value::Struct(record) => record
            .fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value),
        _ => None,
    }
}

fn jar_cookies(jar: &Value) -> Vec<Cookie> {
    let Some(Value::List(list)) = struct_field(jar, "cookies") else {
        return Vec::new();
    };
    list.iter()
        .map(|cookie| {
            let text = |name: &str| match struct_field(cookie, name) {
                Some(Value::String(text)) => text.to_string(),
                _ => String::new(),
            };
            let flag = |name: &str| matches!(struct_field(cookie, name), Some(Value::Bool(true)));
            Cookie {
                name: text("name"),
                value: text("value"),
                domain: text("domain"),
                host_only: flag("host_only"),
                path: text("path"),
                expires_ms: match struct_field(cookie, "expires_ms") {
                    Some(Value::Option(Some(inner))) => match **inner {
                        Value::Int(at) => Some(at),
                        _ => None,
                    },
                    _ => None,
                },
                secure: flag("secure"),
                created_ms: match struct_field(cookie, "created_ms") {
                    Some(Value::Int(at)) => *at,
                    _ => 0,
                },
            }
        })
        .collect()
}

fn jar_value(cookies: &[Cookie]) -> Value {
    let text = |text: &str| Value::String(Arc::new(text.to_string()));
    let list = cookies
        .iter()
        .map(|cookie| {
            Value::Struct(Arc::new(StructVal {
                name: "Cookie".to_string(),
                fields: vec![
                    ("name".to_string(), text(&cookie.name)),
                    ("value".to_string(), text(&cookie.value)),
                    ("domain".to_string(), text(&cookie.domain)),
                    ("host_only".to_string(), Value::Bool(cookie.host_only)),
                    ("path".to_string(), text(&cookie.path)),
                    (
                        "expires_ms".to_string(),
                        Value::Option(cookie.expires_ms.map(|at| Box::new(Value::Int(at)))),
                    ),
                    ("secure".to_string(), Value::Bool(cookie.secure)),
                    ("created_ms".to_string(), Value::Int(cookie.created_ms)),
                ],
            }))
        })
        .collect();
    Value::Struct(Arc::new(StructVal {
        name: "CookieJar".to_string(),
        fields: vec![("cookies".to_string(), Value::List(Arc::new(list)))],
    }))
}
