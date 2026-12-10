# Encodings & URLs

Bytes written as text, URLs taken apart and put together, and the escapes of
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

- **`url::parse` keeps `user`, `path` and `fragment` as written**, escapes included, so `url::build(url::parse(text)?)` gives the text back; `url::unescape_path` reads a segment of the path. The scheme is lowercase. A reference without a scheme, such as `/items?page=2`, has an empty `scheme` and `host`.
- **`query` holds every value of every key**, decoded: `?tag=a&tag=b` is `{"tag": ["a", "b"]}`. `url::build` and `url::build_query` write each value as its own `key=value`, keys in the order of the map.
- **An error is of kind `Invalid`**: a control character, a scheme that does not start with a letter, a port outside 0 to 65535, or a `%` without two hex digits in the path or the fragment.
- **`url::escape` is for a key or a value of a query**: a space is `+`, everything but letters, digits and `-_.~` is escaped. **`url::escape_path` is for one segment of a path**: a space is `%20`, `/` is escaped, and `$&+:=@` stay.
- **`url::unescape` and `url::unescape_path`** read `%XX` escapes back (`unescape` also reads `+` as a space); a `%` without two hex digits or escaped bytes that are not UTF-8 are an `Err` of kind `Invalid`.
- **A request has both forms of its query.** `req.query["tag"]` is the last value of `tag`, `req.query_all["tag"]` every value in order, in `rsc dev` and for `Request.get(url)` in tests alike.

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
