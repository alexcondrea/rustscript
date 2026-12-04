#!/usr/bin/env bash
set -euo pipefail

# Generates llms.txt (compact index + Rosetta Stone) and llms-full.txt (entire book concatenated)
# directly into the mdBook output directory (default: docs/book).

OUT_DIR="${1:-docs/book}"
BASE_URL="https://alexcondrea.github.io/rustscript"

mkdir -p "$OUT_DIR"

# 1. Generate llms.txt (llms.txt standard format + compact Rosetta Stone)
{
  cat <<EOF
# RustScript (.rsx)

> Rust's types, \`match\`, and \`?\`, running instantly like a script with zero borrow-checker.

- Full single-file documentation for LLMs: ${BASE_URL}/llms-full.txt
- Interactive book: ${BASE_URL}/
- Repository: https://github.com/alexcondrea/rustscript

## Documentation Chapters

- [Introduction](${BASE_URL}/introduction.html)
- [Installation](${BASE_URL}/getting-started/installation.html)
- [Quickstart](${BASE_URL}/getting-started/quickstart.html)
- [CLI Reference (rsc)](${BASE_URL}/getting-started/cli-reference.html)
- [Types, Values & Copy-on-Write](${BASE_URL}/language/types-and-values.html)
- [Structs, Enums & Interfaces](${BASE_URL}/language/structs-enums-interfaces.html)
- [Control Flow, Errors & Concurrency](${BASE_URL}/language/control-flow-errors.html)
- [XSS-Safe <Html> Views](${BASE_URL}/language/html-views.html)
- [Capabilities & Deterministic Testing](${BASE_URL}/language/capabilities-testing.html)
- [Standard Capability Leafs Overview](${BASE_URL}/standard-leafs/overview.html)
- [SQL (std/sql)](${BASE_URL}/standard-leafs/sql.html)
- [HTTP & JSON (std/http, std/json)](${BASE_URL}/standard-leafs/http-and-json.html)
- [System Leafs (crypto, fs, env, clock, proc, log)](${BASE_URL}/standard-leafs/system-leafs.html)
- [Lists, Maps & Texts (std/list, std/map, std/text)](${BASE_URL}/standard-leafs/lists-maps-and-texts.html)
- [Packages & Standalone Builds](${BASE_URL}/ecosystem/packages.html)
- [Authoring Native Rust Leafs](${BASE_URL}/ecosystem/custom-leafs.html)
- [Frontend Interop & TypeScript Definitions](${BASE_URL}/ecosystem/frontend-interop.html)
- [100-Line Rosetta Stone](${BASE_URL}/llm-guide/rosetta-stone.html)
- [Agent Workflow & llms.txt](${BASE_URL}/llm-guide/agent-workflow.html)

---

EOF
  cat benchmarks/ROSETTA_STONE.md
} > "${OUT_DIR}/llms.txt"

# 2. Generate llms-full.txt (every chapter in SUMMARY.md order)
{
  cat <<EOF
# The RustScript Book — Complete Documentation (llms-full.txt)

Source: ${BASE_URL}/
Compact index + Rosetta Stone: ${BASE_URL}/llms.txt

EOF

  # Extract markdown paths in exact SUMMARY.md order
  while IFS= read -r rel_path; do
    file="docs/src/${rel_path#./}"
    if [[ -f "$file" ]]; then
      printf '\n---\n\n<!-- source: %s -->\n\n' "$file"
      # Leave out the lines mdBook hides in a `rust` block (`# ` and a lone `#`).
      awk '/^```/ { in_rust = !in_rust && /^```rust/; print; next }
           in_rust && /^#( |$)/ { next }
           { print }' "$file"
      printf '\n'
    fi
  done < <(sed -n 's/.*(\(\.\/[^)]*\.md\)).*/\1/p' docs/src/SUMMARY.md)
} > "${OUT_DIR}/llms-full.txt"

echo "Generated ${OUT_DIR}/llms.txt ($(wc -l < "${OUT_DIR}/llms.txt") lines) and ${OUT_DIR}/llms-full.txt ($(wc -l < "${OUT_DIR}/llms-full.txt") lines)"
