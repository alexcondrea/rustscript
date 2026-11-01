# North Star: The Gleam + Leafs Architecture

> [!IMPORTANT]
> **The Core Insight:** When we split a system into a declarative JSON config (`app.llm.json`) and imperative escape-hatch leaves (`leaves/*.php`), the LLM gets trapped whenever a feature (like Fitboard's matching algorithm, API key auth, or OpenAPI docs) doesn't have a pre-baked switch in the compiler.
>
> By inverting the split—using **Pure Gleam** for 100% of the application logic and **Leafs** strictly as isolated capability packages—the compiler never needs domain-specific additions again.

---

## 1. The Architectural Inversion (Before vs. After)

```mermaid
flowchart LR
    subgraph Old["Old Model: JSON DSL + PHP Leaves (Inverted)"]
        direction TB
        J["app.llm.json (Rigid CRUD Config)"] --> C["Compiler.php (Bloats on every new feature)"]
        L["leaves/*.php (Bespoke Business Logic)"] --> C
        C --> T[".target/ Laravel App"]
    end

    subgraph New["New North Star: Pure Gleam App + Leafs Platform"]
        direction TB
        A["src/app/*.gleam (100% Pure App Logic: Routing, Matching, Auth, UI)"]
        P["leafs/* (Typed Capability Contracts: http, sql, crypto, xlsx, ui)"]
        N["Runtime / OS / Pinned npm (Hidden behind *_ffi.mjs)"]
        A -->|"Strictly Typed Calls (No @external)"| P
        P -->|"@external FFI Quarantine"| N
    end
```

| Dimension | Old JSON DSL (`app.llm.json`) | New Gleam + Leafs Model |
| :--- | :--- | :--- |
| **Where Business Logic Lives** | Trapped between JSON flags & PHP escape hatches | **100% in `src/app/*.gleam`** (pure functions, `case`, pipelines) |
| **What a "Leaf" Is** | Bespoke domain algorithm (`leaves/*.php`) | **Reusable I/O or library capability** (`leafs/sql`, `leafs/xlsx`) |
| **Routing & APIs** | Hardcoded CRUD routes in `Compiler.php` | Pattern-matched `case req.method, req.path` in pure Gleam |
| **Frontend UI** | Fixed list of JSON surfaces (`DataTable`, `FormCard`) | Typed HTML + HTMX functions (`ui.div`, `ui.hx_post`) + design system helpers |
| **LLM Training Data Needed** | High (must memorize custom JSON schema) | **Near Zero** (6 core keywords; entire language fits in a 150-line Rosetta Stone) |
| **Package / `npm` Drift** | Direct exposure to library version churn | **0% exposure** (`npm` packages are quarantined inside `leaf.toml` + `*_ffi.mjs`) |

---

## 2. How the Three Layers Work Together

```mermaid
flowchart TD
    LLM["Fast LLM Agent (Writes ONLY src/app/*.gleam)"]
    Guard["AST & Compiler Guardrail (gleam check + zero-@external rule)"]
    App["Pure Application Layer (Routing, Domain Types, Matching, UI Trees, OpenAPI)"]

    subgraph LeafsRepo["Leafs Package Repository (leaf add <pkg>)"]
        direction LR
        OSLeafs["OS Primitive Leafs (http, sql, crypto, fs, zlib, time)"]
        WrappedLeafs["Wrapped npm/Native Leafs (xlsx, pdf, sharp, stripe)"]
        PureLeafs["Pure Community Leafs (ui/htmx, openapi, auth, csv)"]
    end

    Runtime["Target Runtime (Bun / Node / BEAM)"]

    LLM --> Guard
    Guard -->|" actionable diff diagnostic on error "| LLM
    Guard -->|" 100% verified AST "| App
    App --> OSLeafs
    App --> WrappedLeafs
    App --> PureLeafs
    OSLeafs --> Runtime
    WrappedLeafs --> Runtime
    PureLeafs --> OSLeafs
```

### Layer 1: `src/app/*.gleam` (The LLM's Workspace)
* **6 Core Concepts:** `type`, `pub fn`, `let`, `case`, `use`, and `|>` (pipelines).
* **Strict Purity:** `@external` is banned inside `src/app/`. The LLM cannot touch the filesystem, network, database, or `npm` packages except through the explicit `Leafs` passed into the application entrypoint.
* **No `null`, No Exceptions:** Every fallible operation returns `Result(ok, err)`. If the LLM forgets to handle an error or an enum variant, `gleam check` rejects it and tells the LLM the exact missing pattern.

### Layer 2: `leafs/*` (The Leafs Package Repository)
Developers and agents can publish and share Leafs via a central repository (`leaf add <name>`). Every Leaf has **two sides**:

````carousel
```gleam
// 1. WHAT THE LLM SEES: leafs/xlsx/src/xlsx.gleam
// Frozen, timeless, 100% type-safe contract.
pub type Cell {
  Empty
  Text(String)
  Number(Float)
  Bool(Bool)
}

pub type Sheet {
  Sheet(name: String, rows: List(List(Cell)))
}

@external(javascript, "./xlsx_ffi.mjs", "parse")
pub fn parse(bytes: BitArray) -> Result(List(Sheet), String)
```
<!-- slide -->
```toml
# 2. WHAT THE LEAF MANAGES: leafs/xlsx/leaf.toml
# Solves Gleam's missing npm dependency management!
name = "xlsx"
version = "1.0.0"
kind = "wrapped" # Can later become "pure" without changing xlsx.gleam!

[npm]
xlsx = "0.18.5"
```
<!-- slide -->
```javascript
// 3. QUARANTINED GLUE: leafs/xlsx/src/xlsx_ffi.mjs
// Quarantines JS exceptions, nulls, and version quirks in ~15 lines.
import * as XLSX from "xlsx";
import { Ok, Error, toList } from "../../gleam.mjs";
import { Sheet } from "./xlsx.mjs";

export function parse(bytes) {
  try {
    // Converts messy npm output -> strict Gleam ADTs
    return new Ok(toList(sheets));
  } catch (e) {
    return new Error(String(e.message || e));
  }
}
```
<!-- slide -->
```gleam
// 4. HOW THE LLM USES IT IN src/app/import_candidates.gleam
// Pure pattern matching — zero knowledge of npm:xlsx internals!
pub fn decode_row(cells: List(xlsx.Cell)) -> Result(Candidate, String) {
  case cells {
    [xlsx.Text(name), xlsx.Number(years), xlsx.Text(skills)] ->
      Ok(Candidate(name: name, years: float.round(years), skills: skills))
    _ ->
      Error("Invalid candidate row format")
  }
}
```
````

---

## 3. How `npm` Updates & Gradual Purification Work

```mermaid
sequenceDiagram
    participant Dev as Developer / Dependabot
    participant Repo as Leafs Repository CI
    participant App as Existing LLM Apps (src/app/*)

    Dev->>Repo: Bump npm:xlsx 0.18.5 -> 0.20.0 (or rewrite in Pure Gleam!)
    Repo->>Repo: 1. Verify xlsx.gleam public types unchanged
    Repo->>Repo: 2. Run mandatory test/xlsx_test.gleam contract suite
    alt Contract Tests Pass
        Repo-->>App: Publish new Leaf version (0 lines of src/app/* change!)
    else Contract Tests Fail
        Repo-->>Dev: Reject publish; fix 15-line xlsx_ffi.mjs adapter
    end
```

1. **Zero LLM Version Confusion:** The LLM never imports `npm` packages directly; it only imports `leafs/*` whose `.gleam` signatures are frozen and fit into a ~300-token prompt header.
2. **Gradual Migration from Wrapped $\rightarrow$ Pure:** On Day 1, a developer can wrap `npm:xlsx` in 15 lines. Six months later, an agent can rewrite `leafs/xlsx` in **100% pure Gleam** on top of `leafs/zlib` (OS primitive leaf) while keeping `xlsx.gleam` identical.

---

## 4. Roadmap of Small "Feel-Good" Experiments

> [!TIP]
> No rushed rewrites—each experiment is a self-contained, 1-hour milestone in an isolated `experiments/` sandbox that proves one piece of the thesis.

| Milestone | Experiment | "Feel-Good" Outcome |
| :--- | :--- | :--- |
| **Experiment 1** | **The 150-Line Rosetta Stone Test** | Give a fast model *only* a 150-line Gleam + Leafs cheat-sheet and ask it to implement the **Fitboard** features Luna failed on (API keys, candidate matching, OpenAPI JSON, HTMX cards). Verify 100% pass rate with `gleam check`. |
| **Experiment 2** | **The Diagnostic Self-Repair Test** | Deliberately feed broken code / tricky edge cases to `gleam check` + our `@external` AST gatekeeper and watch a small model self-repair in 1 turn from the compiler output. |
| **Experiment 3** | **Micro `leaf` CLI & 3 Core Leafs** | Build a tiny `leaf add` prototype managing `leaf.toml` (`leafs/http`, `leafs/sql`, `leafs/xlsx` wrapping `npm:xlsx`) with contract tests. |
| **Experiment 4** | **Pure UI + HTMX Leaf (`leafs/ui`)** | Build a single-page Fitboard dashboard + JSON API running live on Bun + Gleam with typed HTML/HTMX functions. |
