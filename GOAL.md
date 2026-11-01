# Milestone Roadmap (`llm-lang-bench`)

## Milestone 1: The "Next.js for Agents" Framework on Gleam + Bun (Completed)
- **Roc-Style Effects as Data (`src/leafs/fx.gleam`)**: Pure `Effect(Response)` free monad for SQL, outbound HTTP `fetch`, env vars, clock, and random tokens, paired with `fx.run_world` for deterministic, zero-network testing.
- **Complete, Domain-Free Capability Leafs (`src/leafs/*`)**:
  - `leafs/http`: Inbound/outbound requests, URL-encoded form parsing, cookie helpers, Bearer token extraction, and test builders.
  - `leafs/sql`: Parameterized `bun:sqlite` queries, multi-statement `exec`, and typed row decoders.
  - `leafs/crypto`: SHA-256, `Bun.password` Argon2id hashing/verification, and CSPRNG tokens.
  - `leafs/json`: Safe JSON construction and nested object/list/primitive decoders.
  - `leafs/ui`: Domain-agnostic typed HTML combinators, HTMX attributes, and generic `page_shell`.
- **Hardened Guardrail (`framework/guardrail.mjs`)**:
  - SHA-256 lockfile (`framework/platform-lock.json`) preventing agents from modifying `src/leafs/`, `framework/`, or `gleam.toml`.
  - Purity scanner banning `@external`, `todo`, `panic`, `let assert`, and unauthorized imports in `src/app/`.
  - CI verification that the Rosetta Stone examples in `AGENTS.md` compile and pass tests in `test/app_bench_test.gleam`.
  - Enforces `gleam build --warnings-as-errors`.
- **Blank Starter Template (`framework/template/` + `bun run reset-app`)**: Ensures `src/app/` starts with zero Fitboard contamination before any benchmark run.

---

## Milestone 2: First Agent Benchmark Run on Fitboard
- Spawn an isolated agent given only `AGENTS.md` and `fitboard/REQUIREMENTS.md` to build the complete Fitboard application inside `src/app/`.
- Measure compilation pass rate, guardrail self-repair turns, and test coverage across all Fitboard acceptance criteria.

---

## Milestone 3: Leafs Package CLI (`leaf add <pkg>`)
- Extract `leaf.toml` manifest handling so external or `npm`-wrapped leafs (e.g., `xlsx`) can be added and contract-tested independently.
