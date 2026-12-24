#!/usr/bin/env bash
# The spending ledger, well's contract. The rule lives in well and in the clients that still carry a
# copy (jahala/well 22), so its home is the test vector each implementation must pass; those runs
# happen in each implementation. Here: the schema compiles, the vector parses, and the vector
# exercises every event and the cap. Run from the repository root, no arguments. One line per
# assertion; exit 0 if all passed, 1 otherwise.
set -u
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root" || exit 1
schema="contracts/ledger.schema.json"
vector="contracts/fixtures/ledger/vector.json"
fail=0
assert() { if [ "$1" -eq 0 ]; then echo "ok - $2"; else echo "not ok - $2"; fail=1; fi; }

[ -f contracts/ledger.md ]; assert $? "the page exists"
node_modules/.bin/ajv compile -s "$schema" --spec=draft2020 -c ajv-formats >/dev/null 2>&1
assert $? "$schema compiles as JSON Schema draft 2020-12"
jq -e '.steps | length > 0' "$vector" >/dev/null 2>&1; assert $? "the vector parses and has steps"
for ev in reserve settle release; do
  jq -e --arg ev "$ev" '[.steps[] | select(.event == $ev)] | length > 0' "$vector" >/dev/null 2>&1
  assert $? "the vector exercises a $ev"
done
jq -e '[.steps[] | select(.expect | tostring | test("refus|ceiling|cap|block"; "i"))] | length > 0' "$vector" >/dev/null 2>&1
assert $? "the vector holds at least one refusal"
jq -e '[.steps[].tool] | unique | length >= 2' "$vector" >/dev/null 2>&1
assert $? "the vector has two spenders sharing one budget"
jq -e '[.across_months.cases[] | select(.expect == "refuse:unsettled")] | length > 0' "$vector" >/dev/null 2>&1
assert $? "the vector holds an old reservation that still blocks its request"
for reason in cap-day cap-week; do
  jq -e --arg r "refuse:$reason" '[.pacing.cases[] | select(.expect == $r)] | length > 0' "$vector" >/dev/null 2>&1
  assert $? "the vector's pacing refuses a reserve with $reason"
done
jq -e '[.steps[] | select(.expect == "refuse:not-yours") | .event] | unique == ["release", "settle"]' "$vector" >/dev/null 2>&1
assert $? "the vector refuses a settle and a release by a tool that did not reserve"
jq -e '[.across_months.cases[] | select(.event.why == "reconciled" and .expect == "allow" and .event.tool != .lines[0].tool)] | length > 0' "$vector" >/dev/null 2>&1
assert $? "the vector lets a person close another tool's reservation as reconciled"
jq -e '[.unpriced.cases[].expect] | unique | contains(["allow", "refuse:cap", "refuse:not-yours", "refuse:unpriced"])' "$vector" >/dev/null 2>&1
assert $? "the vector settles an unpriced call at its estimate, refuses a guess of 0, and counts it against the cap"
# Every line a client may write validates, so the schema and the vector cannot part ways.
lines="$(mktemp -d "${TMPDIR:-/tmp}/ledger-lines.XXXXXX")" || exit 1
jq -c '.across_months.cases[].lines[], .unpriced.cases[].lines[]' "$vector" | split -l 1 -a 4 - "$lines/line-"
for f in "$lines"/line-*; do mv "$f" "$f.json"; done
node_modules/.bin/ajv validate -s "$schema" -d "$lines/line-*.json" --spec=draft2020 -c ajv-formats >/dev/null 2>&1
assert $? "every line in the vector's cases validates against the schema"
# And the marks stay on the events they belong to.
event='{"at":"2026-10-15T09:00:00.000Z","budget":"judge","period":"2026-10","tool":"a","key":"'"$(printf 'a%.0s' {1..64})"'","usd":0.2}'
printf '%s' "$event" | jq '. + {event: "release", why: "refused", unpriced: true}' >"$lines/refused-release.json"
printf '%s' "$event" | jq '. + {event: "settle", unpriced: false}' >"$lines/refused-false.json"
printf '%s' "$event" | jq '. + {event: "settle", cap_usd: 1}' >"$lines/refused-cap.json"
for wrong in release false cap; do
  ! node_modules/.bin/ajv validate -s "$schema" -d "$lines/refused-$wrong.json" --spec=draft2020 -c ajv-formats >/dev/null 2>&1
  assert $? "the schema refuses a mark on the wrong event ($wrong)"
done
if command -v trash >/dev/null 2>&1; then trash "$lines"; else rm -r "$lines"; fi
lock="contracts/fixtures/ledger/lock.json"
jq -e '.cases | length > 0 and all(.[]; has("lock_age_s") and has("breaker_age_s") and has("expect") and has("after"))' "$lock" >/dev/null 2>&1
assert $? "the lock cases parse and each names its setup, outcome and what remains"
jq -e '.lock == "ledger.lock" and .breaker == "ledger.lock.break" and .moment.held_ms > 0' "$lock" >/dev/null 2>&1
assert $? "the lock cases name one lock per budget and hold the moment read under it"
jq -e '[.cases[] | select(.breaker_age_s == 0 and .expect == "not written")] | length > 0' "$lock" >/dev/null 2>&1
assert $? "the lock cases hold a stale lock left alone while another waiter holds the breaker"

if [ "$fail" -eq 0 ]; then echo "ledger.test.sh: all assertions passed"; exit 0; fi
echo "ledger.test.sh: failures present"; exit 1
