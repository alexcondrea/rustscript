# Claude Code Guide (`llm-lang-bench`)

You are working in the **LLM-Native Language & Architecture Benchmark** repository.

## Core Architecture: Gleam + Leafs
1. **Application Logic**: 100% authored in pure **Gleam** (`src/app/*.gleam` or `src/fitboard/*.gleam`).
2. **Strict Purity**: `@external` is strictly forbidden in application domain code. All I/O, database, networking, and external dependencies must be accessed through typed **Leafs** (`leafs/*`).
3. **No Framework Boilerplate**: Do not generate raw PHP, Laravel, or untyped template files.
4. **Primary Benchmark**: **Fitboard** (`fitboard/REQUIREMENTS.md`), testing both API endpoints (Bearer auth, candidate matching, OpenAPI spec) and server-rendered HTMX UI.

## Key References
- Architecture & Design: [`NORTH_STAR.md`](NORTH_STAR.md)
- Agent Conventions & Guidelines: [`AGENTS.md`](AGENTS.md)
- Fitboard Benchmark Spec: [`fitboard/REQUIREMENTS.md`](fitboard/REQUIREMENTS.md)
- Milestone Roadmap: [`GOAL.md`](GOAL.md)
