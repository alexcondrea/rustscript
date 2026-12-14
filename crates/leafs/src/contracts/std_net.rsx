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

// The oldest TLS version a client takes.
pub enum TlsVersion {
    Tls12,
    Tls13,
}

// How `Http.send`, `Net.connect` and `Mail.send` check the server they
// connect to over TLS. Certificates and the key are PEM text.
// `root_certificates` are trusted in place of the built-in roots when
// given; `client_certificate` with `client_key` proves the client to a
// server that asks; a server that offers no TLS version from `min_version`
// up is refused; `insecure_accept_any_certificate` checks nothing, for a
// test server only.
pub struct Tls {
    pub root_certificates: String = "",
    pub client_certificate: String = "",
    pub client_key: String = "",
    pub insecure_accept_any_certificate: Bool = false,
    pub min_version: TlsVersion = TlsVersion::Tls12,
}

// The certificate chain and private key, PEM text, a listener answers TLS
// with.
pub struct ServerTls {
    pub certificate: String,
    pub key: String,
}

// A TCP connection that `Net.connect` opened or a server accepted; `id`
// names it to `write`, `read` and `close`, and `address` is the address of
// the other side.
pub struct Connection {
    pub id: Int,
    pub address: String,
}

// A TCP address `Net.listen` holds; `address` is where it listens, with the
// port the system chose for port 0.
pub struct Listener {
    pub id: Int,
    pub address: String,
}

// A UDP address `Net.bind` holds; `address` is where it receives, with the
// port the system chose for port 0.
pub struct DatagramSocket {
    pub id: Int,
    pub address: String,
}

// A UDP datagram that came in: who sent it and what it holds.
pub struct Datagram {
    pub from: String,
    pub data: Bytes,
}

// A mail server of a domain; the lowest `preference` is tried first.
pub struct MailServer {
    pub host: String,
    pub preference: Int,
}

// A server of a service, as an SRV record names it.
pub struct ServiceServer {
    pub host: String,
    pub port: Int,
    pub priority: Int,
    pub weight: Int,
}

pub capability Net {
    // The addresses `host` stands for, as the system resolves names; an
    // address written as text gives itself. A name nobody knows is `NotFound`.
    fn lookup(host: String) -> Result<List<IpAddress>, Error>
    // The mail servers of `domain`, lowest preference first.
    fn lookup_mail(domain: String) -> Result<List<MailServer>, Error>
    // The TXT records of `domain`, each one text.
    fn lookup_text(domain: String) -> Result<List<String>, Error>
    // The servers of `service` over `protocol` for `domain`
    // (`_xmpp-server._tcp.example.com` for `"xmpp-server", "tcp"`), in the
    // order of priority and then weight.
    fn lookup_service(service: String, protocol: String, domain: String) -> Result<List<ServiceServer>, Error>
    // The name `host` is an alias of, or `host` itself when it is none.
    fn lookup_canonical(host: String) -> Result<String, Error>
    // The name servers of `domain`.
    fn lookup_name_servers(domain: String) -> Result<List<String>, Error>
    // The names an address stands for, its reverse (PTR) records.
    fn lookup_names(address: IpAddress) -> Result<List<String>, Error>
    // A TCP connection to `address` (`host:port`, `[::1]:25`), over TLS when
    // `tls` is given, checked against the host of `address`. It stays open
    // until `close`.
    fn connect(address: String, timeout_ms: Int = 30000, tls: Tls? = None) -> Result<Connection, Error>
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
    // Listens for TCP connections on `address` (`127.0.0.1:0` for a port the
    // system chooses), answering TLS when `tls` is given. An address in use
    // or not of this machine is an `Err`.
    fn listen(address: String, tls: ServerTls? = None) -> Result<Listener, Error>
    // Runs `handle` for every connection `listener` accepts, at most `limit`
    // at once, and closes the connection when `handle` returns. An `Err` of
    // `handle` is logged and the server goes on. Returns on Ctrl-C or
    // SIGTERM, or once `close_listener` closed the listener, after the
    // connections being handled are done.
    fn serve_tcp(listener: Listener, handle: fn(Connection) -> Result<(), Error>, limit: Int = 64) -> Result<(), Error>
        requires limit > 0 else "limit is the most connections handled at once, 1 or more"
    fn close_listener(listener: Listener)
    // Sends `data` as one UDP datagram to `address` and answers with the
    // first datagram that comes back within `timeout_ms`.
    fn exchange_datagram(address: String, data: Bytes, timeout_ms: Int = 5000) -> Result<Bytes, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // A UDP socket on `address` (`0.0.0.0:0` for any port) that sends and
    // receives datagrams until `close_socket`.
    fn bind(address: String) -> Result<DatagramSocket, Error>
    // Sends `data` as one datagram from `socket` to `address`.
    fn send_datagram(socket: DatagramSocket, address: String, data: Bytes) -> Result<(), Error>
    // The next datagram that comes to `socket`, or `None` when none comes
    // within `timeout_ms`.
    fn receive_datagram(socket: DatagramSocket, timeout_ms: Int = 5000) -> Result<Datagram?, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // Runs `handle` for every datagram that comes to `socket`, at most
    // `limit` at once, and sends what it answers back to the sender; `None`
    // sends nothing. Returns on Ctrl-C or SIGTERM, or once `close_socket`
    // closed the socket.
    fn serve_udp(socket: DatagramSocket, handle: fn(Datagram) -> Bytes?, limit: Int = 64) -> Result<(), Error>
        requires limit > 0 else "limit is the most datagrams handled at once, 1 or more"
    fn close_socket(socket: DatagramSocket)
}
