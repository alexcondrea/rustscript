# Agent Workflow & `llms.txt`

RustScript is engineered so AI coding agents can write, verify, and self-repair `.rsx` code in tight, deterministic loops.

## Machine-Readable Documentation Endpoints

This documentation site automatically publishes two standard LLM endpoints at the root:

- **[`/llms.txt`](../llms.txt)** — Compact site map + the 100-line Rosetta Stone (fits in ~2k tokens).
- **[`/llms-full.txt`](../llms-full.txt)** — Every chapter of this book concatenated into a single clean Markdown document for full-context retrieval.

## The Agent Self-Repair Loop

When an agent is editing a RustScript project, give it this 4-command loop:

```bash
# 1. Inspect exact Leaf signatures without guessing
rsc doc std/sql

# 2. Typecheck & verify !Capabilities with machine-readable JSON diagnostics
rsc check --json

# 3. Auto-apply unambiguous fixes (e.g. adding missing `!Sql, !Http` to signatures)
rsc fix

# 4. Run inline deterministic tests + format canonically
rsc test && rsc fmt
```

## Discovering Project Symbols

Agents (and editors) can inspect every struct, enum, interface, and function signature across a multi-file project in one call:

```bash
rsc symbols --json
```

This returns JSON with symbol names, kinds, signatures, capabilities, file paths, and exact line/column spans—eliminating guesswork when navigating larger `.rsx` codebases.
