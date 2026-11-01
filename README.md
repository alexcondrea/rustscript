# LLM-Native Language & Architecture Benchmark (`llm-lang-bench`)

A "Next.js for Agents" framework built on **Pure Gleam $\rightarrow$ Bun**, pairing a minimal, zero-null, exhaustive functional core with **Roc-style Effects as Data (`leafs/fx`)** and a standalone, checksum-locked **Leafs package (`framework/leafs`)**.

---

## Repository Layout

```text
llm-lang-bench/
├── framework/                       # Protected Framework (SHA-256 locked by guardrail)
│   ├── cli.mjs                      # `bun framework/cli.mjs new apps/<name>`
│   ├── platform-lock.json           # SHA-256 lockfile of all framework & leaf files
│   ├── guardrail/check.mjs          # 4-stage purity, doc-compiler, and type gatekeeper
│   ├── runtime/server.mjs           # Generic Bun server, seeder runner & Effect interpreter
│   ├── template/                    # Blank starter app copied by `cli.mjs new`
│   └── leafs/                       # Standalone Gleam package (`name = "leafs"`)
│       ├── gleam.toml
│       ├── specs/*.leaf.toml        # Per-leaf capability manifests
│       ├── src/leafs/               # fx, http, sql, crypto, json, ui
│       └── test/leafs_test.gleam    # Standalone Leaf contract test suite
├── apps/
│   └── fitboard/                    # Benchmark app generated from framework/template
│       ├── REQUIREMENTS.md          # Fitboard benchmark specification
│       ├── gleam.toml               # Depends on `leafs = { path = "../../framework/leafs" }`
│       ├── src/app/router.gleam     # Blank starter route (`GET /`, `GET /health`, `seed()`)
│       └── test/                    # App unit & E2E HTTP tests
└── AGENTS.md, NORTH_STAR.md, GOAL.md
```

---

## Quick Commands (Root or inside `apps/fitboard/`)

* `bun run check` — Verifies framework lockfile, scans `src/app/` with a full-file tokenizer, extracts and compiles `AGENTS.md` Rosetta Stone blocks, and runs `gleam build --warnings-as-errors`.
* `bun run test` — Runs `framework/leafs` contract tests + `apps/fitboard` unit and E2E HTTP tests.
* `bun run new apps/<name>` — Creates a new blank Gleam + Leafs application from `framework/template/`.
* `bun run reset apps/fitboard` — Resets `apps/fitboard/src/app/` and `test/` to the blank starter template.
* `bun run dev` — Starts the Bun HTTP server for `apps/fitboard`.
* `bun run seed` — Runs `router.seed()` against the local SQLite database.

---

## Documentation

* **[Agent Guide & 150-Line Rosetta Stone](AGENTS.md)** — Single source of truth for agents (extracted and compiled in CI).
* **[North Star Architecture](NORTH_STAR.md)** — Deep dive into the Gleam + Leafs design.
* **[Fitboard Benchmark Requirements](apps/fitboard/REQUIREMENTS.md)** — End-to-end benchmark specification.
* **[Roadmap & Goals](GOAL.md)** — Milestone progression and upcoming experiments.
