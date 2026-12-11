//! `std/errors`: the chain of causes of an `Error`, walked from the outside
//! in.

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

pub fn make_errors_handler() -> HostCapabilityHandler {
    Arc::new(handle_errors)
}

fn handle_errors(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let Some(error @ Value::Struct(_)) = args.first() else {
        return Err(format!("`errors::{}` expects an `Error`", ctx.method));
    };
    match ctx.method {
        "has_kind" => {
            let Some(Value::Enum(kind)) = args.get(1) else {
                return Err("`errors::has_kind` expects an `ErrorKind`".into());
            };
            Ok(Value::Bool(chain(error).any(|link| {
                matches!(field(link, "kind"), Some(Value::Enum(own)) if own.variant == kind.variant)
            })))
        }
        "root" => Ok(chain(error).last().unwrap_or(error).clone()),
        other => Err(format!("unknown function `errors::{other}`")),
    }
}

/// `error`, its cause, the cause of that, and so on.
fn chain(error: &Value) -> impl Iterator<Item = &Value> {
    std::iter::successors(Some(error), |link| match field(link, "cause") {
        Some(Value::Option(Some(cause))) => Some(cause.as_ref()),
        _ => None,
    })
}

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    let Value::Struct(error) = value else {
        return None;
    };
    error
        .fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)
}
