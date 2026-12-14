//! Native HTTP Capability Leaf (`std/http`): pure response builders, safe static file serving,
//! and outbound HTTP requests via `ureq`.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rsc_ir::Ty;
use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, StructVal, Value};

use crate::json::{json_to_dynamic_value, json_value_to_rsc};
use crate::tls::TlsOptions;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, TcpConnector, Transport,
    TransportAdapter,
};

/// Builds the host capability handler for `Http`.
pub fn make_http_handler() -> HostCapabilityHandler {
    Arc::new(handle_http)
}

fn handle_http(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "json" => {
            let Some(data) = args.first() else {
                return Err("`http::json` expects data argument".into());
            };
            let status = status_arg(args.get(1), 200, "http::json")?;
            Ok(make_response(
                status,
                vec![("content-type", "application/json; charset=utf-8")],
                data.to_json(&ctx.program.enums)?,
            ))
        }
        "html" => {
            let Some(markup) = args.first() else {
                return Err("`http::html` expects markup argument".into());
            };
            let status = status_arg(args.get(1), 200, "http::html")?;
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
                return Err("`http::text` expects String body".into());
            };
            let status = status_arg(args.get(1), 200, "http::text")?;
            Ok(make_response(
                status,
                vec![("content-type", "text/plain; charset=utf-8")],
                (**body).clone(),
            ))
        }
        "bytes" => {
            let Some(Value::Bytes(data)) = args.first() else {
                return Err("`http::bytes` expects `data: Bytes`".into());
            };
            let content_type = match args.get(1) {
                Some(Value::String(ct)) => ct.as_str(),
                _ => "application/octet-stream",
            };
            let status = status_arg(args.get(2), 200, "http::bytes")?;
            Ok(make_response_with_raw(
                status,
                vec![("content-type", content_type)],
                String::new(),
                Some((**data).clone()),
            ))
        }
        "sse" => {
            let Some(Value::List(events)) = args.first() else {
                return Err("`http::sse` expects `events: List<SseEvent>`".into());
            };
            let mut body = String::new();
            for ev in events.iter() {
                body.push_str(&format_sse_event(ev)?);
            }
            Ok(make_response(
                200,
                vec![
                    ("content-type", "text/event-stream"),
                    ("cache-control", "no-cache"),
                    ("connection", "keep-alive"),
                ],
                body,
            ))
        }
        "sse_stream" => {
            let Some(Value::Closure(cl)) = args.first() else {
                return Err("`http::sse_stream` expects `producer: fn(Int) -> SseEvent?`".into());
            };
            let hdr_entries = vec![
                (
                    Value::String(Arc::new("content-type".to_string())),
                    Value::String(Arc::new("text/event-stream".to_string())),
                ),
                (
                    Value::String(Arc::new("cache-control".to_string())),
                    Value::String(Arc::new("no-cache".to_string())),
                ),
                (
                    Value::String(Arc::new("connection".to_string())),
                    Value::String(Arc::new("keep-alive".to_string())),
                ),
            ];
            Ok(Value::Struct(Arc::new(StructVal {
                name: "Response".to_string(),
                fields: vec![
                    ("status".to_string(), Value::Int(200)),
                    (
                        "headers".to_string(),
                        Value::Map(Arc::new(rsc_vm::map_keeping_first(hdr_entries))),
                    ),
                    ("body".to_string(), Value::String(Arc::new(String::new()))),
                    ("raw_body".to_string(), Value::Option(None)),
                    ("set_cookies".to_string(), no_cookies()),
                    ("timings".to_string(), Value::Option(None)),
                    ("__sse_stream".to_string(), Value::Closure(Arc::clone(cl))),
                ],
            })))
        }
        "parse_query" => {
            let Some(Value::String(raw)) = args.first() else {
                return Err("`http::parse_query` expects `query: String`".into());
            };
            Ok(query_map(raw))
        }
        "build_multipart" => {
            let Some(Value::List(parts)) = args.first() else {
                return Err("`http::build_multipart` expects `parts: List<MultipartPart>`".into());
            };
            let (content_type, body) = build_multipart(parts);
            Ok(Value::Tuple(Arc::new(vec![
                Value::String(Arc::new(content_type)),
                Value::Bytes(Arc::new(body)),
            ])))
        }
        "forward" => {
            let (Some(Value::Struct(request)), Some(Value::String(base_url))) =
                (args.first(), args.get(1))
            else {
                return Err("`http::forward` expects `req: Request, base_url: String`".into());
            };
            forward(request, base_url)
        }
        "dump_client_request" => {
            let Some(Value::Struct(request)) = args.first() else {
                return Err("`http::dump_client_request` expects a `ClientRequest`".into());
            };
            Ok(Value::String(Arc::new(dump_client_request(request)?)))
        }
        "dump_request" | "dump_response" => {
            let Some(Value::Struct(message)) = args.first() else {
                return Err(format!(
                    "`http::{}` expects a `Request` or `Response`",
                    ctx.method
                ));
            };
            Ok(Value::String(Arc::new(if ctx.method == "dump_request" {
                dump_request(message)
            } else {
                dump_response(message)
            })))
        }
        "store_cookies" => {
            let (Some(jar), Some(Value::String(url)), Some(response), Some(Value::Int(now_ms))) =
                (args.first(), args.get(1), args.get(2), args.get(3))
            else {
                return Err(
                    "`http::store_cookies` expects `jar: CookieJar, url: String, res: Response, now_ms: Int`"
                        .into(),
                );
            };
            Ok(crate::cookies::store_cookies(jar, url, response, *now_ms))
        }
        "cookie_header" => {
            let (Some(jar), Some(Value::String(url)), Some(Value::Int(now_ms))) =
                (args.first(), args.get(1), args.get(2))
            else {
                return Err(
                    "`http::cookie_header` expects `jar: CookieJar, url: String, now_ms: Int`"
                        .into(),
                );
            };
            Ok(Value::String(Arc::new(crate::cookies::cookie_header(
                jar, url, *now_ms,
            ))))
        }
        "content_type_of" | "extension_of" => {
            let Some(Value::String(text)) = args.first() else {
                return Err(format!("`http::{}` expects a `String`", ctx.method));
            };
            let found = if ctx.method == "content_type_of" {
                content_type_of(text)
            } else {
                extension_of(text)
            };
            Ok(Value::Option(found.map(|found| {
                Box::new(Value::String(Arc::new(found.to_string())))
            })))
        }
        "parse_multipart" => {
            let Some(Value::Struct(req)) = args.first() else {
                return Err("`http::parse_multipart` expects `req: Request`".into());
            };
            match parse_multipart_request(req) {
                Ok(parts) => Ok(make_http_ok(Value::List(Arc::new(parts)))),
                Err(msg) => Ok(make_http_err(msg)),
            }
        }
        "bad_request" => {
            let Some(Value::String(msg)) = args.first() else {
                return Err("`http::bad_request` expects String message".into());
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
                return Err("`http::redirect` expects location String".into());
            };
            let status = status_arg(args.get(1), 302, "http::redirect")?;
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
                serve_static_file_response(&crate::fs::folder_of(dir), req_path, true)
                    .map(Box::new),
            ))
        }
        "get" | "delete" => {
            let Some(Value::String(url)) = args.first() else {
                return Err(format!("`Http.{}` expects `url: String`", ctx.method));
            };
            let timeout_ms = timeout_arg(args.get(2));
            let verb = ctx.method.to_ascii_uppercase();
            let agent = agent_with_timeout(timeout_ms);
            match run(&agent, request(&verb, url, args.get(1), false), ()) {
                Ok(resp) => match ureq_resp_to_value(resp) {
                    Ok(value) => Ok(make_http_ok(value)),
                    Err(e) => Ok(make_http_err(transport_message(&e, timeout_ms))),
                },
                Err(e) => Ok(make_http_err(transport_message(&e, timeout_ms))),
            }
        }
        "send" => send(args),
        "proxy" => {
            let (Some(Value::Struct(req)), Some(Value::String(base_url))) =
                (args.first(), args.get(1))
            else {
                return Err("`Http.proxy` expects `req: Request, base_url: String`".into());
            };
            match forward(req, base_url)? {
                Value::Struct(request) => Ok(proxy(&request, content_length(req))),
                _ => Err("`Http.proxy` could not build the upstream request".into()),
            }
        }
        "post_json" | "put_json" | "patch_json" => {
            let Some(Value::String(url)) = args.first() else {
                return Err(format!("`Http.{}` expects `url: String`", ctx.method));
            };
            let Some(body_val) = args.get(1) else {
                return Err(format!("`Http.{}` expects `body` argument", ctx.method));
            };
            let payload = body_val.to_json(&ctx.program.enums)?;
            let timeout_ms = timeout_arg(args.get(3));
            let verb = ctx.method.trim_end_matches("_json").to_ascii_uppercase();
            Ok(send_json(
                ctx,
                &verb,
                url,
                &payload,
                args.get(2),
                timeout_ms,
            ))
        }
        other => Err(format!("unknown method `Http.{other}`")),
    }
}

/// `Http.send` of a `ClientRequest`: any method, a body of bytes, how many
/// redirects to follow and how to check the server over TLS.
fn send(args: &[Value]) -> Result<Value, String> {
    let Some(Value::Struct(request)) = args.first() else {
        return Err("`Http.send` expects `request: ClientRequest`".into());
    };
    let field = |name: &str| {
        request
            .fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    };
    let body = client_body(request);
    let timeout_ms = timeout_arg(field("timeout_ms"));
    let redirects = match field("redirects") {
        Some(Value::Int(n)) => u32::try_from(*n).unwrap_or(u32::MAX),
        _ => DEFAULT_REDIRECTS,
    };
    let tls = match TlsOptions::from_value(field("tls")) {
        tls if tls.is_default() => default_tls(),
        tls => match tls.client_config() {
            Ok(config) => config,
            Err(message) => {
                return Ok(crate::std_error_result_of_kind(
                    message,
                    rsc_vm::ERROR_KIND_INVALID,
                ));
            }
        },
    };
    let req = client_call(request, "Http.send")?;
    let started = std::time::Instant::now();
    let trace = matches!(field("trace"), Some(Value::Bool(true))).then(|| {
        Arc::new(std::sync::Mutex::new(Trace {
            started,
            ..Trace::default()
        }))
    });
    let agent = client_agent(Wait::Call(timeout_ms), redirects, tls, trace.as_ref());
    let sent = if body.is_empty() {
        run(&agent, req, ())
    } else {
        run(&agent, req, body)
    };
    let headers = std::time::Instant::now();
    Ok(match sent {
        Ok(resp) => match ureq_resp_to_value(resp) {
            Ok(value) => make_http_ok(match &trace {
                Some(trace) => with_timings(value, &lock_trace(trace), headers),
                None => value,
            }),
            Err(e) => make_http_err(transport_message(&e, timeout_ms)),
        },
        Err(e) => make_http_err(transport_message(&e, timeout_ms)),
    })
}

/// How long the agent of a client call waits: for the whole call, body and
/// redirects included, or for the connection only.
enum Wait {
    Call(u64),
    Connect(u64),
}

/// The agent of a client call: no status is an error, no proxy is taken
/// from the environment, up to `redirects` redirects are followed and
/// `https` goes over `tls`. `trace` gets what the call's hooks see.
fn client_agent(
    wait: Wait,
    redirects: u32,
    tls: Arc<rustls::ClientConfig>,
    trace: Option<&SharedTrace>,
) -> ureq::Agent {
    let builder = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .allow_non_standard_methods(true)
        .max_redirects(redirects)
        .user_agent(USER_AGENT);
    let builder = match wait {
        Wait::Call(ms) => builder.timeout_global(Some(std::time::Duration::from_millis(ms))),
        Wait::Connect(ms) => builder.timeout_connect(Some(std::time::Duration::from_millis(ms))),
    };
    let connector = ClientConnector {
        tls,
        trace: trace.cloned(),
    };
    ureq::Agent::with_parts(builder.build(), connector, TracedResolver(trace.cloned()))
}

/// The TLS configuration of a call that asks for the defaults: the roots
/// of `webpki-roots`, TLS 1.2 and 1.3.
fn default_tls() -> Arc<rustls::ClientConfig> {
    static DEFAULT: std::sync::OnceLock<Arc<rustls::ClientConfig>> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| {
        TlsOptions::from_value(None)
            .client_config()
            .expect("the default TLS configuration builds")
    }))
}

/// `req` with `body` sent by `agent`.
fn run(
    agent: &ureq::Agent,
    req: ureq::http::request::Builder,
    body: impl ureq::AsSendBody,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    agent.run(req.body(body)?)
}

/// The moments an `Http.send` with `trace: true` went through, as the
/// hooks of Go's `net/http/httptrace` see them, for the last request of
/// the call: a redirect starts them over.
#[derive(Debug)]
struct Trace {
    started: std::time::Instant,
    dns_done: Option<std::time::Instant>,
    connect_done: Option<std::time::Instant>,
    tls_done: Option<std::time::Instant>,
    first_byte: Option<std::time::Instant>,
    reused: bool,
    /// How many requests the call has started, the first and each redirect.
    requests: u64,
}

impl Default for Trace {
    fn default() -> Self {
        Trace {
            started: std::time::Instant::now(),
            dns_done: None,
            connect_done: None,
            tls_done: None,
            first_byte: None,
            reused: false,
            requests: 0,
        }
    }
}

type SharedTrace = Arc<std::sync::Mutex<Trace>>;

fn lock_trace(trace: &SharedTrace) -> std::sync::MutexGuard<'_, Trace> {
    trace
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The system's name lookup, which starts every request of a call, the
/// first and each redirect, and ends its lookup phase when there is a
/// trace.
#[derive(Debug, Default)]
struct TracedResolver(Option<SharedTrace>);

impl Resolver for TracedResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = DefaultResolver::default().resolve(uri, config, timeout);
        if let Some(trace) = &self.0 {
            let mut trace = lock_trace(trace);
            *trace = Trace {
                started: trace.started,
                dns_done: Some(std::time::Instant::now()),
                requests: trace.requests + 1,
                ..Trace::default()
            };
        }
        found
    }
}

/// A new connection of a client call: TCP, then TLS for an `https` URL
/// over `tls`, with the end of each phase and the first byte of each
/// answer in `trace`. A kept connection that the next request of a call
/// takes does not come here.
#[derive(Debug)]
struct ClientConnector {
    tls: Arc<rustls::ClientConfig>,
    trace: Option<SharedTrace>,
}

impl Connector for ClientConnector {
    type Out = Box<dyn Transport>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        _chained: Option<()>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(tcp) = TcpConnector::default().connect(details, None::<()>)? else {
            return Ok(None);
        };
        self.stamp(|trace| trace.connect_done = Some(std::time::Instant::now()));
        let transport = if details.needs_tls() {
            let transport = tls_handshake(&self.tls, details, tcp.boxed())?;
            self.stamp(|trace| trace.tls_done = Some(std::time::Instant::now()));
            transport
        } else {
            tcp.boxed()
        };
        Ok(Some(match &self.trace {
            Some(trace) => Box::new(TracedTransport {
                inner: transport,
                request: lock_trace(trace).requests,
                trace: Arc::clone(trace),
            }),
            None => transport,
        }))
    }
}

impl ClientConnector {
    fn stamp(&self, mark: impl FnOnce(&mut Trace)) {
        if let Some(trace) = &self.trace {
            mark(&mut lock_trace(trace));
        }
    }
}

/// A connection that tells `trace` when the first byte of an answer
/// arrives, and whether a later request of the call than the one it was
/// opened or last used for goes out on it, which is a kept connection
/// reused.
#[derive(Debug)]
struct TracedTransport {
    inner: Box<dyn Transport>,
    trace: SharedTrace,
    request: u64,
}

impl Transport for TracedTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        let mut trace = lock_trace(&self.trace);
        if trace.requests != self.request {
            self.request = trace.requests;
            trace.reused = true;
        }
        drop(trace);
        self.inner.transmit_output(amount, timeout)
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        let more = self.inner.await_input(timeout)?;
        if !self.inner.buffers().input().is_empty() {
            let mut trace = lock_trace(&self.trace);
            if trace.first_byte.is_none() {
                trace.first_byte = Some(std::time::Instant::now());
            }
        }
        Ok(more)
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

/// `transport` wrapped in TLS with the host of the call, the handshake done.
fn tls_handshake(
    config: &Arc<rustls::ClientConfig>,
    details: &ConnectionDetails,
    transport: Box<dyn Transport>,
) -> Result<Box<dyn Transport>, ureq::Error> {
    let host = details
        .uri
        .host()
        .unwrap_or_default()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let name = rustls_pki_types::ServerName::try_from(host.to_string())
        .map_err(|_| ureq::Error::Tls("invalid DNS name for TLS"))?;
    let mut connection = rustls::ClientConnection::new(Arc::clone(config), name)
        .map_err(|e| ureq::Error::Io(std::io::Error::other(e)))?;
    let mut socket = TransportAdapter::new(transport, Arc::clone(&details.current_time));
    socket.set_timeout(details.timeout);
    connection.complete_io(&mut socket)?;
    let buffers = LazyBuffers::new(
        details.config.input_buffer_size(),
        details.config.output_buffer_size(),
    );
    Ok(Box::new(TlsTransport {
        buffers,
        stream: rustls::StreamOwned::new(connection, socket),
    }))
}

/// A connection that speaks TLS.
struct TlsTransport {
    buffers: LazyBuffers,
    stream: rustls::StreamOwned<rustls::ClientConnection, TransportAdapter>,
}

impl std::fmt::Debug for TlsTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsTransport").finish_non_exhaustive()
    }
}

impl Transport for TlsTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let output = &self.buffers.output()[..amount];
        std::io::Write::write_all(&mut self.stream, output)?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let input = self.buffers.input_append_buf();
        let amount = std::io::Read::read(&mut self.stream, input)?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

/// `response` with the `timings` of `trace`, whose head was read at
/// `headers` and whose body has just been.
fn with_timings(response: Value, trace: &Trace, headers: std::time::Instant) -> Value {
    let Value::Struct(response) = response else {
        return response;
    };
    let ms = |moment: std::time::Instant| {
        Value::Float(moment.duration_since(trace.started).as_secs_f64() * 1000.0)
    };
    let optional = |moment: Option<std::time::Instant>| {
        Value::Option(moment.map(|moment| Box::new(ms(moment))))
    };
    let first_byte = trace.first_byte.unwrap_or(headers);
    let timings = Value::Struct(Arc::new(StructVal {
        name: "Timings".to_string(),
        fields: vec![
            (
                "dns_ms".to_string(),
                ms(trace.dns_done.unwrap_or(trace.started)),
            ),
            ("connect_ms".to_string(), optional(trace.connect_done)),
            ("tls_ms".to_string(), optional(trace.tls_done)),
            ("first_byte_ms".to_string(), ms(first_byte)),
            ("headers_ms".to_string(), ms(headers)),
            ("total_ms".to_string(), ms(std::time::Instant::now())),
            ("reused".to_string(), Value::Bool(trace.reused)),
        ],
    }));
    let mut response = Arc::unwrap_or_clone(response);
    for (name, value) in &mut response.fields {
        if name == "timings" {
            *value = Value::Option(Some(Box::new(timings.clone())));
        }
    }
    Value::Struct(Arc::new(response))
}

/// The `user-agent` of a client call that sets none.
const USER_AGENT: &str = concat!("rsc/", env!("CARGO_PKG_VERSION"));

/// The body of a `ClientRequest`.
fn client_body(request: &StructVal) -> &[u8] {
    match request.fields.iter().find(|(k, _)| k == "body") {
        Some((_, Value::Bytes(body))) => body.as_slice(),
        _ => &[],
    }
}

/// The call for `request`: its method, URL and [`client_headers`].
fn client_call(request: &StructVal, caller: &str) -> Result<ureq::http::request::Builder, String> {
    let Some(Value::Enum(method)) = struct_field(request, "method") else {
        return Err(format!("`{caller}` expects `method: Method`"));
    };
    let Some(Value::String(url)) = struct_field(request, "url") else {
        return Err(format!("`{caller}` expects `url: String`"));
    };
    let mut req = ureq::http::Request::builder()
        .method(method.variant.to_ascii_uppercase().as_str())
        .uri(url.as_str());
    for (name, value) in client_headers(struct_field(request, "headers")) {
        req = set_header(req, &name, &value);
    }
    Ok(req)
}

fn struct_field<'a>(request: &'a StructVal, name: &str) -> Option<&'a Value> {
    request
        .fields
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
}

/// The headers a client call sends of its own: `headers` with lowercase
/// names, a later spelling of a name in place of an earlier one, and
/// `accept-encoding: gzip` unless they name an encoding or a range, so a
/// client call answers with the body decoded.
fn client_headers(headers: Option<&Value>) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = Vec::new();
    if let Some(Value::Map(headers)) = headers {
        for (name, value) in headers.iter() {
            if let (Value::String(name), Value::String(value)) = (name, value) {
                let name = name.to_ascii_lowercase();
                match lines.iter_mut().find(|(seen, _)| *seen == name) {
                    Some(line) => line.1 = value.to_string(),
                    None => lines.push((name, value.to_string())),
                }
            }
        }
    }
    if !lines
        .iter()
        .any(|(name, _)| name == "accept-encoding" || name == "range")
    {
        lines.push(("accept-encoding".to_string(), "gzip".to_string()));
    }
    lines
}

/// `req` with the header `name` set to `value`, in place of any value it
/// had; a name or value that cannot be sent fails the call.
fn set_header(
    mut req: ureq::http::request::Builder,
    name: &str,
    value: &str,
) -> ureq::http::request::Builder {
    use ureq::http::header::{HeaderName, HeaderValue};
    match (
        HeaderName::from_bytes(name.as_bytes()),
        HeaderValue::from_bytes(value.as_bytes()),
        req.headers_mut(),
    ) {
        (Ok(name), Ok(value), Some(headers)) => {
            headers.insert(name, value);
            req
        }
        _ => req.header(name, value),
    }
}

/// The HTTP/1.1 text `Http.send` writes for `request`, as Go's
/// `httputil.DumpRequestOut` gives it: request line, the `content-length`
/// of a body, the `user-agent`, `accept`, `host` and `authorization` (of a
/// URL with a user) the client adds unless the request sets them, its
/// headers with `accept-encoding`, an empty line and the body as UTF-8.
/// Names are lowercase; a URL that does not parse stands in the request
/// line as it is.
fn dump_client_request(request: &StructVal) -> Result<String, String> {
    let Some(Value::Enum(method)) = struct_field(request, "method") else {
        return Err("`http::dump_client_request` expects `method: Method`".to_string());
    };
    let Some(Value::String(url)) = struct_field(request, "url") else {
        return Err("`http::dump_client_request` expects `url: String`".to_string());
    };
    let body = client_body(request);
    let headers = client_headers(struct_field(request, "headers"));
    let has = |wanted: &str| headers.iter().any(|(name, _)| name == wanted);
    let uri = url.parse::<ureq::http::Uri>().ok();
    let target = uri
        .as_ref()
        .and_then(ureq::http::Uri::path_and_query)
        .map_or(url.as_str(), ureq::http::uri::PathAndQuery::as_str);
    let mut text = format!(
        "{} {} HTTP/1.1\r\n",
        method.variant.to_ascii_uppercase(),
        if target.is_empty() { "/" } else { target }
    );
    let mut lines: Vec<(String, String)> = Vec::new();
    let chunked = headers.iter().any(|(name, value)| {
        name == "transfer-encoding"
            && value
                .split(',')
                .next_back()
                .is_some_and(|last| last.trim() == "chunked")
    });
    if !body.is_empty() && !chunked && !has("content-length") {
        lines.push(("content-length".to_string(), body.len().to_string()));
    }
    if !has("user-agent") {
        lines.push(("user-agent".to_string(), USER_AGENT.to_string()));
    }
    if !has("accept") {
        lines.push(("accept".to_string(), "*/*".to_string()));
    }
    if let Some(uri) = &uri {
        let authority = uri
            .authority()
            .map_or("", ureq::http::uri::Authority::as_str);
        let (user_info, _) = authority.rsplit_once('@').unwrap_or_default();
        let default_port = match uri.scheme_str() {
            Some("https") => 443,
            _ => 80,
        };
        if !has("host")
            && let Some(host) = uri.host()
        {
            lines.push((
                "host".to_string(),
                match uri.port_u16() {
                    Some(port) if port != default_port => format!("{host}:{port}"),
                    _ => host.to_string(),
                },
            ));
        }
        if authority.contains('@') && !has("authorization") {
            let (user, password) = user_info.split_once(':').unwrap_or((user_info, ""));
            lines.push((
                "authorization".to_string(),
                format!(
                    "Basic {}",
                    rsc_vm::encode_base64(format!("{user}:{password}").as_bytes())
                ),
            ));
        }
    }
    for (name, value) in lines.iter().chain(&headers) {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(&String::from_utf8_lossy(body));
    Ok(text)
}

/// Headers that describe one connection, not the message, and do not
/// travel past it (RFC 9110, section 7.6.1), with `host`, which names the
/// server the request was sent to.
const HOP_BY_HOP: [&str; 10] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "host",
];

/// Whether a header of a message passed on is left out: a hop-by-hop one,
/// or one the `connection` header names.
fn stays_behind(name: &str, connection: &str) -> bool {
    HOP_BY_HOP.contains(&name)
        || connection
            .split(',')
            .any(|listed| listed.trim().eq_ignore_ascii_case(name))
}

/// The HTTP/1.1 text of `request` as it came over the wire, as Go's
/// `httputil.DumpRequest` writes it: request line, `host` first, the other
/// headers, an empty line and the body, which is read as UTF-8.
fn dump_request(request: &StructVal) -> String {
    let field = |name: &str| {
        request
            .fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    };
    let method = match field("method") {
        Some(Value::Enum(method)) => method.variant.to_ascii_uppercase(),
        _ => "GET".to_string(),
    };
    let path = match field("path") {
        Some(Value::String(path)) => path.to_string(),
        _ => "/".to_string(),
    };
    let query = match field("query_all") {
        Some(Value::Map(query)) => crate::url::build_query(query),
        _ => String::new(),
    };
    let mut text = format!("{method} {path}");
    if !query.is_empty() {
        text.push('?');
        text.push_str(&query);
    }
    text.push_str(" HTTP/1.1\r\n");
    let mut lines = header_lines(field("headers"));
    lines.sort_by_key(|(name, _)| !name.eq_ignore_ascii_case("host"));
    for (name, value) in lines {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(&body_text(field("raw_body"), field("body")));
    text
}

/// The HTTP/1.1 text of `response` as a server sends it, as Go's
/// `httputil.DumpResponse` writes it: status line, the headers, one
/// `set-cookie` line per cookie, `content-length` unless a header gives
/// it, an empty line and the body, which is read as UTF-8.
fn dump_response(response: &StructVal) -> String {
    let field = |name: &str| {
        response
            .fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    };
    let status = match field("status") {
        Some(Value::Int(status)) => *status,
        _ => 200,
    };
    let reason = u16::try_from(status)
        .ok()
        .and_then(|code| axum::http::StatusCode::from_u16(code).ok())
        .and_then(|code| code.canonical_reason())
        .unwrap_or("");
    let mut text = format!("HTTP/1.1 {status} {reason}").trim_end().to_string();
    text.push_str("\r\n");
    let lines = header_lines(field("headers"));
    let body = match field("raw_body") {
        Some(Value::Option(Some(raw))) => match raw.as_ref() {
            Value::Bytes(raw) => raw.to_vec(),
            _ => Vec::new(),
        },
        _ => match field("body") {
            Some(Value::String(body)) => body.as_bytes().to_vec(),
            _ => Vec::new(),
        },
    };
    let has_length = lines
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-length"));
    for (name, value) in lines {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(Value::List(cookies)) = field("set_cookies") {
        for cookie in cookies.iter() {
            if let Value::String(cookie) = cookie {
                text.push_str(&format!("set-cookie: {cookie}\r\n"));
            }
        }
    }
    if !has_length {
        text.push_str(&format!("content-length: {}\r\n", body.len()));
    }
    text.push_str("\r\n");
    text.push_str(&String::from_utf8_lossy(&body));
    text
}

fn header_lines(headers: Option<&Value>) -> Vec<(String, String)> {
    match headers {
        Some(Value::Map(headers)) => headers
            .iter()
            .filter_map(|(name, value)| match (name, value) {
                (Value::String(name), Value::String(value)) => {
                    Some((name.to_string(), value.to_string()))
                }
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The body of a request: its bytes read as UTF-8, or its text.
fn body_text(raw: Option<&Value>, body: Option<&Value>) -> String {
    match (raw, body) {
        (Some(Value::Bytes(raw)), _) if !raw.is_empty() => {
            String::from_utf8_lossy(raw).into_owned()
        }
        (_, Some(Value::String(body))) => body.to_string(),
        _ => String::new(),
    }
}

/// Tells the next server who asked, as Go's `httputil.ReverseProxy` does:
/// the client IP added to `x-forwarded-for`, the host it asked for in
/// `x-forwarded-host` and `http` or `https` in `x-forwarded-proto`.
fn add_forwarded_headers(
    headers: &mut Vec<(Value, Value)>,
    host: Option<String>,
    remote_addr: &Option<Value>,
    secure: &Option<Value>,
) {
    let text = |text: &str| Value::String(Arc::new(text.to_string()));
    let client_ip = match remote_addr {
        Some(Value::String(address)) if !address.is_empty() => Some(
            address
                .parse::<std::net::SocketAddr>()
                .map(|address| address.ip().to_string())
                .unwrap_or_else(|_| address.to_string()),
        ),
        _ => None,
    };
    let before = headers
        .iter()
        .find_map(|(name, value)| match (name, value) {
            (Value::String(name), Value::String(value))
                if name.eq_ignore_ascii_case("x-forwarded-for") =>
            {
                Some(value.to_string())
            }
            _ => None,
        });
    let forwarded_for = match (before, client_ip) {
        (Some(before), Some(ip)) => Some(format!("{before}, {ip}")),
        (before, ip) => before.or(ip),
    };
    let proto = if matches!(secure, Some(Value::Bool(true))) {
        "https"
    } else {
        "http"
    };
    headers.retain(|(name, _)| {
        !matches!(name, Value::String(name) if name.eq_ignore_ascii_case("x-forwarded-for")
            || name.eq_ignore_ascii_case("x-forwarded-host")
            || name.eq_ignore_ascii_case("x-forwarded-proto"))
    });
    if let Some(forwarded_for) = forwarded_for {
        headers.push((text("x-forwarded-for"), text(&forwarded_for)));
    }
    if let Some(host) = host {
        headers.push((text("x-forwarded-host"), text(&host)));
    }
    headers.push((text("x-forwarded-proto"), text(proto)));
}

/// The `ClientRequest` that sends `request` on to `base_url`: its method,
/// path below the path of `base_url`, query, body and end-to-end headers,
/// without following redirects, which go back to the caller.
fn forward(request: &StructVal, base_url: &str) -> Result<Value, String> {
    let field = |name: &str| {
        request
            .fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let path = match field("path") {
        Some(Value::String(path)) => path.to_string(),
        _ => "/".to_string(),
    };
    let query = match field("query_all") {
        Some(Value::Map(query)) => crate::url::build_query(&query),
        _ => String::new(),
    };
    let mut url = format!("{}{path}", base_url.trim_end_matches('/'));
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query);
    }
    let mut headers: Vec<(Value, Value)> = match field("headers") {
        Some(Value::Map(headers)) => {
            let connection = headers
                .iter()
                .find_map(|(name, value)| match (name, value) {
                    (Value::String(name), Value::String(value))
                        if name.as_str() == "connection" =>
                    {
                        Some(value.to_string())
                    }
                    _ => None,
                })
                .unwrap_or_default();
            headers
                .iter()
                .filter(|(name, _)| match name {
                    Value::String(name) => {
                        let name = name.to_ascii_lowercase();
                        name != "content-length" && !stays_behind(&name, &connection)
                    }
                    _ => false,
                })
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        }
        _ => Vec::new(),
    };
    let host = match field("headers") {
        Some(Value::Map(asked)) => asked.iter().find_map(|(name, value)| match (name, value) {
            (Value::String(name), Value::String(value)) if name.eq_ignore_ascii_case("host") => {
                Some(value.to_string())
            }
            _ => None,
        }),
        _ => None,
    };
    add_forwarded_headers(&mut headers, host, &field("remote_addr"), &field("secure"));
    let method = field("method").ok_or("`http::forward` expects a `Request` with a `method`")?;
    let text = |text: &str| Value::String(Arc::new(text.to_string()));
    Ok(Value::Struct(Arc::new(StructVal {
        name: "ClientRequest".to_string(),
        fields: vec![
            ("method".to_string(), method),
            ("url".to_string(), Value::String(Arc::new(url))),
            (
                "body".to_string(),
                field("raw_body").unwrap_or_else(|| Value::Bytes(Arc::new(Vec::new()))),
            ),
            (
                "headers".to_string(),
                Value::Map(Arc::new(rsc_vm::map_keeping_first(headers))),
            ),
            (
                "timeout_ms".to_string(),
                Value::Int(DEFAULT_TIMEOUT_MS as i64),
            ),
            ("redirects".to_string(), Value::Int(0)),
            (
                "tls".to_string(),
                Value::Struct(Arc::new(StructVal {
                    name: "Tls".to_string(),
                    fields: vec![
                        ("root_certificates".to_string(), text("")),
                        ("client_certificate".to_string(), text("")),
                        ("client_key".to_string(), text("")),
                        (
                            "insecure_accept_any_certificate".to_string(),
                            Value::Bool(false),
                        ),
                        (
                            "min_version".to_string(),
                            Value::Enum(Arc::new(rsc_vm::EnumVal {
                                enum_name: "TlsVersion".to_string(),
                                variant: "Tls12".to_string(),
                                data: rsc_vm::EnumData::Unit,
                            })),
                        ),
                    ],
                })),
            ),
            ("trace".to_string(), Value::Bool(false)),
        ],
    })))
}

/// A request of `verb` to `url` with `headers`; one with a JSON body sends
/// `content-type: application/json` unless `headers` names another.
fn request(
    verb: &str,
    url: &str,
    headers: Option<&Value>,
    json_body: bool,
) -> ureq::http::request::Builder {
    let mut req = ureq::http::Request::builder().method(verb).uri(url);
    if json_body {
        req = set_header(req, "content-type", "application/json");
    }
    for (name, value) in client_headers(headers) {
        req = set_header(req, &name, &value);
    }
    req
}

/// Whether `resp` comes gzip-encoded, which a client call decodes.
fn is_gzip(resp: &ureq::http::Response<ureq::Body>) -> bool {
    resp.headers()
        .get("content-encoding")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| matches!(value.trim(), "gzip" | "x-gzip"))
}

/// The body of `resp`, decoded when it comes gzip-encoded.
fn decoded_reader(resp: ureq::http::Response<ureq::Body>) -> BodyReader {
    if is_gzip(&resp) {
        Box::new(flate2::read::MultiGzDecoder::new(
            resp.into_body().into_reader(),
        ))
    } else {
        Box::new(resp.into_body().into_reader())
    }
}

/// A JSON request whose `2xx` answer is decoded into the type argument; any
/// other status is an `Err` with the status and the body.
fn send_json(
    ctx: &CapabilityCallCtx<'_>,
    verb: &str,
    url: &str,
    payload: &str,
    headers: Option<&Value>,
    timeout_ms: u64,
) -> Value {
    let agent = agent_with_timeout(timeout_ms);
    let resp = match run(
        &agent,
        request(verb, url, headers, true),
        payload.as_bytes(),
    ) {
        Ok(r) if r.status().is_client_error() || r.status().is_server_error() => {
            let code = r.status().as_u16();
            return match read_body(r) {
                Ok((text, _)) => make_http_err(format!("HTTP {code}: {text}")),
                Err(e) => make_http_err(transport_message(&e, timeout_ms)),
            };
        }
        Ok(r) => r,
        Err(e) => return make_http_err(transport_message(&e, timeout_ms)),
    };
    let raw = match read_body(resp) {
        Ok((text, _)) => text,
        Err(e) => return make_http_err(transport_message(&e, timeout_ms)),
    };
    // An answer without a body (`204 No Content`) is the `()` of an `R`
    // that is `()`; any other `R` needs a JSON body.
    if matches!(ctx.type_arg, Some(Ty::Unit)) && raw.trim().is_empty() {
        return make_http_ok(Value::Unit);
    }
    let parsed: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return make_http_err(format!("invalid JSON response: {e}")),
    };
    match ctx.type_arg {
        Some(ty) => match json_value_to_rsc(&parsed, ty, ctx.program, ctx.field_defaults) {
            Ok(v) => make_http_ok(v),
            Err(e) => make_http_err(e),
        },
        None => make_http_ok(json_to_dynamic_value(&parsed)),
    }
}

/// Decodes a URL query string (`a=1&b=x+y`, without the `?`) into a
/// `Map<String, String>`. Keys and values are percent-decoded and `+` is a
/// space; a malformed escape stays as written. A repeated key keeps its last
/// value.
pub(crate) fn query_map(raw: &str) -> Value {
    let mut entries: Vec<(Value, Value)> = Vec::new();
    for pair in raw.split('&').filter(|pair| !pair.is_empty()) {
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = decode_query_component(raw_key);
        if key.is_empty() {
            continue;
        }
        let key = Value::String(Arc::new(key));
        let value = Value::String(Arc::new(decode_query_component(raw_value)));
        match entries.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = value,
            None => entries.push((key, value)),
        }
    }
    Value::Map(Arc::new(rsc_vm::map_keeping_first(entries)))
}

/// A segment of a request path (`a%20b` → `a b`): percent escapes are
/// decoded, `+` stays a plus, a malformed escape stays as written.
pub(crate) fn decode_path_segment(raw: &str) -> String {
    percent_decode(raw, false)
}

pub(crate) fn decode_query_component(raw: &str) -> String {
    percent_decode(raw, true)
}

fn percent_decode(raw: &str, plus_is_space: bool) -> String {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| raw.get(i + 1..i + 3))
            .flatten()
            .filter(|hex| hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[i], escaped) {
            (_, Some(byte)) => {
                decoded.push(byte);
                i += 3;
            }
            (b'+', None) if plus_is_space => {
                decoded.push(b' ');
                i += 1;
            }
            (byte, None) => {
                decoded.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The default of `timeout_ms` when the argument is missing.
const DEFAULT_TIMEOUT_MS: u64 = 30_000;

/// How many redirects `Http.send` follows when the call does not say.
const DEFAULT_REDIRECTS: u32 = 5;

fn timeout_arg(arg: Option<&Value>) -> u64 {
    match arg {
        Some(Value::Int(ms)) => u64::try_from(*ms).unwrap_or(DEFAULT_TIMEOUT_MS),
        _ => DEFAULT_TIMEOUT_MS,
    }
}

/// An agent whose call, body and redirects included, gives up after
/// `timeout_ms`.
fn agent_with_timeout(timeout_ms: u64) -> ureq::Agent {
    client_agent(
        Wait::Call(timeout_ms),
        DEFAULT_REDIRECTS,
        default_tls(),
        None,
    )
}

/// What went wrong on the way, with a timeout said as one.
fn transport_message(error: &(dyn std::error::Error + 'static), timeout_ms: u64) -> String {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(current) = cause {
        let timed_out = match current.downcast_ref::<ureq::Error>() {
            Some(ureq::Error::Timeout(_)) => true,
            Some(ureq::Error::Io(io)) => is_timeout(io),
            _ => current
                .downcast_ref::<std::io::Error>()
                .is_some_and(is_timeout),
        };
        if timed_out {
            return format!("timeout after {timeout_ms} ms");
        }
        cause = match current.downcast_ref::<std::io::Error>() {
            Some(io) => io.get_ref().map(|inner| inner as _),
            None => current.source(),
        };
    }
    error.to_string()
}

fn is_timeout(io: &std::io::Error) -> bool {
    matches!(
        io.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    )
}

/// The body as text, and as bytes when it is not UTF-8.
fn read_body(
    resp: ureq::http::Response<ureq::Body>,
) -> Result<(String, Option<Vec<u8>>), std::io::Error> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut decoded_reader(resp), &mut bytes)?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok((text, None)),
        Err(not_text) => {
            let bytes = not_text.into_bytes();
            Ok((String::from_utf8_lossy(&bytes).into_owned(), Some(bytes)))
        }
    }
}

/// The status, the end-to-end headers and the `set-cookie` values of a response.
type ResponseHead = (i64, Vec<(Value, Value)>, Vec<Value>);

/// The status, the end-to-end headers and the `set-cookie` values of
/// `resp`; `decoded` leaves out the `content-encoding` and the
/// `content-length` of a body that is decoded on the way.
fn response_head(resp: &ureq::http::Response<ureq::Body>, decoded: bool) -> ResponseHead {
    let status = i64::from(resp.status().as_u16());
    let text =
        |value: &ureq::http::HeaderValue| String::from_utf8_lossy(value.as_bytes()).into_owned();
    let connection = resp
        .headers()
        .get("connection")
        .map(text)
        .unwrap_or_default();
    let mut headers: Vec<(Value, Value)> = Vec::new();
    let mut cookies: Vec<Value> = Vec::new();
    for name in resp.headers().keys() {
        let name = name.as_str();
        if stays_behind(name, &connection)
            || decoded && matches!(name, "content-encoding" | "content-length")
        {
            continue;
        }
        let values = resp.headers().get_all(name).iter().map(text);
        if name == "set-cookie" {
            cookies.extend(values.map(|value| Value::String(Arc::new(value))));
            continue;
        }
        headers.push((
            Value::String(Arc::new(name.to_string())),
            Value::String(Arc::new(values.collect::<Vec<_>>().join(", "))),
        ));
    }
    (status, headers, cookies)
}

fn response_value(
    (status, headers, cookies): ResponseHead,
    body: String,
    raw: Option<Vec<u8>>,
    stream: Option<u64>,
) -> Value {
    let mut fields = vec![
        ("status".to_string(), Value::Int(status)),
        (
            "headers".to_string(),
            Value::Map(Arc::new(rsc_vm::map_keeping_first(headers))),
        ),
        ("body".to_string(), Value::String(Arc::new(body))),
        (
            "raw_body".to_string(),
            Value::Option(raw.map(|bytes| Box::new(Value::Bytes(Arc::new(bytes))))),
        ),
        ("set_cookies".to_string(), Value::List(Arc::new(cookies))),
        ("timings".to_string(), Value::Option(None)),
    ];
    if let Some(id) = stream {
        fields.push((STREAMED_BODY.to_string(), Value::Int(id as i64)));
    }
    Value::Struct(Arc::new(StructVal {
        name: "Response".to_string(),
        fields,
    }))
}

fn ureq_resp_to_value(resp: ureq::http::Response<ureq::Body>) -> Result<Value, std::io::Error> {
    let head = response_head(&resp, is_gzip(&resp));
    let (body, raw) = read_body(resp)?;
    Ok(response_value(head, body, raw, None))
}

/// The hidden field of a `Response` from `Http.proxy`: the key of its
/// upstream body in `STREAMED_BODIES`, which the server sends on as it
/// arrives.
pub(crate) const STREAMED_BODY: &str = "__streamed_body";

/// How long an upstream body waits for the server to take it; one that a
/// program dropped instead of answering with it is closed after this.
const STREAMED_BODY_TTL: std::time::Duration = std::time::Duration::from_secs(60);

type BodyReader = Box<dyn std::io::Read + Send + Sync + 'static>;

struct StreamedBodies {
    next: u64,
    waiting: std::collections::HashMap<u64, (std::time::Instant, BodyReader)>,
}

static STREAMED_BODIES: std::sync::Mutex<Option<StreamedBodies>> = std::sync::Mutex::new(None);

/// Keeps `reader` until the server takes it; its key.
fn keep_streamed_body(reader: BodyReader) -> u64 {
    let mut bodies = STREAMED_BODIES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let bodies = bodies.get_or_insert_with(|| StreamedBodies {
        next: 0,
        waiting: std::collections::HashMap::new(),
    });
    let now = std::time::Instant::now();
    bodies
        .waiting
        .retain(|_, (kept, _)| now.duration_since(*kept) < STREAMED_BODY_TTL);
    bodies.next += 1;
    bodies.waiting.insert(bodies.next, (now, reader));
    bodies.next
}

/// The upstream body kept under `id`, once: a response copied with a
/// spread and answered twice streams the first time only.
pub(crate) fn take_streamed_body(id: i64) -> Option<BodyReader> {
    let id = u64::try_from(id).ok()?;
    STREAMED_BODIES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()?
        .waiting
        .remove(&id)
        .map(|(_, reader)| reader)
}

/// The bytes of a request body that `Http.proxy` passes on, read as they
/// arrive and kept for a later look of the program.
struct StreamedRequestBody {
    source: Arc<rsc_vm::LazySource>,
    offset: usize,
}

impl std::io::Read for StreamedRequestBody {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.source.read_at(self.offset, buf)?;
        self.offset += n;
        Ok(n)
    }
}

/// The `content-length` the client gave its request.
fn content_length(request: &StructVal) -> Option<u64> {
    let Some((_, Value::Map(headers))) = request.fields.iter().find(|(k, _)| k == "headers") else {
        return None;
    };
    headers
        .iter()
        .find_map(|(name, value)| match (name, value) {
            (Value::String(name), Value::String(value)) if name.as_str() == "content-length" => {
                value.trim().parse().ok()
            }
            _ => None,
        })
}

/// `Http.proxy`: `request` (from `forward`) sent upstream; the answer's
/// status and end-to-end headers come back at once and its body is kept
/// for the server to stream as the upstream encoded it: a gzip body stays
/// gzip with its `content-encoding`, as Go's `httputil.ReverseProxy`
/// passes it on. No response is a `502` with the cause in the log.
fn proxy(request: &StructVal, length: Option<u64>) -> Value {
    let field = |name: &str| {
        request
            .fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    };
    let (Some(Value::Enum(method)), Some(Value::String(url))) = (field("method"), field("url"))
    else {
        return make_response(502, Vec::new(), String::new());
    };
    let agent = client_agent(Wait::Connect(DEFAULT_TIMEOUT_MS), 0, default_tls(), None);
    let mut req = ureq::http::Request::builder()
        .method(method.variant.to_ascii_uppercase().as_str())
        .uri(url.as_str());
    if let Some(Value::Map(headers)) = field("headers") {
        for (name, value) in headers.iter() {
            if let (Value::String(name), Value::String(value)) = (name, value) {
                req = set_header(req, name, value);
            }
        }
    }
    let sent = match field("body") {
        // The body of the request to this server, sent on as it arrives:
        // with its length when the client gave one, else chunked.
        // A body the program already read goes as it did before.
        Some(Value::Lazy(body)) if let Some(bytes) = body.source.read_whole() => {
            if bytes.is_empty() {
                run(&agent, req, ())
            } else {
                run(&agent, req, bytes.as_slice())
            }
        }
        Some(Value::Lazy(body)) => {
            if let Some(length) = length {
                req = set_header(req, "content-length", &length.to_string());
            }
            run(
                &agent,
                req,
                ureq::SendBody::from_owned_reader(StreamedRequestBody {
                    source: Arc::clone(&body.source),
                    offset: 0,
                }),
            )
        }
        Some(Value::Bytes(body)) if !body.is_empty() => run(&agent, req, body.as_slice()),
        _ => run(&agent, req, ()),
    };
    let client_body_failed = match field("body") {
        Some(Value::Lazy(body)) => body.source.failure().is_some(),
        _ => false,
    };
    match sent {
        Ok(resp) => {
            let head = response_head(&resp, false);
            let id = keep_streamed_body(Box::new(resp.into_body().into_reader()));
            response_value(head, String::new(), None, Some(id))
        }
        // The server answers a body that broke off with its own `400`.
        Err(_) if client_body_failed => make_response(502, Vec::new(), String::new()),
        Err(e) => {
            crate::log::emit(
                crate::log::Level::Error,
                &format!("Http.proxy: {}", transport_message(&e, DEFAULT_TIMEOUT_MS)),
                &[("url".to_string(), url.to_string())],
            );
            make_response(502, Vec::new(), String::new())
        }
    }
}

fn no_cookies() -> Value {
    Value::List(Arc::new(Vec::new()))
}

/// The status argument of a response builder: one from 100 to 599.
fn status_arg(arg: Option<&Value>, default: i64, builder: &str) -> Result<i64, String> {
    let status = match arg {
        Some(Value::Int(status)) => *status,
        _ => default,
    };
    check_status(status).map_err(|message| format!("`{builder}`: {message}"))?;
    Ok(status)
}

/// A status a response can be sent with: 100 to 599.
pub(crate) fn check_status(status: i64) -> Result<(), String> {
    if (100..=599).contains(&status) {
        Ok(())
    } else {
        Err(format!(
            "{status} is not an HTTP status; use one from 100 to 599, such as 200, 404 or 500"
        ))
    }
}

pub(crate) fn make_response(status: i64, headers: Vec<(&str, &str)>, body: String) -> Value {
    make_response_with_raw(status, headers, body, None)
}

pub(crate) fn make_response_with_raw(
    status: i64,
    headers: Vec<(&str, &str)>,
    body: String,
    raw_body: Option<Vec<u8>>,
) -> Value {
    let hdr_entries: Vec<(Value, Value)> = headers
        .into_iter()
        .map(|(k, v)| {
            (
                Value::String(Arc::new(k.to_string())),
                Value::String(Arc::new(v.to_string())),
            )
        })
        .collect();
    let raw_val = Value::Option(raw_body.map(|bytes| Box::new(Value::Bytes(Arc::new(bytes)))));
    Value::Struct(Arc::new(StructVal {
        name: "Response".to_string(),
        fields: vec![
            ("status".to_string(), Value::Int(status)),
            (
                "headers".to_string(),
                Value::Map(Arc::new(rsc_vm::map_keeping_first(hdr_entries))),
            ),
            ("body".to_string(), Value::String(Arc::new(body))),
            ("raw_body".to_string(), raw_val),
            ("set_cookies".to_string(), no_cookies()),
            ("timings".to_string(), Value::Option(None)),
        ],
    }))
}

pub(crate) fn format_sse_event(val: &Value) -> Result<String, String> {
    let Value::Struct(s) = val else {
        return Err(format!("expected SseEvent struct, got {val}"));
    };
    let get_str = |field: &str| -> &str {
        s.fields
            .iter()
            .find(|(k, _)| k == field)
            .and_then(|(_, v)| match v {
                Value::String(str_val) => Some(str_val.as_str()),
                _ => None,
            })
            .unwrap_or("")
    };
    let event = get_str("event");
    let data = get_str("data");
    let id = get_str("id");
    for (field, value) in [("event", event), ("id", id)] {
        if value.contains(['\n', '\r']) {
            return Err(format!(
                "the `{field}` of an `SseEvent` cannot contain a line break: {value:?}; put lines into `data`, which is sent line by line"
            ));
        }
    }

    let mut out = String::new();
    if !event.is_empty() {
        out.push_str("event: ");
        out.push_str(event);
        out.push('\n');
    }
    if !id.is_empty() {
        out.push_str("id: ");
        out.push_str(id);
        out.push('\n');
    }
    for line in data.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        out.push_str("data: ");
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
    Ok(out)
}

fn parse_multipart_request(req: &StructVal) -> Result<Vec<Value>, String> {
    let content_type_hdr = req
        .fields
        .iter()
        .find(|(k, _)| k == "headers")
        .and_then(|(_, v)| match v {
            Value::Map(m) => m.iter().find_map(|(hk, hv)| match (hk, hv) {
                (Value::String(ks), Value::String(vs))
                    if ks.eq_ignore_ascii_case("content-type") =>
                {
                    Some(vs.as_str())
                }
                _ => None,
            }),
            _ => None,
        })
        .ok_or_else(|| "missing Content-Type header".to_string())?;

    let boundary = extract_multipart_boundary(content_type_hdr)?;

    let raw_bytes: Vec<u8> = match req
        .fields
        .iter()
        .find(|(k, _)| k == "raw_body")
        .map(|(_, v)| v)
    {
        Some(Value::Bytes(b)) if !b.is_empty() => (**b).clone(),
        _ => req
            .fields
            .iter()
            .find(|(k, _)| k == "body")
            .and_then(|(_, v)| match v {
                Value::String(s) => Some(s.as_bytes().to_vec()),
                _ => None,
            })
            .unwrap_or_default(),
    };

    parse_multipart_bytes(&raw_bytes, &boundary)
}

fn extract_multipart_boundary(content_type: &str) -> Result<String, String> {
    let segments = split_semicolon_params(content_type);
    let media_type = segments.first().map(|s| s.trim()).unwrap_or_default();
    if !media_type.eq_ignore_ascii_case("multipart/form-data") {
        return Err(format!(
            "expected multipart/form-data Content-Type, got `{content_type}`"
        ));
    }

    for param in segments.iter().skip(1) {
        if let Some((k, v)) = param.split_once('=')
            && k.trim().eq_ignore_ascii_case("boundary")
        {
            let boundary = unquote_param(v.trim());
            if !boundary.is_empty() {
                return Ok(boundary);
            }
        }
    }

    Err("missing multipart boundary in Content-Type".to_string())
}

fn split_semicolon_params(input: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                out.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&input[start..]);
    out
}

/// A parameter value, with the quotes of a quoted string taken off and its
/// `\"` and `\\` read back.
fn unquote_param(val: &str) -> String {
    if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
        let mut out = String::with_capacity(val.len());
        let mut chars = val[1..val.len() - 1].chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => out.extend(chars.next()),
                c => out.push(c),
            }
        }
        out
    } else {
        val.to_string()
    }
}

fn is_boundary_line_end(after: &[u8]) -> bool {
    if after.starts_with(b"--") {
        return true;
    }
    let trimmed = after
        .iter()
        .position(|&b| b != b' ' && b != b'\t')
        .map(|i| &after[i..])
        .unwrap_or(&[]);
    trimmed.starts_with(b"\r\n") || trimmed.starts_with(b"\n")
}

fn find_first_boundary(raw: &[u8], dash_boundary: &[u8]) -> Option<usize> {
    if raw.starts_with(dash_boundary) && is_boundary_line_end(&raw[dash_boundary.len()..]) {
        return Some(0);
    }
    let mut offset = 0;
    while offset + dash_boundary.len() <= raw.len() {
        let rel = raw[offset..]
            .windows(dash_boundary.len())
            .position(|w| w == dash_boundary)?;
        let pos = offset + rel;
        if pos > 0
            && raw[pos - 1] == b'\n'
            && is_boundary_line_end(&raw[pos + dash_boundary.len()..])
        {
            return Some(pos);
        }
        offset = pos + 1;
    }
    None
}

fn find_next_part_boundary(
    raw: &[u8],
    body_start: usize,
    dash_boundary: &[u8],
) -> Option<(usize, usize)> {
    let mut offset = body_start;
    while offset + dash_boundary.len() <= raw.len() {
        let rel = raw[offset..]
            .windows(dash_boundary.len())
            .position(|w| w == dash_boundary)?;
        let pos = offset + rel;
        if is_boundary_line_end(&raw[pos + dash_boundary.len()..]) {
            if pos >= body_start + 2 && &raw[pos - 2..pos] == b"\r\n" {
                return Some((pos - 2, pos));
            }
            if pos > body_start && raw[pos - 1] == b'\n' {
                return Some((pos - 1, pos));
            }
        }
        offset = pos + 1;
    }
    None
}

fn parse_content_disposition(cd: &str) -> Result<(String, Option<String>), String> {
    let mut name: Option<String> = None;
    let mut filename: Option<String> = None;
    for param in split_semicolon_params(cd).into_iter().skip(1) {
        if let Some((k, v)) = param.split_once('=') {
            let key = k.trim();
            let val = unquote_param(v.trim());
            if key.eq_ignore_ascii_case("name") {
                name = Some(val);
            } else if key.eq_ignore_ascii_case("filename") {
                filename = Some(val);
            }
        }
    }
    let name =
        name.ok_or_else(|| "multipart part missing Content-Disposition `name`".to_string())?;
    Ok((name, filename))
}

fn parse_multipart_bytes(raw: &[u8], boundary: &str) -> Result<Vec<Value>, String> {
    let dash_boundary = format!("--{boundary}").into_bytes();
    let mut pos = find_first_boundary(raw, &dash_boundary)
        .ok_or_else(|| "multipart boundary not found in request body".to_string())?;
    let mut parts = Vec::new();

    while pos + dash_boundary.len() <= raw.len() {
        let after = pos + dash_boundary.len();
        if raw[after..].starts_with(b"--") {
            break;
        }
        let mut hdr_start = after;
        while hdr_start < raw.len() && (raw[hdr_start] == b' ' || raw[hdr_start] == b'\t') {
            hdr_start += 1;
        }
        if raw[hdr_start..].starts_with(b"\r\n") {
            hdr_start += 2;
        } else if raw[hdr_start..].starts_with(b"\n") {
            hdr_start += 1;
        } else {
            return Err("malformed multipart boundary line ending".to_string());
        }

        let mut cursor = hdr_start;
        let mut content_disposition: Option<String> = None;
        let mut part_content_type: Option<String> = None;
        loop {
            let Some(nl_rel) = raw[cursor..].iter().position(|&b| b == b'\n') else {
                return Err("malformed multipart headers: unexpected EOF".to_string());
            };
            let line_end = cursor + nl_rel;
            let mut line = &raw[cursor..line_end];
            if line.ends_with(b"\r") {
                line = &line[..line.len() - 1];
            }
            cursor = line_end + 1;
            if line.is_empty() {
                break;
            }
            let line_str = String::from_utf8_lossy(line);
            if let Some((hname, hval)) = line_str.split_once(':') {
                let hname = hname.trim();
                let hval = hval.trim();
                if hname.eq_ignore_ascii_case("content-disposition") {
                    content_disposition = Some(hval.to_string());
                } else if hname.eq_ignore_ascii_case("content-type") {
                    part_content_type = Some(hval.to_string());
                }
            }
        }

        let body_start = cursor;
        let Some((body_end, next_pos)) = find_next_part_boundary(raw, body_start, &dash_boundary)
        else {
            return Err("unterminated multipart part: missing closing boundary".to_string());
        };

        let cd = content_disposition
            .ok_or_else(|| "multipart part missing Content-Disposition header".to_string())?;
        let (name, filename) = parse_content_disposition(&cd)?;
        let content_type = part_content_type.unwrap_or_else(|| "text/plain".to_string());
        let part_bytes = &raw[body_start..body_end];
        let text = String::from_utf8_lossy(part_bytes).into_owned();

        parts.push(Value::Struct(Arc::new(StructVal {
            name: "MultipartPart".to_string(),
            fields: vec![
                ("name".to_string(), Value::String(Arc::new(name))),
                (
                    "filename".to_string(),
                    Value::Option(filename.map(|f| Box::new(Value::String(Arc::new(f))))),
                ),
                (
                    "content_type".to_string(),
                    Value::String(Arc::new(content_type)),
                ),
                ("text".to_string(), Value::String(Arc::new(text))),
                (
                    "data".to_string(),
                    Value::Bytes(Arc::new(part_bytes.to_vec())),
                ),
            ],
        })));

        pos = next_pos;
    }

    Ok(parts)
}

fn make_http_ok(val: Value) -> Value {
    Value::Result {
        is_ok: true,
        val: Box::new(val),
    }
}

fn make_http_err(msg: String) -> Value {
    crate::std_error_result(msg)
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

    if let Ok(canon_target) = std::fs::canonicalize(&candidate)
        && canon_target.starts_with(&canon_dir)
        && canon_target.is_file()
    {
        let bytes = std::fs::read(&canon_target).ok()?;
        return Some((guess_content_type(&canon_target), bytes));
    }

    if spa_fallback && !clean_rel.to_string_lossy().contains('.') {
        let index = canon_dir.join("index.html");
        if let Ok(canon_index) = std::fs::canonicalize(&index)
            && canon_index.starts_with(&canon_dir)
            && canon_index.is_file()
        {
            let bytes = std::fs::read(&canon_index).ok()?;
            return Some((guess_content_type(&canon_index), bytes));
        }
    }

    None
}

fn serve_static_file_response(dir: &Path, req_path: &str, spa_fallback: bool) -> Option<Value> {
    let (ctype, bytes) = read_static_file(dir, req_path, spa_fallback)?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    Some(make_response_with_raw(
        200,
        vec![("content-type", ctype)],
        body,
        Some(bytes),
    ))
}

pub(crate) fn sanitize_rel_path(req_path: &str) -> Option<PathBuf> {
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
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(content_type_of_extension)
        .unwrap_or("application/octet-stream")
}

/// Extensions and their content types; the first extension of a type is
/// the one `http::extension_of` gives.
const CONTENT_TYPES: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("htm", "text/html; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("mjs", "text/javascript; charset=utf-8"),
    ("json", "application/json; charset=utf-8"),
    ("xml", "text/xml; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
    ("csv", "text/csv; charset=utf-8"),
    ("md", "text/markdown; charset=utf-8"),
    ("ics", "text/calendar; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("bmp", "image/bmp"),
    ("tiff", "image/tiff"),
    ("tif", "image/tiff"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("gz", "application/gzip"),
    ("tar", "application/x-tar"),
    ("wasm", "application/wasm"),
    ("rtf", "application/rtf"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("xls", "application/vnd.ms-excel"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
];

fn content_type_of_extension(extension: &str) -> Option<&'static str> {
    CONTENT_TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map(|(_, content_type)| *content_type)
}

/// The content type of a file name by its extension (`report.PDF`,
/// `.pdf` and `pdf` alike).
fn content_type_of(file_name: &str) -> Option<&'static str> {
    let extension = file_name.rsplit_once('.').map_or(file_name, |(_, ext)| ext);
    content_type_of_extension(extension)
}

/// The extension of a content type, without parameters such as
/// `charset`.
fn extension_of(content_type: &str) -> Option<&'static str> {
    let media_type = content_type.split(';').next().unwrap_or("").trim();
    CONTENT_TYPES
        .iter()
        .find(|(_, known)| {
            known
                .split(';')
                .next()
                .is_some_and(|known| known.eq_ignore_ascii_case(media_type))
        })
        .map(|(extension, _)| *extension)
}

/// `multipart/form-data` with its boundary, and the body that holds
/// `parts`. The boundary is made from the parts, so the same parts give
/// the same body, and it occurs in none of them.
fn build_multipart(parts: &[Value]) -> (String, Vec<u8>) {
    use sha2::{Digest, Sha256};
    let mut written: Vec<(String, Vec<u8>)> = Vec::new();
    let mut digest = Sha256::new();
    for part in parts {
        let Value::Struct(part) = part else {
            continue;
        };
        let field = |name: &str| {
            part.fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, v)| v)
        };
        let text = |name: &str| match field(name) {
            Some(Value::String(text)) => text.to_string(),
            _ => String::new(),
        };
        let quoted = |value: &str| {
            value
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace(['\r', '\n'], " ")
        };
        let mut head = format!(
            "Content-Disposition: form-data; name=\"{}\"",
            quoted(&text("name"))
        );
        if let Some(Value::Option(Some(file_name))) = field("filename")
            && let Value::String(file_name) = &**file_name
        {
            head.push_str(&format!("; filename=\"{}\"", quoted(file_name)));
        }
        let content_type = text("content_type").replace(['\r', '\n'], " ");
        head.push_str(&format!("\r\nContent-Type: {content_type}\r\n\r\n"));
        let data = match field("data") {
            Some(Value::Bytes(data)) => data.to_vec(),
            _ => Vec::new(),
        };
        digest.update(head.as_bytes());
        digest.update(&data);
        written.push((head, data));
    }
    let hash = digest.finalize();
    let mut boundary: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    boundary.truncate(32);
    let mut boundary = format!("rsc-{boundary}");
    while written.iter().any(|(head, data)| {
        head.contains(&boundary)
            || data
                .windows(boundary.len())
                .any(|window| window == boundary.as_bytes())
    }) {
        boundary.push('x');
    }
    let mut body = Vec::new();
    for (head, data) in written {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(head.as_bytes());
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}
