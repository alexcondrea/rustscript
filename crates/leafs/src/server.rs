//! The Tokio + Axum HTTP server of `Http.serve`, HTTP/1.1 and over TLS
//! HTTP/2: every request runs the handler of the program in a VM of its own.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request as AxumRequest, State};
use axum::http::{HeaderName, HeaderValue, Method as HttpMethod, StatusCode};
use axum::response::Response as AxumResponse;
use rsc_vm::{EnumData, EnumVal, StructVal, Value, Vm};

use crate::http::read_static_file;

/// What turns the place of a runtime error into `file:line:col` for the
/// log of the server; set once by the command that starts it.
type ErrorLocator = Arc<dyn Fn(rsc_diagnostics::Span) -> Option<String> + Send + Sync>;

static ERROR_LOCATOR: std::sync::OnceLock<ErrorLocator> = std::sync::OnceLock::new();

/// Lets the server log where a runtime error of `routes` happened.
pub fn set_error_locator(locate: ErrorLocator) {
    let _ = ERROR_LOCATOR.set(locate);
}

/// What the client sees of an error inside `routes`: the details are in the
/// log, never in the response, where they could show SQL or file paths.
const INTERNAL_ERROR_BODY: &str = "internal error";

fn log_route_error(method: &str, path: &str, message: &str, at: Option<rsc_diagnostics::Span>) {
    let location = at.and_then(|span| ERROR_LOCATOR.get().and_then(|locate| locate(span)));
    match location {
        Some(location) => crate::log::emit(
            crate::log::Level::Error,
            &format!("runtime error: {message}"),
            &request_fields(method, path, Some(location)),
        ),
        None => crate::log::emit(
            crate::log::Level::Error,
            message,
            &request_fields(method, path, None),
        ),
    }
}

fn request_fields(method: &str, path: &str, at: Option<String>) -> Vec<(String, String)> {
    let mut fields = vec![
        ("method".to_string(), method.to_string()),
        ("path".to_string(), path.to_string()),
    ];
    if let Some(at) = at {
        fields.push(("at".to_string(), at));
    }
    fields
}

/// Where a request gets its VM.
pub type MakeVm = Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>;

/// What runs the handler of the program for a request in its VM.
pub type Handler = Arc<dyn Fn(&mut Vm, Value) -> Result<Value, String> + Send + Sync>;

/// The handler of a program that answers with `routes(req)`.
pub fn routes_handler() -> Handler {
    Arc::new(|vm: &mut Vm, req: Value| vm.call_named("routes", &[req]))
}

struct ServerState {
    static_dir: Option<PathBuf>,
    make_vm: MakeVm,
    handler: Handler,
    body_limit: usize,
    request_timeout: Option<std::time::Duration>,
}

/// The largest request body a server takes unless told otherwise: 10 MiB.
pub const DEFAULT_BODY_LIMIT: usize = 10 * 1024 * 1024;

/// How the server of `rsc dev` and of a built executable is set up beyond
/// its address and folder: plain HTTP with a 10 MiB body limit by default.
#[derive(Debug, Clone)]
pub struct ServerSettings {
    /// PEM files of the certificate chain and the private key; with them
    /// the server answers HTTPS only.
    pub tls: Option<ServerTls>,
    /// The largest request body in bytes; a larger one is answered `400`.
    pub body_limit: usize,
    /// How long a request may run; one that runs longer is answered `503`
    /// and its program stops at its next capability call. `None` is no
    /// limit.
    pub request_timeout: Option<std::time::Duration>,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            tls: None,
            body_limit: DEFAULT_BODY_LIMIT,
            request_timeout: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServerTls {
    pub certificate: PathBuf,
    pub key: PathBuf,
    /// PEM file of the certificate authorities a client certificate must
    /// be signed by; with it every client has to prove itself.
    pub client_ca: Option<PathBuf>,
}

impl ServerSettings {
    /// Reads `--tls-cert <file>`, `--tls-key <file>`, `--tls-client-ca
    /// <file>`, `--body-limit <bytes>` and `--request-timeout <ms>` from
    /// `args`, each falling back to `RSC_TLS_CERT`, `RSC_TLS_KEY`,
    /// `RSC_TLS_CLIENT_CA`, `RSC_BODY_LIMIT` and `RSC_REQUEST_TIMEOUT`. A
    /// certificate without a key, or the other way round, client CAs
    /// without a certificate, a limit that is not a number and a time limit
    /// of zero are errors.
    pub fn from_args_and_env(args: &[String]) -> Result<Self, String> {
        let flag = |name: &str, variable: &str| -> Result<Option<String>, String> {
            match args.iter().position(|arg| arg == name) {
                Some(at) => match args.get(at + 1).filter(|value| !value.starts_with("--")) {
                    Some(value) => Ok(Some(value.clone())),
                    None => Err(format!("`{name}` needs a value after it")),
                },
                None => Ok(std::env::var(variable).ok().filter(|v| !v.is_empty())),
            }
        };
        let client_ca = flag("--tls-client-ca", "RSC_TLS_CLIENT_CA")?.map(PathBuf::from);
        let tls = match (
            flag("--tls-cert", "RSC_TLS_CERT")?,
            flag("--tls-key", "RSC_TLS_KEY")?,
        ) {
            (Some(certificate), Some(key)) => Some(ServerTls {
                certificate: PathBuf::from(certificate),
                key: PathBuf::from(key),
                client_ca,
            }),
            (None, None) if client_ca.is_some() => {
                return Err(
                    "`--tls-client-ca` needs `--tls-cert` and `--tls-key`: client certificates are checked over HTTPS only".into(),
                );
            }
            (None, None) => None,
            (Some(_), None) => {
                return Err(
                    "`--tls-cert` needs `--tls-key`, the private key of the certificate".into(),
                );
            }
            (None, Some(_)) => {
                return Err("`--tls-key` needs `--tls-cert`, the certificate of the key".into());
            }
        };
        let body_limit = match flag("--body-limit", "RSC_BODY_LIMIT")? {
            Some(text) => text.parse::<usize>().map_err(|_| {
                format!("`--body-limit` is a number of bytes, as in `--body-limit 52428800`; found `{text}`")
            })?,
            None => DEFAULT_BODY_LIMIT,
        };
        let request_timeout = match flag("--request-timeout", "RSC_REQUEST_TIMEOUT")? {
            Some(text) => match text.parse::<u64>() {
                Ok(ms) if ms > 0 => Some(std::time::Duration::from_millis(ms)),
                _ => {
                    return Err(format!(
                        "`--request-timeout` is a number of milliseconds above zero, as in `--request-timeout 30000`; leave it out for no limit; found `{text}`"
                    ));
                }
            },
            None => None,
        };
        Ok(Self {
            tls,
            body_limit,
            request_timeout,
        })
    }
}

/// Starts a blocking Tokio + Axum HTTP server on `addr`, forwarding requests to `routes(req)`
/// (or serving matching static files from `static_dir` when present). `announce` is called
/// once the server listens, with the address it got (port 0 picks a free one).
pub fn serve_http(
    addr: &str,
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
    settings: ServerSettings,
    announce: impl FnOnce(std::net::SocketAddr),
) -> Result<(), String> {
    let tls = tls_config(&settings)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(rsc_vm::VM_STACK_SIZE)
        .build()
        .map_err(|e| format!("failed to initialize Tokio runtime: {e}"))?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| format!("failed to bind HTTP listener on `{addr}`: {e}"))?;
        let bound = listener
            .local_addr()
            .map_err(|e| format!("failed to read the address of the HTTP listener: {e}"))?;
        announce(bound);
        let state = Arc::new(ServerState {
            static_dir,
            make_vm,
            handler: routes_handler(),
            body_limit: settings.body_limit,
            request_timeout: settings.request_timeout,
        });
        serve(listener, state, tls, stop_signal()).await
    })
}

/// `Http.serve(handle, server)`: binds the address of `server`, logs where
/// it serves and answers every request with `handle` in a VM of its own
/// until Ctrl-C or SIGTERM stops the servers of the program; then answers
/// the requests already running and returns `Ok(())`. An address that
/// cannot be held, TLS files that cannot be read and settings out of range
/// are an `Err`.
pub fn serve_program(call: rsc_vm::HttpServeCall) -> Result<Value, String> {
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err(
            "`Http.serve` is called where the runtime of another server runs; start every server from `main`, next to each other with `concurrent`".to_string(),
        );
    }
    let (address, settings) = match server_of(&call.server) {
        Ok(found) => found,
        Err(message) => return Ok(invalid(message)),
    };
    if crate::serving::stopped() {
        return Ok(crate::make_ok_result(Value::Unit));
    }
    let tls = match tls_config(&settings) {
        Ok(tls) => tls,
        Err(message) => return Ok(invalid(message)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(rsc_vm::VM_STACK_SIZE)
        .build()
        .map_err(|e| format!("`Http.serve` cannot start its runtime: {e}"))?;
    let factory = call.make_vm;
    let handler = call.handler;
    let state = Arc::new(ServerState {
        static_dir: None,
        make_vm: Arc::new(move || Ok(factory())),
        handler: Arc::new(move |vm: &mut Vm, req: Value| vm.call_closure(&handler, &[req])),
        body_limit: settings.body_limit,
        request_timeout: settings.request_timeout,
    });
    let scheme = if tls.is_some() { "https" } else { "http" };
    runtime.block_on(async move {
        let listener = match tokio::net::TcpListener::bind(&address).await {
            Ok(listener) => listener,
            Err(e) => return Ok(bind_error(&address, &e)),
        };
        let bound = match listener.local_addr() {
            Ok(bound) => bound,
            Err(e) => return Ok(bind_error(&address, &e)),
        };
        crate::serving::begin();
        crate::log::emit(
            crate::log::Level::Info,
            "serving HTTP",
            &[("address".to_string(), format!("{scheme}://{bound}"))],
        );
        let served = serve(listener, state, tls, crate::serving::until_stopped()).await;
        crate::serving::end();
        served.map(|()| crate::make_ok_result(Value::Unit))
    })
}

fn invalid(message: String) -> Value {
    crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID)
}

/// The error of an address that cannot be held: in use is `Conflict`, not
/// of this machine `Invalid`.
fn bind_error(address: &str, error: &std::io::Error) -> Value {
    let kind = match error.kind() {
        std::io::ErrorKind::AddrInUse => rsc_vm::ERROR_KIND_CONFLICT,
        std::io::ErrorKind::AddrNotAvailable | std::io::ErrorKind::InvalidInput => {
            rsc_vm::ERROR_KIND_INVALID
        }
        _ => rsc_vm::ERROR_KIND_INTERNAL,
    };
    crate::std_error_result_of_kind(format!("cannot hold `{address}`: {error}"), kind)
}

/// The address and settings of an `HttpServer` value.
fn server_of(server: &Value) -> Result<(String, ServerSettings), String> {
    let Value::Struct(server) = server else {
        return Err(format!(
            "`Http.serve` expects an `HttpServer`, got {server}"
        ));
    };
    let field = |name: &str| {
        server
            .fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
    };
    let Some(Value::String(address)) = field("address") else {
        return Err("`HttpServer` has no `address`".to_string());
    };
    let body_limit = match field("body_limit") {
        Some(Value::Int(limit)) if *limit > 0 => *limit as usize,
        Some(Value::Int(limit)) => {
            return Err(format!(
                "`body_limit` is the largest request body in bytes, 1 or more; found {limit}"
            ));
        }
        _ => DEFAULT_BODY_LIMIT,
    };
    let request_timeout = match field("request_timeout_ms") {
        Some(Value::Option(Some(ms))) => match ms.as_ref() {
            Value::Int(ms) if *ms > 0 => Some(std::time::Duration::from_millis(*ms as u64)),
            other => {
                return Err(format!(
                    "`request_timeout_ms` is a number of milliseconds above zero, or `None` for no limit; found {other}"
                ));
            }
        },
        _ => None,
    };
    let tls = match field("tls") {
        Some(Value::Option(Some(tls))) => {
            let Value::Struct(tls) = tls.as_ref() else {
                return Err("`tls` of `HttpServer` is an `HttpTls`".to_string());
            };
            let path = |name: &str| {
                tls.fields.iter().find(|(field, _)| field == name).and_then(
                    |(_, value)| match value {
                        Value::String(path) => Some(PathBuf::from(path.as_str())),
                        Value::Option(Some(inner)) => match inner.as_ref() {
                            Value::String(path) => Some(PathBuf::from(path.as_str())),
                            _ => None,
                        },
                        _ => None,
                    },
                )
            };
            let (Some(certificate), Some(key)) = (path("certificate"), path("key")) else {
                return Err("`HttpTls` needs `certificate` and `key`".to_string());
            };
            Some(ServerTls {
                certificate,
                key,
                client_ca: path("client_ca"),
            })
        }
        _ => None,
    };
    Ok((
        address.as_str().to_string(),
        ServerSettings {
            tls,
            body_limit,
            request_timeout,
        },
    ))
}

fn tls_config(settings: &ServerSettings) -> Result<Option<Arc<rustls::ServerConfig>>, String> {
    match &settings.tls {
        Some(files) => {
            crate::tls::server_config(&files.certificate, &files.key, files.client_ca.as_deref())
                .map(Some)
        }
        None => Ok(None),
    }
}

/// [`serve_http_on`] with `settings`, for tests of TLS and the body limit.
#[cfg(test)]
pub(crate) async fn serve_http_on_with(
    listener: tokio::net::TcpListener,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
    settings: ServerSettings,
) -> Result<(), String> {
    serve_http_until_with(listener, make_vm, settings, std::future::pending()).await
}

/// [`serve_http_until`] with `settings`, for tests of stopping a TLS server.
#[cfg(test)]
pub(crate) async fn serve_http_until_with(
    listener: tokio::net::TcpListener,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
    settings: ServerSettings,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let tls = tls_config(&settings)?;
    let state = Arc::new(ServerState {
        static_dir: None,
        make_vm,
        handler: routes_handler(),
        body_limit: settings.body_limit,
        request_timeout: settings.request_timeout,
    });
    serve(listener, state, tls, stop).await
}

/// Async version of [`serve_http`] for callers already running inside a Tokio runtime.
pub async fn serve_http_async(
    addr: &str,
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("failed to bind HTTP listener on `{addr}`: {e}"))?;
    serve_http_on(listener, static_dir, make_vm).await
}

/// Serves on a listener the caller has bound, for a caller that needs the
/// address before the server runs (port 0 picks a free one). Ctrl-C or
/// `SIGTERM` stops it gracefully: no new connection is taken and the
/// requests already running are answered.
pub async fn serve_http_on(
    listener: tokio::net::TcpListener,
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
) -> Result<(), String> {
    serve_http_until(listener, static_dir, make_vm, stop_signal()).await
}

/// Ctrl-C, or `SIGTERM` where there is one: what a terminal or a service
/// manager sends to stop the server.
async fn stop_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

/// Serves until `stop` completes, then answers the requests already running
/// and returns.
pub async fn serve_http_until(
    listener: tokio::net::TcpListener,
    static_dir: Option<PathBuf>,
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let state = Arc::new(ServerState {
        static_dir,
        make_vm,
        handler: routes_handler(),
        body_limit: DEFAULT_BODY_LIMIT,
        request_timeout: None,
    });
    serve(listener, state, None, stop).await
}

async fn serve(
    listener: tokio::net::TcpListener,
    state: Arc<ServerState>,
    tls: Option<Arc<rustls::ServerConfig>>,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> Result<(), String> {
    let app = Router::new().fallback(handle_request).with_state(state);
    match tls {
        None => serve_connections(plain_connections(listener), app, stop).await,
        Some(config) => serve_connections(tls_connections(listener, config), app, stop).await,
    }
    Ok(())
}

/// A connection ready for HTTP, whether its client chose HTTP/2 and who
/// is at its other end.
type Accepted<Io> = (Io, bool, Peer);

/// The other end of a connection, which every request of it carries: its
/// address, whether it came over TLS and the DER certificate it proved
/// itself with in the handshake.
#[derive(Clone, Default)]
pub(crate) struct Peer {
    pub(crate) remote_addr: String,
    pub(crate) secure: bool,
    pub(crate) client_cert: Option<Arc<Vec<u8>>>,
}

/// Serves every connection `connections` hands over until `stop` completes,
/// then takes no new one and answers the requests already running. A
/// connection speaks HTTP/2 only when its client chose it in the TLS
/// handshake, so plain HTTP is HTTP/1.1 alone.
async fn serve_connections<Io>(
    mut connections: tokio::sync::mpsc::Receiver<Accepted<Io>>,
    app: Router,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) where
    Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let graceful = hyper_util::server::graceful::GracefulShutdown::new();
    let mut stop = std::pin::pin!(stop);
    loop {
        let (io, http2, peer) = tokio::select! {
            next = connections.recv() => match next {
                Some(connection) => connection,
                None => break,
            },
            () = &mut stop => break,
        };
        let service =
            hyper_util::service::TowerToHyperService::new(app.clone().layer(axum::Extension(peer)));
        let watcher = graceful.watcher();
        tokio::spawn(async move {
            let builder =
                hyper_util::server::conn::auto::Builder::new(hyper_util::rt::TokioExecutor::new());
            let builder = if http2 {
                builder.http2_only()
            } else {
                builder.http1_only()
            };
            let connection = builder.serve_connection(hyper_util::rt::TokioIo::new(io), service);
            let _ = watcher.watch(connection).await;
        });
    }
    drop(connections);
    graceful.shutdown().await;
}

/// The connections `listener` accepts, each HTTP/1.1.
fn plain_connections(
    listener: tokio::net::TcpListener,
) -> tokio::sync::mpsc::Receiver<Accepted<tokio::net::TcpStream>> {
    let (sender, connections) = tokio::sync::mpsc::channel(64);
    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                () = sender.closed() => return,
            };
            match accepted {
                Ok((stream, address)) => {
                    let peer = Peer {
                        remote_addr: address.to_string(),
                        ..Peer::default()
                    };
                    if sender.send((stream, false, peer)).await.is_err() {
                        return;
                    }
                }
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
            }
        }
    });
    connections
}

/// How long a client has to finish the TLS handshake.
const HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The connections `listener` accepts whose TLS handshake is done, HTTP/2
/// where the client chose `h2`. Each handshake runs in a task of its own,
/// so a client that stalls holds up no other.
fn tls_connections(
    listener: tokio::net::TcpListener,
    config: Arc<rustls::ServerConfig>,
) -> tokio::sync::mpsc::Receiver<Accepted<tokio_rustls::server::TlsStream<tokio::net::TcpStream>>> {
    let (sender, connections) = tokio::sync::mpsc::channel(64);
    let acceptor = tokio_rustls::TlsAcceptor::from(config);
    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                () = sender.closed() => return,
            };
            let (stream, address) = match accepted {
                Ok(accepted) => accepted,
                Err(_) => {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    continue;
                }
            };
            let (acceptor, sender) = (acceptor.clone(), sender.clone());
            tokio::spawn(async move {
                if let Ok(Ok(tls)) =
                    tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await
                {
                    let session = tls.get_ref().1;
                    let http2 = session.alpn_protocol() == Some(b"h2".as_slice());
                    let peer = Peer {
                        remote_addr: address.to_string(),
                        secure: true,
                        client_cert: session
                            .peer_certificates()
                            .and_then(|chain| chain.first())
                            .map(|cert| Arc::new(cert.to_vec())),
                    };
                    let _ = sender.send((tls, http2, peer)).await;
                }
            });
        }
    });
    connections
}

/// What the client gets for a request that ran past the time limit.
const TIMED_OUT_BODY: &str = "the request took too long";

async fn handle_request(State(state): State<Arc<ServerState>>, req: AxumRequest) -> AxumResponse {
    let Some(limit) = state.request_timeout else {
        return answer_request(state, req, None).await;
    };
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let deadline = std::time::Instant::now() + limit;
    match tokio::time::timeout(limit, answer_request(state, req, Some(deadline))).await {
        Ok(response) => response,
        Err(_) => timed_out_response(&method, &path),
    }
}

/// The `503` of a request that ran past its time limit, and its line in the
/// log, whether the timer or the program at a capability call saw it first.
fn timed_out_response(method: &str, path: &str) -> AxumResponse {
    let mut fields = request_fields(method, path, None);
    fields.push(("status".to_string(), "503".to_string()));
    crate::log::emit(
        crate::log::Level::Warn,
        "request ran past its time limit",
        &fields,
    );
    json_error_response(StatusCode::SERVICE_UNAVAILABLE, TIMED_OUT_BODY.to_string())
}

async fn answer_request(
    state: Arc<ServerState>,
    req: AxumRequest,
    deadline: Option<std::time::Instant>,
) -> AxumResponse {
    let (parts, body) = req.into_parts();
    let peer = parts.extensions.get::<Peer>().cloned();
    let req_path = parts.uri.path().to_string();
    let Some(method_variant) = method_variant(&parts.method) else {
        return AxumResponse::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .header("allow", "GET, POST, PUT, PATCH, DELETE, OPTIONS, HEAD")
            .header("content-type", "application/json; charset=utf-8")
            .body(Body::from(
                serde_json::json!({ "error": "method not allowed" }).to_string(),
            ))
            .unwrap_or_else(|_| AxumResponse::new(Body::empty()));
    };
    let is_get_or_head = matches!(parts.method, HttpMethod::GET | HttpMethod::HEAD);

    if is_get_or_head && let Some(dir) = &state.static_dir {
        // Only shadow `routes` when an actual static file matches (not SPA fallback for API paths).
        if let Some((ctype, bytes)) = read_static_file(dir, &req_path, false) {
            return AxumResponse::builder()
                .status(StatusCode::OK)
                .header("content-type", ctype)
                .body(Body::from(bytes))
                .unwrap_or_else(|_| AxumResponse::new(Body::empty()));
        }
    }

    let declared_length = parts
        .headers
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if declared_length.is_some_and(|length| length > state.body_limit as u64) {
        // Read up to the limit, as before, so the client is not cut off
        // while it still writes.
        let _ = axum::body::to_bytes(body, state.body_limit).await;
        return body_failed_response(LENGTH_LIMIT_EXCEEDED);
    }
    // A body still to come is read when the program first looks at it, or
    // passed on by `Http.proxy` as it arrives.
    let (rsc_req, source) = if axum::body::HttpBody::is_end_stream(&body) {
        let rsc_req = build_rsc_request(
            &parts.method,
            &parts.uri,
            &parts.headers,
            String::new(),
            Vec::new(),
            peer.as_ref(),
        );
        (rsc_req, None)
    } else {
        let source = rsc_vm::LazySource::new(ClientBody {
            body,
            runtime: tokio::runtime::Handle::current(),
            limit: state.body_limit,
            read: 0,
            pending: axum::body::Bytes::new(),
            deadline,
        });
        let rsc_req = request_value(
            &parts.method,
            &parts.uri,
            &parts.headers,
            rsc_vm::LazyField::text(&source),
            rsc_vm::LazyField::bytes(&source),
            peer.as_ref(),
        );
        (rsc_req, Some(source))
    };

    let make_vm = state.make_vm.clone();
    let handler = state.handler.clone();
    let call_res = tokio::task::spawn_blocking(move || {
        let mut vm = match make_vm() {
            Ok(vm) => vm,
            Err(e) => return (Err(e), None, None),
        };
        if let Some(deadline) = deadline {
            vm.set_deadline(deadline);
        }
        let result = handler(&mut vm, rsc_req);
        // The rest of a body the program left unread is read as before
        // the handler ran: one over the limit is still refused.
        let failed = source.and_then(|source| source.bytes().err());
        (result, vm.error_span(), failed)
    })
    .await;
    let call_res = match call_res {
        Ok((_, _, Some(failed))) => return body_failed_response(&failed),
        Ok((result, at, None)) => Ok((result, at)),
        Err(join_err) => Err(join_err),
    };

    let method = method_variant.to_ascii_uppercase();
    let outcome = match call_res {
        Ok((Ok(val), _)) => match client_error(&val) {
            Some(ClientError {
                status,
                message,
                sent,
            }) => {
                let mut fields = request_fields(&method, &req_path, None);
                fields.push(("status".to_string(), status.to_string()));
                crate::log::emit(crate::log::Level::Warn, &message, &fields);
                return json_error_response(status, sent);
            }
            None => rsc_result_to_axum_with_vm(val, Some(state.make_vm.clone())),
        },
        Ok((Err(vm_err), _)) if vm_err.starts_with(rsc_vm::TIMED_OUT) => {
            return timed_out_response(&method, &req_path);
        }
        Ok((Err(vm_err), at)) => Err((vm_err, at)),
        Err(join_err) => Err((format!("VM worker panicked: {join_err}"), None)),
    };
    outcome.unwrap_or_else(|(message, at)| {
        log_route_error(&method, &req_path, &message, at);
        json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            INTERNAL_ERROR_BODY.to_string(),
        )
    })
}

/// The variant of `Method` for an HTTP method; `None` for one that
/// `routes` cannot match (`PROPFIND`, `TRACE`, ...).
fn method_variant(method: &HttpMethod) -> Option<&'static str> {
    Some(match *method {
        HttpMethod::GET => "Get",
        HttpMethod::POST => "Post",
        HttpMethod::PUT => "Put",
        HttpMethod::PATCH => "Patch",
        HttpMethod::DELETE => "Delete",
        HttpMethod::OPTIONS => "Options",
        HttpMethod::HEAD => "Head",
        _ => return None,
    })
}

/// The `400` of a request whose body could not be read whole, as the
/// server answered before it read bodies on demand.
fn body_failed_response(message: &str) -> AxumResponse {
    json_error_response(
        StatusCode::BAD_REQUEST,
        format!("failed to read request body: {message}"),
    )
}

const LENGTH_LIMIT_EXCEEDED: &str = "length limit exceeded";

/// The body of a request as a blocking reader, for the thread a program
/// runs on: at most `limit` bytes, until `deadline`.
struct ClientBody {
    body: Body,
    runtime: tokio::runtime::Handle,
    limit: usize,
    read: usize,
    pending: axum::body::Bytes,
    deadline: Option<std::time::Instant>,
}

impl std::io::Read for ClientBody {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.pending.is_empty() {
            let body = &mut self.body;
            let next = std::future::poll_fn(|cx| {
                axum::body::HttpBody::poll_frame(std::pin::Pin::new(&mut *body), cx)
            });
            let frame = match self.deadline {
                Some(deadline) => self
                    .runtime
                    .block_on(async { tokio::time::timeout_at(deadline.into(), next).await })
                    .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?,
                None => self.runtime.block_on(next),
            };
            match frame {
                None => return Ok(0),
                Some(Err(e)) => return Err(std::io::Error::other(e.to_string())),
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        self.read += data.len();
                        if self.read > self.limit {
                            return Err(std::io::Error::other(LENGTH_LIMIT_EXCEEDED));
                        }
                        self.pending = data;
                    }
                }
            }
        }
        let n = buf.len().min(self.pending.len());
        buf[..n].copy_from_slice(&self.pending.split_to(n));
        Ok(n)
    }
}

pub(crate) fn build_rsc_request(
    method: &HttpMethod,
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
    body: String,
    raw_body: Vec<u8>,
    peer: Option<&Peer>,
) -> Value {
    request_value(
        method,
        uri,
        headers,
        Value::String(Arc::new(body)),
        Value::Bytes(Arc::new(raw_body)),
        peer,
    )
}

fn request_value(
    method: &HttpMethod,
    uri: &axum::http::Uri,
    headers: &axum::http::HeaderMap,
    body: Value,
    raw_body: Value,
    peer: Option<&Peer>,
) -> Value {
    let method_variant = method_variant(method).unwrap_or("Get");
    let method_val = Value::Enum(Arc::new(EnumVal {
        enum_name: "Method".to_string(),
        variant: method_variant.to_string(),
        data: EnumData::Unit,
    }));

    let path = uri.path().to_string();
    let segments: Vec<Value> = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| Value::String(Arc::new(crate::http::decode_path_segment(s))))
        .collect();

    let query = crate::http::query_map(uri.query().unwrap_or(""));

    // A header sent more than once is one entry with the values joined, as
    // HTTP allows: `, ` between them, `; ` for cookies.
    let mut combined: Vec<(String, String)> = Vec::new();
    for (k, v) in headers {
        let Ok(value) = v.to_str() else {
            continue;
        };
        let name = k.as_str().to_ascii_lowercase();
        match combined.iter_mut().find(|(existing, _)| *existing == name) {
            Some((_, joined)) => {
                joined.push_str(if name == "cookie" { "; " } else { ", " });
                joined.push_str(value);
            }
            None => combined.push((name, value.to_string())),
        }
    }
    // HTTP/2 sends the host in the request line, where HTTP/1.1 has a header.
    if let Some(authority) = uri.authority()
        && !combined.iter().any(|(name, _)| name == "host")
    {
        combined.push(("host".to_string(), authority.to_string()));
    }
    let hdr_entries: Vec<(Value, Value)> = combined
        .into_iter()
        .map(|(name, value)| {
            (
                Value::String(Arc::new(name)),
                Value::String(Arc::new(value)),
            )
        })
        .collect();

    Value::Struct(Arc::new(StructVal {
        name: "Request".to_string(),
        fields: vec![
            ("method".to_string(), method_val),
            ("path".to_string(), Value::String(Arc::new(path))),
            ("segments".to_string(), Value::List(Arc::new(segments))),
            ("query".to_string(), query),
            (
                "headers".to_string(),
                Value::Map(Arc::new(rsc_vm::map_keeping_first(hdr_entries))),
            ),
            ("body".to_string(), body),
            ("raw_body".to_string(), raw_body),
            (
                "query_all".to_string(),
                Value::Map(Arc::new(crate::url::query_lists(uri.query().unwrap_or("")))),
            ),
            (
                "client_cert".to_string(),
                Value::Option(
                    peer.and_then(|peer| peer.client_cert.as_ref())
                        .map(|der| Box::new(Value::Bytes(Arc::clone(der)))),
                ),
            ),
            (
                "remote_addr".to_string(),
                Value::String(Arc::new(
                    peer.map(|peer| peer.remote_addr.clone())
                        .unwrap_or_default(),
                )),
            ),
            (
                "secure".to_string(),
                Value::Bool(peer.is_some_and(|peer| peer.secure)),
            ),
        ],
    }))
}

struct ReceiverStream(tokio::sync::mpsc::Receiver<Result<Vec<u8>, std::io::Error>>);

impl futures_core::Stream for ReceiverStream {
    type Item = Result<Vec<u8>, std::io::Error>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

/// A failure inside `routes` or in what it answered: the message for the
/// log and where it happened, if known.
type RouteFailure = (String, Option<rsc_diagnostics::Span>);

#[allow(dead_code)]
pub(crate) fn rsc_result_to_axum(val: Value) -> AxumResponse {
    rsc_result_to_axum_with_vm(val, None).unwrap_or_else(|_| {
        json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            INTERNAL_ERROR_BODY.to_string(),
        )
    })
}

fn rsc_result_to_axum_with_vm(
    val: Value,
    make_vm: Option<Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>>,
) -> Result<AxumResponse, RouteFailure> {
    match val {
        Value::Result { is_ok: true, val } => rsc_response_to_axum(&val, make_vm),
        Value::Result { is_ok: false, val } => Err((
            format!("the handler returned Err: {}", extract_error_message(&val)),
            None,
        )),
        other @ Value::Struct(_) => rsc_response_to_axum(&other, make_vm),
        other => Err((
            format!("unexpected return value from the handler: {other}"),
            None,
        )),
    }
}

fn rsc_response_to_axum(
    val: &Value,
    make_vm: Option<Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>>,
) -> Result<AxumResponse, RouteFailure> {
    let Value::Struct(s) = val else {
        return Err((format!("expected Response struct, got {val}"), None));
    };

    let status = match s.fields.iter().find(|(k, _)| k == "status") {
        Some((_, Value::Int(n))) => *n,
        _ => 200,
    };
    crate::http::check_status(status)
        .map_err(|message| (format!("the response of the handler: {message}"), None))?;
    let status_code = u16::try_from(status)
        .ok()
        .and_then(|code| StatusCode::from_u16(code).ok())
        .ok_or_else(|| (format!("{status} is not an HTTP status"), None))?;

    let mut builder = AxumResponse::builder().status(status_code);
    if let Some((_, Value::Map(hdrs))) = s.fields.iter().find(|(k, _)| k == "headers") {
        for (k, v) in hdrs.iter() {
            let (Value::String(ks), Value::String(vs)) = (k, v) else {
                continue;
            };
            let name = HeaderName::from_bytes(ks.as_bytes()).map_err(|_| {
                (
                    format!(
                        "the response of the handler has the header name {:?}, which HTTP does not allow; a name is letters, digits and `-`",
                        ks.as_str()
                    ),
                    None,
                )
            })?;
            let value = HeaderValue::from_str(vs).map_err(|_| {
                (
                    format!(
                        "the response of the handler has the header `{}` with the value {:?}, which HTTP does not allow; a value has no line breaks",
                        ks.as_str(),
                        vs.as_str()
                    ),
                    None,
                )
            })?;
            builder = builder.header(name, value);
        }
    }
    if let Some((_, Value::List(cookies))) = s.fields.iter().find(|(k, _)| k == "set_cookies") {
        for cookie in cookies.iter() {
            let Value::String(cookie) = cookie else {
                continue;
            };
            let value = HeaderValue::from_str(cookie).map_err(|_| {
                (
                    format!(
                        "the response of the handler has the cookie {:?} in `set_cookies`, which HTTP does not allow; a cookie has no line breaks",
                        cookie.as_str()
                    ),
                    None,
                )
            })?;
            builder = builder.header(axum::http::header::SET_COOKIE, value);
        }
    }

    if let Some((_, Value::Closure(cl))) = s.fields.iter().find(|(k, _)| k == "__sse_stream") {
        let Some(make_vm) = make_vm else {
            return Err((
                "SSE stream requires an active server runtime".to_string(),
                None,
            ));
        };
        let cl = Arc::clone(cl);
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(16);
        tokio::task::spawn_blocking(move || {
            let mut vm = match make_vm() {
                Ok(v) => v,
                Err(e) => {
                    let frame = format!("event: error\ndata: {}\n\n", e.replace('\n', " "));
                    let _ = tx.blocking_send(Ok(frame.into_bytes()));
                    return;
                }
            };
            for tick in 0i64.. {
                if tx.is_closed() {
                    break;
                }
                match vm.call_closure(&cl, &[Value::Int(tick)]) {
                    Ok(Value::Option(Some(ev))) => match crate::http::format_sse_event(&ev) {
                        Ok(frame) => {
                            if tx.blocking_send(Ok(frame.into_bytes())).is_err() {
                                break;
                            }
                        }
                        Err(e) => {
                            crate::log::emit(
                                crate::log::Level::Error,
                                &format!("SSE stream: {e}"),
                                &[],
                            );
                            let frame = format!("event: error\ndata: {}\n\n", e.replace('\n', " "));
                            let _ = tx.blocking_send(Ok(frame.into_bytes()));
                            break;
                        }
                    },
                    Ok(Value::Option(None)) => break,
                    Ok(other) => {
                        let frame =
                            format!("event: error\ndata: expected SseEvent?, got {other}\n\n");
                        let _ = tx.blocking_send(Ok(frame.into_bytes()));
                        break;
                    }
                    Err(e) => {
                        crate::log::emit(
                            crate::log::Level::Error,
                            &format!("SSE stream: {e}"),
                            &[],
                        );
                        let frame = format!("event: error\ndata: {}\n\n", e.replace('\n', " "));
                        let _ = tx.blocking_send(Ok(frame.into_bytes()));
                        break;
                    }
                }
            }
        });

        return builder
            .body(Body::from_stream(ReceiverStream(rx)))
            .map_err(|e| (e.to_string(), None));
    }

    if let Some((_, Value::Int(id))) = s
        .fields
        .iter()
        .find(|(k, _)| k == crate::http::STREAMED_BODY)
        && let Some(reader) = crate::http::take_streamed_body(*id)
    {
        return builder
            .body(Body::from_stream(ReceiverStream(pipe_body(reader))))
            .map_err(|e| (e.to_string(), None));
    }

    if let Some((_, Value::Option(Some(inner)))) = s.fields.iter().find(|(k, _)| k == "raw_body")
        && let Value::Bytes(b) = inner.as_ref()
    {
        return builder
            .body(Body::from((**b).clone()))
            .map_err(|e| (e.to_string(), None));
    }

    let body = s
        .fields
        .iter()
        .find(|(k, _)| k == "body")
        .and_then(|(_, v)| match v {
            Value::String(b) => Some((**b).clone()),
            _ => None,
        })
        .unwrap_or_default();

    builder
        .body(Body::from(body))
        .map_err(|e| (e.to_string(), None))
}

/// The chunks of `reader` as it yields them, for a body that streams: a
/// few chunks wait at most, so a slow client slows the reading, and a client
/// that leaves stops it. A failed read ends the body as cut short.
fn pipe_body(
    mut reader: Box<dyn std::io::Read + Send + Sync + 'static>,
) -> tokio::sync::mpsc::Receiver<Result<Vec<u8>, std::io::Error>> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(4);
    tokio::task::spawn_blocking(move || {
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            match std::io::Read::read(&mut reader, &mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.blocking_send(Ok(buffer[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    crate::log::emit(
                        crate::log::Level::Error,
                        &format!("Http.proxy: the upstream body broke off: {e}"),
                        &[],
                    );
                    let _ = tx.blocking_send(Err(e));
                    break;
                }
            }
        }
    });
    rx
}

/// An `Err` of `routes` that is the client's: the status, the message for
/// the log and what the client is sent.
struct ClientError {
    status: StatusCode,
    message: String,
    sent: String,
}

/// The `Err` of `routes` whose kind is the client's: `Invalid` is a 400,
/// `NotFound` a 404 and `Conflict` a 409, by the kind of the outermost
/// error. The client is sent its message, unless a leaf made it naming a
/// path or a program of this machine; then it is sent what the status says.
/// The causes are never sent: the log gets the whole chain. `None` for any
/// other kind, which stays a 500 with its message in the log.
fn client_error(val: &Value) -> Option<ClientError> {
    let Value::Result { is_ok: false, val } = val else {
        return None;
    };
    let Value::Struct(error) = val.as_ref() else {
        return None;
    };
    let field = |name: &str| {
        error
            .fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value)
    };
    let Some(Value::Enum(kind)) = field("kind") else {
        return None;
    };
    if kind.enum_name != "ErrorKind" {
        return None;
    }
    let (status, generic) = match kind.variant.as_str() {
        rsc_vm::ERROR_KIND_INVALID => (StatusCode::BAD_REQUEST, "invalid request"),
        rsc_vm::ERROR_KIND_NOT_FOUND => (StatusCode::NOT_FOUND, "not found"),
        rsc_vm::ERROR_KIND_CONFLICT => (StatusCode::CONFLICT, "conflict"),
        _ => return None,
    };
    let Some(Value::String(message)) = field("message") else {
        return None;
    };
    let sent = if crate::host_errors::names_the_host(message) {
        generic.to_string()
    } else {
        (**message).clone()
    };
    Some(ClientError {
        status,
        message: rsc_vm::error_chain_text(val).unwrap_or_else(|| (**message).clone()),
        sent,
    })
}

fn extract_error_message(val: &Value) -> String {
    if let Some(chain) = rsc_vm::error_chain_text(val) {
        return chain;
    }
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
