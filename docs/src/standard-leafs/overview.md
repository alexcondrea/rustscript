# Standard Capability Leafs

RustScript ships with **9 built-in Capability Leafs** compiled directly into the `rsc` binary and backed by battle-tested Rust crates (`rusqlite`, `axum`/`tokio`, `ureq`, `argon2`, `sha2`, `serde_json`).

| Import Path | Capability | Purpose |
| :--- | :--- | :--- |
| `std/sql::{Sql}` | `!Sql` | SQLite queries, parameterized statements, struct row decoding |
| `std/http::{Http, Method, Request, Response, SseEvent, MultipartPart, Error}` | Pure builders + `!Http` client | HTTP server routing, SSE streaming, multipart uploads, static files, HTTP client |
| `std/json::{Json}` | Pure | Zero-boilerplate struct/enum JSON codecs + dynamic `Json` |
| `std/crypto::{Crypto}` | Pure hashing + `!Crypto` CSPRNG/Argon2 | SHA-256, HMAC-SHA256, Argon2 password hashing, CSPRNG tokens |
| `std/fs::{Fs}` | `!Fs` | Text & binary file I/O, directory listing, temp paths |
| `std/env::{Env}` | `!Env` | Environment variables, CLI args, current working directory |
| `std/clock::{Clock}` | `!Clock` | Wall clock (`DateTime`), Unix ms timestamps, timers |
| `std/proc::{Proc, ProcOutput}` | `!Proc` | External subprocess execution |
| `std/log::{Log}` | `!Log` | Structured logging (`info`, `warn`, `error`, `debug`) |

## Shared `Error` Type

`std/sql`, `std/http`, `std/crypto`, `std/fs`, `std/env`, and `std/proc` share the same unified error struct so `?` works seamlessly across Leafs without boilerplate error-wrapping:

```rust
pub struct Error {
    pub message: String,
}
```

## Inspecting Leaf Signatures from the CLI

Any time you (or an LLM) need exact signatures without leaving the terminal:

```bash
rsc doc std/sql
rsc doc std/http
```
