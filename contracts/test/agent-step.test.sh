#!/usr/bin/env bash
# The agent-step contract: the schema compiles; the valid step folder reads with no problem and uses
# every grader type; and every break in broken.json, each one change to that folder, is refused with
# the problem named in the right file. Run from the repository root, no arguments. Prints one line
# per assertion. Exits 0 if every assertion passed, 1 otherwise.
set -u

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root" || exit 1

schema="contracts/agent-step.schema.json"
step="contracts/fixtures/agent-step/valid/sort-reports"
broken="contracts/fixtures/agent-step/broken.json"
fail=0
assert() {
  local status="$1"; shift
  if [ "$status" -eq 0 ]; then echo "ok - $*"; else echo "not ok - $*"; fail=1; fi
}

[ -f contracts/agent-step.md ]; assert $? "agent-step: the page exists"
node_modules/.bin/ajv compile -s "$schema" --spec=draft2020 -c ajv-formats --strict=false >/dev/null 2>&1
assert $? "agent-step: the schema compiles"

node contracts/test/lib/agent-step.mjs "$step"
assert $? "agent-step: the valid step reads with no problem"

for type in schema pattern quoted tool-used file-written agreement rubric; do
  grep -rqF "\"type\": \"$type\"" "$step"/cases/*/graders; assert $? "agent-step: the valid step has a $type grader"
  jq -e --arg t "$type" 'any(.[]; .files[]? | objects | .type == $t)' "$broken" >/dev/null
  assert $? "agent-step: a broken $type grader is among the breaks"
done

node contracts/test/lib/agent-step.mjs "$step" "$broken"
assert $? "agent-step: every break is refused, in the file that holds it"

if [ "$fail" -eq 0 ]; then echo "agent-step.test.sh: all assertions passed"; exit 0; fi
echo "agent-step.test.sh: failures present"; exit 1
