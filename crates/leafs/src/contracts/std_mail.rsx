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

// A mailbox: `name` is what a mail program shows, `email` where it goes.
pub struct Address {
    pub name: String = "",
    pub email: String,
}

pub struct Attachment {
    pub filename: String,
    pub content_type: String = "application/octet-stream",
    pub data: Bytes,
}

// A mail to send. With `text` and `html` both, the reader picks one; any
// attachments go after them. `bcc` receives it without being named in it.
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

// How the connection to the server is protected: `StartTls` upgrades a
// plain connection (port 587), `Tls` starts with TLS (port 465), `Plain`
// sends everything readable, for a test server only.
pub enum Security {
    StartTls,
    Tls,
    Plain,
}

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

// The SMTP server that delivers a message; `user` and `password` log in
// when given, with whichever of PLAIN and LOGIN the server offers. `tls`
// checks the server for `StartTls` and `Tls`; `Plain` has no TLS to check.
pub struct SmtpServer {
    pub host: String,
    pub port: Int = 587,
    pub security: Security = Security::StartTls,
    pub user: String = "",
    pub password: String = "",
    pub timeout_ms: Int = 30000,
    pub tls: Tls = Tls {},
}

// The header block of a received mail and what follows it. Header names
// are lowercase; a header that comes more than once has every value, in
// order; a value that runs over several lines is one line.
pub struct Received {
    pub headers: Map<String, List<String>>,
    pub body: String,
}

// `Ada Lovelace <ada@example.com>`, `"Lovelace, Ada" <ada@example.com>` or
// `ada@example.com`.
pub fn parse_address(text: String) -> Result<Address, Error>
// Addresses separated by commas, as in a `To` header.
pub fn parse_address_list(text: String) -> Result<List<Address>, Error>
// The address as a header writes it, the name quoted where it needs to be.
pub fn format_address(address: Address) -> String
pub fn parse_message(text: String) -> Result<Received, Error>

pub capability Mail {
    // Delivers `message` to every address of `to`, `cc` and `bcc`.
    fn send(server: SmtpServer, message: Message) -> Result<(), Error>
        requires server.timeout_ms > 0 else "a timeout is a positive number of milliseconds"
}
