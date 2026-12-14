# Encodings & URLs

Bytes written as text (base64, base32, hex, quoted-printable), URLs taken apart and put together, and the escapes of
a query or a path. None of it touches the outside world, so nothing here is a
capability and nothing needs a `mock`.

## Bytes as Text: base64, base32, hex

`Bytes` has these methods without an import:

| Write | Read back | Alphabet |
| :--- | :--- | :--- |
| `data.to_base64(padded = true)` | `Bytes.from_base64(text) -> Bytes?` | RFC 4648 base64, `+` and `/` |
| `data.to_base64_url(padded = true)` | `Bytes.from_base64_url(text) -> Bytes?` | base64 for URLs and file names, `-` and `_` |
| `data.to_base32(padded = true)` | `Bytes.from_base32(text) -> Bytes?` | RFC 4648 base32, `A-Z2-7` |
| `data.to_base32_hex(padded = true)` | `Bytes.from_base32_hex(text) -> Bytes?` | base32 with the extended hex alphabet, `0-9A-V` |
| `data.to_hex()` | `Bytes.from_hex(text) -> Bytes?` | two lowercase hex digits a byte; either case is read |
| `data.to_quoted_printable()` | `Bytes.from_quoted_printable(text) -> Bytes?` | RFC 2045 quoted-printable for mail bodies: printable ASCII stays, other bytes are `=XX`, line breaks are `\r\n`, lines are broken with `=` after 76 characters |

- **Padding is chosen when writing and either form is read.** `data.to_base64_url(false)` writes a JWT segment without `=`; `Bytes.from_base64_url` reads it with or without.
- **A text the encoding cannot have written is `None`**, as for `Int.parse`: a character outside the alphabet, a length no input gives, or padding in the wrong place.

```rust
fn token_part(raw: String) -> String {
    Bytes.from_utf8(raw).to_base64_url(false)
}

fn main() {
    let encoded = token_part("{\"sub\":\"42\"}")
    let decoded = Bytes.from_base64_url(encoded) ?? Bytes.from_utf8("")
    println("${encoded} ${decoded.to_utf8()}")
}
```

## Joining, Finding and Cutting Bytes

`a + b` joins two `Bytes`, `==` compares them, and these methods are the byte forms of the `std/text` methods, without an import. Every position counts bytes, where a `String` counts characters:

| Method | Gives |
| :--- | :--- |
| `data.slice(start, end = len)` | the bytes from `start` up to, not including, `end`; a position past the end stops there, an `end` before `start` or a negative position is a runtime error |
| `data.index_of(part)`, `data.last_index_of(part)` | the position of the first or last `part`, as `Int?` |
| `data.contains(part)`, `data.starts_with(part)`, `data.ends_with(part)` | whether `part` occurs, starts or ends the bytes |
| `data.split(separator)` | the pieces between each `separator`, as `List<Bytes>`; an empty separator is a runtime error |

One byte is `data.read_uint(i, 1)`, and `Bytes.from_int(n, 1)` is the byte `n`.

```rust
fn after_header(packet: Bytes) -> Bytes {
    let marker = Bytes.from_hex("0d0a0d0a") ?? Bytes.from_utf8("")
    match packet.index_of(marker) {
        Some(at) => packet.slice(at + marker.len()),
        None => packet,
    }
}

fn main() {
    let packet = Bytes.from_utf8("Host: a\r\n\r\nbody")
    println("${after_header(packet).to_utf8()} ${(Bytes.from_utf8("ab") + Bytes.from_int(33, 1)).to_utf8()}")
}
```

## Numbers as Bytes

Binary formats and protocols hold numbers in a fixed number of bytes or as varints. `Bytes` reads and writes both without an import:

| Write | Read | Form |
| :--- | :--- | :--- |
| `Bytes.from_int(n, size, little_endian = false)` | `data.read_int(offset, size, little_endian = false) -> Int?` (signed), `data.read_uint(...) -> Int?` (unsigned) | `size` is 1, 2, 4 or 8 bytes, big-endian unless `little_endian` |
| `Bytes.from_uvarint(n)` | `data.read_uvarint(offset) -> (Int, Int)?` | unsigned varint, 7 bits a byte (Protocol Buffers) |
| `Bytes.from_varint(n)` | `data.read_varint(offset) -> (Int, Int)?` | signed varint, zigzag-encoded so small negative numbers stay short |

- **A read is `None` when the bytes are not there**: an `offset` past the end, a varint cut off. `read_uint` of 8 bytes is also `None` when the number is larger than the largest `Int`. A varint read gives the number and how many bytes it took, so the next one starts at `offset + length`.
- **`Bytes.from_int` writes a number that fits `size` bytes as a signed or an unsigned number**: `Bytes.from_int(255, 1)` and `Bytes.from_int(-1, 1)` are both `ff`; `256` in one byte is a runtime error. A size other than 1, 2, 4 or 8 is a compile error where it is written as a literal and a runtime error otherwise; `Bytes.from_uvarint` of a negative number is a runtime error.

```rust
fn header_length(packet: Bytes) -> Int {
    packet.read_uint(2, 2) ?? 0
}

fn main() {
    let packet = Bytes.from_hex("0a0b0120") ?? Bytes.from_utf8("")
    println("${header_length(packet)} ${Bytes.from_int(288, 2).to_hex()}")
}
```

## `std/url`

<!-- ignore: the contract of std/url, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/url::{Url, Error}

// `scheme://user@host:port/path?query#fragment`
pub struct Url {
    pub scheme: String = "",
    pub user: String = "",
    pub host: String = "",
    pub port: Int? = None,
    pub path: String = "",
    pub query: Map<String, List<String>> = {},
    pub fragment: String = "",
}

pub fn parse(text: String) -> Result<Url, Error>
pub fn build(url: Url) -> String
pub fn parse_query(query: String) -> Map<String, List<String>>
pub fn build_query(query: Map<String, List<String>>) -> String
pub fn escape(text: String) -> String
pub fn unescape(text: String) -> Result<String, Error>
pub fn escape_path(segment: String) -> String
pub fn unescape_path(segment: String) -> Result<String, Error>
```

- **`url::parse` keeps `user`, `path` and `fragment` as written**, escapes included, and `url::build` writes them back so; `url::unescape_path` reads a segment of the path. The scheme is lowercase, and the query is written from its map: the values of a key together, a space as `+`. A path escape of bytes that are not UTF-8 (`%E9`) is kept. A reference without a scheme, such as `/items?page=2`, has an empty `scheme` and `host`.
- **`query` holds every value of every key**, decoded: `?tag=a&tag=b` is `{"tag": ["a", "b"]}`. `url::build` and `url::build_query` write each value as its own `key=value`, keys in the order of the map.
- **An error is of kind `Invalid`**: a control character, a scheme that does not start with a letter, a port outside 0 to 65535, or a `%` without two hex digits in the path or the fragment.
- **`url::escape` is for a key or a value of a query**: a space is `+`, everything but letters, digits and `-_.~` is escaped. **`url::escape_path` is for one segment of a path**: a space is `%20`, `/` is escaped, and `$&+:=@` stay.
- **`url::unescape` and `url::unescape_path`** read `%XX` escapes back (`unescape` also reads `+` as a space); a `%` without two hex digits or escaped bytes that are not UTF-8 are an `Err` of kind `Invalid`.
- **A request has both forms of its query.** `req.query["tag"]` is the last value of `tag`, `req.query_all["tag"]` every value in order, in a request of `Http.serve` and for `Request.get(url)` in tests alike.

```rust
use std/url::{Url, Error}

fn next_page(link: String) -> Result<String, Error> {
    let current = url::parse(link)?
    let page = Int.parse((current.query["page"] ?? ["1"])[0] ?? "1") ?? 1
    var query = current.query
    query["page"] = ["${page + 1}"]
    Ok(url::build(Url { ...current, query: query }))
}

fn main() {
    match next_page("https://example.com/items?tag=a&tag=b&page=2") {
        Ok(link) => println(link),
        Err(error) => println(error.message),
    }
}
```

## `std/encoding`

<!-- ignore: the contract of std/encoding, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/encoding::{PemBlock, DerValue, Error}

pub struct PemBlock {
    pub label: String,
    pub headers: Map<String, String> = {},
    pub data: Bytes,
}

pub enum DerValue {
    Boolean(Bool),
    Integer(Int),
    BigInteger(Bytes),
    BitString { data: Bytes, length: Int },
    OctetString(Bytes),
    Null,
    ObjectIdentifier(String),
    Utf8String(String),
    PrintableString(String),
    Ia5String(String),
    UtcTime(DateTime),
    GeneralizedTime(DateTime),
    Sequence(List<DerValue>),
    Set(List<DerValue>),
    Tagged { number: Int, children: List<DerValue> },
    TaggedBytes { number: Int, data: Bytes },
    Raw(Bytes),
}

pub fn parse_csv(text: String, separator: String = ",") -> Result<List<List<String>>, Error>
pub fn build_csv(rows: List<List<String>>, separator: String = ",") -> String
pub fn build_table(rows: List<List<String>>, gap: Int = 2, align_right: List<Int> = []) -> String
pub fn parse_pem(text: String) -> Result<List<PemBlock>, Error>
pub fn build_pem(blocks: List<PemBlock>) -> String
pub fn parse_der(data: Bytes) -> Result<DerValue, Error>
pub fn build_der(value: DerValue) -> Result<Bytes, Error>
```

- **CSV follows RFC 4180.** A field in `"` may hold the separator, line breaks and `""` for a quote; a line ends with `\n` or `\r\n`; empty lines are skipped. Every row has as many fields as the first, and a row that does not, a quote inside an unquoted field or a quoted field never closed is an `Err` of kind `Invalid` that names the line.
- **`encoding::build_csv` quotes a field only where it needs it**: when it holds the separator, a quote or a line break, or starts with a space or a tab. Each row ends with `\n`.
- **The separator is one character** other than a quote or a line break, `,` unless given: `encoding::parse_csv(text, ";")`, `encoding::parse_csv(text, "\t")`. Another separator is a compile error where the call is written with a literal, a runtime error otherwise.
- **`encoding::build_table` writes rows in aligned columns** for a terminal or a log: each column as wide as its widest cell in characters, `gap` spaces between columns (2 unless given), `\n` after each row. A column listed in `align_right` (from 0) is padded on its left, as amounts are; the last cell of a row aligned left gets no spaces after it. `encoding::build_table([["name", "qty"], ["Kiwi", "3"]], 1, [1])` is `"name qty\nKiwi   3\n"`.
- **A table with a header row** is the first row and the rest: `rows[0]` names the columns, `rows.slice(1)` holds the records (with `use std/list`).
- **`encoding::parse_pem` reads every block** (`-----BEGIN CERTIFICATE-----` ... `-----END CERTIFICATE-----`) and skips the text around them; `Key: Value` lines at the start of a block are its `headers`. A block without its end line or with a body that is not base64 is an `Err` of kind `Invalid`. **`encoding::build_pem`** writes the bytes in lines of 64 characters.
- **`encoding::parse_der` reads one ASN.1 value in DER** (X.690), such as a certificate, a key or a signature, into a `DerValue` tree; **`encoding::build_der`** writes one back, so `build_der(parse_der(der)?)?` gives the same bytes. A number that fits an `Int` is `Integer`, a larger one (a serial number, an RSA modulus) `BigInteger` with its big-endian two's complement bytes; `build_der` of a `BigInteger` whose number fits an `Int`, or with a needless leading `00` or `ff` byte, is `Invalid`, so every number has one form (an unsigned number whose first byte is 80 or more gets a `00` in front). `BitString` counts its `length` in bits (a key usage leaves bits of its last byte unused). `UtcTime` and `GeneralizedTime` are `DateTime`s; a `UtcTime` holds whole seconds from 1950 to 2049. `Tagged { number, children }` is a constructed context-specific `[number]` (an explicit tag), `TaggedBytes { number, data }` a primitive one (an implicit tag, such as a DNS name `[2]` in a subjectAltName). `Raw` keeps the whole encoding of any other element (an `ENUMERATED`, a `BMPString`, an application tag). The bytes of an `OctetString` or a `BitString` stay bytes: an extension value is read with `parse_der` again. Data cut off, BER that DER does not allow (indefinite or needlessly long lengths, integers with a needless leading byte), nesting deeper than 64 and bytes after the value are `Invalid` with the byte where it went wrong; so is a value `build_der` cannot write (an object identifier that is not dotted numbers such as `1.2.840.113549`, a character a `PrintableString` or `Ia5String` does not allow). Children of a `Set` are written in the order given.

```rust
use std/encoding::{Error}

fn totals(csv: String) -> Result<String, Error> {
    let rows = encoding::parse_csv(csv, ";")?
    var out: List<List<String>> = []
    for row in rows {
        out.push([row[0] ?? "", "${(Int.parse(row[1] ?? "") ?? 0) * 2}"])
    }
    Ok(encoding::build_csv(out))
}

fn main() {
    match totals("a;1\nb;2\n") {
        Ok(text) => print(text),
        Err(error) => println(error.message),
    }
}
```

```rust
use std/encoding::{DerValue, Error}

fn version(der: Bytes) -> Result<Int, Error> {
    match encoding::parse_der(der)? {
        DerValue::Sequence(fields) => {
            match fields[0] {
                Some(DerValue::Integer(n)) => Ok(n),
                _ => Err(Error { message: "no version" }),
            }
        }
        _ => Err(Error { message: "not a sequence" }),
    }
}

fn main() {
    let der = match encoding::build_der(DerValue::Sequence([DerValue::Integer(2), DerValue::ObjectIdentifier("2.5.4.3")])) {
        Ok(der) => der,
        Err(_) => Bytes.from_utf8(""),
    }
    match version(der) {
        Ok(n) => println("${der.to_hex()} version ${n}"),
        Err(error) => println(error.message),
    }
}
```
