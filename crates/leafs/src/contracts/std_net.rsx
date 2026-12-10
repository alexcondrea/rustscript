pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
}

// An IP address as `net::parse_ip` reads it: `version` is 4 or 6, `bytes`
// its 4 or 16 bytes and `text` the short way to write it (`2001:db8::1`).
// `is_private` is `10/8`, `172.16/12`, `192.168/16` or `fc00::/7`.
pub struct IpAddress {
    pub text: String,
    pub version: Int,
    pub bytes: Bytes,
    pub is_loopback: Bool,
    pub is_private: Bool,
    pub is_link_local: Bool,
    pub is_multicast: Bool,
    pub is_unspecified: Bool,
}

// A network such as `10.1.0.0/16`: `address` keeps only its first `bits`
// bits.
pub struct IpPrefix {
    pub text: String,
    pub address: IpAddress,
    pub bits: Int,
}

pub fn parse_ip(text: String) -> Result<IpAddress, Error>
pub fn parse_prefix(text: String) -> Result<IpPrefix, Error>
// Whether `address` is in the network `prefix`; an address of the other
// version never is.
pub fn contains(prefix: IpPrefix, address: IpAddress) -> Bool
