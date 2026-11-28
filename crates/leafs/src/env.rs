//! Native Environment Capability Leaf (`std/env`).

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

use crate::{make_error_result, make_ok_result};

/// Builds the host capability handler for `Env`.
pub fn make_env_handler() -> HostCapabilityHandler {
    Arc::new(handle_env)
}

fn handle_env(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "get" => {
            let Some(Value::String(key)) = args.first() else {
                return Err("`Env.get` expects `key: String`".into());
            };
            let opt = std::env::var(key.as_str())
                .ok()
                .map(|val| Box::new(Value::String(Arc::new(val))));
            Ok(Value::Option(opt))
        }
        "require" => {
            let Some(Value::String(key)) = args.first() else {
                return Err("`Env.require` expects `key: String`".into());
            };
            match std::env::var(key.as_str()) {
                Ok(val) => Ok(make_ok_result(Value::String(Arc::new(val)))),
                Err(_) => Ok(make_error_result(
                    ctx,
                    format!("missing required environment variable: {key}"),
                )),
            }
        }
        "args" => {
            let values = std::env::args()
                .map(|arg| Value::String(Arc::new(arg)))
                .collect();
            Ok(Value::List(Arc::new(values)))
        }
        "cwd" => match std::env::current_dir() {
            Ok(dir) => Ok(make_ok_result(Value::String(Arc::new(
                dir.to_string_lossy().into_owned(),
            )))),
            Err(e) => Ok(make_error_result(ctx, e.to_string())),
        },
        other => Err(format!("unknown method `Env.{other}`")),
    }
}
