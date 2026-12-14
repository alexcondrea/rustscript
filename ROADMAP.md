# Roadmap: RustScript v0.1, v0.2 & v0.3

RustScript is built pragmatically—proving fast bytecode execution first, wiring real Capability Leafs second, validating LLM first-try generation accuracy third, and providing production developer ergonomics, formatting, and IDE support in v0.3.

---

## Milestone 1 — Core Compiler & Register Bytecode VM (`rsc run`, `rsc test`) — **[COMPLETED]**

**Goal:** Parse, typecheck, and execute pure `.rsx` programs and inline tests in `<10ms` from a single Rust binary.

- **Cargo Workspace Architecture (`crates/`):**
  - `lexer` — Zero-copy token stream supporting `${expr}` string interpolation, `"""` multiline strings, and `<Html>` tag modes.
  - `parser` — Recursive-descent + Pratt expression parser producing span-annotated ASTs with resilient error recovery.
  - `typeck` — Bidirectional typechecker for generics, exhaustive `match` decision trees, `Option`/`Result` flow typing, and `!Capability` set propagation.
  - `ir` — Desugared intermediate representation (lowering spreads, `for` list comprehensions, `?`, and CoW value clones); its functions and expressions carry no resolved types.
  - `vm` — Compact register-based bytecode compiler and interpreter with Copy-on-Write (`Arc`/CoW) value semantics.
  - `cli` — The `rsc` binary (`rsc run`, `rsc test`, `rsc check`).
- **v0.1 Core Language Features:**
  - Built-ins: `Int`, `Float`, `Decimal`, `Bool`, `String`, `Bytes`, `DateTime`, `List<T>`, `Map<K, V>`, `Option<T>` (`T?`), `Result<T, E>`.
  - `struct` (with defaults & `{ ...spread }`), `enum` sum types, `impl` methods (`self` & `mut self`), `let` vs `var`.
  - `for x in items` list/unit expressions (`continue`/`break`), `let ... else`, exhaustive `match`, `?`, `${expr}`.
  - Built-in `test "name" { ... }` runner with crisp, LLM-readable compiler diagnostics.

---

## Milestone 2 — Native Core Leafs & Web Ergonomics — **[COMPLETED]**

**Goal:** Ship everything needed to build and serve real data-driven web apps and APIs without leaving `rsc`.

- **Blocking Execution Model:**
  - The HTTP server accepts connections on Tokio (`hyper`/`axum`); each request runs its own VM on a thread of Tokio's blocking pool, and a Leaf call such as `Sql.query` or `Http.get` blocks that thread until it returns.
  - `concurrent(...)` runs each of its calls on an OS thread of its own, with its own VM. There is no fiber scheduler: concurrency is bounded by threads.
- **Core Standard Capability Leafs:**
  - `std/sql` — SQLite Leaf backed by `rusqlite` (parameterized queries, automatic `struct` row decoding, `Sql.transaction(body)`). One connection is shared by all requests: while a transaction runs, `Sql` calls from outside it wait until it ends.
  - `std/http` — HTTP server & client Leaf backed by `axum`/`hyper` + static asset serving (`Http.static_file(dir, req)`, bundled by `rsc build --static`); the server is `Http.serve(handle)`, called from `main`.
  - `std/json` — Zero-boilerplate `struct` / flat `{ "type": "..." }` `enum` codecs + dynamic `Json` value escape hatch.
  - `std/crypto` — Password hashing (`Argon2`), HMAC/SHA-256, CSPRNG tokens.
  - `std/fs` — Filesystem operations (`read_text`, `read_bytes`, `write_text`, `write_bytes`, `exists`, `list_dir`, `create_dir_all`, `remove`, `temp_dir`).
  - `std/env` — Process configuration (`get`, `require`, `args`, `cwd`), mockable in tests without mutating global env state.
  - `std/clock` — Wall clock & timers (`now`, `unix_ms`, `sleep_ms`), allowing deterministic time travel via `mock Clock`.
  - `std/proc` — External subprocess execution (`Proc.run(program, args) -> Result<ProcOutput, Error>`).
  - `std/log` — Structured logging (`info`, `warn`, `error`, `debug` with `Map<String, String>` fields).
- **Views, Capabilities & Tooling:**
  - Native XSS-safe `<Html>` expressions.
  - Full compile-time `!Capability` verification + `mock Capability { ... } in { ... }` test isolation.
  - `rsc dev` live reload (runs `main` again on every change) + automatic `types.d.ts` TypeScript definition emission + `rsc doc <leaf>`.

---

## Milestone 3 — The `degrees` Benchmark & LLM Rosetta Stone — **[COMPLETED]**

**Goal:** Prove end-to-end developer ergonomics and measure first-try LLM code generation reliability empirically.

- **Reference Application (`examples/degrees/`):**
  - Full `degrees` + `degree_label` multilingual service running on `rsc` with SQLite migrations, JSON + `<Html>` endpoints, static frontend interop, and 100% deterministic `rsc test` coverage.
- **The 100-Line RustScript Rosetta Stone & Benchmark Suite:**
  - Author a compact ~100-line system prompt capturing the entire RustScript grammar and Core Leaf signatures.
  - Benchmark zero-shot / first-try pass rates (`rsc check` + `rsc test`) across frontier and open-weight LLMs on realistic CRUD, billing (`Decimal`), HTML rendering, and multi-step capability workflows—comparing token efficiency and pass@1 against TypeScript, Go, Gleam, and Rust.

---

## v0.2 — Open Ecosystem (`interface`, `rsc.toml` & Dynamic Rust-Crate Leafs, `rsc fix`) — **[COMPLETED]**

**Goal:** Enable modular application architecture, pure test fakes without capability boilerplate, and zero-friction package dependency management.

- **`interface` & `impl Interface for Type`:**
  - Interfaces and explicit implementations usable directly as first-class value types (`mailer: Mailer`) without trait-bound soup or `Box<dyn ...>` indirection.
  - Pure test fakes satisfying effectful interfaces with fewer or zero ambient `!Capabilities`.
- **`rsc.toml` Packages & Dynamic Rust-Crate Leaf Plugins:**
  - `kind = "pure"` packages guaranteeing zero ambient I/O at the compiler level.
  - `kind = "leaf"` dynamic plugins wrapping Rust crates via `rsc-leaf-sdk` into cached `.so`/`.dylib` modules loaded in `<0.3ms`.
- **Developer Tooling & Quick Fixes (`rsc fix` & VS Code):**
  - `rsc init` and `rsc add` package management CLI commands.
  - `rsc fix` and 1-click VS Code `Ctrl+.` Quick Fix actions for missing `!Capabilities` and diagnostic corrections.

---

## v0.3 — Production & Daily-Driver DX — **[COMPLETED]**

**Goal:** Deliver top-tier daily-driver developer ergonomics, automatic formatting on save, IDE hover/definition/completions via `rsc symbols --json`, closure capability inference, `concurrent` fan-out on OS threads, streaming SSE & multipart HTTP, and standalone single-binary `rsc build`.

- **IDE & Formatting Integration:**
  - `rsc fmt --stdin` document formatter supporting format-on-save.
  - `rsc symbols --json` background symbol indexing powering VS Code Hover tooltips, Go-to-Definition, and method/symbol Autocompletion.
- **Concurrency & Closures:**
  - Automatic closure `!Capability` inference.
  - `concurrent(...)` structured concurrency fan-out for parallel I/O tasks.
- **Advanced HTTP Streaming & Multipart:**
  - `http::sse` & `http::sse_stream` for Server-Sent Events.
  - `http::bytes` & `http::parse_multipart` for file uploads and binary payloads.
- **Standalone Artifacts:**
  - `rsc build` compiling self-contained standalone application binaries.

---

## Later

1. **Pure Package Registry (`rsc add`):**
   - Content-addressed `.rsx` package manager guaranteeing zero ambient I/O for community packages at the compiler level.
2. **Cooperative Fibers:**
   - Suspend a VM on a Leaf I/O call and let Tokio drive other requests, in place of one blocked thread per request and per `concurrent` call.
3. **WebAssembly Component Model (WIT) Backend:**
   - Add resolved types to the IR, then lower it to Wasm GC / Component Model modules, allowing Capability Leafs to be authored in any WIT-compatible language and `rsc` apps to deploy onto serverless Wasm edge runtimes.
4. **Shared Pure Logic in the Browser:**
   - Compile pure `.rsx` domain/validation modules directly to tiny Wasm/JS bundles alongside `types.d.ts` so complex business rules run identically on client and server.
