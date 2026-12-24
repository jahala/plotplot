#!/usr/bin/env bash
# Validates every contracts/fixtures/adapter/valid-*.json against contracts/adapter.schema.json,
# and confirms each negative fixture (contracts/fixtures/adapter/invalid-*.json) is rejected.
# The same fixtures are pinned in mull, whose own tests read them, so both sides run them. Run
# from the repository root, no arguments. Prints one line per assertion. Exits 0 if every
# assertion passed, 1 otherwise.
set -u

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root" || exit 1

schema="contracts/adapter.schema.json"
fixdir="contracts/fixtures/adapter"

fail=0
assert() {
  local status="$1"; shift
  if [ "$status" -eq 0 ]; then
    echo "ok - $*"
  else
    echo "not ok - $*"
    fail=1
  fi
}

[ -f "$schema" ]; assert $? "adapter schema exists at $schema"
if [ "$fail" -ne 0 ]; then
  echo "adapter.test.sh: cannot continue without the schema"
  exit 1
fi

if ! node_modules/.bin/ajv compile -s "$schema" --spec=draft2020 -c ajv-formats >/dev/null 2>&1; then
  assert 1 "$schema itself compiles as a JSON Schema draft 2020-12 document"
  echo "adapter.test.sh: cannot continue with an invalid schema"
  exit 1
fi
assert 0 "$schema itself compiles as a JSON Schema draft 2020-12 document"

# A plan entry repeats two shapes of the manifest's: a site's terms, and a place's posting rules, which
# the entry holds beside its terms. Each schema carries its own copy, so a tool that reads one needs no
# other file. This keeps the copies the same; their descriptions may differ.
jq -e -n --slurpfile a "$schema" --slurpfile p contracts/capture-plan.schema.json '
  def shape: walk(if type == "object" and (.description | type) == "string" then del(.description) else . end);
  $a[0].properties.terms as $terms | $p[0].properties.sources.items.properties as $entry
  | ($terms | del(.properties.posting) | shape) == ($entry.terms | shape)
    and ($terms.properties.posting | shape) == ($entry.posting | shape)' >/dev/null
assert $? "a plan entry's terms and posting have the manifest's shapes"

positives=0
for file in "$fixdir"/valid*.json; do
  positives=$((positives + 1))
  node_modules/.bin/ajv validate -s "$schema" -d "$file" --spec=draft2020 -c ajv-formats >/dev/null 2>&1
  assert $? "$(basename "$file") validates against the adapter schema"
done
[ "$positives" -ge 1 ]; assert $? "at least one valid fixture (found $positives)"

# The optional counts of 2026-12 appear among the valid fixtures.
[ -f "$fixdir/valid-counts.json" ]; assert $? "a manifest that says where the source states its counts is among the valid fixtures"

# The settings that decide the channel appear among the valid fixtures too.
[ -f "$fixdir/valid-channel-from.json" ]; assert $? "a manifest that names the settings deciding its channel is among the valid fixtures"

negatives=0
for file in "$fixdir"/invalid-*.json; do
  negatives=$((negatives + 1))
  if node_modules/.bin/ajv validate -s "$schema" -d "$file" --spec=draft2020 -c ajv-formats >/dev/null 2>&1; then
    assert 1 "$(basename "$file") is rejected by the adapter schema"
  else
    assert 0 "$(basename "$file") is rejected by the adapter schema"
  fi
done
[ "$negatives" -ge 10 ]; assert $? "at least ten negative fixtures (found $negatives)"

exit "$fail"
