# Milestone 3 — LLM Rosetta Stone & Empirical Benchmark Results

All four benchmark suites were generated from **only** the 98-line [ROSETTA_STONE.md](./ROSETTA_STONE.md) primer and the task prompt (`benchmarks/tasks/01..04_*.md`), with **zero access** to compiler source code, `SPEC.md`, `examples/`, or shell execution.

---

## 1. Pass Rates & Execution Latency

| # | Task | Model Tier | Lines | `rsc check` (`pass@1`) | `rsc test` (`pass@1`) | `pass@2` (1-Turn Diagnostic Repair) | Final Check / Test Latency |
| :- | :--- | :--- | --: | :---: | :---: | :---: | :---: |
| **01** | [01_courses_hydrogen.rsx](./generated/01_courses_hydrogen.rsx) (`!Sql` + `<Html>` + `Http`) | **Hydrogen** | 136 | PASS | 1/2 tests\* | **PASS (2/2 tests)** | `0.76ms` / `1.75ms` |
| **02** | [02_invoice_billing_neon.rsx](./generated/02_invoice_billing_neon.rsx) (`Decimal` + CoW + `!Clock, !Log`) | **Neon** | 176 | **PASS** | **PASS (3/3 tests)** | **PASS** | `0.67ms` / `1.13ms` |
| **03** | [03_auth_tokens_neon.rsx](./generated/03_auth_tokens_neon.rsx) (`!Sql, !Env, !Clock, !Crypto`) | **Neon** | 140 | **PASS** | **PASS (4/4 tests)** | **PASS** | `0.75ms` / `1.27ms` |
| **04** | [04_fs_export_hydrogen.rsx](./generated/04_fs_export_hydrogen.rsx) (`!Sql, !Fs, !Log` CSV export) | **Hydrogen** | 75 | FAIL (2 typeck errs) | — | `rsc check` **PASS** (`pass@3` test **PASS**) | `0.74ms` / `0.78ms` |

*\*In Task 01 `pass@1`, Hydrogen's own mock wrote `if _sql.contains("FROM course")` before checking `FROM course_tag`, which matched both queries; 1-turn VM diagnostic output (`missing field course_id on CourseRow`) enabled immediate self-repair.*

### Aggregate Takeaways
- **Neon (`pass@1`):** **100% zero-shot `pass@1`** (`2/2` modules, `7/7` unit tests passing on the very first generation without running the compiler once).
- **Hydrogen (lightest tier):** **100% `rsc check` at `pass@2`**, and **100% end-to-end test pass** once given compiler/assertion feedback—validating that sub-2ms actionable diagnostics turn even the smallest, fastest model tier into a reliable RustScript author.
- **Verification Speed:** Every benchmark module typechecks in **`0.67ms–0.76ms`** and runs its full mocked capability test suite in **`0.78ms–1.75ms`**.

---

## 2. Language Ergonomics Uncovered by Empirical LLM Testing

Running blind zero-shot generations on **Hydrogen** surfaced three real-world ergonomics improvements that were immediately folded back into `rsc`:

1. **Unified `?.` for Both `T?` and `Result<T, E>` (`routes(req)?.status`):**
   - Rust-trained models naturally write `routes(req)?.status` expecting `(routes(req)?).status`, which collided with `?.` optional-chaining tokenization.
   - `rsc-typeck` and `rsc-ir` now support `?.` on **both** `T?` (optional chaining) and `Result<T, E>` (`?` propagation followed by member access).
2. **Comma-Separated Multi-Capability Mocks (`mock Sql { ... }, Fs { ... }, Log { ... } in { ... }`):**
   - Instead of 3-level nested `mock` blocks, Hydrogen instinctively wrote comma-separated capability clauses in a single `mock ... in { ... }` expression—now natively supported by `rsc-parser`.
3. **Zero-Cost `.clone()` Compatibility + `for`-Filter Diagnostic Hint:**
   - Rust muscle-memory occasionally emits `x.clone()`. Supporting `.clone()` as an O(1) Copy-on-Write identity method eliminates false-positive compile errors, while single-branch `if` tails inside `for` comprehensions now emit a direct `help: filter in for expressions with if !cond { continue }` hint.

---

## 3. Hybrid Local-First Pipeline Benchmark (`Nemotron-3-Nano-4B` -> `rsc` -> **Hydrogen** Diff)

Testing the two-stage cost-optimization pipeline via [run_nemotron_drafts.mjs](./run_nemotron_drafts.mjs):
1. **Stage 1 (`$0.00` Local Draft):** `NVIDIA-Nemotron-3-Nano-4B` (`Q4_K_M`, `2.8 GB` GGUF, `enable_thinking: false`, ~28 tok/s on Vulkan) writes the initial architecture, types, SQL queries, routes, and test scaffolding.
2. **Stage 2 (Micro-cost Cloud Diff):** `rsc check` / `rsc test` (`<1.5ms`) pinpoints exact syntax/type errors, and **Hydrogen** applies surgical `edit_file` patches—zero **Neon** or **Carbon** tokens used.

| # | Task | Stage 1 (`Nemotron-4B`, `$0`) | Stage 2 (**Hydrogen** Diff) | Final `rsc check` / `rsc test` |
| :- | :--- | :--- | :--- | :--- |
| **01** | [01_courses](./hybrid_bench/01_courses_stage2_hydrogen.rsx) | 119 lines (`24.4 tok/s`) | `+82 / -75` lines -> **PASS** | `1.23ms` / `1.63ms` (2/2 tests) |
| **02** | [02_invoice_billing](./hybrid_bench/02_invoice_billing_stage2_hydrogen.rsx) | 83 lines (`28.0 tok/s`) | `+29 / -28` lines (**65% local kept!**) -> **PASS** | `0.42ms` / `0.99ms` (1/1 test) |
| **03** | [03_auth_tokens](./hybrid_bench/03_auth_tokens_stage2_hydrogen.rsx) | 60 lines (`27.8 tok/s`) | `+62 / -22` lines -> **PASS** | `0.47ms` / `1.38ms` (4/4 tests) |
| **04** | [04_fs_export](./hybrid_bench/04_fs_export_stage2_hydrogen.rsx) | 54 lines (`27.8 tok/s`) | `+30 / -29` lines (**45% local kept!**) -> **PASS** | `0.58ms` / `0.72ms` (1/1 test) |

**Result:** **4/4 (100% pass rate)** using **only** a `2.8 GB` local 4B model + **Hydrogen** surgical diffs!

---

## 4. Compiler-guided repair (November 2026)

Language models wrote RustScript from the Rosetta Stone alone, with the output of `rsc check` and `rsc test` as their only feedback. Large hosted models solved every task, mostly on the first draft; a local 3B model did not get a draft through the compiler. Where models repeated a habit from Rust, the compiler now answers with one targeted error and a fix to copy. Tasks, runners and detailed numbers are kept outside this repository.

---

## 5. Reproducing Locally

```bash
./benchmarks/eval.sh
node benchmarks/run_nemotron_drafts.mjs
```
