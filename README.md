# LLM-Native Language & Architecture Benchmark (`llm-lang-bench`)

A research and benchmark platform pioneering the **Gleam + Leafs Architecture**: pairing a minimal, pure functional language (**Gleam**) with modular capability packages (**Leafs**) to achieve zero-hallucination, high-leverage application engineering with small/fast AI models.

---

## The North Star Architecture

We invert the traditional DSL + compiler model:
- **100% Pure Application Logic (`src/app/*.gleam`)**: Authored in Gleam with only 6 core concepts (`type`, `pub fn`, `let`, `case`, `use`, `|>`), with exhaustive pattern matching and zero `null` or unhandled exceptions. `@external` is strictly prohibited in application code.
- **Leafs Capability Platform (`leafs/*`)**: Reusable, strongly typed contracts for I/O, networking, database, cryptography, and UI (`leafs/http`, `leafs/sql`, `leafs/crypto`, `leafs/ui`).
- **Target Runtime**: High-performance JavaScript running on Bun or Node, or BEAM (Erlang/OTP).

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

## Primary Benchmark: Fitboard

Our primary end-to-end benchmark application is **Fitboard** (`fitboard/REQUIREMENTS.md`):
- Multi-actor job board for Recruiters and Candidates.
- Custom API key authentication (`Authorization: Bearer <key>`).
- Recruiter flow: `POST /api/jobs`, viewing applicants ranked by match score.
- Candidate flow: matching CVs via structured AI output (`POST /api/matches`), submitting applications (`POST /api/jobs/{id}/applications`).
- Agent discovery: `GET /agents.md`, `GET /openapi.json`, `GET /llms.txt`.
- Server-rendered reactive UI powered by HTMX (`leafs/ui`).

---

## Documentation Links

- **[North Star Architecture](NORTH_STAR.md)**: Deep dive into the Gleam + Leafs architecture, FFI quarantine, and gradual purification.
- **[Agent Guidelines](AGENTS.md)**: Architectural conventions, type safety rules, and purity constraints for AI agents.
- **[Fitboard Requirements](fitboard/REQUIREMENTS.md)**: Complete benchmark functional specifications.
- **[Milestone Roadmap](GOAL.md)**: 4-phase iteration roadmap from the 150-line Rosetta Stone to live Bun deployment.
