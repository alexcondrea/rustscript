//! Native Structured Logging Capability Leaf (`std/log`).
//!
//! Every line goes to standard error, as text (`[INFO] message key=value`)
//! or as one JSON object, chosen by `RSC_LOG_FORMAT`; `RSC_LOG_LEVEL` drops
//! the levels below it. The server and `Sql` write their own lines through
//! the same format.

use std::fmt::Write as _;
use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

/// How severe a line is, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }

    fn parse(text: &str) -> Option<Level> {
        match text.trim().to_ascii_lowercase().as_str() {
            "debug" => Some(Level::Debug),
            "info" => Some(Level::Info),
            "warn" => Some(Level::Warn),
            "error" => Some(Level::Error),
            _ => None,
        }
    }
}

/// How a line is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
}

/// The lowest level written: `RSC_LOG_LEVEL`, `info` when it is not set or
/// names no level.
fn min_level() -> Level {
    std::env::var("RSC_LOG_LEVEL")
        .ok()
        .and_then(|text| Level::parse(&text))
        .unwrap_or(Level::Info)
}

/// `RSC_LOG_FORMAT=json` writes JSON, anything else text.
fn format() -> Format {
    match std::env::var("RSC_LOG_FORMAT") {
        Ok(text) if text.trim().eq_ignore_ascii_case("json") => Format::Json,
        _ => Format::Text,
    }
}

/// Writes one line at `level` with `fields` in order, unless the level is
/// below `RSC_LOG_LEVEL`.
pub fn emit(level: Level, message: &str, fields: &[(String, String)]) {
    if level < min_level() {
        return;
    }
    let line = match format() {
        Format::Text => format_text_line(level, message, fields),
        Format::Json => format_json_line(&now_rfc3339(), level, message, fields),
    };
    eprintln!("{line}");
}

/// Builds the host capability handler for `Log`.
pub fn make_log_handler() -> HostCapabilityHandler {
    Arc::new(handle_log)
}

fn handle_log(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let level = match ctx.method {
        "info" => Level::Info,
        "warn" => Level::Warn,
        "error" => Level::Error,
        "debug" => Level::Debug,
        other => return Err(format!("unknown method `Log.{other}`")),
    };

    let Some(Value::String(message)) = args.first() else {
        return Err(format!("`Log.{}` expects `message: String`", ctx.method));
    };

    let fields = match args.get(1) {
        Some(Value::Map(entries)) => entries
            .iter()
            .map(|(k, v)| (plain_text(k), plain_text(v)))
            .collect(),
        None => Vec::new(),
        Some(other) => {
            return Err(format!(
                "`Log.{}` expects `fields: Map<String, String>`, got {other}",
                ctx.method
            ));
        }
    };

    emit(level, message.as_str(), &fields);
    Ok(Value::Unit)
}

fn plain_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.as_str().to_string(),
        other => other.to_string(),
    }
}

/// `[LEVEL] message key=value`; a value with a space, `=`, `"` or a line
/// break is quoted so the line still reads back as pairs.
pub(crate) fn format_text_line(level: Level, message: &str, fields: &[(String, String)]) -> String {
    let mut line = format!("[{}] {message}", level.name());
    for (key, value) in fields {
        let _ = write!(line, " {key}={}", quoted_if_needed(value));
    }
    line
}

fn quoted_if_needed(value: &str) -> String {
    if value.is_empty()
        || value
            .chars()
            .any(|c| c.is_whitespace() || c == '=' || c == '"')
    {
        serde_json::to_string(value).unwrap_or_else(|_| value.to_string())
    } else {
        value.to_string()
    }
}

/// `{"time":…,"level":…,"msg":…,"key":"value"}`; a field named `time`,
/// `level` or `msg` keeps its value under the same name after them.
pub(crate) fn format_json_line(
    time: &str,
    level: Level,
    message: &str,
    fields: &[(String, String)],
) -> String {
    let mut line = String::from("{");
    let push = |line: &mut String, key: &str, value: &str| {
        if line.len() > 1 {
            line.push(',');
        }
        let _ = write!(
            line,
            "{}:{}",
            serde_json::to_string(key).unwrap_or_default(),
            serde_json::to_string(value).unwrap_or_default()
        );
    };
    push(&mut line, "time", time);
    push(&mut line, "level", level.name());
    push(&mut line, "msg", message);
    for (key, value) in fields {
        push(&mut line, key, value);
    }
    line.push('}');
    line
}

fn now_rfc3339() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i128 * 1_000_000);
    rsc_vm::time::format_iso(nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn text_line_quotes_values_with_spaces() {
        assert_eq!(
            format_text_line(
                Level::Info,
                "started",
                &pairs(&[("port", "8080"), ("name", "my app")])
            ),
            "[INFO] started port=8080 name=\"my app\""
        );
    }

    #[test]
    fn json_line_holds_time_level_message_and_fields() {
        assert_eq!(
            format_json_line(
                "2026-01-02T03:04:05.000Z",
                Level::Warn,
                "slow \"query\"",
                &pairs(&[("ms", "812")])
            ),
            r#"{"time":"2026-01-02T03:04:05.000Z","level":"WARN","msg":"slow \"query\"","ms":"812"}"#
        );
    }

    #[test]
    fn levels_order_from_debug_to_error() {
        assert!(Level::Debug < Level::Info && Level::Warn < Level::Error);
        assert_eq!(Level::parse(" WARN "), Some(Level::Warn));
        assert_eq!(Level::parse("loud"), None);
    }
}
