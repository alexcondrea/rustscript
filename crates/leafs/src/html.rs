//! `std/html`: text escaped for HTML as an `<Html>` literal escapes it, and
//! character references read back.

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

pub fn make_html_handler() -> HostCapabilityHandler {
    Arc::new(handle_html)
}

fn handle_html(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let Some(Value::String(text)) = args.first() else {
        return Err(format!("`html::{}` expects a `String`", ctx.method));
    };
    match ctx.method {
        "escape" => Ok(string(rsc_vm::escape_html(text))),
        "unescape" => Ok(string(
            html_escape::decode_html_entities(text.as_str()).into_owned(),
        )),
        other => Err(format!("unknown function `html::{other}`")),
    }
}

fn string(text: String) -> Value {
    Value::String(Arc::new(text))
}
