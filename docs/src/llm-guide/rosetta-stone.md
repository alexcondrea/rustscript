# 100-Line Rosetta Stone (LLM System Prompt)

Copy-paste this compact reference into any LLM system prompt or `AGENTS.md` to get high first-try (`pass@1`) RustScript code generation.

---

```markdown
# RustScript (`.rsx`) — 100-Line Rosetta Stone

## 1. Imports (ONLY these `std/...` modules, `rsc.toml` packages or folders of the project; any other `use` line is an error), Types & Literals (NO `;`)
use std/sql::{Sql}
use std/http::{Method, Request, Response, SseEvent, MultipartPart, Error}
use std/json
use std/crypto
use std/fs::{Fs}
use std/env::{Env}
use std/clock::{Clock}
use std/proc::{Proc, ProcOutput}
use std/log::{Log}

- Modules (projects with folders): a folder under `src/` is a module; its files see each other. From another module: `use billing` then `billing::total(x)` (functions go through the module with `::`), `use billing::{Invoice}` (types by name), nested `use billing/tax` then `tax::rate()`, package `use labels` then `labels::shown(x)`. A native leaf package is used the same way, and its capability is imported by name too (`use slug_leaf::{Slug}`). Only `pub` leaves a folder: a function, a type, a field (`pub id: Int`) and a method; a struct with private fields is built by a `pub fn` of its module; `pub` is an error on a method of `impl Shape for Circle`. Files directly in `src/` cannot be imported.
- Primitives: `Int` (`42`; `Int.from_decimal(d)`, `Int.from_float(f)` cut off the fraction; bits with Rust's operators and precedence `a & b`, `a | b`, `a ^ b` (NOT a power: `x.pow(y)`), `n << k`, `n >> k` (sign kept), `!n` (every bit), `x |= flag`; `+ - *` stop on overflow, `a.wrapping_add(b)`/`wrapping_sub`/`wrapping_mul` wrap for hashes), `Float` (`3.14`, `Float.from_int(n)`, `Float.from_decimal(d)`; `f.round()`/`f.floor()`/`f.ceil()` return an `Int`), `Decimal` (`19.99d`, `0d`, `Decimal.from_int(n)`, `Decimal.parse(s) -> Decimal?` (every `parse` reads plain digits only: `"-19.99"` yes, `" 7"`/`"+7"`/`"5d"` are `None`; `Int.parse("ff", 16)` reads a base, `n.to_base(16)` writes one, `Bool.parse(s) -> Bool?`), `d.round(2)` rounds AND keeps 2 digits: `"${19.9d.round(2)}" == "19.90"`; `d.floor()`/`d.ceil()` return an `Int`), NO `as` casts, NO `.to_int()`/`.to_float()`, `f.to_fixed(2)` is a `Float` as TEXT with 2 digits (a `Decimal` uses `d.round(2)`), `Bool`, `String` (`"hi ${x}"` is the ONLY way from a value to text: NO `.to_string()`; auto-dedented `"""..."""`, `s.chars() -> List<String>` is the ONLY way through its characters: NO `for c in s`, NO `s.split("")`; with `use std/text` positions count characters: `s.slice(start, end)`, `s.index_of(part) -> Int?`, `s.pad_start(width, "0")`, `s.split_once("=") -> (String, String)?`, `s.lines()` (no `\n`/`\r\n`); NO `s[i]`, NO `s.substring`), `Bytes` (`Bytes.from_utf8(s)`, `bytes.to_utf8()`, `bytes.is_utf8()`; `bytes.to_base64()`/`to_base64_url(false)`/`to_base32()`/`to_hex()`/`to_quoted_printable()` write text, `Bytes.from_base64(s) -> Bytes?` and the other `from_*` read it back, padded or not; numbers: `Bytes.from_int(n, 4, little_endian = false)`, `data.read_int(offset, 4) -> Int?`, `read_uint`, `Bytes.from_varint(n)`, `data.read_varint(offset) -> (Int, Int)?`; `a + b` joins, `data.slice(start, end)`, `index_of`/`last_index_of(part) -> Int?`, `contains`, `starts_with`, `ends_with`, `split(separator) -> List<Bytes>`, positions in bytes), `DateTime` (`DateTime.parse(...) -> DateTime?`, `DateTime.from_unix(sec)`, `t + Duration.hours(1)`, `later - earlier` is a `Duration`, `t.hour(zone)`, `t.date(zone)`, `t.format("%Y-%m-%d %H:%M", zone)`, `DateTime.parse(text, "%d.%m.%Y", zone)`), `Date` (`Date.parse("2026-01-31")`, `d.add_months(1)`, `d.weekday()`, `d.at(9, 0, 0, zone)`), `Duration` (`Duration.minutes(5)`, prints `5m0s`), `Zone` (`Zone.named("Europe/Berlin") -> Zone?`), `Html` (`view.render() -> String`), `Json`, `()` (no value: `-> Result<(), Error>`; NO `Unit`/`void`).
- Optionals & Results: `T?` (`Some(v)` / `None`), `x?.field`, `x?.method()`, `a ?? b ?? fallback`, `x != None`. `Result<T, E>` (`Ok(v)` / `Err(e)`), `?` early-return unwrap. NO methods on `T?`/`Result` (no `unwrap_or`, `is_some`, `ok_or`, `is_ok`, `map`): use `??`, `let ... else`, `?`, `match`. A `Result` statement must be used (`?`, `match`, or `let _ = ...`), also as the last line of a `test`. Automatic closure `!Capability` inference & `concurrent(fn() { ... }, fn() { ... })`; a pool over a list is `concurrent_each(items, 4, fn(item) { ... }) -> List<R>` (results in order, at most 4 at a time; NO mutexes, NO channels); a value shared by requests and tasks is `!State` of `std/state`: `State.update("hits", 0, fn(n) { n + 1 })`, `State.get<T>(name) -> T?`, `State.set(name, v)`, `State.get_or_init(name, fn() { load() })` (runs once).
- Collections (Safe Indexing — returns `T?` / `V?`):
  - `List<T>` (`[1, 2]`): `items[i] -> T?`. Base methods: `.len()`, `.push(x)`/`.pop()` (on `var`), NO `.map`/`.filter`: change a list with `for` (`continue` skips an element). `use std/list` adds `.is_empty()`, `.contains(x)`, `.join(sep)`, `.sum()`, `.sort_by(fn(a, b) { a.n - b.n })` (returns an `Int`: negative when `a` comes first), `.sort_by_key(fn(x) { ... })`, `.any(...)`, `.all(...)`, `.find(...)`, `.fold(init, fn(acc, x) { ... })`, `.group_by(fn(x) { ... })`, `.index_of(x) -> Int?`, `.slice(start, end)` (insert/delete = `xs.slice(0, i) + [x] + xs.slice(i)`), `.reverse()`, `.min()`/`.max() -> T?`, `.dedupe()`, `.chunk(n)`, `.is_sorted()`, `.binary_search(x) -> (Int, Bool)`, priority queue `q = q.heap_push(x, fn(x) { key })`/`q = q.heap_pop(fn(x) { key })` with `q[0]` the smallest; natural sort is `.sort_by_key(fn(x) { x })`; numbers, `Duration`, `String`, `Date` and `DateTime` have `a.min(b)`/`a.max(b)` and `a.compare(b)` (`-1`/`0`/`1`, a `sort_by` comparator: `x.name.compare(y.name)`), without import; without the `use`, they are "no method" errors.
  - `Map<K, V>` (`{"k": v}`, empty `{}`): `m[k] -> V?`. Mutate `var m: Map<String, Int> = {}` via `m[k] = v` (NO `.insert`). Base methods: `.len()`, `.remove(k)`; `use std/map` adds `.contains_key(k)`, `.is_empty()`, `.keys()`, `.values()`, `.merge(other)`. NO `.get(k)` on maps or lists: index. Walk it ONLY with `for (k, v) in m { ... }` (insertion order; `for (k, _) in m` for keys; `.keys()` and `.values()` are lists). NO `.iter()`/`.into_iter()`/`.collect()` on lists or maps: use them directly.

## 2. Structs, Enums, `interface`, `impl` & CoW (`let` vs `var`)
pub struct Item { pub sku: String, pub price: Decimal, pub qty: Int = 1, pub note: String? = None }
pub enum Status { Pending, Paid { receipt_id: String }, Failed(String) } // JSON: {"type":"Paid","receipt_id":"..."}; all-unit `enum Channel { Email, Post }` → "Email"
pub interface Notifier { fn notify(self, msg: String) -> Result<(), Error> !Http }
impl Item {
    pub fn subtotal(self) -> Decimal { self.price * Decimal.from_int(self.qty) }
    pub fn add_qty(mut self, extra: Int) { self.qty += extra }
}
- One spelling, others are errors: `use x::{Name}` (braces), `!A, !B` (a `!` each), commas between fields, variants and `match` arms, NO `,` right before `)`/`]`/`}`, `if n > 1 {` and `for x in xs {` (no parentheses), `Point { x: x }` in a struct value (no shorthand), `Point { x: x }` in a pattern (write `Point { x }`), a `main` with a result (print with `println`), `+` and `+=` on texts (write `"${a}${b}"`, `s = "${s}b"`), two statements on one line, `1000`/`1.5` (no `_`, no `1.50`), `fn(Int) -> ()`, `impl<T> Box {` (no `<T>` on the type).
- Warnings are advice and the program still runs: `done == true` (write `done`), `match` on a `Bool` (write `if`), `Decimal.from_int(1)` (write `1d`), `fn(x) { double(x) }` (write `double`), `p = Point { ...p, x: 2 }` (write `p.x = 2`), a binding that is never read (write `_`), a `var` that is never changed, an effect that is never used, a function named `map`/`filter` over a list and a function (write `for`), a statement whose value is dropped and does nothing (`1 + 2`). `concurrent` of fewer than two calls is an error. A habit from another language (`null`, `===`, `.length`, `t.0`, `(x) => ...`, `a ? b : c`, `[.., last]`) is one error whose help names the RustScript form; a run-time error ends with `at file:line:col`.
- NOT Rust: NO `&` references/borrows (`a & b` is the bit and of two `Int`s), NO `let mut` (always use `var`), NO `|x|` closures (always use `fn(x) { ... }`), NO `assert_eq!` macros (call `assert_eq(a, b)`), NO `::new()` on `List`/`Map`/`String` (use `[]`, `{}`, `""` with the type on the binding: `var m: Map<String, Int> = {}`), NO Rust type names (`Vec<T>`/`HashMap<K, V>`/`Option<T>`/`i64`/`bool` are `List<T>`/`Map<K, V>`/`T?`/`Int`/`Bool`), NO changing an outer `var` inside a closure (closures capture values: return the new value or use `.fold`).
let base = Item { sku: "A1", price: 9.50d }
var draft = Item { ...base, qty: 2 }
draft.add_qty(1)

## 3. Control Flow & `<Html>` Views (Quote Static Text in `<Html>`!)
// `for` is the ONLY loop (NO `while`, NO `loop`): `for i in 0..n { ... }` repeats n times (the range `0..n` is a `List<Int>`, end NOT included).
let lines: List<String> = for it in cart {
    if it.qty <= 0 { continue }
    "${it.sku}: ${it.subtotal()}"
}
let Some(id) = Int.parse(raw_id) else { return Ok(http::bad_request("invalid id")) }

pub fn CartView(items: List<Item>) -> Html {
    <section class="cart">
        <h1>"Your Cart"</h1>
        <ul>${for it in items { <li data-sku=${it.sku}><strong>${it.sku}</strong>"${it.qty}x"</li> }}</ul>
    </section>
}

## 4. Standard Modules: `Cap.method(...)` = Effect (`!Cap` on Callers Unless Discharged by `mock`), `module::function(...)` = NO Effect (NEVER `Http.json`, `Json.encode`)
- `Error`: `pub struct Error { pub message: String, pub kind: ErrorKind = ErrorKind::Internal }` with `pub enum ErrorKind { Invalid, NotFound, Conflict, Internal }` (shared across `Sql`, `Http`, `Json`, `Crypto`, `Fs`, `Env`, `Proc`; import `ErrorKind` like `Error`; a module that imports one of them cannot declare its own `Error`: name it `AppError`). `json::decode` errors are `Invalid`, a duplicate unique key of `Sql` is `Conflict`, the rest `Internal`. An `Err` of `routes` is a `400` (`Invalid`), `404` (`NotFound`) or `409` (`Conflict`) with `{"error":"<message>"}`, an `Internal` one a `500` with `{"error":"internal error"}`: `None => Err(Error { message: "degree ${id} not found", kind: ErrorKind::NotFound })`.
- `Sql` (`!Sql`): `query<T>(sql, params = [])`, `query_optional<T>(sql, params = [])`, `execute(sql, params = [])` (one statement), `execute_batch(sql)` (several, no params); a `Decimal` is stored as TEXT, so keep amounts SQL sorts or sums as `Int` cents.
- `std/http`: `http::json`, `html`, `text`, `bytes`, `sse`, `sse_stream`, `parse_multipart`, `build_multipart(parts) -> (String, Bytes)`, `content_type_of(file_name) -> String?`, `extension_of(content_type) -> String?`, `bad_request`, `not_found`, `redirect`, `parse_query`; `!Http`: `Http.get(url, headers = {}, timeout_ms = 30000)` (any status is `Ok`), `Http.post_json<T, R>(url, body, headers = {}, timeout_ms = 30000)` (a non-2xx status is `Err`; an empty body is `Ok(())` for `R = ()`, written or inferred), `Http.put_json<T, R>` and `Http.patch_json<T, R>` (as `post_json`), `Http.delete(url, headers = {}, timeout_ms = 30000)` (like `get`), `Http.send(ClientRequest { method, url, body: Bytes, headers, timeout_ms, redirects = 5, tls: Tls { root_certificates, client_certificate, client_key, insecure_accept_any_certificate } })` (any method and body, any status is `Ok`), `Http.static_file`.
- Server (`rsc dev`, built executables): plain HTTP by default; HTTPS with `--tls-cert cert.pem --tls-key key.pem` (or `RSC_TLS_CERT`/`RSC_TLS_KEY`); `--body-limit <bytes>` (`RSC_BODY_LIMIT`, default 10 MiB, larger body = `400`).
- `std/json`: `json::encode(val)` (`json::encode(val, "  ")` indents; a parsed `Json` encodes as the JSON it holds), `json::decode<T>(raw) -> Result<T, Error>`, `json::parse(raw) -> Result<Json, Error>`.
- `std/crypto`: on `Bytes`: `crypto::hash(data, Hash::Sha256)` (`Md5`, `Sha1`, `Sha224`…`Sha512`, `Sha3_224`…`Sha3_512`), `crypto::hmac(key, message, Hash::Sha256)`, `crypto::shake(data, length, 256)`, `crypto::checksum(data, Checksum::Crc32) -> Int` (`Crc32c`, `Crc64Iso`, `Crc64Ecma`, `Adler32`, `Fnv32`, `Fnv32a`, `Fnv64`, `Fnv64a`), `crypto::constant_time_equal(a, b)` for secrets, `crypto::hkdf(secret, salt, info, length) -> Result<Bytes, Error>`, `crypto::pbkdf2(password, salt, iterations, length)`, `crypto::open(key, sealed, associated, Cipher::AesGcm) -> Result<Bytes, Error>`; keys `PrivateKey`/`PublicKey { kind: KeyKind, der: Bytes }` (PKCS#8/SPKI DER, PEM via `encoding::parse_pem`; `KeyKind::Ed25519`, `X25519`, `P256`, `P384`, `Rsa`): `crypto::parse_private_key(der)`, `parse_public_key(der)`, `public_key(key)`, `verify(public, message, signature, Hash::Sha256, RsaPadding::Pss) -> Bool`, `decrypt(key, ciphertext) -> Result<Bytes, Error>` (RSA-OAEP), `shared_secret(key, peer)`; `crypto::parse_certificate(der) -> Result<Certificate, Error>` (`subject`, `issuer`, `not_after`, `dns_names`, `public_key: PublicKey?`, …), `crypto::issued_by(certificate, issuer) -> Bool`; `crypto::verify_password`; text in, hex out: `crypto::hash(Bytes.from_utf8(s)).to_hex()`; `!Crypto`: `Crypto.hash_password`, `Crypto.random_token(bytes = 32)`, `Crypto.seal(key, plaintext, associated, Cipher::AesGcm) -> Result<Bytes, Error>` (random nonce inside; `ChaCha20Poly1305`), `Crypto.generate_key(KeyKind::Ed25519, bits = 2048) -> PrivateKey`, `Crypto.sign(key, message, Hash::Sha256, RsaPadding::Pss) -> Result<Bytes, Error>` (ECDSA as `r`‖`s`; `RsaPadding::Pkcs1v15` for RS256), `Crypto.encrypt(public, message) -> Result<Bytes, Error>` (RSA-OAEP).
- `std/url`: `url::parse(text) -> Result<Url, Error>` (`scheme`, `user`, `host`, `port: Int?`, `path`, `query: Map<String, List<String>>`, `fragment`), `url::build(url)`, `url::parse_query`/`build_query` (every value of a key), `url::escape`/`unescape` (query value, space is `+`), `url::escape_path`/`unescape_path` (one segment); `req.query_all[k]` is every value of a repeated query key, `req.query[k]` the last.
- `std/encoding`: `encoding::parse_csv(text, separator = ",") -> Result<List<List<String>>, Error>`, `encoding::build_csv(rows, separator = ",")`, `encoding::parse_pem(text) -> Result<List<PemBlock>, Error>` (`label`, `headers`, `data: Bytes`), `encoding::build_pem(blocks)`, `encoding::build_table(rows, gap = 2, align_right = [])` (aligned columns for a terminal, widths in characters).
- `std/math`: `math::PI`, `E`, `MAX_INT`, `MIN_INT`, `MAX_FLOAT`, `SMALLEST_FLOAT`, `EPSILON`, `INFINITY`, `NAN`; methods of `Float`: `sqrt`, `cbrt`, `pow(y: Float)`, `exp`, `exp_m1`, `log(base = math::E)`, `log_1p`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `y.atan2(x)`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, `hypot`, `is_nan`, `is_infinite`, `is_finite`, `to_bits`; `math::float_from_bits(n)`; methods of `Int` on its 64 bits that have no operator: `shift_right_unsigned(n)` (zeros come in), `rotate_left(n)`, `count_ones`, `leading_zeros`, `trailing_zeros`, `bit_length`, `reverse_bits`, `reverse_bytes`. NaN and infinities are values, never a stop.
- `std/random`: `!Random`: `Random.int(start, end)` (`end` excluded, like `start..end`; `end > start`), `Random.float()` (0.0 up to 1.0), `Random.choice(items) -> T?` (`None` for an empty list), `Random.shuffle(items)`, `Random.bytes(count) -> Bytes` (keys, nonces); no seed: `mock Random { int(start, _end) => start }` in tests.
- `std/path`: `path::join(["src", name])` (empty parts left out, cleaned), `path::clean(p)`, `path::dir(p)`, `path::base(p)`, `path::ext(p)` (`".gz"`, `""` without one), `path::is_abs(p)`, `path::relative(base, target) -> Result<String, Error>`, `path::matches("*.rsx", name)` (`*`/`?` never cross `/`); `/` only, nothing touches the disk.
- `std/archive`: `archive::compress(data, Compression::Gzip, level = 6)` (`Gzip`/`Zlib`/`Deflate`), `archive::decompress(data, format, limit) -> Result<Bytes, Error>`, `archive::read_zip(data)`/`read_tar(data) -> Result<List<Entry>, Error>`, `archive::write_zip(entries)`/`write_tar(entries) -> Result<Bytes, Error>` with `Entry { name, data }`; `.tar.gz` = `read_tar(archive::decompress(data)?)`.
- `std/regex`: `let re = regex::parse("(?<y>\\d{4})-(\\d{2})")?` (RE2: linear time, no back references; bad pattern `Invalid`), `regex::is_match(re, text)`, `regex::find(re, text) -> Match?` (`text`, `start`, `end` in characters, `groups[1]`, `named["y"]`), `regex::find_all(re, text, limit)`, `regex::replace(re, text, "$2/\${y}", limit)`, `regex::split(re, text, limit)`, `regex::escape(text)`.
- `std/html`: `html::escape(text)` (what `<Html>` writes for `${text}`, for HTML built outside a literal), `html::unescape("caf&eacute; &#x1F600;")` (every named and numbered reference with its `;`).
- `std/xml`: `xml::decode<Feed>(raw)?` (field = attribute or child element of its name, `List` = every such child, field `text` = the element's text), `xml::encode(value, "feed")` (fields as child elements), `xml::parse(raw) -> Result<XmlElement, Error>` (`name`, `attributes`, `children: List<XmlNode>` with `XmlNode::Element`/`XmlNode::Text`), `xml::build(root)`; DOCTYPE and unknown entities are `Invalid`.
- `std/net`: `net::parse_ip(text)?` (`text`, `version`, `bytes`, `is_private`, `is_loopback`, …), `net::parse_prefix("10.0.0.0/8")?`, `net::contains(prefix, ip)`; `!Net`: `Net.lookup(host)?`, `Net.connect("host:port")?` → `Connection`, `Net.write(c, bytes)?`, `Net.read(c, max, timeout_ms)?` (empty = closed), `Net.close(c)`, `Net.exchange_datagram(address, bytes)?` (UDP).
- `std/mail`: `mail::parse_address("Ada <ada@example.com>")?` (`name`, `email`), `mail::parse_address_list(text)?`, `mail::format_address(address)`, `mail::parse_message(raw)?` (`headers: Map<String, List<String>>` lowercase, `body`); `!Mail`: `Mail.send(SmtpServer { host, port = 587, security = Security::StartTls, user, password }, Message { from, to, cc, bcc, subject, text, html, attachments })?`.
- `std/image`: `image::decode(bytes)?` -> `Image { width, height, pixels }` (RGBA; PNG, JPEG, GIF; `max_pixels = 40000000`), `image::format_of(bytes) -> ImageFormat?`, `image::encode(img, ImageFormat::Jpeg, 80)?`, `image::new(w, h, Color { red, green, blue })`, `pixel(img, x, y) -> Color`, `set_pixel`, `crop(img, x, y, w, h)`, `resize(img, w, h)`, `draw(onto, img, x, y)` — all pure, new image each time.
- `std/env`: `env::parse_args(Env.args())?` -> `Args { flags: Map<String, String>, positional: List<String> }`; flags are `--name=value` or `--name` (`"true"`), NO `--name value`, NO `-v`; after `--` all positional.
- `std/list`, `std/map`, `std/text` add methods to `List`, `Map`, `String` (see section 1); a file says `use std/text` to call `s.trim()`; a `String` has only `.len()`, `.min`, `.max` and `.compare` without it.
- `Fs` (`!Fs`): `read_text`, `read_bytes`, `write_text`, `write_bytes`, `exists`, `metadata` (`size`, `modified`, `is_dir`, `mode`), `set_mode(path, Int.parse("755", 8) ?? 0)` (no octal literal), `link(target, path)`, `read_link`, `read_static(path)` (a file of the `--static` folder, bundled by `rsc build`), `list_dir`, `create_dir_all`, `remove`, `temp_dir`.
- `Env` (`!Env`): `get`, `require`, `args`, `cwd`, `home_dir`, `user_name`, `hostname` (each `Result<String, Error>`), `exit(status)` (0..255, ends the program at once). `Clock` (`!Clock`): `now`, `unix_ms`, `sleep_ms`, `monotonic` (`Clock.monotonic() - start` is the elapsed `Duration`), `local_zone`.
- `Proc` (`!Proc`): `run(prog, args = [])`. `Log` (`!Log`): `info`, `warn`, `error`, `debug`.

## 5. Routing & Deterministic `test` + `mock` (`?` Allowed Inside `test`!)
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
test "GET /items/:id" {
    mock Sql {
        query_optional(_sql, params) => if params == [1] { Ok(Some(Item { sku: "A1", price: 10.00d })) } else { Ok(None) }
    } in {
        assert_eq(routes(Request.get("/items/1"))?.status, 200)
        assert_eq(routes(Request.get("/items/9"))?.status, 404)
    }
}
- A `mock` handler may change a `var` of the test to count or record calls (`var calls = 0` before the `mock`, `calls += 1` in the handler, `assert_eq(calls, 2)` after it). A closure `fn(x) { ... }` may not.
- `skip("reason")` (only inside a `test`) ends a test that cannot run here; reported as `SKIP`, not a failure. NO `#[ignore]`.
```
