# The spending ledger: one door for every paid call

The contract every program that spends on a shared budget follows: well's ledger (`jahala/well`).
well implements it (`src/ledger.ts`) and offers it as a command, `well run`, which a program in any
language can spend through. Programs that still carry a copy of the rule must pass the same vector,
and are to call the command instead: pollen, graft and the owner's judge runner (jahala/well 22).
The rule's home is the test vector, not any client: `contracts/fixtures/ledger/vector.json`. Schema:
`contracts/ledger.schema.json`. First drafted by cultivate; changed since by well.

## Files

| File | Holds |
|---|---|
| `budgets.json` | one budget each, set by the owner: `{"judge": {"period": "month", "cap_usd": 5, "day_usd": 0.5, "week_usd": 1.875}}`; `day_usd` and `week_usd` are optional |
| `<budget>/<yyyy-mm>.jsonl` | the ledger: one event per line, append-only, never edited |
| `<budget>/ledger.lock` | an empty directory that exists only while one writer decides and appends; one per budget, for every month |
| `<budget>/state.json` | running totals well keeps so a decision reads only what is new: the bytes folded of each month file, the spend per month and per minute, the open reservations; derived from the ledger alone, rebuilt when missing, and safe for any other client to ignore or delete |

All three live in one folder, by default `~/.local/share/well/`. A program that finds no budget for
what it is about to spend refuses to spend.

## Events

| Field | Meaning |
|---|---|
| `at` | when the event was written, UTC, ISO 8601 |
| `budget` | which budget, such as `judge` |
| `period` | `yyyy-mm`, the file it belongs to |
| `tool` | the program that wrote it |
| `key` | sha256 of the request's canonical JSON (its model, state and questions, keys sorted, no spaces), lowercase hex |
| `event` | `reserve`, `settle` or `release` |
| `usd` | for `reserve`, the estimate; for `settle`, what the provider charged; for `release`, 0 |
| `why` | on `release` only: `not-sent` (the call never left), `refused` (the provider refused it without charging), or `reconciled` (a person checked the bill) |
| `cap_usd` | on `reserve` only: the cap the decision compared against. Reserve lines written before this field existed lack it, and are never rewritten to add it |
| `unpriced` | on `settle` only, and always `true`: nobody could price the call, so `usd` repeats the estimate |

## Decisions

Amounts are compared in millionths of a dollar, so a sum of cents never fails on rounding.
Spent is the sum of `settle` amounts in the period. Open reservations are `reserve` events with no
later `settle` or `release` for the same key, in any period up to this one. A reservation stays open
until it is settled or released, however old, because never resending blind is the point; a person
clears an old one with a `release` whose `why` is `reconciled`. Until then it is held against the cap.
The vector's `across_months` cases hold this.

Each budget also paces its spending inside the month, so a month's budget is never spent on its
first day. The day limit, `day_usd`, holds over the 24 hours before the event's moment, and the
week limit, `week_usd`, over the 7 days before it; a rolling window has no boundary that would let
two days' spending through at once, and needs no time zone. Windows count whole minutes: the day
holds the settles written in the 1,440 minutes up to and including the event's minute, and the week
those of the 10,080 minutes up to and including it, so a client keeps one sum per minute instead of
every settle. Spent in a window is every `settle` written in it, so the week reaches into the month
before. Every open reservation is held against
every limit. A budget without `day_usd` gets the cap times 3/30, and without `week_usd` the cap
times 1.5/4, each rounded down to the millionth: three times an even day's share, and one and a
half times an even week's. A refused reserve names the first limit it does not fit, in the order
month (`cap`), week (`cap-week`), day (`cap-day`). The vector's `pacing` cases hold this.

| Event | Allowed when | Refused with |
|---|---|---|
| `reserve` | the key has no open reservation, and for the month, the week and the day, spent in it plus every open reservation plus this estimate is at most its limit | `unsettled`, `cap`, `cap-week` or `cap-day` |
| `settle` | the key has an open reservation that this tool made; the charge may exceed the estimate | `no-reservation`, `not-yours` or, when marked `unpriced`, `unpriced` |
| `release` | the key has an open reservation that this tool made, or `why` is `reconciled` | `no-reservation` or `not-yours` |

Only the tool that reserved a call knows what became of it, so only that tool may close it. A person who
checked the bill and found no charge may close any, as `reconciled`. A release records $0, so a call
the bill does show is settled instead, at the amount charged and under the name of the tool that
reserved it.

An allowed `reserve` writes the cap it was decided under as `cap_usd`. The vector marks each one
with `writes`, and a step with `owner_sets_cap_usd` changes the budget's cap before it is decided.

A reservation that never settles blocks sending the same request again until a person reconciles it,
because the provider may already have charged it. Only a rate limit (HTTP 429 or 529) or a failure
before the request left the machine may be retried under the same reservation.

A call that was charged at a price nobody can tell is settled with `"unpriced": true`, never at 0,
because a 0 would read as a free call and the cap would not count it. Its `usd` must equal the open
reservation's estimate, so nobody chooses the number, and it counts against every limit like any
other settle. When that estimate is 0 and the reservation's `cap_usd` is above 0 or missing, the
settle is refused as `unpriced` and the reservation waits for a person: 0 would be a guess. Whoever
shows a total says beside it how many of its calls are unpriced. The vector's `unpriced` cases hold
this.

A budget with a cap of 0 charges nothing. When a call was estimated at 0 under such a cap and reports
no cost, its client settles it at 0, so nothing waits for a person. The cap that counts is the one in
force before the call was sent.

## The lock

A writer takes the budget's lock by creating `<budget>/ledger.lock` as a directory, which is atomic
on every filesystem and the same call in every runtime. Holding it, the writer reads the clock and
the ledger, decides, appends at most one line, and removes the directory. The moment is read under
the lock because a writer may have waited: with an earlier one it would miss, in its day and its
week, what was charged meanwhile. There is one lock for the whole budget because a decision reads
every month: with one per month, two writers at a month's turn could each miss the other's
reservation and pass a limit together. A lock older than 60 seconds belongs to a writer that died.
Only one waiter may remove it: the waiter first creates `<budget>/ledger.lock.break` as a directory,
checks the lock's age again, removes the lock only if it is still older than 60 seconds, then
removes the breaker. Without the breaker, a waiter that saw the old lock could remove the fresh lock
another writer had just taken, and two writers would decide at once (well measured the cap passed in
5 of 20 trials). A breaker older than 60 seconds belongs to a waiter that died and may be removed. A
writer that finds its lock gone when it releases it reports that, because another writer may have
decided at the same time. The lock and the breaker hold no data. Every client passes the lock cases
in `contracts/fixtures/ledger/lock.json`, so clients in different runtimes share the lock safely.

### Moving to this lock

The lock in use until well moves (jahala/well 3) is one per month file, `<yyyy-mm>.jsonl.lock`. A
client on the old lock and one on the new do not see each other, so the two must never run side by
side. Every client that carries a copy of the ledger's code calls the `well` command first, and only
then does well take the new lock. A `well run` that is under way keeps the old lock until it
settles, so well switches only while no `well` command is running on the ledger.

## What a reader may rely on

- **The cap holds across programs.** Every program spending the same budget reads and writes the same
  file, so one program's call in flight counts against the next program's reservation.
- **Nothing is rewritten.** A mistake is corrected by a later event, never by editing a line.
- **The ledger holds money, not answers.** Each program keeps its own recorded answers for replay.

## Breaches

A month breaches when its settled spend passes the highest `cap_usd` its reserve lines carry. A
charge may exceed its estimate, so spend can pass the cap even when every reservation fit. A month
whose reserve lines carry no cap, because they were written before reserves carried it, is judged
against the cap the budgets file names today, and a reader says which cap it used: `ledger` or
`budgets`. A cap the owner changes later never moves the line for a month the ledger already
records. The vector's `breaches` block holds the cases.

## Lifetime

One file per budget per month, kept. Months older than a year may be compacted to one summary line
per budget, kept for the books, except that every reservation still open is kept as it was written.
