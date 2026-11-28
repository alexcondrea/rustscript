//! Native Subprocess Capability Leaf (`std/proc`).

use std::process::Command;
use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, StructVal, Value};

use crate::{make_error_result, make_ok_result};

/// Builds the host capability handler for `Proc`.
pub fn make_proc_handler() -> HostCapabilityHandler {
    Arc::new(handle_proc)
}

fn handle_proc(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "run" => {
            let Some(Value::String(program)) = args.first() else {
                return Err("`Proc.run` expects `program: String`".into());
            };
            let mut cmd_args = Vec::new();
            match args.get(1) {
                Some(Value::List(items)) => {
                    for item in items.iter() {
                        match item {
                            Value::String(s) => cmd_args.push(s.as_str()),
                            other => {
                                return Err(format!(
                                    "`Proc.run` expects `args: List<String>`, got element {other}"
                                ));
                            }
                        }
                    }
                }
                None => {}
                Some(other) => {
                    return Err(format!(
                        "`Proc.run` expects `args: List<String>`, got {other}"
                    ));
                }
            }

            match Command::new(program.as_str()).args(&cmd_args).output() {
                Ok(output) => {
                    let status = output.status.code().unwrap_or(-1) as i64;
                    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                    let proc_out = Value::Struct(Arc::new(StructVal {
                        name: "ProcOutput".to_string(),
                        fields: vec![
                            ("status".to_string(), Value::Int(status)),
                            ("stdout".to_string(), Value::String(Arc::new(stdout))),
                            ("stderr".to_string(), Value::String(Arc::new(stderr))),
                        ],
                    }));
                    Ok(make_ok_result(proc_out))
                }
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        other => Err(format!("unknown method `Proc.{other}`")),
    }
}
