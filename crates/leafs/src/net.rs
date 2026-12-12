//! `std/net`: IP addresses and prefixes, pure, and the `Net` capability:
//! name lookups, TCP connections and UDP exchanges.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

/// The open connections of `Net.connect`, by id.
static CONNECTIONS: Mutex<BTreeMap<i64, TcpStream>> = Mutex::new(BTreeMap::new());

static NEXT_ID: AtomicI64 = AtomicI64::new(1);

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
    let connection = || match args.first() {
        Some(Value::Struct(connection)) => match field(connection, "id") {
            Some(Value::Int(id)) => Ok(*id),
            _ => Err(format!("`Net.{method}` expects a `Connection`")),
        },
        _ => Err(format!("`Net.{method}` expects a `Connection`")),
    };
    let bytes = |at: usize| match args.get(at) {
        Some(Value::Bytes(data)) => Ok(data.as_slice()),
        _ => Err(format!("`Net.{method}` expects `data: Bytes`")),
    };
    match method {
        "lookup" => Ok(lookup(text(0)?)),
        "connect" => Ok(connect(text(0)?, millis(1, 30_000))),
        "write" => {
            let (id, data) = (connection()?, bytes(1)?);
            Ok(with_connection(id, |stream| {
                stream.set_write_timeout(Some(millis(2, 30_000)))?;
                stream.write_all(data)?;
                Ok(Value::Unit)
            }))
        }
        "read" => {
            let id = connection()?;
            let max = match args.get(1) {
                Some(Value::Int(max)) => usize::try_from(*max).unwrap_or(1).max(1),
                _ => 65_536,
            };
            Ok(with_connection(id, |stream| {
                stream.set_read_timeout(Some(millis(2, 30_000)))?;
                let mut buf = vec![0u8; max];
                let n = stream.read(&mut buf)?;
                buf.truncate(n);
                Ok(Value::Bytes(Arc::new(buf)))
            }))
        }
        "close" => {
            let id = connection()?;
            if let Some(stream) = connections().remove(&id) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
            Ok(Value::Unit)
        }
        "exchange_datagram" => Ok(exchange_datagram(text(0)?, bytes(1)?, millis(2, 5_000))),
        other => Err(format!("unknown method `Net.{other}`")),
    }
}

fn connections() -> std::sync::MutexGuard<'static, BTreeMap<i64, TcpStream>> {
    CONNECTIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `Ok` of what `work` does with the connection `id`, or the error. The
/// stream is a clone, so a slow read does not hold the table.
fn with_connection(id: i64, work: impl FnOnce(&mut TcpStream) -> std::io::Result<Value>) -> Value {
    let stream = connections().get(&id).map(TcpStream::try_clone);
    match stream {
        None => std_error_result_of_kind(
            format!("connection {id} is not open; it was closed or never opened"),
            rsc_vm::ERROR_KIND_INVALID,
        ),
        Some(Err(e)) => io_error(&e),
        Some(Ok(mut stream)) => match work(&mut stream) {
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

fn connect(address: &str, timeout: Duration) -> Value {
    let targets = match address.to_socket_addrs() {
        Ok(targets) => targets.collect::<Vec<_>>(),
        Err(e) => {
            return std_error_result_of_kind(
                format!("`{address}` is not an address to connect to (`host:port`): {e}"),
                rsc_vm::ERROR_KIND_INVALID,
            );
        }
    };
    let mut last = None;
    for target in targets {
        match TcpStream::connect_timeout(&target, timeout) {
            Ok(stream) => {
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                connections().insert(id, stream);
                return make_ok_result(Value::Struct(Arc::new(StructVal {
                    name: "Connection".to_string(),
                    fields: vec![
                        ("id".to_string(), Value::Int(id)),
                        (
                            "address".to_string(),
                            Value::String(Arc::new(address.to_string())),
                        ),
                    ],
                })));
            }
            Err(e) => last = Some(e),
        }
    }
    match last {
        Some(e) => io_error(&e),
        None => std_error_result_of_kind(
            format!("`{address}` resolves to no address"),
            rsc_vm::ERROR_KIND_NOT_FOUND,
        ),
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
