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

## 3. Reproducing Locally

```bash
./benchmarks/eval.sh
```
