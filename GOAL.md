# Milestone Roadmap (`llm-lang-bench`)

## Milestone 1: The "Next.js for Agents" Framework on Gleam + Bun (Completed)
- **True Framework vs. App Separation**:
  - `framework/leafs/` is a standalone Gleam package (`name = "leafs"`) with per-leaf `specs/*.leaf.toml` manifests and its own `test/leafs_test.gleam` contract suite.
  - `bun framework/cli.mjs new apps/<name>` generates isolated applications in `apps/<name>/` (such as `apps/fitboard/`) from `framework/template/`.
  - `framework/runtime/server.mjs` dynamically loads any app's compiled router and runs `boot()`, `seed()`, and `handle(req)`.
- **Roc-Style Effects as Data (`leafs/fx`)**: Pure `Effect(Response)` free monad (`Done`, `Fetch`, `SqlExec`, `SqlRun`, `SqlBatch`, `SqlQuery`, `GetEnv`, `NowUnix`, `RandomToken`, `Log`) with `fx.run_world` for deterministic, zero-network testing.
- **Complete, Domain-Free Capability Leafs**:
  - `leafs/http`: Inbound/outbound requests, `base_url(req)`, URL-decoded form parsing, cookie helpers, Bearer token extraction, and test builders.
  - `leafs/sql`: Parameterized `bun:sqlite` queries, `exec -> Result(Nil, String)`, atomic `batch` transactions, and typed row decoders.
  - `leafs/crypto`: SHA-256, `Bun.password` Argon2id hashing/verification, and CSPRNG tokens.
  - `leafs/json`: Safe JSON construction, object property decoders, and direct `Value` decoders (`as_string`, `as_int`, `as_float`, `as_bool`, `as_list`).
  - `leafs/ui`: Domain-agnostic typed HTML combinators, HTMX attributes, and generic `page_shell`.
- **Hardened 4-Stage Guardrail (`framework/guardrail/check.mjs`)**:
  - SHA-256 lockfile (`framework/platform-lock.json`) protecting all `framework/*` files, `AGENTS.md`, and app manifests.
  - Full-file state-machine tokenizer stripping comments and multiline strings before banning `@external`, `todo`, `panic`, `let assert`, and unauthorized imports in `src/app/`.
  - Extracts the actual ` ```gleam ` code blocks from Section 2 of `AGENTS.md` and compiles them with `gleam build --warnings-as-errors`.
  - Compiles the target app with `gleam build --warnings-as-errors`.

---

## Milestone 2: First Agent Benchmark Run on `apps/fitboard`
- Spawn an isolated agent given only `AGENTS.md` and `apps/fitboard/REQUIREMENTS.md` to build the complete Fitboard application inside `apps/fitboard/src/app/` and `apps/fitboard/test/`.
- Measure compilation pass rate, guardrail self-repair turns, and test coverage across all Fitboard acceptance criteria.
