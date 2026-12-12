# Contributor & Agent Guide (`AGENTS.md`)

Welcome to the **RustScript** (`rsc` / `.rsx`) repository. This guide gives human contributors and coding agents quick orientation on how the project is organized and how we engineer the compiler, VM, and standard Leafs.

---

## 1. Read the Core Docs First

Before designing syntax changes, adding compiler passes, or implementing Capability Leafs, align with:

1. **[README.md](./README.md)** — High-level pitch, the 5 core goals, and CLI overview.
2. **[NORTH_STAR.md](./NORTH_STAR.md)** — Architectural pillars: local reasoning, Swift-style CoW value semantics, Pure Packages vs. Capability Leafs, and the Bytecode VM -> Wasm strategy.
3. **[SPEC.md](./SPEC.md)** — Canonical RustScript v0.3 syntax, types, `<Html>` views, `!Capability` rules, and the `degrees` reference example.
4. **[ROADMAP.md](./ROADMAP.md)** — Completed milestones (`Milestone 1`–`3`, `v0.2`, `v0.3`) and later work.

---

## 2. Workspace Layout

The Rust codebase lives in a Cargo workspace under `crates/`:

```text
rustscript/
├── Cargo.toml            # Workspace root (Rust 2024 edition)
├── crates/
│   ├── lexer/            # Tokenization (`${}` interpolation, `"""` strings, `<Html>` modes)
│   ├── parser/           # AST definitions + recursive-descent / Pratt parser
│   ├── typeck/           # Bidirectional typechecking, exhaustiveness, `!Capability` checking
│   ├── ir/               # Desugared IR, the boundary the VM compiles (no resolved types yet)
│   ├── vm/               # Register bytecode compiler, CoW runtime values, `concurrent` on OS threads
│   ├── diagnostics/      # Spans, source map, house-format diagnostics
│   ├── fmt/              # `rsc fmt` formatter
│   ├── pkg/              # `rsc.toml` / `rsc.lock`, pure-package check, native Leaf loader
│   ├── leaf-sdk/         # SDK for native Rust-crate Leafs
│   ├── leafs/            # Standard modules (`std/sql`, `std/http`, `std/json`, … — see the std table in SPEC.md) and the HTTP server
│   ├── conformance/      # Whole-program tests and checked doc snippets
│   └── cli/              # `rsc` binary (`run`, `test`, `check`, `dev`, `doc`, `build`, `fmt`, `fix`, `symbols`, `types`, `init`, `add`)
├── examples/
│   └── degrees/          # Reference `degrees` + `degree_label` app
└── benchmarks/           # LLM Rosetta Stone prompt & pass@1 evaluation suite
```

---

## 3. Core Engineering Principles

### Keep the Language Surface Area Tiny
- **One obvious way:** Resist adding aliases, alternative loop forms, implicit coercions, or configuration knobs. If a problem can be solved cleanly with `struct`, `enum`, `impl`, `match`, `for` expressions, `let ... else`, and `?`, do not add new syntax.
- **Spec-driven changes:** Keep [SPEC.md](./SPEC.md) synchronized with the parser and typechecker so the docs never drift from reality.

### Preserve Strict Compiler Phase Boundaries
- Keep `lexer -> parser -> typeck -> ir -> vm` cleanly decoupled:
  - The **VM** should execute lowered **IR / bytecode** without knowing surface syntax sugar (`?.`, `??`, `{ ...spread }`, `<Html>` tags).
  - Keeping the IR free of surface syntax keeps a later WebAssembly / Component Model backend possible; that backend would first need resolved types in the IR, which it does not carry today.

### Treat Diagnostics as a First-Class Feature (Human + LLM Friendly)
- Every lexer, parser, type, exhaustiveness, and `!Capability` error must include:
  1. Exact file, line, and column span.
  2. Expected vs. actual types or missing pattern arms / capabilities (e.g., ``function `load_degrees` calls `Sql.query`, which requires `!Sql` in its signature``).
  3. A concrete, copy-pasteable fix suggestion whenever unambiguous.
- Actionable diagnostics dramatically boost both human flow state and LLM self-repair / pass rates.

### Fast, Deterministic Tests Everywhere
- Every grammar construct, type rule, diagnostic message, and VM opcode should have fast unit or snapshot tests (`cargo test`).
- Avoid network or wall-clock flakiness in tests—use deterministic inputs and in-memory SQLite (`:memory:`) or capability mocks.
