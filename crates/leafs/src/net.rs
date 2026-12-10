//! `std/net`: IP addresses and prefixes, pure.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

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
        "parse_ip" => Ok(answer(parse_ip(text(0)?).map(|ip| address_value(&ip)))),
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
            ("text".to_string(), Value::String(Arc::new(ip.to_string()))),
            ("version".to_string(), Value::Int(version)),
            ("bytes".to_string(), Value::Bytes(Arc::new(bytes))),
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
