# North Star: Philosophy & Architecture

RustScript exists because modern application development forces a false choice:

- **Dynamic scripting languages (TypeScript, Python, PHP):** Instant iteration and rich ecosystems, undermined by `null`/`undefined` traps, `0.1 + 0.2` float bugs, `async`/`await` coloring, hidden exceptions, and shared-reference mutation bugs.
- **Systems languages (Rust):** World-class data modeling (`struct`, `enum`, `match`, `Result`, `?`), weighed down by lifetimes, borrow-checker friction, `.iter().cloned().collect()` ceremony, and slow compile-link loops that web CRUD and business logic never needed.

RustScript keeps **Rust's data modeling and honesty**, drops **systems-level memory ceremony**, and optimizes relentlessly for **local reasoning**.

---

## 1. Local Reasoning First (Human + LLM Ergonomics)

A language is easy for both humans under time pressure and LLMs in a limited context window when **you can understand a 40-line function without opening five other files**.

RustScript enforces local reasoning structurally:

- **Honest Signatures:** Every input, output, error path, and external capability is declared up front:
  ```rust
  pub fn checkout(cart: List<Item>, user: User) -> Result<OrderStatus, Error> !Sql, !Http
  ```
  If a function does not list `!Sql` or `!Http`, it **cannot** touch the database or network. Period.
- **Zero Spooky Action at a Distance:**
  - **No class inheritance hierarchies** or virtual method dispatch.
  - **No implicit `this`** binding surprises.
  - **No hidden exceptions** flying across stack frames (`Result<T, E>` + `?` handles recoverable errors explicitly).
  - **No wildcard imports** (`use foo::*` is a syntax error; every external symbol is traceable via `Ctrl+F` to a `use` line at the top of the file).
- **Visually Explicit Control & State:**
  - Immutable `let` by default; local mutation requires `var` and operates on **values**, never aliasing distant callers.
  - Early exits stand out on the left margin via `let Some(x) = ... else { return ... }` and postfix `?`.

---

## 2. Where Each Language Contributes

RustScript deliberately synthesizes proven ideas rather than inventing novelty for its own sake:

| Inspiration | What RustScript Adopts | What RustScript Leaves Behind |
| :--- | :--- | :--- |
| **Gleam** | Tiny grammar, exhaustive `match`, zero `null`/`undefined`, pure packages vs. isolated **Capability Leafs**. | Pure-FP-only recursion loops, lack of dot-methods (`impl`) or ergonomic local `var` mutation. |
| **Rust** | `struct` + `enum` sum types, `impl` dot-methods, `Result<T, E>` + `?`, Cargo-grade single CLI (`rsc`). | Borrow checker, lifetimes (`'a`), `String` vs `&str`, trait-bound soup, `#[derive(...)]` boilerplate, slow linkers. |
| **Swift** | `let` vs `var` with **Copy-on-Write value semantics** (`d.years = 4`, `mut self`), default struct fields, `T?` / `?.` / `??`, auto-dedented `"""` strings. | Massive keyword surface area, Objective-C legacy class semantics, complex protocol witness tables. |
| **Go** | Folder = module (zero `mod.rs` ceremony), **zero `async`/`await` coloring** (transparent task suspension on I/O + explicit `concurrent(...)`), instant startup. | `nil` pointer panics, verbose `if err != nil` repetition, lack of sum types / enums. |
| **TypeScript / JSON** | 1-to-1 JSON shape harmony (`T?`, `{ ...spread }`, flat `{ "type": "..." }` discriminated unions, `${expr}` strings, auto-emitted `types.d.ts`). | Runtime type erasure, `any` leakage, `null` vs `undefined` duality, `number` precision traps, `npm` supply-chain risk. |

### Why Swift-Style Value Semantics Are a Superpower

In JavaScript, Python, or Java, passing an object to a helper function passes a mutable shared reference—mutating a field silently mutates the caller's data. Pure functional languages overcorrect by banning `d.years = 4` completely.

RustScript uses **value semantics backed by Copy-on-Write (CoW)**:

```rust
let original = Degree { code: "BSC-CS", years: 3 }
var draft = original
draft.years = 4          // Mutates `draft` in place; `original.years` is still 3!
```

You get natural imperative mutation locally (`var`, `mut self`) **and** mathematical immutability across function boundaries.

### Why TypeScript Harmony Beats Inventing Another SPA Framework

RustScript does not try to replace React, Svelte, or Vue in the browser. Instead:
- Plain `struct` and `enum` definitions serialize cleanly to idiomatic JSON (including flat `{ "type": "Variant", ... }` discriminated unions).
- `rsc dev` automatically emits a zero-dependency `types.d.ts` file matching all public API types, giving any Vite/Svelte/React/Vue frontend end-to-end type safety out of the box.
- Built-in `<Html>` expressions cover server-rendered pages, HTMX fragments, and transactional emails with ~5% syntax budget.

---

## 3. Pure Packages vs. Capability Leafs

Most package ecosystems suffer from **ambient authority**: installing a left-pad or date-formatting package grants it full access to your filesystem, environment variables, and network. Meanwhile, brand-new languages starve because rewriting Postgres, HTTP/2, TLS, S3, and crypto drivers from scratch takes a decade.

RustScript solves both problems with a strict two-tier architecture:

```mermaid
flowchart TD
    App["Application Code (.rsx)"]
    Pure["Pure Packages (.rsx - Zero Ambient I/O)"]
    Leafs["Capability Leafs (!Sql, !Http, !S3, !Crypto)"]
    VM["Rust Register Bytecode VM"]
    Crates["Battle-Tested Rust Crates (rusqlite, hyper, ring)"]
    Wasm["Future: Wasm Component Model (WIT Host)"]

    App --> Pure
    App -->|"Explicit !Capability"| Leafs
    Pure --> VM
    Leafs --> VM
    VM --> Crates
    VM -.->|"Possible Later Backend"| Wasm
```

1. **Pure Packages (100% `.rsx`):**
   - Community libraries for validation, pricing math, routing helpers, parsers, markdown, or HTML components contain **zero I/O primitives**.
   - Supply-chain safe by construction: a pure package literally cannot read `.env` or open a socket unless you pass a capability-bearing function into it.
2. **Capability Leafs (Typed Host Bridges):**
   - All side effects live behind explicit, narrow **Leafs** (`std/sql`, `std/http`, `std/s3`, `std/crypto`, `std/clock`).
   - Today, Leafs are thin, audited wrappers over battle-tested Rust crates (`rusqlite`, `axum`/`hyper`, `rustls`, `ring`) compiled directly into `rsc`.
   - Running `rsc doc std/sql` prints a ~30-line frozen `.rsx` signature contract. LLMs never hallucinate sprawling third-party ORM APIs because every Leaf surface is tiny, uniform, and inspectable.

---

## 4. Execution Strategy: Bytecode VM First, Wasm Later

`rsc` ships as a **single, self-contained Rust binary** executing a clean five-stage pipeline:

```mermaid
flowchart LR
    Src["Source (.rsx)"] --> Lex["Lexer"]
    Lex --> Parse["Parser (AST)"]
    Parse --> Typeck["Bidirectional Typechecker"]
    Typeck --> IR["Desugared IR"]
    IR --> VM["Register Bytecode VM"]
    IR -.->|"Future Backend"| WIT["Wasm + WIT"]
```

- **Why a Register Bytecode VM first?**
  - Compiling `.rsx` to compact in-memory bytecode takes **milliseconds**, delivering a Python/Bun-like edit-run-test loop (`rsc run`, `rsc test`) with full static type and capability checking.
- **How requests and Leaf calls run today:**
  - The HTTP server accepts connections on **Tokio** (`hyper`/`axum`). Each request runs its own VM on a thread of Tokio's blocking pool, and a Leaf call such as `Sql.query(...)` or `Http.get(...)` blocks that thread until it returns. `concurrent(...)` runs each of its calls on an OS thread of its own. Code reads synchronously; how many requests run at once is bounded by threads. The VM has no fiber scheduler yet.
- **Why lower through an IR?**
  - The IR is the boundary between surface syntax and execution: spreads, defaults, `?` and `<Html>` are gone by the time the VM compiles it. Its functions and expressions carry no resolved types yet; a **WebAssembly Component Model (WIT)** backend would first need them added.
