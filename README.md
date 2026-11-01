# LLM-Native Language & Architecture Benchmark (`llm-lang-bench`)

A "Next.js for Agents" framework built on **Pure Gleam $\rightarrow$ Bun**, pairing a minimal, zero-null, exhaustive functional core with **Roc-style Effects as Data (`leafs/fx`)** and quarantined capability **Leafs (`src/leafs/*`)**.

---

## Architecture Overview

* **Layer 1 — Pure Application (`src/app/*.gleam`)**: Agents write 100% of business logic, routing, validation, matching, OpenAPI specs, and HTML/HTMX views here. `@external`, `todo`, `panic`, and `let assert` are banned.
* **Layer 2 — Protected Leafs (`src/leafs/*`)**: Checksum-locked capability contracts (`fx`, `http`, `sql`, `crypto`, `json`, `ui`). Side effects are returned as pure `fx.Effect(Response)` data values, allowing deterministic in-memory testing (`fx.run_world`) with zero network calls.
* **Layer 3 — Bun Runtime (`framework/server.mjs` & `framework/guardrail.mjs`)**: Executes `Effect` values in production on `Bun.serve` + `bun:sqlite`, and enforces platform checksums, AST purity, and `gleam build --warnings-as-errors`.

---

## Quick Commands

* `bun run check` — Verifies platform lockfile, `src/app/` purity rules, Rosetta Stone doc parity, and `gleam build --warnings-as-errors`.
* `bun run test` — Runs `gleam test` (unit + Rosetta Stone + Leaf contracts) and `bun test` (over-the-wire HTTP tests).
* `bun run dev` — Starts the Bun HTTP server on port 3000.
* `bun run reset-app` — Resets `src/app/` and `test/e2e.test.mjs` to the blank starter template before a benchmark run.

---

## Documentation

* **[Agent Guide & 150-Line Rosetta Stone](AGENTS.md)** — Single source of truth for agents (verified to compile in CI).
* **[North Star Architecture](NORTH_STAR.md)** — Deep dive into the Gleam + Leafs design.
* **[Fitboard Benchmark Requirements](fitboard/REQUIREMENTS.md)** — End-to-end benchmark specification used to evaluate agents building on the framework.
* **[Roadmap & Goals](GOAL.md)** — Milestone progression and upcoming experiments.
