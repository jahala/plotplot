#!/usr/bin/env bash
# Runs the contract tests, contracts/test/*.test.sh, a few at a time, prints one line per
# test with its outcome, and exits 1 if a test that is not listed in contracts/test/EXPECTED_RED
# failed. A listed test still runs and is reported (red or unevaluable, exit 3); a listed test
# that passes is reported as "green, remove its EXPECTED_RED line". Tests that need a checkout
# or a tool they cannot find exit 3 and are reported as unevaluable, never as green.
#
#   scripts/contracts-test.sh           every test; wants the beds' checkouts and tools
#   scripts/contracts-test.sh --alone   the tests that need nothing but this repository, which
#                                       is what CI runs. contracts/test/NEEDS_A_BED names the
#                                       others; a test it does not name has to pass here.
#
# CONTRACTS_JOBS sets how many run at once (4 unless set).
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
expected="contracts/test/EXPECTED_RED"
needs_a_bed="contracts/test/NEEDS_A_BED"
listed_in() { grep -q -E "^${2//./\\.}[[:space:]]" "$1"; }

alone=0
case "${1:-}" in
  "") ;;
  --alone) alone=1 ;;
  *) echo "usage: scripts/contracts-test.sh [--alone]" >&2; exit 2 ;;
esac

fail=0
while read -r name _; do
  case "$name" in ""|"#"*) continue ;; esac
  [ -f "contracts/test/$name" ] || { echo "$name: listed in $needs_a_bed, and there is no such test"; fail=1; }
done < "$needs_a_bed"

tests=()
for t in contracts/test/*.test.sh; do
  if [ "$alone" -eq 1 ] && listed_in "$needs_a_bed" "$(basename "$t")"; then
    echo "$(basename "$t"): not run, it needs another bed"
  else
    tests+=("$t")
  fi
done

logs="$(mktemp -d "${TMPDIR:-/tmp}/plotplot-contracts-test.XXXXXX")" || exit 1
# shellcheck disable=SC2329  # the trap below calls it.
put_away() { if command -v trash >/dev/null 2>&1; then trash "$logs" 2>/dev/null || true; fi; }
trap put_away EXIT
# shellcheck disable=SC2016  # $0 and $1 are the inner shell's: the log directory and the test.
printf '%s\n' "${tests[@]}" | xargs -P "${CONTRACTS_JOBS:-4}" -n 1 bash -c \
  'log="$0/$(basename "$1")"; bash "$1" > "$log.log" 2>&1; echo "$?" > "$log.status"' "$logs"

for t in "${tests[@]}"; do
  name="$(basename "$t")"
  log="$logs/$name.log"
  listed=0
  listed_in "$expected" "$name" && listed=1
  status="$(cat "$logs/$name.status" 2>/dev/null || echo "none, it never finished")"
  case "$status" in
    0) if [ "$listed" -eq 1 ]; then echo "$name: green, remove its EXPECTED_RED line"; fail=1; else echo "$name: ok"; fi ;;
    3) echo "$name: unevaluable ($(grep -m1 -E '^[a-z-]+\.test\.sh:' "$log" | cut -d: -f2- | sed 's/^ //' | cut -c1-110))"; [ "$listed" -eq 1 ] || fail=1 ;;
    *) n="$(grep -c '^not ok' "$log")"
       if [ "$listed" -eq 1 ]; then echo "$name: red as recorded ($n not ok)"
       else
         echo "$name: FAILED ($n not ok, exit $status)"; fail=1
         if [ "$n" -gt 0 ]; then grep '^not ok' "$log" | head -5 | sed 's/^/  /'; else tail -5 "$log" | sed 's/^/  /'; fi
       fi ;;
  esac
done
exit "$fail"
