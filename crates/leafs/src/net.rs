//! `std/net`: IP addresses and prefixes, pure, and the `Net` capability:
//! name lookups, TCP connections over TLS or not, TCP and UDP servers and
//! UDP sockets.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket,
};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, StructVal, Value};

use crate::{make_ok_result, std_error_result_of_kind};

pub fn make_net_functions_handler() -> HostCapabilityHandler {
    Arc::new(handle_net_functions)
}

fn handle_net_functions(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`net::{}` expects a `String`", ctx.method)),
    };
    match ctx.method {
        "parse_ip" => Ok(answer(
            parse_zoned_ip(text(0)?).map(|(ip, zone)| zoned_address_value(&ip, zone)),
        )),
        "parse_prefix" => Ok(answer(
            parse_prefix(text(0)?).map(|(ip, bits)| prefix_value(&ip, bits)),
        )),
        "contains" => {
            let (Some(Value::Struct(prefix)), Some(Value::Struct(address))) =
                (args.first(), args.get(1))
            else {
                return Err("`net::contains` expects `IpPrefix` and `IpAddress`".into());
            };
            Ok(Value::Bool(contains(prefix, address)))
        }
        other => Err(format!("unknown function `net::{other}`")),
    }
}

fn answer(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(value) => make_ok_result(value),
        Err(message) => std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID),
    }
}

pub(crate) fn parse_ip(text: &str) -> Result<IpAddr, String> {
    text.parse::<IpAddr>().map_err(|_| {
        format!("`{text}` is not an IP address, such as `192.168.1.20` or `2001:db8::1`")
    })
}

/// An address that may name the interface it is for after `%`, which only
/// an IPv6 address does (`fe80::1%eth0`).
fn parse_zoned_ip(text: &str) -> Result<(IpAddr, Option<&str>), String> {
    let Some((address, zone)) = text.split_once('%') else {
        return parse_ip(text).map(|ip| (ip, None));
    };
    match parse_ip(address)? {
        IpAddr::V6(_) if !zone.is_empty() && !zone.contains('%') => {
            parse_ip(address).map(|ip| (ip, Some(zone)))
        }
        IpAddr::V6(_) => Err(format!(
            "`{text}` has no zone after `%`; a zone names an interface, such as `fe80::1%eth0`"
        )),
        IpAddr::V4(_) => Err(format!(
            "`{text}` gives an IPv4 address a zone; only an IPv6 address has one, such as `fe80::1%eth0`"
        )),
    }
}

fn parse_prefix(text: &str) -> Result<(IpAddr, u8), String> {
    let Some((address, bits)) = text.split_once('/') else {
        return Err(format!(
            "`{text}` is not a prefix: an address, `/` and its number of bits, such as `10.1.0.0/16`"
        ));
    };
    let ip = parse_ip(address)?;
    let most: u8 = if ip.is_ipv4() { 32 } else { 128 };
    let version = if ip.is_ipv4() { "IPv4" } else { "IPv6" };
    let bits: u8 = match bits.parse::<u8>() {
        Ok(bits) if bits <= most => bits,
        _ => {
            return Err(format!(
                "`{text}` has {bits} prefix bits; an {version} prefix has 0 to {most}"
            ));
        }
    };
    Ok((masked(ip, bits), bits))
}

/// `ip` with every bit after the first `bits` cleared.
fn masked(ip: IpAddr, bits: u8) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(bits)).unwrap_or(0);
            IpAddr::V4(Ipv4Addr::from(u32::from(v4) & mask))
        }
        IpAddr::V6(v6) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(bits)).unwrap_or(0);
            IpAddr::V6(Ipv6Addr::from(u128::from(v6) & mask))
        }
    }
}

fn contains(prefix: &StructVal, address: &StructVal) -> bool {
    let bytes = |s: &StructVal| match field(s, "bytes") {
        Some(Value::Bytes(bytes)) => Some(bytes.to_vec()),
        _ => None,
    };
    let (Some(Value::Struct(network)), Some(Value::Int(bits))) =
        (field(prefix, "address"), field(prefix, "bits"))
    else {
        return false;
    };
    let (Some(network), Some(address)) = (bytes(network), bytes(address)) else {
        return false;
    };
    let (Some(network), Some(address), Ok(bits)) = (
        ip_of_bytes(&network),
        ip_of_bytes(&address),
        u8::try_from(*bits),
    ) else {
        return false;
    };
    network.is_ipv4() == address.is_ipv4() && masked(address, bits) == masked(network, bits)
}

fn ip_of_bytes(bytes: &[u8]) -> Option<IpAddr> {
    match bytes.len() {
        4 => <[u8; 4]>::try_from(bytes).ok().map(IpAddr::from),
        16 => <[u8; 16]>::try_from(bytes).ok().map(IpAddr::from),
        _ => None,
    }
}

fn field<'a>(s: &'a StructVal, name: &str) -> Option<&'a Value> {
    s.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

pub(crate) fn address_value(ip: &IpAddr) -> Value {
    zoned_address_value(ip, None)
}

fn zoned_address_value(ip: &IpAddr, zone: Option<&str>) -> Value {
    let (version, bytes, is_private, is_link_local) = match ip {
        IpAddr::V4(v4) => (4, v4.octets().to_vec(), v4.is_private(), v4.is_link_local()),
        IpAddr::V6(v6) => (
            6,
            v6.octets().to_vec(),
            v6.is_unique_local(),
            v6.is_unicast_link_local(),
        ),
    };
    Value::Struct(Arc::new(StructVal {
        name: "IpAddress".to_string(),
        fields: vec![
            (
                "text".to_string(),
                Value::String(Arc::new(match zone {
                    Some(zone) => format!("{ip}%{zone}"),
                    None => ip.to_string(),
                })),
            ),
            ("version".to_string(), Value::Int(version)),
            ("bytes".to_string(), Value::Bytes(Arc::new(bytes))),
            (
                "zone".to_string(),
                Value::Option(zone.map(|zone| Box::new(Value::String(Arc::new(zone.to_string()))))),
            ),
            ("is_loopback".to_string(), Value::Bool(ip.is_loopback())),
            ("is_private".to_string(), Value::Bool(is_private)),
            ("is_link_local".to_string(), Value::Bool(is_link_local)),
            ("is_multicast".to_string(), Value::Bool(ip.is_multicast())),
            (
                "is_unspecified".to_string(),
                Value::Bool(ip.is_unspecified()),
            ),
        ],
    }))
}

fn prefix_value(ip: &IpAddr, bits: u8) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "IpPrefix".to_string(),
        fields: vec![
            (
                "text".to_string(),
                Value::String(Arc::new(format!("{ip}/{bits}"))),
            ),
            ("address".to_string(), address_value(ip)),
            ("bits".to_string(), Value::Int(i64::from(bits))),
        ],
    }))
}

/// An open TCP connection: the socket, and the TLS session over it when
/// there is one. A plain connection is read and written through clones of
/// the socket, so a slow read does not hold up a write.
struct Open {
    socket: TcpStream,
    tls: Option<Mutex<Session>>,
}

enum Session {
    Client(rustls::ClientConnection),
    Server(rustls::ServerConnection),
}

trait Duplex: Read + Write {}

impl<T: Read + Write> Duplex for T {}

impl Open {
    /// What `work` does with the stream of the connection: the socket, or
    /// the TLS session over a clone of it.
    fn with_stream<T>(
        &self,
        work: impl FnOnce(&mut dyn Duplex) -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        let mut socket = self.socket.try_clone()?;
        match &self.tls {
            None => work(&mut socket),
            Some(session) => match &mut *lock(session) {
                Session::Client(session) => work(&mut rustls::Stream::new(session, &mut socket)),
                Session::Server(session) => work(&mut rustls::Stream::new(session, &mut socket)),
            },
        }
    }

    fn close(&self) {
        if let Some(session) = &self.tls
            && let Ok(mut session) = session.try_lock()
        {
            let mut socket = &self.socket;
            match &mut *session {
                Session::Client(session) => {
                    session.send_close_notify();
                    let _ = session.write_tls(&mut socket);
                }
                Session::Server(session) => {
                    session.send_close_notify();
                    let _ = session.write_tls(&mut socket);
                }
            }
        }
        let _ = self.socket.shutdown(std::net::Shutdown::Both);
    }
}

/// A TCP listener of `Net.listen`; it is non-blocking, so a server can
/// look for a stop between connections. One task of a server waits on it
/// at a time; the others wait for `waiting`, which costs nothing.
struct Listening {
    socket: TcpListener,
    tls: Option<Arc<rustls::ServerConfig>>,
    waiting: Mutex<()>,
}

/// The open connections, listeners and UDP sockets, by id.
static CONNECTIONS: Mutex<BTreeMap<i64, Arc<Open>>> = Mutex::new(BTreeMap::new());
static LISTENERS: Mutex<BTreeMap<i64, Arc<Listening>>> = Mutex::new(BTreeMap::new());
static SOCKETS: Mutex<BTreeMap<i64, Arc<UdpSocket>>> = Mutex::new(BTreeMap::new());

static NEXT_ID: AtomicI64 = AtomicI64::new(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// How long a server waits for a connection or a datagram before it looks
/// again whether it was told to stop.
const SERVER_POLL: Duration = Duration::from_millis(200);

/// How long a server waits for a client to finish its TLS handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Whether Ctrl-C or SIGTERM came while a server ran; servers then stop
/// taking work, and later ones return at once.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// How many `serve_tcp` and `serve_udp` calls are running.
static SERVING: AtomicUsize = AtomicUsize::new(0);

static WATCHING: std::sync::Once = std::sync::Once::new();

/// Starts listening for Ctrl-C and SIGTERM, once, and returns when the
/// handlers are in place. The first signal while a server runs stops the
/// servers; one when none runs, or a second one, ends the program as the
/// signal would have without the handlers.
fn watch_for_stop() {
    WATCHING.call_once(|| {
        let (ready, listening) = std::sync::mpsc::channel::<()>();
        let watcher = std::thread::Builder::new()
            .name("rsc-net-stop".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                runtime.block_on(async move {
                    #[cfg(unix)]
                    {
                        use tokio::signal::unix::{SignalKind, signal};
                        let (Ok(mut interrupt), Ok(mut terminate)) = (
                            signal(SignalKind::interrupt()),
                            signal(SignalKind::terminate()),
                        ) else {
                            return;
                        };
                        let _ = ready.send(());
                        loop {
                            let code = tokio::select! {
                                _ = interrupt.recv() => 130,
                                _ = terminate.recv() => 143,
                            };
                            stop_or_exit(code);
                        }
                    }
                    #[cfg(not(unix))]
                    {
                        let _ = ready.send(());
                        loop {
                            if tokio::signal::ctrl_c().await.is_err() {
                                return;
                            }
                            stop_or_exit(130);
                        }
                    }
                });
            });
        if watcher.is_ok() {
            let _ = listening.recv_timeout(Duration::from_secs(5));
        }
    });
}

/// Stops the running servers on the first signal; ends the program with
/// `code` when none runs or they were told already.
fn stop_or_exit(code: i32) {
    if SERVING.load(Ordering::SeqCst) == 0 || STOPPED.swap(true, Ordering::SeqCst) {
        std::process::exit(code);
    }
}

/// Builds the host capability handler for `Net`.
pub fn make_net_handler() -> HostCapabilityHandler {
    Arc::new(handle_net)
}

fn handle_net(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let method = ctx.method;
    let text = |at: usize| match args.get(at) {
        Some(Value::String(text)) => Ok(text.as_str()),
        _ => Err(format!("`Net.{method}` expects a `String`")),
    };
    let millis = |at: usize, default: u64| match args.get(at) {
        Some(Value::Int(ms)) => Duration::from_millis(u64::try_from(*ms).unwrap_or(default)),
        _ => Duration::from_millis(default),
    };
    let id = |at: usize, kind: &str| match args.get(at) {
        Some(Value::Struct(handle)) => match field(handle, "id") {
            Some(Value::Int(id)) => Ok(*id),
            _ => Err(format!("`Net.{method}` expects a `{kind}`")),
        },
        _ => Err(format!("`Net.{method}` expects a `{kind}`")),
    };
    let bytes = |at: usize| match args.get(at) {
        Some(Value::Bytes(data)) => Ok(data.as_slice()),
        _ => Err(format!("`Net.{method}` expects `data: Bytes`")),
    };
    let option = |at: usize| match args.get(at) {
        Some(Value::Option(Some(value))) => Some(value.as_ref()),
        _ => None,
    };
    match method {
        "lookup" => Ok(lookup(text(0)?)),
        "lookup_mail" => Ok(dns::mail(text(0)?)),
        "lookup_text" => Ok(dns::text(text(0)?)),
        "lookup_service" => Ok(dns::service(text(0)?, text(1)?, text(2)?)),
        "lookup_canonical" => Ok(dns::canonical(text(0)?)),
        "lookup_name_servers" => Ok(dns::name_servers(text(0)?)),
        "lookup_names" => match args.first() {
            Some(Value::Struct(address)) => Ok(dns::names(address)),
            _ => Err("`Net.lookup_names` expects an `IpAddress`".into()),
        },
        "connect" => Ok(connect(text(0)?, millis(1, 30_000), option(2))),
        "write" => {
            let (id, data) = (id(0, "Connection")?, bytes(1)?);
            Ok(with_connection(id, |open| {
                open.socket.set_write_timeout(Some(millis(2, 30_000)))?;
                open.with_stream(|stream| {
                    stream.write_all(data)?;
                    stream.flush()
                })?;
                Ok(Value::Unit)
            }))
        }
        "read" => {
            let id = id(0, "Connection")?;
            let max = match args.get(1) {
                Some(Value::Int(max)) => usize::try_from(*max).unwrap_or(1).max(1),
                _ => 65_536,
            };
            Ok(with_connection(id, |open| {
                open.socket.set_read_timeout(Some(millis(2, 30_000)))?;
                let mut buf = vec![0u8; max];
                let n = open.with_stream(|stream| match stream.read(&mut buf) {
                    // A peer that closes without ending TLS has still closed.
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(0),
                    read => read,
                })?;
                buf.truncate(n);
                Ok(Value::Bytes(Arc::new(buf)))
            }))
        }
        "close" => {
            close_connection(id(0, "Connection")?);
            Ok(Value::Unit)
        }
        "listen" => Ok(listen(text(0)?, option(1))),
        "close_listener" => {
            lock(&LISTENERS).remove(&id(0, "Listener")?);
            Ok(Value::Unit)
        }
        "exchange_datagram" => Ok(exchange_datagram(text(0)?, bytes(1)?, millis(2, 5_000))),
        "bind" => Ok(bind(text(0)?)),
        "send_datagram" => {
            let (id, to, data) = (id(0, "DatagramSocket")?, text(1)?, bytes(2)?);
            Ok(with_socket(id, |socket| {
                let target = to.to_socket_addrs()?.next().ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::NotFound, "no address")
                })?;
                socket.send_to(data, target)?;
                Ok(Value::Unit)
            }))
        }
        "receive_datagram" => {
            let id = id(0, "DatagramSocket")?;
            let timeout = millis(1, 5_000);
            Ok(with_socket(id, |socket| {
                socket.set_read_timeout(Some(timeout))?;
                let mut buf = vec![0u8; 65_536];
                match socket.recv_from(&mut buf) {
                    Ok((n, from)) => {
                        buf.truncate(n);
                        Ok(Value::Option(Some(Box::new(datagram_value(from, buf)))))
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                    {
                        Ok(Value::Option(None))
                    }
                    Err(e) => Err(e),
                }
            }))
        }
        "close_socket" => {
            lock(&SOCKETS).remove(&id(0, "DatagramSocket")?);
            Ok(Value::Unit)
        }
        // The steps of `serve_tcp` and `serve_udp`, which the VM runs.
        "start_serving" => Ok(start_serving(args.first())),
        "stop_serving" => {
            SERVING.fetch_sub(1, Ordering::SeqCst);
            Ok(Value::Unit)
        }
        "accept" => Ok(accept(id(0, "Listener")?)),
        "receive" => Ok(receive(id(0, "DatagramSocket")?)),
        "handled" => {
            handled(args);
            Ok(Value::Unit)
        }
        other => Err(format!("unknown method `Net.{other}`")),
    }
}

fn close_connection(id: i64) {
    if let Some(open) = lock(&CONNECTIONS).remove(&id) {
        open.close();
    }
}

/// `Ok` of what `work` does with the connection `id`, or the error. The
/// table is held only to find the connection.
fn with_connection(id: i64, work: impl FnOnce(&Open) -> std::io::Result<Value>) -> Value {
    let open = lock(&CONNECTIONS).get(&id).cloned();
    match open {
        None => std_error_result_of_kind(
            format!("connection {id} is not open; it was closed or never opened"),
            rsc_vm::ERROR_KIND_INVALID,
        ),
        Some(open) => match work(&open) {
            Ok(value) => make_ok_result(value),
            Err(e) => io_error(&e),
        },
    }
}

fn with_socket(id: i64, work: impl FnOnce(&UdpSocket) -> std::io::Result<Value>) -> Value {
    let socket = lock(&SOCKETS).get(&id).cloned();
    match socket {
        None => std_error_result_of_kind(
            format!("socket {id} is not open; it was closed or never bound"),
            rsc_vm::ERROR_KIND_INVALID,
        ),
        Some(socket) => match work(&socket) {
            Ok(value) => make_ok_result(value),
            Err(e) => io_error(&e),
        },
    }
}

fn io_error(error: &std::io::Error) -> Value {
    let message = match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "timeout".to_string(),
        _ => error.to_string(),
    };
    std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INTERNAL)
}

fn handle_value(name: &str, id: i64, address: String) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: name.to_string(),
        fields: vec![
            ("id".to_string(), Value::Int(id)),
            ("address".to_string(), Value::String(Arc::new(address))),
        ],
    }))
}

fn datagram_value(from: SocketAddr, data: Vec<u8>) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Datagram".to_string(),
        fields: vec![
            (
                "from".to_string(),
                Value::String(Arc::new(from.to_string())),
            ),
            ("data".to_string(), Value::Bytes(Arc::new(data))),
        ],
    }))
}

fn lookup(host: &str) -> Value {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return make_ok_result(Value::List(Arc::new(vec![address_value(&ip)])));
    }
    match (host, 0).to_socket_addrs() {
        Ok(found) => {
            let mut ips: Vec<IpAddr> = Vec::new();
            for address in found {
                if !ips.contains(&address.ip()) {
                    ips.push(address.ip());
                }
            }
            make_ok_result(Value::List(Arc::new(
                ips.iter().map(address_value).collect(),
            )))
        }
        Err(e) => std_error_result_of_kind(
            format!("`{host}` cannot be resolved: {e}"),
            rsc_vm::ERROR_KIND_NOT_FOUND,
        ),
    }
}

/// The addresses `address` stands for, or the `Invalid` error that it is
/// none to `use_it` (`connect to`, `listen on`).
fn socket_addresses(address: &str, use_it: &str) -> Result<Vec<SocketAddr>, Value> {
    match address.to_socket_addrs() {
        Ok(found) => Ok(found.collect()),
        Err(e) => Err(std_error_result_of_kind(
            format!("`{address}` is not an address to {use_it} (`host:port`): {e}"),
            rsc_vm::ERROR_KIND_INVALID,
        )),
    }
}

/// The host part of `host:port` or `[v6]:port`.
fn host_of(address: &str) -> &str {
    match address
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
    {
        Some((host, _)) => host,
        None => address.rsplit_once(':').map_or(address, |(host, _)| host),
    }
}

fn connect(address: &str, timeout: Duration, tls: Option<&Value>) -> Value {
    let config = match tls {
        None => None,
        Some(tls) => match crate::tls::TlsOptions::from_value(Some(tls)).client_config() {
            Ok(config) => Some(config),
            Err(message) => return std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID),
        },
    };
    let targets = match socket_addresses(address, "connect to") {
        Ok(targets) => targets,
        Err(error) => return error,
    };
    let mut last = None;
    let mut socket = None;
    for target in targets {
        match TcpStream::connect_timeout(&target, timeout) {
            Ok(stream) => {
                socket = Some(stream);
                break;
            }
            Err(e) => last = Some(e),
        }
    }
    let Some(socket) = socket else {
        return match last {
            Some(e) => io_error(&e),
            None => std_error_result_of_kind(
                format!("`{address}` resolves to no address"),
                rsc_vm::ERROR_KIND_NOT_FOUND,
            ),
        };
    };
    let tls = match config {
        None => None,
        Some(config) => match client_handshake(config, address, &socket, timeout) {
            Ok(session) => Some(Mutex::new(Session::Client(session))),
            Err(error) => return error,
        },
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    lock(&CONNECTIONS).insert(id, Arc::new(Open { socket, tls }));
    make_ok_result(handle_value("Connection", id, address.to_string()))
}

fn client_handshake(
    config: Arc<rustls::ClientConfig>,
    address: &str,
    socket: &TcpStream,
    timeout: Duration,
) -> Result<rustls::ClientConnection, Value> {
    let host = host_of(address);
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|_| {
        std_error_result_of_kind(
            format!("`{host}` is no host name or address TLS can check"),
            rsc_vm::ERROR_KIND_INVALID,
        )
    })?;
    let failed = |e: &dyn std::fmt::Display| {
        std_error_result_of_kind(
            format!("TLS with `{address}` failed: {e}"),
            rsc_vm::ERROR_KIND_INTERNAL,
        )
    };
    let mut session = rustls::ClientConnection::new(config, name).map_err(|e| failed(&e))?;
    handshake(&mut session, socket, timeout).map_err(|e| failed(&tls_cause(&e)))?;
    Ok(session)
}

/// Runs the TLS handshake of `session` over `socket` within `timeout`.
fn handshake<S: rustls::SideData>(
    session: &mut rustls::ConnectionCommon<S>,
    socket: &TcpStream,
    timeout: Duration,
) -> std::io::Result<()> {
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    let mut socket = socket;
    while session.is_handshaking() {
        session.complete_io(&mut socket)?;
    }
    Ok(())
}

/// What went wrong in a handshake: the TLS alert or error inside an I/O
/// error, or the I/O error.
fn tls_cause(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "timeout".to_string(),
        _ => error
            .get_ref()
            .map_or_else(|| error.to_string(), ToString::to_string),
    }
}

fn listen(address: &str, tls: Option<&Value>) -> Value {
    let tls = match tls {
        None => None,
        Some(Value::Struct(tls)) => {
            let text = |name: &str| match field(tls, name) {
                Some(Value::String(text)) => text.to_string(),
                _ => String::new(),
            };
            match crate::tls::server_config_of_pem(
                &text("certificate"),
                "certificate",
                &text("key"),
                "key",
            ) {
                Ok(config) => Some(Arc::new(config)),
                Err(message) => {
                    return std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID);
                }
            }
        }
        Some(_) => {
            return std_error_result_of_kind(
                "`Net.listen` expects `tls: ServerTls?`".to_string(),
                rsc_vm::ERROR_KIND_INVALID,
            );
        }
    };
    let targets = match socket_addresses(address, "listen on") {
        Ok(targets) => targets,
        Err(error) => return error,
    };
    let socket = match TcpListener::bind(&targets[..]) {
        Ok(socket) => socket,
        Err(e) => return bind_error(address, &e),
    };
    let bound = match socket
        .set_nonblocking(true)
        .and_then(|()| socket.local_addr())
    {
        Ok(bound) => bound,
        Err(e) => return io_error(&e),
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    lock(&LISTENERS).insert(
        id,
        Arc::new(Listening {
            socket,
            tls,
            waiting: Mutex::new(()),
        }),
    );
    make_ok_result(handle_value("Listener", id, bound.to_string()))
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
    std_error_result_of_kind(format!("cannot hold `{address}`: {error}"), kind)
}

fn bind(address: &str) -> Value {
    let targets = match socket_addresses(address, "bind") {
        Ok(targets) => targets,
        Err(error) => return error,
    };
    let socket = match UdpSocket::bind(&targets[..]) {
        Ok(socket) => socket,
        Err(e) => return bind_error(address, &e),
    };
    let bound = match socket.local_addr() {
        Ok(bound) => bound,
        Err(e) => return io_error(&e),
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    lock(&SOCKETS).insert(id, Arc::new(socket));
    make_ok_result(handle_value("DatagramSocket", id, bound.to_string()))
}

/// `Ok` when the listener or socket a server is to serve is open; from
/// then on Ctrl-C and SIGTERM stop servers.
fn start_serving(endpoint: Option<&Value>) -> Value {
    let Some(Value::Struct(endpoint)) = endpoint else {
        return std_error_result_of_kind(
            "`Net.serve_tcp` expects a `Listener`".to_string(),
            rsc_vm::ERROR_KIND_INVALID,
        );
    };
    let Some(Value::Int(id)) = field(endpoint, "id") else {
        return std_error_result_of_kind(
            format!("`{}` has no id", endpoint.name),
            rsc_vm::ERROR_KIND_INVALID,
        );
    };
    let open = match endpoint.name.as_str() {
        "Listener" => lock(&LISTENERS).contains_key(id),
        _ => lock(&SOCKETS).contains_key(id),
    };
    if !open {
        let what = if endpoint.name == "Listener" {
            "listener"
        } else {
            "socket"
        };
        return std_error_result_of_kind(
            format!("{what} {id} is not open; it was closed or never opened"),
            rsc_vm::ERROR_KIND_INVALID,
        );
    }
    watch_for_stop();
    SERVING.fetch_add(1, Ordering::SeqCst);
    make_ok_result(Value::Unit)
}

/// The next connection of the listener `id` as `Some`, `None` when none
/// came for a while, or `()` once the server is to stop.
fn accept(id: i64) -> Value {
    let Some(listening) = lock(&LISTENERS).get(&id).cloned() else {
        return Value::Unit;
    };
    let waiting = lock(&listening.waiting);
    let started = Instant::now();
    loop {
        if STOPPED.load(Ordering::SeqCst) || !lock(&LISTENERS).contains_key(&id) {
            return Value::Unit;
        }
        match listening.socket.accept() {
            Ok((socket, peer)) => {
                drop(waiting);
                return Value::Option(accepted(&listening, socket, peer));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if started.elapsed() >= SERVER_POLL {
                    return Value::Option(None);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                crate::log::emit(
                    crate::log::Level::Error,
                    &format!("cannot accept a connection: {e}"),
                    &[],
                );
                return Value::Option(None);
            }
        }
    }
}

/// The connection of `socket` from `peer`, after its TLS handshake when the
/// listener answers TLS; `None` when that failed, which is logged.
fn accepted(listening: &Listening, socket: TcpStream, peer: SocketAddr) -> Option<Box<Value>> {
    let address = peer.to_string();
    let tls = match &listening.tls {
        None => None,
        Some(config) => {
            let session = rustls::ServerConnection::new(Arc::clone(config))
                .map_err(|e| std::io::Error::other(e.to_string()))
                .and_then(|mut session| {
                    socket.set_nonblocking(false)?;
                    handshake(&mut session, &socket, HANDSHAKE_TIMEOUT).map(|()| session)
                });
            match session {
                Ok(session) => Some(Mutex::new(Session::Server(session))),
                Err(e) => {
                    crate::log::emit(
                        crate::log::Level::Error,
                        &format!("TLS handshake failed: {}", tls_cause(&e)),
                        &[("address".to_string(), address)],
                    );
                    let _ = socket.shutdown(std::net::Shutdown::Both);
                    return None;
                }
            }
        }
    };
    if socket.set_nonblocking(false).is_err() {
        return None;
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    lock(&CONNECTIONS).insert(id, Arc::new(Open { socket, tls }));
    Some(Box::new(handle_value("Connection", id, address)))
}

/// The next datagram that came to the socket `id` as `Some`, `None` when
/// none came for a while, or `()` once the server is to stop.
fn receive(id: i64) -> Value {
    if STOPPED.load(Ordering::SeqCst) {
        return Value::Unit;
    }
    let Some(socket) = lock(&SOCKETS).get(&id).cloned() else {
        return Value::Unit;
    };
    let mut buf = vec![0u8; 65_536];
    let received = socket
        .set_read_timeout(Some(SERVER_POLL))
        .and_then(|()| socket.recv_from(&mut buf));
    match received {
        Ok((n, from)) => {
            buf.truncate(n);
            Value::Option(Some(Box::new(datagram_value(from, buf))))
        }
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            Value::Option(None)
        }
        Err(e) => {
            crate::log::emit(
                crate::log::Level::Error,
                &format!("cannot receive a datagram: {e}"),
                &[],
            );
            Value::Option(None)
        }
    }
}

/// What a server does once `handle` returned for a connection or a
/// datagram: `[endpoint, item, answer, runtime error]`. The connection is
/// closed and an answer of a datagram sent back; a runtime error or an
/// `Err` is logged.
fn handled(args: &[Value]) {
    let [
        Value::Struct(endpoint),
        Value::Struct(item),
        answer,
        Value::String(runtime_error),
    ] = args
    else {
        return;
    };
    let address = match (field(item, "address"), field(item, "from")) {
        (Some(Value::String(address)), _) | (_, Some(Value::String(address))) => {
            address.to_string()
        }
        _ => String::new(),
    };
    if let Some(Value::Int(id)) = field(item, "id")
        && item.name == "Connection"
    {
        close_connection(*id);
    }
    let fields = [("address".to_string(), address.clone())];
    if !runtime_error.is_empty() {
        crate::log::emit(
            crate::log::Level::Error,
            &format!("runtime error: {runtime_error}"),
            &fields,
        );
        return;
    }
    match answer {
        Value::Result { is_ok: false, val } => crate::log::emit(
            crate::log::Level::Error,
            &rsc_vm::error_chain_text(val).unwrap_or_else(|| val.to_string()),
            &fields,
        ),
        Value::Option(Some(reply)) => {
            let (Some(Value::Int(id)), Value::Bytes(reply)) =
                (field(endpoint, "id"), reply.as_ref())
            else {
                return;
            };
            let socket = lock(&SOCKETS).get(id).cloned();
            if let Some(socket) = socket
                && let Err(e) = socket.send_to(reply, address.as_str())
            {
                crate::log::emit(
                    crate::log::Level::Error,
                    &format!("cannot answer a datagram: {e}"),
                    &fields,
                );
            }
        }
        _ => {}
    }
}

fn exchange_datagram(address: &str, data: &[u8], timeout: Duration) -> Value {
    let exchanged = (|| {
        let target = address
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no address"))?;
        let local = if target.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = UdpSocket::bind(local)?;
        socket.set_read_timeout(Some(timeout))?;
        socket.connect(target)?;
        socket.send(data)?;
        let mut buf = vec![0u8; 65_536];
        let n = socket.recv(&mut buf)?;
        buf.truncate(n);
        Ok::<_, std::io::Error>(buf)
    })();
    match exchanged {
        Ok(answer) => make_ok_result(Value::Bytes(Arc::new(answer))),
        Err(e) => io_error(&e),
    }
}

/// The DNS records of a name other than its addresses, asked of the name
/// servers the system is set up with.
mod dns {
    use std::net::IpAddr;
    use std::sync::{Arc, OnceLock};

    use hickory_resolver::TokioResolver;
    use hickory_resolver::net::NetError;
    use hickory_resolver::proto::rr::{RData, RecordType};
    use rsc_vm::{StructVal, Value};

    use crate::{make_ok_result, std_error_result_of_kind};

    /// The resolver and the runtime its lookups run on, made once.
    fn resolver() -> Result<&'static (tokio::runtime::Runtime, TokioResolver), String> {
        static RESOLVER: OnceLock<Result<(tokio::runtime::Runtime, TokioResolver), String>> =
            OnceLock::new();
        RESOLVER
            .get_or_init(|| {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .build()
                    .map_err(|e| format!("DNS cannot be set up: {e}"))?;
                let resolver = {
                    let _entered = runtime.enter();
                    TokioResolver::builder_tokio()
                        .and_then(|builder| builder.build())
                        .map_err(|e| format!("the system's DNS setup cannot be read: {e}"))?
                };
                Ok((runtime, resolver))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// The records of `record_type` for `name`, in the order they came,
    /// each turned into a value by `answer`; a name without any is
    /// `NotFound`. The lookup runs on a thread of its own, so a caller
    /// inside another runtime does not block it.
    fn records(
        name: &str,
        record_type: RecordType,
        answer: impl Fn(&RData) -> Option<Value>,
    ) -> Value {
        let (runtime, resolver) = match resolver() {
            Ok(resolver) => resolver,
            Err(message) => {
                return std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INTERNAL);
            }
        };
        let query = name.to_string();
        let found = std::thread::scope(|scope| {
            scope
                .spawn(|| runtime.block_on(resolver.lookup(query.as_str(), record_type)))
                .join()
        });
        match found {
            Ok(Ok(lookup)) => make_ok_result(Value::List(Arc::new(
                lookup
                    .answers()
                    .iter()
                    .filter_map(|record| answer(&record.data))
                    .collect(),
            ))),
            Ok(Err(error)) => lookup_error(name, record_type, &error),
            Err(_) => std_error_result_of_kind(
                format!("the lookup of `{name}` stopped"),
                rsc_vm::ERROR_KIND_INTERNAL,
            ),
        }
    }

    fn lookup_error(name: &str, record_type: RecordType, error: &NetError) -> Value {
        if error.is_no_records_found() || error.is_nx_domain() {
            std_error_result_of_kind(
                format!("`{name}` has no {record_type} records"),
                rsc_vm::ERROR_KIND_NOT_FOUND,
            )
        } else {
            std_error_result_of_kind(
                format!("the {record_type} lookup of `{name}` failed: {error}"),
                rsc_vm::ERROR_KIND_INTERNAL,
            )
        }
    }

    /// A name as text without the root dot DNS ends it with.
    fn name_text(name: &hickory_resolver::proto::rr::Name) -> Value {
        let text = name.to_utf8();
        Value::String(Arc::new(
            text.strip_suffix('.').unwrap_or(&text).to_string(),
        ))
    }

    fn record(name: &str, fields: Vec<(&str, Value)>) -> Value {
        Value::Struct(Arc::new(StructVal {
            name: name.to_string(),
            fields: fields
                .into_iter()
                .map(|(field, value)| (field.to_string(), value))
                .collect(),
        }))
    }

    /// Sorts the list in a found result by `key`.
    fn sorted_by(found: Value, key: impl Fn(&Value) -> (i64, i64)) -> Value {
        match found {
            Value::Result { is_ok: true, val } => match *val {
                Value::List(items) => {
                    let mut items = items.as_ref().clone();
                    items.sort_by_key(|item| key(item));
                    make_ok_result(Value::List(Arc::new(items)))
                }
                other => make_ok_result(other),
            },
            other => other,
        }
    }

    fn int_field(value: &Value, name: &str) -> i64 {
        match value {
            Value::Struct(s) => match super::field(s, name) {
                Some(Value::Int(n)) => *n,
                _ => 0,
            },
            _ => 0,
        }
    }

    pub(super) fn mail(domain: &str) -> Value {
        let found = records(domain, RecordType::MX, |data| match data {
            RData::MX(mx) => Some(record(
                "MailServer",
                vec![
                    ("host", name_text(&mx.exchange)),
                    ("preference", Value::Int(i64::from(mx.preference))),
                ],
            )),
            _ => None,
        });
        sorted_by(found, |server| (int_field(server, "preference"), 0))
    }

    pub(super) fn text(domain: &str) -> Value {
        records(domain, RecordType::TXT, |data| match data {
            RData::TXT(txt) => Some(Value::String(Arc::new(
                txt.txt_data
                    .iter()
                    .map(|part| String::from_utf8_lossy(part))
                    .collect::<String>(),
            ))),
            _ => None,
        })
    }

    pub(super) fn service(service: &str, protocol: &str, domain: &str) -> Value {
        let name = format!("_{service}._{protocol}.{domain}");
        let found = records(&name, RecordType::SRV, |data| match data {
            RData::SRV(srv) => Some(record(
                "ServiceServer",
                vec![
                    ("host", name_text(&srv.target)),
                    ("port", Value::Int(i64::from(srv.port))),
                    ("priority", Value::Int(i64::from(srv.priority))),
                    ("weight", Value::Int(i64::from(srv.weight))),
                ],
            )),
            _ => None,
        });
        sorted_by(found, |server| {
            (int_field(server, "priority"), -int_field(server, "weight"))
        })
    }

    pub(super) fn canonical(host: &str) -> Value {
        let found = records(host, RecordType::CNAME, |data| match data {
            RData::CNAME(alias) => Some(name_text(&alias.0)),
            _ => None,
        });
        match found {
            Value::Result { is_ok: true, val } => match *val {
                Value::List(names) => make_ok_result(
                    names
                        .last()
                        .cloned()
                        .unwrap_or_else(|| Value::String(Arc::new(host.to_string()))),
                ),
                other => make_ok_result(other),
            },
            // A name that is no alias is its own canonical name.
            Value::Result {
                is_ok: false,
                ref val,
            } if super::kind_of(val) == Some(rsc_vm::ERROR_KIND_NOT_FOUND) => {
                match super::lookup(host) {
                    Value::Result { is_ok: true, .. } => {
                        make_ok_result(Value::String(Arc::new(host.to_string())))
                    }
                    _ => found,
                }
            }
            other => other,
        }
    }

    pub(super) fn name_servers(domain: &str) -> Value {
        records(domain, RecordType::NS, |data| match data {
            RData::NS(server) => Some(name_text(&server.0)),
            _ => None,
        })
    }

    pub(super) fn names(address: &StructVal) -> Value {
        let ip = match super::field(address, "bytes") {
            Some(Value::Bytes(bytes)) => super::ip_of_bytes(bytes),
            _ => None,
        };
        let Some(ip) = ip else {
            return std_error_result_of_kind(
                "`Net.lookup_names` expects an `IpAddress` from `net::parse_ip`".to_string(),
                rsc_vm::ERROR_KIND_INVALID,
            );
        };
        let name = hickory_resolver::proto::rr::Name::from(ip).to_utf8();
        let found = records(&name, RecordType::PTR, |data| match data {
            RData::PTR(target) => Some(name_text(&target.0)),
            _ => None,
        });
        match found {
            Value::Result {
                is_ok: false,
                ref val,
            } if super::kind_of(val) == Some(rsc_vm::ERROR_KIND_NOT_FOUND) => {
                std_error_result_of_kind(
                    format!("{} has no name", IpAddr::to_string(&ip)),
                    rsc_vm::ERROR_KIND_NOT_FOUND,
                )
            }
            other => other,
        }
    }
}

/// The kind of a std `Error` value, by its variant name.
fn kind_of(error: &Value) -> Option<&'static str> {
    let Value::Struct(error) = error else {
        return None;
    };
    match field(error, "kind") {
        Some(Value::Enum(kind)) => [
            rsc_vm::ERROR_KIND_INVALID,
            rsc_vm::ERROR_KIND_NOT_FOUND,
            rsc_vm::ERROR_KIND_CONFLICT,
            rsc_vm::ERROR_KIND_INTERNAL,
        ]
        .into_iter()
        .find(|name| kind.variant == *name),
        _ => None,
    }
}
