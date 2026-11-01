# GitHub Copilot Instructions (`llm-lang-bench`)

This repository designs and benchmarks an LLM-native architecture pairing pure Gleam with modular capability packages (Leafs).

When writing code or implementing features:
1. Write 100% pure Gleam in application directories (`src/app/`, `src/fitboard/`).
2. Do not use `@external` annotations in application code; quarantine external capabilities in `leafs/*`.
3. Adhere to the Fitboard specification in `fitboard/REQUIREMENTS.md`.
4. Follow the architecture defined in `NORTH_STAR.md` and `AGENTS.md`.
