# Autonomous Iteration Goal: Gleam + Leafs Architecture & Fitboard Benchmark

```bash
/goal Read AGENTS.md, NORTH_STAR.md, and fitboard/REQUIREMENTS.md. Execute the 4-phase milestone roadmap for the Gleam + Leafs platform: (1) author the 150-line Gleam + Leafs Rosetta Stone cheat-sheet and verify fast models implementing Fitboard core modules pass `gleam check`, (2) implement the AST purity gatekeeper (banning `@external` in application domain) and diagnostic self-repair loop, (3) create the micro `leaf` package manager and 3 core capability leafs (`leafs/http`, `leafs/crypto`, `leafs/sql`), and (4) build the live Fitboard benchmark application on Bun + Gleam with typed HTMX UI combinators (`leafs/ui`) and OpenAPI documentation.
```

---

## 4-Phase Milestone Roadmap

### Milestone 1: The 150-Line Rosetta Stone & Fitboard Type Suite
- Author `docs/rosetta-stone.gleam` (< 150 lines):
  - Document the 6 core concepts: `type` (ADTs & records), `pub fn`, `let`, `case` pattern matching, `use` syntactic sugar, and `|>` pipelines.
  - Zero jargon, dense, high-signal reference for small/fast models.
- Implement the core Fitboard domain types in `src/fitboard/types.gleam`:
  - `User`, `AccountType` (Recruiter, Candidate)
  - `ApiKey`, `Job`, `Requirement`, `MatchResult`, `Application`
  - Strongly typed request/response DTOs for recruiter and candidate flows.
- Verify that fast models (`gemini-2.0-flash`, `claude-3-5-haiku`, `gpt-4o-mini`) can generate 100% valid Gleam code matching this schema on the first pass with `gleam check`.

---

### Milestone 2: Purity Gatekeeper & Diagnostic Self-Repair Loop
- Build a lightweight AST checker that enforces the **Purity Rule**:
  - Prohibit `@external` annotations inside `src/app/` or `src/fitboard/`.
  - Ensure all external interactions occur through `leafs/*` contracts.
- Benchmark compiler error self-repair:
  - Feed compiler error outputs from `gleam check` back into fast models.
  - Measure single-turn repair rate for type mismatches, non-exhaustive `case` expressions, and unused variables.

---

### Milestone 3: Micro `leaf` Package Manager & Core Capability Leafs
- Define `leaf.toml` package specification and manifest format.
- Build reference Leafs:
  - `leafs/http`: Request, Response, Status, Method, Query, and Header types.
  - `leafs/crypto`: Key hashing (SHA-256), bearer token parsing, and secure random token generation.
  - `leafs/sql`: Parameterized query contract and SQLite/Postgres adapter interfaces.
- Add contract tests (`test/leafs/*_test.gleam`) validating each Leaf contract independently.

---

### Milestone 4: Live Fitboard Benchmark on Bun + Gleam with Typed HTMX
- Implement `leafs/ui`:
  - Pure typed HTML combinators (`div`, `span`, `table`, `form`, `input`, `button`).
  - Typed HTMX attributes (`hx_get`, `hx_post`, `hx_target`, `hx_swap`).
- Implement the Fitboard application in `src/fitboard/`:
  - Public routes: `GET /`, `GET /jobs`, `GET /jobs/{id}`, `GET /agents.md`, `GET /llms.txt`, `GET /openapi.json`.
  - Recruiter API: `POST /api/jobs`, `GET /api/jobs/{id}/applicants`.
  - Candidate API: `POST /api/matches`, `POST /api/jobs/{id}/applications`.
  - Auth middleware: Bearer token validation and account-type enforcement.
- Run live on Bun target with automated contract and HTTP tests.
