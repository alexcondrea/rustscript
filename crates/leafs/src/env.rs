//! Native Environment Capability Leaf (`std/env`).

use std::io::{BufRead, Read};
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
        "read_line" => {
            let mut line = String::new();
            match std::io::stdin().lock().read_line(&mut line) {
                Ok(0) | Err(_) => Ok(Value::Option(None)),
                Ok(_) => {
                    if line.ends_with('\n') {
                        line.pop();
                        if line.ends_with('\r') {
                            line.pop();
                        }
                    }
                    Ok(Value::Option(Some(Box::new(Value::String(Arc::new(line))))))
                }
            }
        }
        "read_input" => {
            let mut data = Vec::new();
            if let Err(e) = std::io::stdin().lock().read_to_end(&mut data) {
                return Ok(make_error_result(format!(
                    "reading the standard input failed: {e}"
                )));
            }
            Ok(match String::from_utf8(data) {
                Ok(text) => make_ok_result(Value::String(Arc::new(text))),
                Err(_) => crate::std_error_result_of_kind(
                    "the standard input is not UTF-8 text".into(),
                    rsc_vm::ERROR_KIND_INVALID,
                ),
            })
        }
        other => Err(format!("unknown method `Env.{other}`")),
    }
}
