# Network & Mail (`std/net`, `std/mail`)

## `std/net`: IP addresses and prefixes

<!-- ignore: the contract of std/net, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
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

pub struct IpPrefix {
    pub text: String,
    pub address: IpAddress,
    pub bits: Int,
}

pub fn parse_ip(text: String) -> Result<IpAddress, Error>
pub fn parse_prefix(text: String) -> Result<IpPrefix, Error>
pub fn contains(prefix: IpPrefix, address: IpAddress) -> Bool
```

- **An address is read once, then asked:** `net::parse_ip` gives `version` (4 or 6), the 4 or 16 `bytes`, `text` written the short way (`2001:0db8::0001` is `2001:db8::1`) and what kind of address it is. `is_private` is `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` or `fc00::/7`; `is_link_local` is `169.254.0.0/16` or `fe80::/10`.
- **A prefix keeps only its network bits:** `net::parse_prefix("2001:db8::77/32")` is `2001:db8::/32`. More bits than the address has is `Invalid`.
- **`net::contains(prefix, address)`** is `false` for an address of the other version; an IPv4 address written inside IPv6 (`::ffff:10.0.0.1`) is an IPv6 address.
- **An IPv6 address may name its interface:** `net::parse_ip("fe80::1%eth0")` has `zone` `Some("eth0")` and keeps it in `text`; an address without one has `None`. An IPv4 address with a zone, or a prefix with one, is `Invalid`.
- **Text that is no address is `Invalid`**, so `?` in the handler of `Http.serve` answers it with a `400`.

```rust
use std/net::{IpAddress, IpPrefix, Error}

fn is_internal(client: String) -> Result<Bool, Error> {
    let office = net::parse_prefix("10.20.0.0/16")?
    let ip = net::parse_ip(client)?
    Ok(ip.is_loopback || net::contains(office, ip))
}
```

## `std/net`: the `Net` capability

<!-- ignore: the contract of std/net, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
pub enum TlsVersion { Tls12, Tls13 }
pub struct Tls {
    pub root_certificates: String = "",
    pub client_certificate: String = "",
    pub client_key: String = "",
    pub insecure_accept_any_certificate: Bool = false,
    pub min_version: TlsVersion = TlsVersion::Tls12,
}
pub struct ServerTls { pub certificate: String, pub key: String }
pub struct Connection { pub id: Int, pub address: String }
pub struct Listener { pub id: Int, pub address: String }
pub struct DatagramSocket { pub id: Int, pub address: String }
pub struct Datagram { pub from: String, pub data: Bytes }
pub struct MailServer { pub host: String, pub preference: Int }
pub struct ServiceServer { pub host: String, pub port: Int, pub priority: Int, pub weight: Int }

pub capability Net {
    fn lookup(host: String) -> Result<List<IpAddress>, Error>
    fn lookup_mail(domain: String) -> Result<List<MailServer>, Error>
    fn lookup_text(domain: String) -> Result<List<String>, Error>
    fn lookup_service(service: String, protocol: String, domain: String) -> Result<List<ServiceServer>, Error>
    fn lookup_canonical(host: String) -> Result<String, Error>
    fn lookup_name_servers(domain: String) -> Result<List<String>, Error>
    fn lookup_names(address: IpAddress) -> Result<List<String>, Error>
    fn connect(address: String, timeout_ms: Int = 30000, tls: Tls? = None) -> Result<Connection, Error>
    fn write(connection: Connection, data: Bytes, timeout_ms: Int = 30000) -> Result<(), Error>
    fn read(connection: Connection, max: Int = 65536, timeout_ms: Int = 30000) -> Result<Bytes, Error>
    fn close(connection: Connection)
    fn listen(address: String, tls: ServerTls? = None) -> Result<Listener, Error>
    fn serve_tcp(listener: Listener, handle: fn(Connection) -> Result<(), Error>, limit: Int = 64) -> Result<(), Error>
    fn close_listener(listener: Listener)
    fn exchange_datagram(address: String, data: Bytes, timeout_ms: Int = 5000) -> Result<Bytes, Error>
    fn bind(address: String) -> Result<DatagramSocket, Error>
    fn send_datagram(socket: DatagramSocket, address: String, data: Bytes) -> Result<(), Error>
    fn receive_datagram(socket: DatagramSocket, timeout_ms: Int = 5000) -> Result<Datagram?, Error>
    fn serve_udp(socket: DatagramSocket, handle: fn(Datagram) -> Bytes?, limit: Int = 64) -> Result<(), Error>
    fn close_socket(socket: DatagramSocket)
}
```

- **`Net.lookup(host)`** resolves a name the way the system does (hosts file, DNS) into every distinct address; text that is already an address gives itself. A name nobody knows is `NotFound`.
- **The other DNS records** are asked of the name servers the system is set up with (`/etc/resolv.conf`): `lookup_mail` gives the mail servers (MX) lowest preference first, `lookup_text` each TXT record as one text, `lookup_service("xmpp-server", "tcp", "example.com")` the SRV records of `_xmpp-server._tcp.example.com` by priority and then highest weight, `lookup_canonical` the name an alias (CNAME) ends at, or the host itself when it is none, `lookup_name_servers` the NS records and `lookup_names(address)` the names of an address (PTR). Names come without the final dot; a name without such records is `NotFound`.
- **A TCP connection is a value naming an open socket:** `Net.connect("host:port")` opens it, `write` sends all of the bytes, `read` answers with what has come (at most `max` bytes, empty once the other side closed) and `close` ends it. Using a closed connection is `Invalid`. A program closes what it opens; a connection left open lives as long as the program.
- **TLS is a parameter, not another connection:** `Net.connect(address, 5000, Some(Tls {}))` runs the handshake before it answers and checks the certificate against the host of `address` and the built-in roots; `Tls` is the record `Http.send` and `Mail.send` take, with the same fields; `min_version: TlsVersion::Tls13` refuses a server that speaks only TLS 1.2. `read` and `write` then carry the plain bytes.
- **A server is a handler the runtime runs:** `Net.listen(address)` holds the address (`127.0.0.1:0` lets the system choose a port; `listener.address` tells which). An address in use is `Conflict`, one that is not of this machine `Invalid`. `Net.serve_tcp(listener, handle, limit)` runs `handle` for every connection, at most `limit` at once on their own tasks, as `concurrent_each` runs its function, and closes the connection when `handle` returns. An `Err` or a runtime error of `handle` is logged with the address of the client, as `Http.serve` logs one of its handler, and the server goes on.
- **A server returns on Ctrl-C or SIGTERM**, once the connections being handled are done, and the program goes on after the call, or once `close_listener` closed its listener, which is how a test stops it. A second signal while handlers still run, or one when no server runs, ends the program as the signal does without a server. `Net.listen(address, Some(ServerTls { certificate, key }))` answers TLS with a PEM certificate chain and key; a client that fails the handshake is logged and never reaches `handle`.
- **UDP:** `Net.exchange_datagram(address, data)` sends one datagram and answers with the first that comes back, for request-and-answer protocols such as DNS or NTP. For more than one exchange, `Net.bind(address)` holds a socket: `send_datagram` sends from it, `receive_datagram` answers with the next `Datagram` (who sent it, what it holds) or `None` when none came within `timeout_ms`, and `close_socket` ends it. `Net.serve_udp(socket, handle, limit)` runs `handle` for every datagram and sends back what it answers; `None` sends nothing.
- **Timeouts** give `Err` with the message `timeout`; other failures (refused, reset, a certificate that is not trusted) are `Internal` with the system's text.
- **Tests mock it** like any capability: `mock Net { connect(a, _t, _tls) => Ok(Connection { id: 1, address: a }), read(_c, _m, _t) => Ok(Bytes.from_utf8("220 ready")), close(_c) => () } in { ... }`. A mocked `serve_tcp` gets the handler and calls it on the connections the test makes up: `serve_tcp(_l, handle, _limit) => handle(Connection { id: 2, address: "10.0.0.9:4000" })`.

```rust
use std/net::{Net, Connection, Error}
use std/text

fn banner(address: String) -> Result<String, Error> !Net {
    let connection = Net.connect(address, 5000)?
    let greeting = Net.read(connection, 512, 5000)?
    Net.close(connection)
    Ok(greeting.to_utf8().trim())
}
```

A TCP echo server, and a test of it that makes up the connection:

```rust
use std/net::{Net, Connection, Listener, Error}
use std/text

fn echo(connection: Connection) -> Result<(), Error> !Net {
    let data = Net.read(connection, 1024, 5000)?
    Net.write(connection, data)
}

pub fn main() !Net {
    match Net.listen("0.0.0.0:7007") {
        Ok(listener) => {
            let _ = Net.serve_tcp(listener, echo, 16)
        }
        Err(e) => println("cannot listen: ${e}"),
    }
}

test "echoes" {
    let answer = mock Net {
        listen(address, _tls) => Ok(Listener { id: 1, address: address }),
        serve_tcp(_l, handle, _limit) => handle(Connection { id: 2, address: "client:1" }),
        read(_c, _m, _t) => Ok(Bytes.from_utf8("ping")),
        write(_c, data, _t) => if data.to_utf8() == "ping" { Ok(()) } else { Err(Error { message: "changed" }) },
    } in {
        let listener = Net.listen("127.0.0.1:0")?
        Net.serve_tcp(listener, echo)
    }
    assert_eq(answer, Ok(()))
}
```

## `std/mail`: addresses, received headers and sending

<!-- ignore: the contract of std/mail, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
pub struct Address { pub name: String = "", pub email: String }
pub struct Attachment { pub filename: String, pub content_type: String = "application/octet-stream", pub data: Bytes }
pub struct Message {
    pub from: Address,
    pub to: List<Address>,
    pub cc: List<Address> = [],
    pub bcc: List<Address> = [],
    pub reply_to: List<Address> = [],
    pub subject: String,
    pub text: String = "",
    pub html: String = "",
    pub attachments: List<Attachment> = [],
}
pub enum Security { StartTls, Tls, Plain }
pub struct SmtpServer {
    pub host: String,
    pub port: Int = 587,
    pub security: Security = Security::StartTls,
    pub user: String = "",
    pub password: String = "",
    pub timeout_ms: Int = 30000,
    pub tls: Tls = Tls {},
}
pub struct Received { pub headers: Map<String, List<String>>, pub body: String }

pub fn parse_address(text: String) -> Result<Address, Error>
pub fn parse_address_list(text: String) -> Result<List<Address>, Error>
pub fn format_address(address: Address) -> String
pub fn parse_message(text: String) -> Result<Received, Error>

pub capability Mail {
    fn send(server: SmtpServer, message: Message) -> Result<(), Error>
}
```

- **Addresses:** `mail::parse_address("Ada Lovelace <ada@example.com>")` gives `name` and `email`; `parse_address_list` reads a header's comma-separated list, a quoted name with a comma in it staying one address; `format_address` writes one back, quoting the name where it has to. Text that is no address is `Invalid`.
- **A received mail:** `mail::parse_message(text)` splits the header block from the body, unfolds values that run over several lines and keeps every value of a header that comes more than once, under its lowercase name. A header line without `:` is `Invalid`. The body stays as it came: its MIME parts are not taken apart. A header block alone, without a blank line after it (the header of a MIME part, or of a text protocol read over `!Net`), reads with an empty `body`.
- **Sending:** `Mail.send(server, message)` delivers through SMTP, built as `text`, `html` or both (the reader picks), with the attachments after them; `bcc` gets the mail without being named in it. `StartTls` (port 587) and `Tls` (port 465) check the server with `server.tls`, the `Tls` record of `Http.send` and `Net.connect`: the built-in roots unless `root_certificates` names its own, a client certificate with `client_certificate` and `client_key`, `min_version` (TLS 1.2 by default, `TlsVersion::Tls13` for 1.3 only) and `insecure_accept_any_certificate` for a test server; PEM that holds no certificate or key is `Invalid`. `Plain` is for a test server and has no TLS, so `tls` is not used. With `user`, the client logs in with PLAIN or LOGIN, whichever the server offers. A sender or recipient that is no address is `Invalid`; a server that refuses or cannot be reached is `Internal`.
- **Tests mock it:** `mock Mail { send(_server, message) => { ... Ok(()) } } in { ... }` sees the message instead of a server.

```rust
use std/mail::{Mail, Message, Address, SmtpServer, Error}

fn welcome(email: String, password: String) -> Result<(), Error> !Mail {
    let server = SmtpServer { host: "smtp.example.com", user: "app", password: password }
    Mail.send(server, Message {
        from: Address { name: "Registry", email: "registry@example.com" },
        to: [Address { email: email }],
        subject: "Welcome",
        text: "Your account is ready.",
    })
}
```
