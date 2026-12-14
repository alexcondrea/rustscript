# Standard Leafs

RustScript ships with **26 standard modules** compiled directly into the `rsc` binary and backed by battle-tested Rust crates (`rusqlite`, `axum`/`tokio`, `ureq`, `argon2`, `sha2`, `serde_json`).

| Module | Functions (no effect) | Capability (effect) | Purpose |
| :--- | :--- | :--- | :--- |
| `std/sql` | — | `Sql` (`!Sql`) | SQLite queries, parameterized statements, struct row decoding |
| `std/http` | `http::json`, `html`, `text`, `bytes`, `sse`, `sse_stream`, `bad_request`, `not_found`, `redirect`, `parse_query`, `parse_multipart`, `build_multipart`, `content_type_of`, `extension_of`, `forward` | `Http` (`!Http`: client, `proxy`, `static_file`) | HTTP server routing, SSE streaming, multipart uploads, static files, HTTP client, reverse proxy |
| `std/json` | `json::encode`, `decode<T>`, `parse` | — | Zero-boilerplate struct/enum JSON codecs + dynamic `Json` |
| `std/crypto` | `crypto::hash`, `hmac`, `constant_time_equal`, `hkdf`, `verify_password` | `Crypto` (`!Crypto` CSPRNG/Argon2) | SHA-256, SHA-384 and SHA-512 hashes, HMAC, HKDF, comparing secrets, Argon2 password hashing, CSPRNG tokens |
| `std/fs` | — | `Fs` (`!Fs`) | Files and folders: read, write or append text and bytes, metadata and permission bits, symbolic links, files bundled with `--static`, list and walk folders, rename, copy, remove, temporary paths |
| `std/env` | `env::parse_args` | `Env` (`!Env`) | Environment variables, CLI args (and `--name=value` flags taken apart), current working directory, user, home folder and machine name, exit status, standard input |
| `std/clock` | — | `Clock` (`!Clock`) | Wall clock (`DateTime`), Unix ms timestamps, sleeping, a monotonic reading for elapsed time, the machine's time zone |
| `std/proc` | — | `Proc` (`!Proc`) | External subprocess execution |
| `std/log` | — | `Log` (`!Log`) | Structured logging (`info`, `warn`, `error`, `debug`) |
| `std/list` | methods of `List`: `all`, `any`, `contains`, `find`, `fold`, `group_by`, `is_empty`, `join`, `sort_by`, `sort_by_key`, `sum` | — | What a list can be asked beyond `len`, `push`, `pop` |
| `std/map` | methods of `Map`: `contains_key`, `is_empty`, `keys`, `values` | — | What a map can be asked beyond `len`, `remove` |
| `std/text` | methods of `String` to search, cut, pad, trim, classify and quote it: `index_of`, `slice`, `split`, `split_once`, `pad_start`, `trim`, `is_digit`, `quote`, … | — | What a text can be asked beyond `len` |
| `std/url` | `url::parse`, `build`, `parse_query`, `build_query`, `escape`, `unescape`, `escape_path`, `unescape_path` | — | URLs taken apart and built, query strings with every value of a key, escapes |
| `std/encoding` | `encoding::parse_csv`, `build_csv`, `build_table`, `parse_pem`, `build_pem`, `parse_der`, `build_der` | — | CSV tables (RFC 4180), aligned text tables, PEM blocks and ASN.1 values in DER |
| `std/math` | constants `math::PI`, `MAX_INT`, `INFINITY`, …; methods of `Float`: `sqrt`, `pow`, `log`, `sin`, `atan2`, `hypot`, `is_nan`, …; `math::float_from_bits`; methods of `Int` on its bits: `shift_right_unsigned`, `rotate_left`, `count_ones`, … | — | Analysis and trigonometry on floats, number limits, what the bit operators leave out |
| `std/random` | — | `!Random`: `int(start, end)`, `float`, `choice`, `shuffle`, `bytes` | Random numbers and orders from the system's secure generator, fixed in tests with `mock` |
| `std/path` | `path::join`, `clean`, `dir`, `base`, `ext`, `is_abs`, `relative`, `matches` | — | Paths taken apart, joined, made relative and matched against a pattern, as text |
| `std/regex` | `regex::parse`, `is_match`, `find`, `find_all`, `replace`, `split`, `escape` | — | Regular expressions read once and matched in linear time, positions in characters |
| `std/html` | `html::escape`, `unescape` | — | Text escaped for HTML outside an `<Html>` literal, character references read back |
| `std/xml` | `xml::decode`, `encode`, `parse`, `build` | — | XML read into a type or a tree and written back; DOCTYPEs refused |
| `std/net` | `net::parse_ip`, `parse_prefix`, `contains` | `Net` (`!Net`: `lookup`, `lookup_mail`, `lookup_text`, `lookup_service`, `lookup_canonical`, `lookup_name_servers`, `lookup_names`, `connect`, `write`, `read`, `close`, `listen`, `serve_tcp`, `close_listener`, `exchange_datagram`, `bind`, `send_datagram`, `receive_datagram`, `serve_udp`, `close_socket`) | IP addresses and networks, name and DNS record lookups, TCP connections over TLS or not, TCP and UDP servers, UDP sockets |
| `std/mail` | `mail::parse_address`, `parse_address_list`, `format_address`, `parse_message` | `Mail` (`!Mail`: `send` over SMTP with STARTTLS or TLS and login) | Email addresses and received headers read from text; mail with text, HTML and attachments sent |
| `std/state` | — | `State` (`!State`: `get`, `set`, `update`, `get_or_init`) | Values shared by every request and task, changed one at a time; counters, caches, things loaded once |
| `std/template` | `template::parse`, `render_text`, `render_html` | — | Logic-less templates read when the program runs, written as text or as HTML escaped for where each value stands |
| `std/image` | `image::format_of`, `decode`, `encode`, `new`, `pixel`, `set_pixel`, `crop`, `resize`, `draw` | — | PNG, JPEG and GIF read into RGBA `Image` values and written back; thumbnails and image checks |
| `std/errors` | `errors::has_kind`, `root` | — | The chain of causes of an `Error`: whether any error in it has a kind, and the one that started it |

## Official Leafs

What few programs need, or what needs large Rust crates, is an official leaf in `leafs/` of the repository rather than a standard module: a package with a `contract.rsx` and a native library that `rsc` builds with `cargo` the first time a project uses it. An app depends on it by path and imports it by its name; its `Error` is the standard one, and `ErrorKind` comes from `use std/errors::{ErrorKind}`.

| Leaf | Functions (no effect) | Capability (effect) | Purpose |
| :--- | :--- | :--- | :--- |
| `crypto_pki` | `crypto_pki::hash`, `hmac`, `shake`, `checksum`, `hkdf`, `pbkdf2`, `open`, `parse_private_key`, `parse_public_key`, `public_key`, `verify`, `decrypt`, `shared_secret`, `parse_certificate`, `issued_by`, `verify_chain`, `system_roots`, `create_certificate`, `create_csr`, `parse_csr`, `create_crl`, `parse_crl`, `crl_issued_by`, `mlkem_encapsulation_key`, `mlkem_decapsulate` | `Pki` (`!Pki`: `seal`, `generate_key`, `sign`, `encrypt`, `mlkem_generate`, `mlkem_encapsulate`) | SHA-1, SHA-224, SHA-3 and MD5 hashes, CRC/Adler/FNV checksums, PBKDF2, AES-GCM and ChaCha20-Poly1305, Ed25519/ECDSA/RSA signatures, X25519/ECDH, RSA-OAEP, ML-KEM, X.509 certificates, requests and revocation lists ([Cryptography](crypto.md)) |
| `archive` | `archive::compress`, `decompress`, `read_zip`, `write_zip`, `read_tar`, `write_tar` | — | gzip, zlib and deflate; zip and tar archives as lists of entries ([Paths & Archives](paths-and-archives.md)) |

## Functions and Capabilities

A call says whether it has an effect:

- **`Capability.method(...)` touches the outside world.** `Sql.query(...)`, `Http.get(...)`, `Crypto.random_token()`: the function that calls it says `!Sql`, and a test replaces it with `mock`.
- **`module::function(...)` only computes.** `http::json(...)`, `crypto::hash(...)`, `json::decode<T>(...)`: no `!`, nothing to mock.

`std/list`, `std/map` and `std/text` add methods to built-in types instead: a file that says `use std/text` can write `name.trim()`. See [Lists, Maps & Texts](lists-maps-and-texts.md).

A file imports a module once: `use std/http` makes `http::` usable, and the braces list the types and the capability the file names (`use std/http::{Http, Request, Response, Error}`). A function never goes into the braces.

## Shared `Error` Type

`std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`, `std/proc`, `std/url`, `std/encoding`, `std/path`, `std/regex`, `std/xml` and `std/template` share the same unified error struct so `?` works seamlessly across Leafs without boilerplate error-wrapping:

```rust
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
```

`kind` says whose error it is. An `Error { message }` that names no kind is `Internal`, and so is every error of a standard module except two: a `json::decode` error is `Invalid`, and a `Sql` call that would duplicate a unique key is `Conflict`. `Http.serve` answers an `Err` of its handler by its kind: `Invalid` is a `400`, `NotFound` a `404`, `Conflict` a `409`, `Internal` a `500` (see [HTTP & JSON](http-and-json.md)). `ErrorKind` is imported by name like `Error` (`use std/json::{Error, ErrorKind}`), from any of these modules.

`cause` is the error this one was caused by: a function that adds what it was doing wraps the error it got with `Error { message: "load config", kind: error.kind, cause: Some(error) }`. `"${error}"` writes the messages of the whole chain from the outside in (``load config: field `port`: expected Int, got "x"``), and [`std/errors`](errors.md) asks the chain for a kind or its last error.

It stays one type: a module that imports one of these modules and declares its own `Error` does not compile, and the error says to rename the own type (`AppError`). The same holds for the root module of a project next to any module that imports one, because every module sees the names of the root module.

## Inspecting Leaf Signatures from the CLI

Any time you (or an LLM) need exact signatures without leaving the terminal:

```bash
rsc doc std/sql
rsc doc std/http
```
