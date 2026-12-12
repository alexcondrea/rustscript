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
- **Text that is no address is `Invalid`**, so `?` in `routes` answers it with a `400`.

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
pub struct Connection {
    pub id: Int,
    pub address: String,
}

pub capability Net {
    fn lookup(host: String) -> Result<List<IpAddress>, Error>
    fn connect(address: String, timeout_ms: Int = 30000) -> Result<Connection, Error>
    fn write(connection: Connection, data: Bytes, timeout_ms: Int = 30000) -> Result<(), Error>
    fn read(connection: Connection, max: Int = 65536, timeout_ms: Int = 30000) -> Result<Bytes, Error>
    fn close(connection: Connection)
    fn exchange_datagram(address: String, data: Bytes, timeout_ms: Int = 5000) -> Result<Bytes, Error>
}
```

- **`Net.lookup(host)`** resolves a name the way the system does (hosts file, DNS) into every distinct address; text that is already an address gives itself. A name nobody knows is `NotFound`.
- **A TCP connection is a value naming an open socket:** `Net.connect("host:port")` opens it, `write` sends all of the bytes, `read` answers with what has come (at most `max` bytes, empty once the other side closed) and `close` ends it. Using a closed connection is `Invalid`. A program closes what it opens; a connection left open lives as long as the program.
- **`Net.exchange_datagram(address, data)`** sends one UDP datagram and answers with the first that comes back, for request-and-answer protocols such as DNS or NTP.
- **Timeouts** give `Err` with the message `timeout`; other failures (refused, reset) are `Internal` with the system's text.
- **Not here:** listening for connections (a server is `routes` under `rsc dev`), TLS on a raw connection (use `Http.send` or `Mail.send`).
- **Tests mock it** like any capability: `mock Net { connect(a, _t) => Ok(Connection { id: 1, address: a }), read(_c, _m, _t) => Ok(Bytes.from_utf8("220 ready")), close(_c) => () } in { ... }`.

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
- **Sending:** `Mail.send(server, message)` delivers through SMTP, built as `text`, `html` or both (the reader picks), with the attachments after them; `bcc` gets the mail without being named in it. `StartTls` (port 587) and `Tls` (port 465) check the server against the built-in roots; `Plain` is for a test server. With `user`, the client logs in with PLAIN or LOGIN, whichever the server offers. A sender or recipient that is no address is `Invalid`; a server that refuses or cannot be reached is `Internal`.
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
