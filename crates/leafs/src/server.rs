//! Tokio + Axum HTTP server (`rsc dev`) bridging incoming requests to a RustScript
//! `routes(req: Request) -> Result<Response, Error>` entrypoint and optional static assets.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request as AxumRequest, State};
use axum::http::{HeaderName, HeaderValue, Method as HttpMethod, StatusCode};
use axum::response::Response as AxumResponse;
use rsc_vm::{EnumData, EnumVal, StructVal, Value, Vm};

use crate::http::read_static_file;

struct ServerState {
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
}

/// Starts a blocking Tokio + Axum HTTP server on `addr`, forwarding requests to `routes(req)`
/// (or serving matching static files from `static_dir` when present).
pub fn serve_http(
    addr: &str,
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
) -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("failed to initialize Tokio runtime: {e}"))?;
    rt.block_on(serve_http_async(addr, static_dir, make_vm))
}

/// Async version of [`serve_http`] for callers already running inside a Tokio runtime.
pub async fn serve_http_async(
    addr: &str,
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
) -> Result<(), String> {
    let state = Arc::new(ServerState {
        static_dir,
        make_vm,
    });
    let app = Router::new()
        .fallback(handle_request)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("failed to bind HTTP listener on `{addr}`: {e}"))?;

    axum::serve(listener, app)
        .await
        .map_err(|e| format!("HTTP server error: {e}"))
}

async fn handle_request(State(state): State<Arc<ServerState>>, req: AxumRequest) -> AxumResponse {
    let (parts, body) = req.into_parts();
    let req_path = parts.uri.path().to_string();
    let is_get_or_head = matches!(parts.method, HttpMethod::GET | HttpMethod::HEAD);

    if is_get_or_head {
        if let Some(dir) = &state.static_dir {
            // Only shadow `routes` when an actual static file matches (not SPA fallback for API paths).
            if let Some((ctype, bytes)) = read_static_file(dir, &req_path, false) {
                return AxumResponse::builder()
                    .status(StatusCode::OK)
                    .header("content-type", ctype)
                    .body(Body::from(bytes))
                    .unwrap_or_else(|_| AxumResponse::new(Body::empty()));
            }
        }
    }

    let body_bytes = match axum::body::to_bytes(body, 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            return json_error_response(
                StatusCode::BAD_REQUEST,
                format!("failed to read request body: {e}"),
            );
        }
    };
    let body_str = String::from_utf8_lossy(&body_bytes).into_owned();
    let rsc_req = build_rsc_request(&parts.method, &parts.uri, &parts.headers, body_str);

    let make_vm = state.make_vm.clone();
    let call_res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let mut vm = make_vm()?;
        vm.call_named("routes", &[rsc_req])
    })
    .await;

    match call_res {
        Ok(Ok(val)) => rsc_result_to_axum(val),
        Ok(Err(vm_err)) => json_error_response(StatusCode::INTERNAL_SERVER_ERROR, vm_err),
        Err(join_err) => json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("VM worker panicked: {join_err}"),
        ),
    }
}

pub(crate) fn build_rsc_request(
    method: &HttpMethod,
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
    body: String,
) -> Value {
    let method_variant = match *method {
        HttpMethod::GET => "Get",
        HttpMethod::POST => "Post",
        HttpMethod::PUT => "Put",
        HttpMethod::PATCH => "Patch",
        HttpMethod::DELETE => "Delete",
        HttpMethod::OPTIONS => "Options",
        HttpMethod::HEAD => "Head",
        _ => "Get",
    };
    let method_val = Value::Enum(Arc::new(EnumVal {
        enum_name: "Method".to_string(),
        variant: method_variant.to_string(),
        data: EnumData::Unit,
    }));

    let path = uri.path().to_string();
    let segments: Vec<Value> = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| Value::String(Arc::new(s.to_string())))
        .collect();

    let mut query_entries: Vec<(Value, Value)> = Vec::new();
    if let Some(qs) = uri.query() {
        for pair in qs.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if !k.is_empty() {
                query_entries.push((
                    Value::String(Arc::new(k.to_string())),
                    Value::String(Arc::new(v.to_string())),
                ));
            }
        }
    }

    let hdr_entries: Vec<(Value, Value)> = headers
        .iter()
        .filter_map(|(k, v)| {
            let vs = v.to_str().ok()?;
            Some((
                Value::String(Arc::new(k.as_str().to_ascii_lowercase())),
                Value::String(Arc::new(vs.to_string())),
            ))
        })
        .collect();

    Value::Struct(Arc::new(StructVal {
        name: "Request".to_string(),
        fields: vec![
            ("method".to_string(), method_val),
            ("path".to_string(), Value::String(Arc::new(path))),
            ("segments".to_string(), Value::List(Arc::new(segments))),
            ("query".to_string(), Value::Map(Arc::new(query_entries))),
            ("headers".to_string(), Value::Map(Arc::new(hdr_entries))),
            ("body".to_string(), Value::String(Arc::new(body))),
        ],
    }))
}

pub(crate) fn rsc_result_to_axum(val: Value) -> AxumResponse {
    match val {
        Value::Result { is_ok: true, val } => rsc_response_to_axum(&val),
        Value::Result { is_ok: false, val } => {
            let msg = extract_error_message(&val);
            json_error_response(StatusCode::INTERNAL_SERVER_ERROR, msg)
        }
        other @ Value::Struct(_) => rsc_response_to_axum(&other),
        other => json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("unexpected return value from `routes`: {other}"),
        ),
    }
}

fn rsc_response_to_axum(val: &Value) -> AxumResponse {
    let Value::Struct(s) = val else {
        return json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("expected Response struct, got {val}"),
        );
    };

    let status_code = s
        .fields
        .iter()
        .find(|(k, _)| k == "status")
        .and_then(|(_, v)| match v {
            Value::Int(n) => u16::try_from(*n).ok(),
            _ => None,
        })
        .and_then(|code| StatusCode::from_u16(code).ok())
        .unwrap_or(StatusCode::OK);

    let body = s
        .fields
        .iter()
        .find(|(k, _)| k == "body")
        .and_then(|(_, v)| match v {
            Value::String(b) => Some((**b).clone()),
            _ => None,
        })
        .unwrap_or_default();

    let mut builder = AxumResponse::builder().status(status_code);
    if let Some((_, Value::Map(hdrs))) = s.fields.iter().find(|(k, _)| k == "headers") {
        for (k, v) in hdrs.iter() {
            if let (Value::String(ks), Value::String(vs)) = (k, v) {
                if let (Ok(hk), Ok(hv)) = (
                    HeaderName::from_bytes(ks.as_bytes()),
                    HeaderValue::from_str(vs),
                ) {
                    builder = builder.header(hk, hv);
                }
            }
        }
    }

    builder
        .body(Body::from(body))
        .unwrap_or_else(|e| json_error_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn extract_error_message(val: &Value) -> String {
    match val {
        Value::String(s) => (**s).clone(),
        Value::Struct(s) => s
            .fields
            .iter()
            .find(|(k, _)| k == "message")
            .map(|(_, v)| v.to_string())
            .unwrap_or_else(|| val.to_string()),
        other => other.to_string(),
    }
}

fn json_error_response(status: StatusCode, message: String) -> AxumResponse {
    let body = serde_json::json!({ "error": message }).to_string();
    AxumResponse::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .body(Body::from(body))
        .unwrap_or_else(|_| AxumResponse::new(Body::empty()))
}
