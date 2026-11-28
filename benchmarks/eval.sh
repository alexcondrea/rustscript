#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RSC="${ROOT}/target/release/rsc"

if [[ ! -x "$RSC" ]]; then
  echo "Building release rsc..."
  (cd "$ROOT" && mise exec -- cargo build --release)
fi

echo "============================================================"
echo "  RustScript Milestone 3 — Zero-Shot pass@1 Benchmark Suite"
echo "============================================================"
echo ""

TOTAL=0
PASSED_CHECK=0
PASSED_TEST=0

for f in "${ROOT}"/benchmarks/generated/*.rsx; do
  [[ -e "$f" ]] || continue
  TOTAL=$((TOTAL + 1))
  NAME="$(basename "$f")"
  LINES="$(wc -l < "$f" | tr -d ' ')"
  echo "[$TOTAL] $NAME (${LINES} lines)"

  if CHECK_OUT="$("$RSC" check "$f" 2>&1)"; then
    echo "    check: PASS -> $CHECK_OUT"
    PASSED_CHECK=$((PASSED_CHECK + 1))
    if TEST_OUT="$("$RSC" test "$f" 2>&1)"; then
      SUMMARY="$(echo "$TEST_OUT" | tail -n 1)"
      echo "    test:  PASS -> $SUMMARY"
      PASSED_TEST=$((PASSED_TEST + 1))
    else
      echo "    test:  FAIL"
      echo "$TEST_OUT" | sed 's/^/      /'
    fi
  else
    echo "    check: FAIL"
    echo "$CHECK_OUT" | sed 's/^/      /'
  fi
  echo ""
done

echo "------------------------------------------------------------"
echo "  Summary: check ${PASSED_CHECK}/${TOTAL} | test (pass@1) ${PASSED_TEST}/${TOTAL}"
echo "------------------------------------------------------------"
exit $(( TOTAL - PASSED_TEST ))
