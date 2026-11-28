# Roadmap: Building RustScript v0.1

RustScript is built pragmatically in three focused milestones—proving fast bytecode execution first, wiring real Tokio-backed Capability Leafs second, and validating LLM first-try generation accuracy third.

---

## Milestone 1 — Core Compiler & Register Bytecode VM (`rsc run`, `rsc test`)

**Goal:** Parse, typecheck, and execute pure `.rsx` programs and inline tests in `<10ms` from a single Rust binary.

- **Cargo Workspace Architecture (`crates/`):**
  - `lexer` — Zero-copy token stream supporting `${expr}` string interpolation, `"""` multiline strings, and `<Html>` tag modes.
  - `parser` — Recursive-descent + Pratt expression parser producing span-annotated ASTs with resilient error recovery.
  - `typeck` — Bidirectional typechecker for generics, exhaustive `match` decision trees, `Option`/`Result` flow typing, and `!Capability` set propagation.
  - `ir` — Desugared, explicitly typed intermediate representation (lowering spreads, `for` list comprehensions, `?`, and CoW value clones).
  - `vm` — Compact register-based bytecode compiler and interpreter with Copy-on-Write (`Arc`/CoW) value semantics.
  - `cli` — The `rsc` binary (`rsc run`, `rsc test`, `rsc check`).
- **v0.1 Core Language Features:**
  - Built-ins: `Int`, `Float`, `Decimal`, `Bool`, `String`, `Bytes`, `DateTime`, `List<T>`, `Map<K, V>`, `Option<T>` (`T?`), `Result<T, E>`.
  - `struct` (with defaults & `{ ...spread }`), `enum` sum types, `impl` methods (`self` & `mut self`), `let` vs `var`.
  - `for x in items` list/unit expressions (`continue`/`break`), `let ... else`, exhaustive `match`, `?`, `${expr}`.
  - Built-in `test "name" { ... }` runner with crisp, LLM-readable compiler diagnostics.

---

## Milestone 2 — Native Core Leafs & Web Ergonomics

**Goal:** Ship everything needed to build and serve real data-driven web apps and APIs without leaving `rsc`.

- **Tokio-Backed Fiber Suspension:**
  - Cooperative VM fiber scheduler yielding transparently to Tokio on Leaf I/O calls, plus `concurrent(...)` fan-out.
- **Core Standard Capability Leafs:**
  - `std/sql` — SQLite Leaf backed by `rusqlite` (parameterized queries, transactions, automatic `struct` row decoding).
  - `std/http` — HTTP server & client Leaf backed by `axum`/`hyper` + `Http.static("./web/dist")` asset serving.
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
  - `rsc dev` live reload + automatic `types.d.ts` TypeScript definition emission + `rsc doc <leaf>`.

---

## Milestone 3 — The `degrees` Benchmark & LLM Rosetta Stone

**Goal:** Prove end-to-end developer ergonomics and measure first-try LLM code generation reliability empirically.

- **Reference Application (`examples/degrees/`):**
  - Full `degrees` + `degree_label` multilingual service running on `rsc` with SQLite migrations, JSON + `<Html>` endpoints, static frontend interop, and 100% deterministic `rsc test` coverage.
- **The 100-Line RustScript Rosetta Stone & Benchmark Suite:**
  - Author a compact ~100-line system prompt capturing the entire RustScript grammar and Core Leaf signatures.
  - Benchmark zero-shot / first-try pass rates (`rsc check` + `rsc test`) across frontier and open-weight LLMs on realistic CRUD, billing (`Decimal`), HTML rendering, and multi-step capability workflows—comparing token efficiency and pass@1 against TypeScript, Go, Gleam, and Rust.

---

## Future Horizon (Post-v0.1)

1. **Pure Package Registry (`rsc add`):**
   - Content-addressed `.rsx` package manager guaranteeing zero ambient I/O for community packages at the compiler level.
2. **WebAssembly Component Model (WIT) Backend:**
   - Lower the **Typed IR** directly to Wasm GC / Component Model modules, allowing Capability Leafs to be authored in any WIT-compatible language and `rsc` apps to deploy onto serverless Wasm edge runtimes.
3. **Shared Pure Logic in the Browser:**
   - Compile pure `.rsx` domain/validation modules directly to tiny Wasm/JS bundles alongside `types.d.ts` so complex business rules run identically on client and server.
