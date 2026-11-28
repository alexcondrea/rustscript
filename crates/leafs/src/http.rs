//! Native HTTP Capability Leaf (`std/http`): pure response builders, safe static file serving,
//! and outbound HTTP requests via `ureq`.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, StructVal, Value};

use crate::json::{json_to_dynamic_value, json_value_to_rsc};

/// Builds the host capability handler for `Http`.
pub fn make_http_handler() -> HostCapabilityHandler {
    Arc::new(handle_http)
}

fn handle_http(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "json" => {
            let Some(data) = args.first() else {
                return Err("`Http.json` expects data argument".into());
            };
            let status = match args.get(1) {
                Some(Value::Int(s)) => *s,
                _ => 200,
            };
            Ok(make_response(
                status,
                vec![("content-type", "application/json; charset=utf-8")],
                data.to_json(),
            ))
        }
        "html" => {
            let Some(markup) = args.first() else {
                return Err("`Http.html` expects markup argument".into());
            };
            let status = match args.get(1) {
                Some(Value::Int(s)) => *s,
                _ => 200,
            };
            let body = match markup {
                Value::Html(h) => h.render(),
                other => other.to_string(),
            };
            Ok(make_response(
                status,
                vec![("content-type", "text/html; charset=utf-8")],
                body,
            ))
        }
        "text" => {
            let Some(Value::String(body)) = args.first() else {
                return Err("`Http.text` expects String body".into());
            };
            let status = match args.get(1) {
                Some(Value::Int(s)) => *s,
                _ => 200,
            };
            Ok(make_response(
                status,
                vec![("content-type", "text/plain; charset=utf-8")],
                (**body).clone(),
            ))
        }
        "bad_request" => {
            let Some(Value::String(msg)) = args.first() else {
                return Err("`Http.bad_request` expects String message".into());
            };
            let body = serde_json::json!({ "error": msg.as_str() }).to_string();
            Ok(make_response(
                400,
                vec![("content-type", "application/json; charset=utf-8")],
                body,
            ))
        }
        "not_found" => {
            let msg = match args.first() {
                Some(Value::String(m)) => m.as_str(),
                _ => "Not found",
            };
            let body = serde_json::json!({ "error": msg }).to_string();
            Ok(make_response(
                404,
                vec![("content-type", "application/json; charset=utf-8")],
                body,
            ))
        }
        "redirect" => {
            let Some(Value::String(location)) = args.first() else {
                return Err("`Http.redirect` expects location String".into());
            };
            let status = match args.get(1) {
                Some(Value::Int(s)) => *s,
                _ => 302,
            };
            Ok(make_response(
                status,
                vec![("location", location.as_str())],
                String::new(),
            ))
        }
        "static_file" => {
            let Some(Value::String(dir)) = args.first() else {
                return Err("`Http.static_file` expects `dir: String`".into());
            };
            let Some(Value::Struct(req)) = args.get(1) else {
                return Err("`Http.static_file` expects `req: Request`".into());
            };
            let req_path = req
                .fields
                .iter()
                .find(|(k, _)| k == "path")
                .and_then(|(_, v)| match v {
                    Value::String(s) => Some(s.as_str()),
                    _ => None,
                })
                .unwrap_or("/");
            Ok(Value::Option(
                serve_static_file_response(Path::new(dir.as_str()), req_path, true)
                    .map(Box::new),
            ))
        }
        "get" => {
            let Some(Value::String(url)) = args.first() else {
                return Err("`Http.get` expects `url: String`".into());
            };
            let mut req = ureq::get(url);
            if let Some(Value::Map(headers)) = args.get(1) {
                for (k, v) in headers.iter() {
                    if let (Value::String(ks), Value::String(vs)) = (k, v) {
                        req = req.set(ks, vs);
                    }
                }
            }
            match req.call() {
                Ok(resp) | Err(ureq::Error::Status(_, resp)) => {
                    Ok(make_http_ok(ureq_resp_to_value(resp)))
                }
                Err(ureq::Error::Transport(t)) => Ok(make_http_err(ctx, t.to_string())),
            }
        }
        "post_json" => {
            let Some(Value::String(url)) = args.first() else {
                return Err("`Http.post_json` expects `url: String`".into());
            };
            let Some(body_val) = args.get(1) else {
                return Err("`Http.post_json` expects `body` argument".into());
            };
            let payload = body_val.to_json();
            let resp = match ureq::post(url)
                .set("content-type", "application/json")
                .send_string(&payload)
            {
                Ok(r) => r,
                Err(ureq::Error::Status(code, r)) => {
                    let body_txt = r.into_string().unwrap_or_default();
                    return Ok(make_http_err(
                        ctx,
                        format!("HTTP {code}: {body_txt}"),
                    ));
                }
                Err(ureq::Error::Transport(t)) => {
                    return Ok(make_http_err(ctx, t.to_string()));
                }
            };
            let raw = match resp.into_string() {
                Ok(s) => s,
                Err(e) => return Ok(make_http_err(ctx, format!("failed reading HTTP body: {e}"))),
            };
            let parsed: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(e) => return Ok(make_http_err(ctx, format!("invalid JSON response: {e}"))),
            };
            let val = match ctx.type_arg {
                Some(ty) => match json_value_to_rsc(&parsed, ty, ctx.program) {
                    Ok(v) => v,
                    Err(e) => return Ok(make_http_err(ctx, e)),
                },
                None => json_to_dynamic_value(&parsed),
            };
            Ok(make_http_ok(val))
        }
        other => Err(format!("unknown method `Http.{other}`")),
    }
}

fn ureq_resp_to_value(resp: ureq::Response) -> Value {
    let status = resp.status() as i64;
    let headers: Vec<(Value, Value)> = resp
        .headers_names()
        .into_iter()
        .filter_map(|name| {
            let val = resp.header(&name)?.to_string();
            Some((
                Value::String(Arc::new(name.to_ascii_lowercase())),
                Value::String(Arc::new(val)),
            ))
        })
        .collect();
    let body = resp.into_string().unwrap_or_default();
    Value::Struct(Arc::new(StructVal {
        name: "Response".to_string(),
        fields: vec![
            ("status".to_string(), Value::Int(status)),
            ("headers".to_string(), Value::Map(Arc::new(headers))),
            ("body".to_string(), Value::String(Arc::new(body))),
        ],
    }))
}

pub(crate) fn make_response(status: i64, headers: Vec<(&str, &str)>, body: String) -> Value {
    let hdr_entries: Vec<(Value, Value)> = headers
        .into_iter()
        .map(|(k, v)| {
            (
                Value::String(Arc::new(k.to_string())),
                Value::String(Arc::new(v.to_string())),
            )
        })
        .collect();
    Value::Struct(Arc::new(StructVal {
        name: "Response".to_string(),
        fields: vec![
            ("status".to_string(), Value::Int(status)),
            ("headers".to_string(), Value::Map(Arc::new(hdr_entries))),
            ("body".to_string(), Value::String(Arc::new(body))),
        ],
    }))
}

fn make_http_ok(val: Value) -> Value {
    Value::Result {
        is_ok: true,
        val: Box::new(val),
    }
}

fn make_http_err(ctx: &CapabilityCallCtx<'_>, msg: String) -> Value {
    let err_val = if ctx.program.structs.contains_key("Error") {
        Value::Struct(Arc::new(StructVal {
            name: "Error".to_string(),
            fields: vec![("message".to_string(), Value::String(Arc::new(msg)))],
        }))
    } else {
        Value::String(Arc::new(msg))
    };
    Value::Result {
        is_ok: false,
        val: Box::new(err_val),
    }
}

/// Safely resolves `req_path` under `dir`, rejecting `..` traversal, and returns a
/// `(content_type, bytes)` tuple if a matching static file exists.
pub(crate) fn read_static_file(
    dir: &Path,
    req_path: &str,
    spa_fallback: bool,
) -> Option<(&'static str, Vec<u8>)> {
    let clean_rel = sanitize_rel_path(req_path)?;
    let canon_dir = std::fs::canonicalize(dir).ok()?;

    let candidate = if clean_rel.as_os_str().is_empty() {
        canon_dir.join("index.html")
    } else {
        canon_dir.join(&clean_rel)
    };

    if let Ok(canon_target) = std::fs::canonicalize(&candidate) {
        if canon_target.starts_with(&canon_dir) && canon_target.is_file() {
            let bytes = std::fs::read(&canon_target).ok()?;
            return Some((guess_content_type(&canon_target), bytes));
        }
    }

    if spa_fallback && !clean_rel.to_string_lossy().contains('.') {
        let index = canon_dir.join("index.html");
        if let Ok(canon_index) = std::fs::canonicalize(&index) {
            if canon_index.starts_with(&canon_dir) && canon_index.is_file() {
                let bytes = std::fs::read(&canon_index).ok()?;
                return Some((guess_content_type(&canon_index), bytes));
            }
        }
    }

    None
}

fn serve_static_file_response(dir: &Path, req_path: &str, spa_fallback: bool) -> Option<Value> {
    let (ctype, bytes) = read_static_file(dir, req_path, spa_fallback)?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    Some(make_response(200, vec![("content-type", ctype)], body))
}

fn sanitize_rel_path(req_path: &str) -> Option<PathBuf> {
    if req_path.contains('\0') {
        return None;
    }
    let path_only = req_path.split('?').next().unwrap_or(req_path);
    let trimmed = path_only.trim_start_matches('/');
    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

pub(crate) fn guess_content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
