//! Native Environment Capability Leaf (`std/env`).

use std::sync::{Arc, OnceLock};

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

use crate::{make_error_result, make_ok_result};

static PROGRAM_ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// Sets what `Env.args()` answers: the arguments of the program, without the
/// command that started it. Without a call it answers `[]`.
pub fn set_program_args(args: Vec<String>) {
    let _ = PROGRAM_ARGS.set(args);
}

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
                Err(_) => Ok(make_error_result(format!(
                    "missing required environment variable: {key}"
                ))),
            }
        }
        "args" => {
            let values = PROGRAM_ARGS
                .get()
                .into_iter()
                .flatten()
                .map(|arg| Value::String(Arc::new(arg.clone())))
                .collect();
            Ok(Value::List(Arc::new(values)))
        }
        "cwd" => match std::env::current_dir() {
            Ok(dir) => Ok(make_ok_result(Value::String(Arc::new(
                dir.to_string_lossy().into_owned(),
            )))),
            Err(e) => Ok(make_error_result(e.to_string())),
        },
        other => Err(format!("unknown method `Env.{other}`")),
    }
}
