//! Native Filesystem Capability Leaf (`std/fs`).

use std::path::Path;
use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

use crate::{make_error_result, make_ok_result};

/// Builds the host capability handler for `Fs`.
pub fn make_fs_handler() -> HostCapabilityHandler {
    Arc::new(handle_fs)
}

fn handle_fs(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "read_text" => {
            let Some(Value::String(path)) = args.first() else {
                return Err("`Fs.read_text` expects `path: String`".into());
            };
            match std::fs::read_to_string(path.as_str()) {
                Ok(text) => Ok(make_ok_result(Value::String(Arc::new(text)))),
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "read_bytes" => {
            let Some(Value::String(path)) = args.first() else {
                return Err("`Fs.read_bytes` expects `path: String`".into());
            };
            match std::fs::read(path.as_str()) {
                Ok(bytes) => Ok(make_ok_result(Value::Bytes(Arc::new(bytes)))),
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "write_text" => {
            let (Some(Value::String(path)), Some(Value::String(content))) =
                (args.first(), args.get(1))
            else {
                return Err("`Fs.write_text` expects `(path: String, content: String)`".into());
            };
            match std::fs::write(path.as_str(), content.as_bytes()) {
                Ok(()) => Ok(make_ok_result(Value::Unit)),
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "write_bytes" => {
            let (Some(Value::String(path)), Some(Value::Bytes(data))) =
                (args.first(), args.get(1))
            else {
                return Err("`Fs.write_bytes` expects `(path: String, data: Bytes)`".into());
            };
            match std::fs::write(path.as_str(), data.as_slice()) {
                Ok(()) => Ok(make_ok_result(Value::Unit)),
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "exists" => {
            let Some(Value::String(path)) = args.first() else {
                return Err("`Fs.exists` expects `path: String`".into());
            };
            Ok(Value::Bool(Path::new(path.as_str()).exists()))
        }
        "list_dir" => {
            let Some(Value::String(path)) = args.first() else {
                return Err("`Fs.list_dir` expects `path: String`".into());
            };
            match read_sorted_dir(path.as_str()) {
                Ok(names) => {
                    let values = names
                        .into_iter()
                        .map(|n| Value::String(Arc::new(n)))
                        .collect();
                    Ok(make_ok_result(Value::List(Arc::new(values))))
                }
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "create_dir_all" => {
            let Some(Value::String(path)) = args.first() else {
                return Err("`Fs.create_dir_all` expects `path: String`".into());
            };
            match std::fs::create_dir_all(path.as_str()) {
                Ok(()) => Ok(make_ok_result(Value::Unit)),
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "remove" => {
            let Some(Value::String(path)) = args.first() else {
                return Err("`Fs.remove` expects `path: String`".into());
            };
            let target = Path::new(path.as_str());
            let res = match std::fs::symlink_metadata(target) {
                Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(target),
                Ok(_) => std::fs::remove_file(target),
                Err(e) => Err(e),
            };
            match res {
                Ok(()) => Ok(make_ok_result(Value::Unit)),
                Err(e) => Ok(make_error_result(ctx, e.to_string())),
            }
        }
        "temp_dir" => {
            let dir = std::env::temp_dir().to_string_lossy().into_owned();
            Ok(Value::String(Arc::new(dir)))
        }
        other => Err(format!("unknown method `Fs.{other}`")),
    }
}

fn read_sorted_dir(path: &str) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}
