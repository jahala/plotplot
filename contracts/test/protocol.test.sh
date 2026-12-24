#!/usr/bin/env bash
# Validates every line of contracts/fixtures/protocol/valid-adapter-lines.jsonl and
# valid-runner-lines.jsonl against contracts/protocol.schema.json, and confirms each
# negative fixture (contracts/fixtures/protocol/invalid-*.json) is rejected. The same
# fixtures are pinned in mull, whose own tests read them, so both sides run them. Run from
# the repository root, no arguments. Prints one line per assertion. Exits 0 if every
# assertion passed, 1 otherwise.
set -u

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root" || exit 1

schema="contracts/protocol.schema.json"
fixdir="contracts/fixtures/protocol"

fail=0
scratch="$(mktemp -d "${TMPDIR:-/tmp}/plotplot-protocol.XXXXXX")"
put_away() { if command -v trash >/dev/null 2>&1; then trash "$@" 2>/dev/null || true; fi; }
trap 'put_away "$scratch"' EXIT
assert() {
  local status="$1"; shift
  if [ "$status" -eq 0 ]; then
    echo "ok - $*"
  else
    echo "not ok - $*"
    fail=1
  fi
}

[ -f "$schema" ]; assert $? "protocol schema exists at $schema"
if [ "$fail" -ne 0 ]; then
  echo "protocol.test.sh: cannot continue without the schema"
  exit 1
fi

if ! node_modules/.bin/ajv compile -s "$schema" --spec=draft2020 -c ajv-formats >/dev/null 2>&1; then
  assert 1 "$schema itself compiles as a JSON Schema draft 2020-12 document"
  echo "protocol.test.sh: cannot continue with an invalid schema"
  exit 1
fi
assert 0 "$schema itself compiles as a JSON Schema draft 2020-12 document"

# JSON Lines: one line of the protocol per line, each validated on its own.
for valid in "$fixdir/valid-adapter-lines.jsonl" "$fixdir/valid-runner-lines.jsonl"; do
  lines=0
  while IFS= read -r line || [ -n "$line" ]; do
    [ -z "$line" ] && continue
    lines=$((lines + 1))
    item="$scratch/line-$lines.json"
    printf '%s\n' "$line" > "$item"
    node_modules/.bin/ajv validate -s "$schema" -d "$item" --spec=draft2020 -c ajv-formats >/dev/null 2>&1
    assert $? "$(basename "$valid") line $lines validates against the protocol schema"
  done < "$valid"
  [ "$lines" -ge 1 ]; assert $? "$(basename "$valid") holds at least one line (found $lines)"
done

# Each optional addition of 2026-12 appears among the valid lines.
grep -q '"found": {"kept"' "$fixdir/valid-adapter-lines.jsonl"; assert $? "a state line saying its read was a sample is among the valid lines"
grep -q '"type": "stop"' "$fixdir/valid-adapter-lines.jsonl"; assert $? "a stop line is among the valid lines"
grep -q '"type": "wait"' "$fixdir/valid-adapter-lines.jsonl"; assert $? "a wait line is among the valid lines"

negatives=0
for file in "$fixdir"/invalid-*.json; do
  negatives=$((negatives + 1))
  if node_modules/.bin/ajv validate -s "$schema" -d "$file" --spec=draft2020 -c ajv-formats >/dev/null 2>&1; then
    assert 1 "$(basename "$file") is rejected by the protocol schema"
  else
    assert 0 "$(basename "$file") is rejected by the protocol schema"
  fi
done
[ "$negatives" -ge 10 ]; assert $? "at least ten negative fixtures (found $negatives)"

exit "$fail"
