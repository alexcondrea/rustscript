# Network & Mail (`std/net`)

## `std/net`: IP addresses and prefixes

<!-- ignore: the contract of std/net, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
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
- **Text that is no address is `Invalid`**, so `?` in `routes` answers it with a `400`. A zone (`fe80::1%eth0`) is not read.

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
