pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
}

// An IP address as `net::parse_ip` reads it: `version` is 4 or 6, `bytes`
// its 4 or 16 bytes and `text` the short way to write it (`2001:db8::1`).
// `zone` is the interface an IPv6 address is written for (`eth0` of
// `fe80::1%eth0`); `text` keeps it. `is_private` is `10/8`, `172.16/12`,
// `192.168/16` or `fc00::/7`.
pub struct IpAddress {
    pub text: String,
    pub version: Int,
    pub bytes: Bytes,
    pub zone: String? = None,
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

// A TCP connection that `Net.connect` opened; `id` names it to `write`,
// `read` and `close`, and `address` is the address it was opened to.
pub struct Connection {
    pub id: Int,
    pub address: String,
}

pub capability Net {
    // The addresses `host` stands for, as the system resolves names; an
    // address written as text gives itself. A name nobody knows is `NotFound`.
    fn lookup(host: String) -> Result<List<IpAddress>, Error>
    // A TCP connection to `address` (`host:port`, `[::1]:25`). It stays open
    // until `close`.
    fn connect(address: String, timeout_ms: Int = 30000) -> Result<Connection, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // Sends all of `data`.
    fn write(connection: Connection, data: Bytes, timeout_ms: Int = 30000) -> Result<(), Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // What has come, at most `max` bytes, waiting up to `timeout_ms` for the
    // first; empty once the other side has closed the connection.
    fn read(connection: Connection, max: Int = 65536, timeout_ms: Int = 30000) -> Result<Bytes, Error>
        requires max > 0 else "max is the most bytes to read, 1 or more"
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    fn close(connection: Connection)
    // Sends `data` as one UDP datagram to `address` and answers with the
    // first datagram that comes back within `timeout_ms`.
    fn exchange_datagram(address: String, data: Bytes, timeout_ms: Int = 5000) -> Result<Bytes, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
}
