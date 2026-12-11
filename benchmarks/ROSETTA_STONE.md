# RustScript (`.rsx`) — 100-Line Rosetta Stone

## 1. Imports (ONLY these `std/...` modules, `rsc.toml` packages or folders of the project; any other `use` line is an error), Types & Literals (NO `;`)
```rust
use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json
use std/crypto
use std/fs::{Fs}
use std/env::{Env}
use std/clock::{Clock}
use std/proc::{Proc, ProcOutput}
use std/log::{Log}
use std/list
```
- **Modules (projects with folders):** a folder under `src/` is a module; its files see each other. From another module: `use billing` then `billing::total(x)` (functions go through the module with `::`), `use billing::{Invoice}` (types by name), nested `use billing/tax` then `tax::rate()`, package `use labels` then `labels::shown(x)`. A native leaf package is used the same way, and its capability is imported by name too (`use slug_leaf::{Slug}`). Only `pub` leaves a folder: a function, a type, a field (`pub id: Int`) and a method; a struct with private fields is built by a `pub fn` of its module; `pub` is an error on a method of `impl Shape for Circle`. Files directly in `src/` cannot be imported.
- **Constants:** a top-level `const MAX: Int = 10` (type required, `pub const` for other modules) holds a value known when the program is compiled: literals, operators, other `const`s, list/map/tuple/struct/enum literals of them, no calls. Use `MAX` in its module, `limits::MAX` from another (after `use limits`); `MAX = 2` is an error, copy it into a `var`; a `const` can be a parameter default and counts as a constant in `requires`.
- **Primitives:** `Int` (`42`; `Int.from_decimal(d)`, `Int.from_float(f)` cut off the fraction; bits with Rust's operators and precedence `a & b`, `a | b`, `a ^ b` (NOT a power: `x.pow(y)`), `n << k`, `n >> k` (sign kept), `!n` (every bit), `x |= flag`; `+ - *` stop on overflow, `a.wrapping_add(b)`/`wrapping_sub`/`wrapping_mul` wrap for hashes), `Float` (`3.14`, `Float.from_int(n)`, `Float.from_decimal(d)`; `f.round()`/`f.floor()`/`f.ceil()` return an `Int`), `Decimal` (`19.99d`, `0d`, `"${19.99d}" == "19.99"`, `Decimal.from_int(n)`, `Decimal.parse(s) -> Decimal?` (every `parse` reads plain digits only: `"-19.99"` yes, `" 7"`/`"+7"`/`"5d"` are `None`; `Int.parse("ff", 16)` reads a base, `n.to_base(16)` writes one, `Bool.parse(s) -> Bool?`), `d.round(2)` rounds AND keeps 2 digits: `"${19.9d.round(2)}" == "19.90"`; `d.floor()`/`d.ceil()` return an `Int`), `BigInt` (any size, for what overflows an `Int`: `BigInt.parse(s, base = 10) -> BigInt?`, `BigInt.from_int(n)`, `+ - * / %` and `<` between two `BigInt`s only, NO `b + 1`; `use std/math` for `b.pow(n)`, `b.to_base(16)`, `b.to_int() -> Int?`; JSON a string), NO `as` casts, NO `.to_int()`/`.to_float()` (the one exception: `b.to_int() -> Int?` of a `BigInt`), `f.to_fixed(2)` is a `Float` as TEXT with 2 digits (a `Decimal` uses `d.round(2)`), `Bool`, `String` (`"hi ${x}"` is the ONLY way from a value to text: NO `.to_string()`; auto-dedented `"""..."""`, `s.chars() -> List<String>` is the ONLY way through its characters: NO `for c in s`, NO `s.split("")`; with `use std/text` positions count characters: `s.slice(start, end)`, `s.index_of(part) -> Int?`, `s.pad_start(width, "0")`, `s.split_once("=") -> (String, String)?`, `s.lines()` (no `\n`/`\r\n`); NO `s[i]`, NO `s.substring`), `Bytes` (`Bytes.from_utf8(s)`, `bytes.to_utf8()`, `bytes.is_utf8()`; `bytes.to_base64()`/`to_base64_url(false)`/`to_base32()`/`to_hex()`/`to_quoted_printable()` write text, `Bytes.from_base64(s) -> Bytes?` and the other `from_*` read it back, padded or not; numbers: `Bytes.from_int(n, 4, little_endian = false)`, `data.read_int(offset, 4) -> Int?`, `read_uint`, `Bytes.from_varint(n)`, `data.read_varint(offset) -> (Int, Int)?`; `a + b` joins, `data.slice(start, end)`, `index_of`/`last_index_of(part) -> Int?`, `contains`, `starts_with`, `ends_with`, `split(separator) -> List<Bytes>`, positions in bytes), `DateTime` (`DateTime.parse("2026-11-28T12:00:00Z") -> DateTime?`, `DateTime.from_unix(sec)`, `t + Duration.hours(1)`, `later - earlier` is a `Duration`, `t.hour(zone)`, `t.date(zone)`, `t.format("%Y-%m-%d %H:%M", zone)`, `DateTime.parse(text, "%d.%m.%Y", zone)`), `Date` (`Date.parse("2026-01-31")`, `d.add_months(1)`, `d.weekday()`, `d.at(9, 0, 0, zone)`), `Duration` (`Duration.minutes(5)`, prints `5m0s`), `Zone` (`Zone.named("Europe/Berlin") -> Zone?`), `Html`, `Json`, `()` (no value: `-> Result<(), Error>`; NO `Unit`/`void`).
- **Generics:** `fn max<T: Ordered>(a: T, b: T) -> T`, `fn has<T: Equatable>(items: List<T>, x: T) -> Bool`, `impl<T: Ordered> Box { ... }`: one bound per parameter, `Ordered` (`Int`, `Float`, `Decimal`, `String`, `DateTime`, `Date`, `Duration`) includes `Equatable` (no function or interface value inside). A bare `T` cannot be compared with `==` or `<` (error: write `<T: Equatable>` / `<T: Ordered>`); an interface is not a bound (take it as the parameter type: `fn f(x: Named)`).
- **Optionals & Results:** `T?` (`Some(v)` / `None`), `x?.field`, `x?.method()`, `a ?? b ?? fallback`, `x != None`. `Result<T, E>` (`Ok(v)` / `Err(e)`), `?` early-return unwrap. NO methods on `T?`/`Result` (no `unwrap_or`, `is_some`, `ok_or`, `is_ok`, `map`): use `??`, `let ... else`, `?`, `match`. A `Result` statement must be used (`?`, `match`, or `let _ = ...`), also as the last line of a `test`. Automatic closure `!Capability` inference & `concurrent(a(), b())` / `concurrent(fn() { ... }, fn() { ... })`; a pool over a list is `concurrent_each(items, 4, fn(item) { ... }) -> List<R>` (results in order, at most 4 at a time; NO mutexes, NO channels); a value shared by requests and tasks is `!State` of `std/state`: `State.update("hits", 0, fn(n) { n + 1 })`, `State.get<T>(name) -> T?`, `State.set(name, v)`, `State.get_or_init(name, fn() { load() })` (runs once).
- **Collections (Safe Indexing!):**
  - `List<T>` (`[1, 2]`): `items[i]` returns **`T?`** (unwrap via `??` or `let Some(x) = items[0] else`); on a `var` an element is a place you can change in place: `cs[0].n = 5`, `cs[0].n += 1`, `grid[1][2] = 7`, `m["a"][0] = 3`, `cs[0].inc()` (a `mut self` method); a missing index or key on the way is a runtime error; through a `let` it is an error (write `var`). Base methods: `.len()`, `.push(x)`/`pop()` (on `var`), NO `.map`/`.filter`: change a list with `for` (`continue` skips an element). `use std/list` adds `.is_empty()`, `.contains(x)`, `.join(sep)` (on `List<String>`), `.sum()`, `.sort_by(fn(a, b) { a.n - b.n })` (returns an `Int`: negative when `a` comes first), `.sort_by_key(fn(x) { ... })`, `.any(fn(x) { ... })`, `.all(fn(x) { ... })`, `.find(fn(x) { ... })`, `.fold(init, fn(acc, x) { ... })`, `.group_by(fn(x) { ... })`, `.index_of(x) -> Int?`, `.slice(start, end)` (insert/delete = `xs.slice(0, i) + [x] + xs.slice(i)`), `.reverse()`, `.min()`/`.max() -> T?`, `.dedupe()`, `.chunk(n)`, `.is_sorted()`, `.binary_search(x) -> (Int, Bool)`, priority queue `q = q.heap_push(x, fn(x) { key })`/`q = q.heap_pop(fn(x) { key })` with `q[0]` the smallest; natural sort is `.sort_by_key(fn(x) { x })`; numbers, `Duration`, `String`, `Date` and `DateTime` have `a.min(b)`/`a.max(b)` and `a.compare(b)` (`-1`/`0`/`1`, a `sort_by` comparator: `x.name.compare(y.name)`), without import.
  - `Map<K, V>` (`{"k": v}`, empty `{}`): `m[k]` returns **`V?`**. Mutate `var m: Map<String, Int> = {}` via `m[k] = v` (NO `.insert`). Equal maps ignore order (`{"a": 1, "b": 2} == {"b": 2, "a": 1}`). Base methods: `.len()`, `.remove(k)`; `use std/map` adds `.contains_key(k)`, `.is_empty()`, `.keys()`, `.values()`, `.merge(other)`. NO `.get(k)` on maps or lists: index. Walk it ONLY with `for (k, v) in m { ... }` (insertion order; `for (k, _) in m` for keys; `.keys()` and `.values()` are lists). NO `.iter()`/`.into_iter()`/`.collect()` on lists or maps: use them directly.

## 2. Structs, Enums, `interface`, `impl` & Copy-on-Write (`let` vs `var`)
```rust,continues
pub struct Item { pub sku: String, pub price: Decimal, pub qty: Int = 1, pub note: String? = None }
pub enum Status { Pending, Paid { receipt_id: String }, Failed(String) } // JSON: {"type":"Paid","receipt_id":"..."}; all-unit `enum Channel { Email, Post }` → "Email"

pub interface Notifier {
    fn notify(self, msg: String) -> Result<(), Error> !Http
}

impl Item {
    pub fn subtotal(self) -> Decimal { self.price * Decimal.from_int(self.qty) }
    pub fn add_qty(mut self, extra: Int) { self.qty += extra }
}

pub fn draft_item() -> Item {
    let base = Item { sku: "A1", price: 9.50d }
    var draft = Item { ...base, qty: 2 }
    draft.add_qty(1)
    draft
}
```
- **One spelling:** others are errors: `use x::{Name}` (braces), `!A, !B` (a `!` each), commas between fields, variants and `match` arms, NO `,` right before `)`/`]`/`}`, `if n > 1 {` and `for x in xs {` (no parentheses), `Point { x: x }` in a struct value (no shorthand), `Point { x: x }` in a pattern (write `Point { x }`), a `main` with a result (print with `println`), `+` and `+=` on texts (write `"${a}${b}"`, `s = "${s}b"`), two statements on one line, `1000`/`1.5` (no `_`, no `1.50`), `fn(Int) -> ()`, `impl<T> Box {` (no `<T>` on the type).
- Warnings are advice and the program still runs: `done == true` (write `done`), `match` on a `Bool` (write `if`), `Decimal.from_int(1)` (write `1d`), `fn(x) { double(x) }` (write `double`), `p = Point { ...p, x: 2 }` (write `p.x = 2`), a binding that is never read (write `_`), a `var` that is never changed, an effect that is never used, a function named `map`/`filter` over a list and a function (write `for`), a statement whose value is dropped and does nothing (`1 + 2`). `concurrent` of fewer than two calls is an error. A habit from another language (`null`, `===`, `.length`, `t.0`, `(x) => ...`, `a ? b : c`, `[.., last]`) is one error whose help names the RustScript form; a run-time error ends with `at file:line:col`.
- **NOT Rust:** NO `&` references/borrows (`a & b` is the bit and of two `Int`s), NO `let mut` (always use `var`), NO `|x|` closures (always use `fn(x) { ... }`), NO `assert_eq!` `!` macros (call `assert_eq(a, b)`), NO `::new()` on `List`/`Map`/`String` (use `[]`, `{}`, `""` with the type on the binding: `var m: Map<String, Int> = {}`), NO Rust type names (`Vec<T>`/`HashMap<K, V>`/`Option<T>`/`i64`/`bool` are `List<T>`/`Map<K, V>`/`T?`/`Int`/`Bool`), NO changing an outer `var` inside a closure (closures capture values: return the new value or use `.fold`).

## 3. Control Flow & `<Html>` Views (Quote Static Text in `<Html>`!)
```rust,continues
// `for` is the ONLY loop (NO `while`, NO `loop`): `for i in 0..n { ... }` repeats n times (the range `0..n` is a `List<Int>`, end NOT included). It is an expression returning `List<U>` when tail has a value (`continue` skips items):
pub fn show_cart(cart: List<Item>, raw_id: String) -> Result<Response, Error> {
    let lines: List<String> = for it in cart {
        if it.qty <= 0 { continue }
        "${it.sku}: ${it.subtotal()}"
    }
    // `let ... else` keeps happy path flat (`else` MUST diverge with `return`, `break`, or `continue`):
    let Some(id) = Int.parse(raw_id) else { return Ok(http::bad_request("invalid id")) }
    Ok(http::json({ "id": "${id}", "lines": lines.join(",") }))
}

// `<Html>` auto-escapes Strings and splices Html / List<Html>. Static text inside tags MUST be `"..."` or `${expr}`.
// `view.render() -> String` is the only Html method (tests: `assert(CartView(items).render().contains("Your Cart"))`):
pub fn CartView(items: List<Item>) -> Html {
    <section class="cart">
        <h1>"Your Cart"</h1>
        <ul>${for it in items { <li data-sku=${it.sku}><strong>${it.sku}</strong>"${it.qty}x"</li> }}</ul>
    </section>
}
```

## 4. Standard Modules: `Cap.method(...)` = Effect (`!Cap` on Callers Unless Discharged by `mock`), `module::function(...)` = NO Effect (NEVER `Http.json`, `Json.encode`)
- `Error`: `pub struct Error { pub message: String, pub kind: ErrorKind = ErrorKind::Internal }` with `pub enum ErrorKind { Invalid, NotFound, Conflict, Internal }` (shared across `Sql`, `Http`, `Json`, `Crypto`, `Fs`, `Env`, `Proc`; import `ErrorKind` like `Error`; a module that imports one of them cannot declare its own `Error`: name it `AppError`). `json::decode` errors are `Invalid`, a duplicate unique key of `Sql` is `Conflict`, the rest `Internal`. An `Err` of `routes` is a `400` (`Invalid`), `404` (`NotFound`) or `409` (`Conflict`) with `{"error":"<message>"}`, an `Internal` one a `500` with `{"error":"internal error"}`: `None => Err(Error { message: "degree ${id} not found", kind: ErrorKind::NotFound })`.
- `Sql` (`!Sql`): `Sql.query<T>(sql, params = []) -> Result<List<T>, Error>`, `Sql.query_optional<T>(sql, params = []) -> Result<T?, Error>`, `Sql.execute(sql, params = []) -> Result<Int, Error>` (one statement), `Sql.execute_batch(sql) -> Result<(), Error>` (several, no params), `Sql.transaction(fn() { ... }) -> Result<T, Error>` (the body's `Ok` commits, `Err` or `?` rolls back; under `mock Sql` the body runs against the arms). (`params` accepts mixed scalars `[1, "abc", 9.99d, None]`; rows decode into any `struct` by column name; a `Decimal` is stored as TEXT, so keep amounts SQL sorts or sums as `Int` cents; an enum whose variants carry no data is a param and a field, stored as TEXT holding the variant name).
- `std/http`: functions (NO `!`, ALWAYS `http::`): `http::json(val, status = 200)`, `http::html(h, status = 200)`, `http::text(s, status = 200)`, `http::bad_request(msg)`, `http::not_found(msg = "Not found")`, `http::redirect(loc, status = 302)`, `http::bytes(...)`, `http::parse_query(form_body) -> Map<String, String>`, `http::parse_multipart(...)`, `build_multipart(parts) -> (String, Bytes)`, `content_type_of(file_name) -> String?`, `extension_of(content_type) -> String?`, `http::sse(...)`, `http::sse_stream(...)`.
- Server (`rsc dev`, built executables): plain HTTP by default; HTTPS with `--tls-cert cert.pem --tls-key key.pem` (or `RSC_TLS_CERT`/`RSC_TLS_KEY`); `--body-limit <bytes>` (`RSC_BODY_LIMIT`, default 10 MiB, larger body = `400`).
  - Capability (`!Http`): `Http.get(url, headers = {}, timeout_ms = 30000) -> Result<Response, Error>` (any status is `Ok`), `Http.post_json<T, R>(url, body, headers = {}, timeout_ms = 30000) -> Result<R, Error>` (a non-2xx status is `Err`; an empty body is `Ok(())` for `R = ()`, written or inferred), `Http.put_json<T, R>` and `Http.patch_json<T, R>` (same parameters and rules as `post_json`), `Http.delete(url, headers = {}, timeout_ms = 30000) -> Result<Response, Error>` (like `get`), `Http.send(ClientRequest { method, url, body: Bytes, headers, timeout_ms, redirects = 5, tls: Tls { root_certificates, client_certificate, client_key, insecure_accept_any_certificate } }) -> Result<Response, Error>` (any method and body, any status is `Ok`), `Http.static_file(dir, req) -> Response?`.
  - Types: `SseEvent`, `MultipartPart`.
  - `Request`: fields `method` (`Method::Get|Post|Put|Patch|Delete`), `path: String`, `segments: List<String>`, `query: Map<String, String>` (URL-decoded), `headers: Map<String, String>`, `body: String`; helpers `Request.get("/a?k=v")`, `Request.post("/a", body)`, `req.with_header(k, v)`, `req.accepts_html()`. `Response`: `status`, `headers`, `body`, `res.body_text()`.
- `std/json`: `json::encode(val, indent = "") -> String` (`"  "` indents; a parsed `Json` encodes as the JSON it holds), `json::decode<T>(raw) -> Result<T, Error>`, `json::parse(raw) -> Result<Json, Error>`; PATCH body field: `use std/json::{Patch}`, `note: Patch<String>` decodes missing → `Patch::Absent`, `null` → `Patch::Null`, value → `Patch::Set(v)` (encode leaves `Absent` out; NO `Patch<String?>`, NO `Patch` as SQL param: `match` it).
- `std/crypto`: on `Bytes`: `crypto::hash(data, Hash::Sha256)` (`Md5`, `Sha1`, `Sha224`…`Sha512`, `Sha3_224`…`Sha3_512`), `crypto::hmac(key, message, Hash::Sha256)`, `crypto::shake(data, length, 256)`, `crypto::checksum(data, Checksum::Crc32) -> Int` (`Crc32c`, `Crc64Iso`, `Crc64Ecma`, `Adler32`, `Fnv32`, `Fnv32a`, `Fnv64`, `Fnv64a`), `crypto::constant_time_equal(a, b)` for secrets, `crypto::hkdf(secret, salt, info, length) -> Result<Bytes, Error>`, `crypto::pbkdf2(password, salt, iterations, length)`, `crypto::open(key, sealed, associated, Cipher::AesGcm) -> Result<Bytes, Error>`; keys `PrivateKey`/`PublicKey { kind: KeyKind, der: Bytes }` (PKCS#8/SPKI DER, PEM via `encoding::parse_pem`; `KeyKind::Ed25519`, `X25519`, `P256`, `P384`, `Rsa`): `crypto::parse_private_key(der)`, `parse_public_key(der)`, `public_key(key)`, `verify(public, message, signature, Hash::Sha256, RsaPadding::Pss) -> Bool`, `decrypt(key, ciphertext) -> Result<Bytes, Error>` (RSA-OAEP), `shared_secret(key, peer)`; `crypto::parse_certificate(der) -> Result<Certificate, Error>` (`subject`, `issuer`, `not_after`, `dns_names`, `public_key: PublicKey?`, …), `crypto::issued_by(certificate, issuer) -> Bool`, `crypto::verify_password(pw, hash)`; text in, hex out: `crypto::hash(Bytes.from_utf8(s)).to_hex()`; `!Crypto`: `Crypto.hash_password(pw) -> Result<String, Error>`, `Crypto.random_token(bytes = 32) -> String`, `Crypto.seal(key, plaintext, associated, Cipher::AesGcm) -> Result<Bytes, Error>` (random nonce inside; `ChaCha20Poly1305`), `Crypto.generate_key(KeyKind::Ed25519, bits = 2048) -> PrivateKey`, `Crypto.sign(key, message, Hash::Sha256, RsaPadding::Pss) -> Result<Bytes, Error>` (ECDSA as `r`‖`s`; `RsaPadding::Pkcs1v15` for RS256), `Crypto.encrypt(public, message) -> Result<Bytes, Error>` (RSA-OAEP).
- `std/url`: `url::parse(text) -> Result<Url, Error>` (`scheme`, `user`, `host`, `port: Int?`, `path`, `query: Map<String, List<String>>`, `fragment`), `url::build(url)`, `url::parse_query`/`build_query` (every value of a key), `url::escape`/`unescape` (query value, space is `+`), `url::escape_path`/`unescape_path` (one segment); `req.query_all[k]` is every value of a repeated query key, `req.query[k]` the last.
- `std/encoding`: `encoding::parse_csv(text, separator = ",") -> Result<List<List<String>>, Error>`, `encoding::build_csv(rows, separator = ",")`, `encoding::parse_pem(text) -> Result<List<PemBlock>, Error>` (`label`, `headers`, `data: Bytes`), `encoding::build_pem(blocks)`, `encoding::build_table(rows, gap = 2, align_right = [])` (aligned columns for a terminal, widths in characters), `encoding::parse_der(data) -> Result<DerValue, Error>` / `encoding::build_der(value) -> Result<Bytes, Error>` (ASN.1 DER tree: `Sequence(List<DerValue>)`, `Integer(Int)`, `BigInteger(Bytes)`, `ObjectIdentifier("1.2.840.113549")`, `OctetString`, `BitString { data, length }`, `Tagged { number, children }`, …; an extension's `OctetString` is read with `parse_der` again).
- `std/math`: `math::PI`, `E`, `MAX_INT`, `MIN_INT`, `MAX_FLOAT`, `SMALLEST_FLOAT`, `EPSILON`, `INFINITY`, `NAN`; methods of `Float`: `sqrt`, `cbrt`, `pow(y: Float)`, `exp`, `exp_m1`, `log(base = math::E)`, `log_1p`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `y.atan2(x)`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, `hypot`, `is_nan`, `is_infinite`, `is_finite`, `to_bits`; `math::float_from_bits(n)`; methods of `Int` on its 64 bits that have no operator: `shift_right_unsigned(n)` (zeros come in), `rotate_left(n)`, `count_ones`, `leading_zeros`, `trailing_zeros`, `bit_length`, `reverse_bits`, `reverse_bytes`. NaN and infinities are values, never a stop.
- `std/random`: `!Random`: `Random.int(start, end)` (`end` excluded, like `start..end`; `end > start`), `Random.float()` (0.0 up to 1.0), `Random.choice(items) -> T?` (`None` for an empty list), `Random.shuffle(items)`, `Random.bytes(count) -> Bytes` (keys, nonces); no seed: `mock Random { int(start, _end) => start }` in tests.
- `std/path`: `path::join(["src", name])` (empty parts left out, cleaned), `path::clean(p)`, `path::dir(p)`, `path::base(p)`, `path::ext(p)` (`".gz"`, `""` without one), `path::is_abs(p)`, `path::relative(base, target) -> Result<String, Error>`, `path::matches("*.rsx", name)` (`*`/`?` never cross `/`); `/` only, nothing touches the disk.
- `std/archive`: `archive::compress(data, Compression::Gzip, level = 6)` (`Gzip`/`Zlib`/`Deflate`), `archive::decompress(data, format, limit) -> Result<Bytes, Error>`, `archive::read_zip(data)`/`read_tar(data) -> Result<List<Entry>, Error>`, `archive::write_zip(entries)`/`write_tar(entries) -> Result<Bytes, Error>` with `Entry { name, data }`; `.tar.gz` = `read_tar(archive::decompress(data)?)`.
- `std/regex`: `let re = regex::parse("(?<y>\\d{4})-(\\d{2})")?` (RE2: linear time, no back references; bad pattern `Invalid`), `regex::is_match(re, text)`, `regex::find(re, text) -> Match?` (`text`, `start`, `end` in characters, `groups[1]`, `named["y"]`), `regex::find_all(re, text, limit)`, `regex::replace(re, text, "$2/\${y}", limit)`, `regex::split(re, text, limit)`, `regex::escape(text)`.
- `std/html`: `html::escape(text)` (what `<Html>` writes for `${text}`, for HTML built outside a literal), `html::unescape("caf&eacute; &#x1F600;")` (every named and numbered reference with its `;`).
- `std/xml`: `xml::decode<Feed>(raw)?` (field = attribute or child element of its name, `List` = every such child, field `text` = the element's text), `xml::encode(value, "feed")` (fields as child elements), `xml::parse(raw) -> Result<XmlElement, Error>` (`name`, `attributes`, `children: List<XmlNode>` with `XmlNode::Element`/`XmlNode::Text`), `xml::build(root)`; DOCTYPE and unknown entities are `Invalid`.
- `std/template`: `let t = template::parse("Hi {{name}}{{#items}} {{.}}{{/items}}{{^paid}} (unpaid){{/paid}}")?` (logic-less: `{{a.b}}`, `{{#list}}` per element, `{{#flag}}`/`{{#optional}}` once, `{{^x}}` inverted, `{{! comment }}`; no partials, no `{{{raw}}}`), `template::render_text(t, data)?` (struct or `Map`), `template::render_html(t, data)? -> Html` (escaped like `<Html>`, `javascript:` URLs become `#`; placeholder in `<script>`, `on...`/`style` or unquoted attributes is `Invalid`); a missing name is `Invalid`.
- `std/net`: `net::parse_ip(text)?` (`text`, `version`, `bytes`, `is_private`, `is_loopback`, …), `net::parse_prefix("10.0.0.0/8")?`, `net::contains(prefix, ip)`; `!Net`: `Net.lookup(host)?`, `Net.connect("host:port")?` → `Connection`, `Net.write(c, bytes)?`, `Net.read(c, max, timeout_ms)?` (empty = closed), `Net.close(c)`, `Net.exchange_datagram(address, bytes)?` (UDP).
- `std/mail`: `mail::parse_address("Ada <ada@example.com>")?` (`name`, `email`), `mail::parse_address_list(text)?`, `mail::format_address(address)`, `mail::parse_message(raw)?` (`headers: Map<String, List<String>>` lowercase, `body`); `!Mail`: `Mail.send(SmtpServer { host, port = 587, security = Security::StartTls, user, password }, Message { from, to, cc, bcc, subject, text, html, attachments })?`.
- `std/image`: `image::decode(bytes)?` -> `Image { width, height, pixels }` (RGBA; PNG, JPEG, GIF; `max_pixels = 40000000`), `image::format_of(bytes) -> ImageFormat?`, `image::encode(img, ImageFormat::Jpeg, 80)?`, `image::new(w, h, Color { red, green, blue })`, `pixel(img, x, y) -> Color`, `set_pixel`, `crop(img, x, y, w, h)`, `resize(img, w, h)`, `draw(onto, img, x, y)` — all pure, new image each time.
- `std/env`: `env::parse_args(Env.args())?` -> `Args { flags: Map<String, String>, positional: List<String> }`; flags are `--name=value` or `--name` (`"true"`), NO `--name value`, NO `-v`; after `--` all positional.
- `std/list`, `std/map`, `std/text` add methods to `List`, `Map`, `String` (see section 1); a file says `use std/text` to call `s.trim()`; a `String` has only `.len()`, `.min`, `.max` and `.compare` without it.
- `Fs` (`!Fs`): `read_text(p)`, `write_text(p, s)`, `exists(p) -> Bool`, `list_dir(p)`, `create_dir_all(p)`, `remove(p)`, `temp_dir() -> String`, `metadata(p)?.mode` (permission bits), `set_mode(p, Int.parse("755", 8) ?? 0)` (no octal literal), `link(target, p)` (symbolic), `read_link(p)`, `read_static(p)?` (a file of the `--static` folder, bundled into the executable by `rsc build --static`; no `include_str!`).
- `Env` (`!Env`): `Env.get(k) -> String?`, `Env.require(k) -> Result<String, Error>`, `Env.args() -> List<String>` (the program's own arguments: `rsc run app.rsx a b` gives `["a", "b"]`), `Env.home_dir()?`, `Env.user_name()?`, `Env.hostname()?`, `Env.exit(status)` (0..255, ends the program at once; no `std::process::exit`).
- `Clock` (`!Clock`): `Clock.now() -> DateTime`, `Clock.unix_ms() -> Int`, `Clock.sleep_ms(ms)`, `Clock.monotonic() -> Duration` (elapsed: `Clock.monotonic() - start`), `Clock.local_zone() -> Zone`.
- `Proc` (`!Proc`): `Proc.run(prog, args = []) -> Result<ProcOutput, Error>`. `Log` (`!Log`): `Log.info(msg, fields = {})`.

## 5. Routing & Deterministic `test` + `mock` (`?` Allowed Inside `test`!)
```rust,continues
pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["items", raw]) => {
            let Some(id) = Int.parse(raw) else { return Ok(http::bad_request("bad id")) }
            let Some(row) = Sql.query_optional<Item>("SELECT sku, price, qty FROM item WHERE id = ?", [id])? else {
                return Ok(http::not_found())
            }
            Ok(http::json(row))
        }
        _ => Ok(http::not_found()),
    }
}

test "GET /items/:id returns 200 and 404 deterministically" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] { Ok(Some(Item { sku: "A1", price: 10.00d })) } else { Ok(None) }
        }
    } in {
        assert_eq(routes(Request.get("/items/1"))?.status, 200)
        assert_eq(routes(Request.get("/items/9"))?.status, 404)
    }
}
```
- A `mock` handler may change a `var` of the test to count or record calls (`var calls = 0` before the `mock`, `calls += 1` in the handler, `assert_eq(calls, 2)` after it). A closure `fn(x) { ... }` may not.
- `skip("reason")` (only inside a `test`) ends a test that cannot run here; reported as `SKIP`, not a failure. NO `#[ignore]`.
