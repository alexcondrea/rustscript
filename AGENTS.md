# LLM-Native Language & Architecture Benchmark (`llm-lang-bench`)

Welcome to the **LLM-Native Language & Architecture Benchmark** repository.

This project designs and benchmarks an **LLM-native application architecture** pairing a minimal, pure functional language (**Gleam**) with modular capability packages (**Leafs**), using **Fitboard** as our primary end-to-end benchmark application.

---

## 1. Core Thesis & The Architectural Inversion

> **Pure Gleam for 100% of application logic + Leafs as isolated capability contracts.**

### The Problem We Solved
In earlier iterations, splitting an application into a rigid JSON DSL (`app.llm.json`) and bespoke imperative escape hatches (`leaves/*.php` / Laravel boilerplate) trapped LLMs whenever a real-world product required features outside pre-baked compiler macros. When building **Fitboard**, requirements like custom Bearer token authentication, multi-entity candidate matching algorithms, dynamic OpenAPI documents, and specific HTTP response codes could not be expressed without continually bloating the compiler.

### The Inverted Architecture: Gleam + Leafs
By contrast, **Gleam** offers the ultimate LLM-native surface:
1. **Minimal Surface Area (Rosetta Stone < 150 lines)**: Gleam has only 6 core syntactic constructs (`type`, `pub fn`, `let`, `case`, `use`, and `|>`). It has no classes, no inheritance, no macros, no hidden control flow, and no global state.
2. **Zero Hallucination & Exhaustive Matching**: No `null` or implicit exceptions. All fallible operations return `Result(ok, err)`. The compiler strictly enforces exhaustive pattern matching—if an LLM misses an edge case or enum variant, `gleam check` provides the exact missing branch.
3. **Quarantined Capabilities ("Leafs")**: Instead of allowing arbitrary imports or unconstrained FFI, all I/O, database, cryptography, and external libraries live strictly inside modular **Leafs** (`leafs/*`).

```mermaid
flowchart TD
    LLM["Fast LLM Agent (Writes ONLY src/app/*.gleam)"]
    Guard["AST & Compiler Guardrail (gleam check + zero-@external rule)"]
    App["Pure Application Layer (Routing, Domain Types, Matching, UI Trees, OpenAPI)"]

    subgraph LeafsRepo["Leafs Package System (leafs/*)"]
        direction LR
        OSLeafs["OS Primitive Leafs (http, sql, crypto, fs, time)"]
        WrappedLeafs["Wrapped npm/Native Leafs (xlsx, etc. behind *_ffi.mjs)"]
        PureLeafs["Pure Community Leafs (ui/htmx, openapi, auth)"]
    end

    Runtime["Target Runtime (Bun / Node / BEAM)"]

    LLM --> Guard
    Guard -->|" Actionable compiler diff on error "| LLM
    Guard -->|" Verified AST "| App
    App --> OSLeafs
    App --> WrappedLeafs
    App --> PureLeafs
    OSLeafs --> Runtime
    WrappedLeafs --> Runtime
    PureLeafs --> OSLeafs
```

---

## 2. The Three Architectural Layers

### Layer 1: `src/app/*.gleam` (Application Domain)
- **Role**: 100% of the application business logic, HTTP routing, request validation, matching algorithms, OpenAPI document synthesis, and UI view trees.
- **Strict Purity**: `@external` is **forbidden** inside `src/app/`. All interaction with the outside world occurs through typed parameters or Leaf modules.
- **Pipelines & Pattern Matching**: Application flow is modeled as pure data pipelines (`req |> auth.require_bearer |> handle_route`).

### Layer 2: `leafs/*` (The Leafs Platform)
- Each Leaf is a self-contained, typed capability contract.
- A leaf provides:
  - `leaf.toml`: Package metadata and pinned dependencies.
  - `src/<name>.gleam`: Strongly typed, immutable public API exposed to application code.
  - Optional `src/<name>_ffi.mjs`: Quarantined runtime adapter (for wrapped packages) that converts foreign exceptions and nulls into strict Gleam `Result` types.
- **Core Leafs**:
  - `leafs/http`: Request, response, status codes, headers, and routing primitives.
  - `leafs/sql`: Parameterized database queries, migrations, and connection pool wrappers.
  - `leafs/crypto`: Key hashing, secret generation, and constant-time token verification.
  - `leafs/ui`: Typed HTML combinators and HTMX attributes (`hx_get`, `hx_post`, `hx_target`, `hx_swap`).
  - `leafs/openapi`: Type-safe OpenAPI v3 schema definitions.

### Layer 3: Target Runtime
- Target compilation: JavaScript output executed via **Bun** / **Node** or Erlang/OTP (**BEAM**).

---

## 3. Benchmark Target: Fitboard

All architectural decisions and language experiments are benchmarked against the complete **Fitboard** specification (`fitboard/REQUIREMENTS.md`):

1. **Two Core Flows**:
   - **Recruiter**: API key generation, posting jobs via `POST /api/jobs`, viewing candidate applicants ranked by match score.
   - **Candidate**: Matching CV via `POST /api/matches`, applying via `POST /api/jobs/{id}/applications`.
2. **AI & Agent Integration**:
   - Public agent instruction endpoints (`GET /agents.md`, `GET /openapi.json`, `GET /llms.txt`).
   - Match scoring via external model or structured test matcher with caching.
3. **Blade-Free HTMX UI**:
   - Clean, reactive server-rendered UI for Human visitors (browse jobs, register, connect assistant, view posted jobs and submitted applications).

---

## 4. Verification Protocol

Any proposed code change or experiment must pass:
1. **Gleam Compilation**: `gleam check` / `gleam build` passes with **zero warnings and zero errors**.
2. **Purity Rule**: No `@external` annotations outside the designated `leafs/` directory.
3. **Contract Tests**: All unit and integration tests under `test/` pass.

See [`NORTH_STAR.md`](NORTH_STAR.md) for full architectural details and code examples.
