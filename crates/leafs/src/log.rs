//! Native Structured Logging Capability Leaf (`std/log`).

use std::fmt::Write as _;
use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

/// Builds the host capability handler for `Log`.
pub fn make_log_handler() -> HostCapabilityHandler {
    Arc::new(handle_log)
}

fn handle_log(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let level = match ctx.method {
        "info" => "INFO",
        "warn" => "WARN",
        "error" => "ERROR",
        "debug" => "DEBUG",
        other => return Err(format!("unknown method `Log.{other}`")),
    };

    let Some(Value::String(message)) = args.first() else {
        return Err(format!("`Log.{}` expects `message: String`", ctx.method));
    };

    let empty = rsc_vm::MapEntries::new();
    let fields = match args.get(1) {
        Some(Value::Map(entries)) => &**entries,
        None => &empty,
        Some(other) => {
            return Err(format!(
                "`Log.{}` expects `fields: Map<String, String>`, got {other}",
                ctx.method
            ));
        }
    };

    eprintln!("{}", format_log_line(level, message.as_str(), fields));
    Ok(Value::Unit)
}

pub(crate) fn format_log_line(level: &str, message: &str, fields: &rsc_vm::MapEntries) -> String {
    let mut line = format!("[{level}] {message}");
    for (k, v) in fields {
        let key = match k {
            Value::String(s) => s.as_str().to_string(),
            other => other.to_string(),
        };
        let val = match v {
            Value::String(s) => s.as_str().to_string(),
            other => other.to_string(),
        };
        let _ = write!(line, " {key}={val}");
    }
    line
}
