# The calibration ledger: plan

Whether the garden's own judgements are right, as numbers. Predictions written before a
dispatch and graded after; gate findings against the allowances that waved them through;
judge stamps against the humans who later disagreed. Nothing here changes a level or a
stamp. It puts a count in front of the person who does.

Status: plan, 2026-09-08. Moved from the website's repository on 2026-12-25. Follows the boundaries settled on 2026-09-05: each bed emits its
own domain's events, tend owns the reducer and the hot spots in `next`, pleach keeps what a
disposed worktree would lose. Answers the architecture review's last open question (§14):
how a feedback loop from false blocks flows back into rule changes without a human reading
every one.

## 1. Why a ledger of judgements

Every bed already records outcomes: tend's stamps and `run:` lines, pleach's journal and
receipts, weeder's SARIF. None records what anyone expected, and none divides a verdict by
its later fate. Two failures follow. A loop whose predictions are never written cannot be
told from one that narrates after the fact. And allowances accumulate silently: every
`Weeder-allow` is a hole in a slice, and a pile of them is where deviance normalizes. The
tended-repository page names both; this plan is the instrument.

An audit of another repository on 2026-09-08 is the worked example. Its charter wrote a
prediction discipline, a calibration log and a devil's-advocate cycle, and none was used,
because no file the verifier reads had a slot for them. Four months later the repository
measured itself against a baseline far too weak to mean anything, and hid test files to
keep a run green. A ledger that graded predictions would have surfaced the first within a
week; one that counted hidden tests would have surfaced the second the day it happened.

## 2. What it stands on

- tend's Tried grammar (`FORMAT.md` §2.6) and its one appender; the casting ledger
  (`src/run/casting.ts`), whose refusals this plan copies: unverified work is never yield,
  nothing is extrapolated, a cell with no evidence has no rate.
- weeder's SARIF: a suppressed finding stays in the log with a `suppressions` entry and,
  under `--strict`, keeps its level. Trailers are in `git log`.
- pleach's journal and sealed receipts, extended to keep the smoke gate's SARIF and the
  worktree's friction journal at settle.
- The friction profile in contracts (OpenTelemetry GenAI names), for the event shape.

## 3. The three folds

**Predictions.** A `predict:` line before dispatch (check, expected outcome, confidence,
one line why) and a `graded:` line the verifier appends from the next `run:` outcome. A
missing prediction is recorded as `none`, never scored. Read out as hits and misses by
confidence band, per file, per principal, with the last misses verbatim.

**Allowances.** Per repository, per weeder rule: block-level findings against findings a
trailer allowed. Sources: `git log --format=%B` for trailers, weeder's `gate.allowed` and
`gate.blocked` friction events, pleach's kept SARIF. A hot spot when the allowed share of a
rule crosses the bar weeder itself calibrates against, two percent of judged changes. The
sentence names the rule, the repository and the count; whether the rule is wrong here or the
code is stays a human call.

**Judge agreement.** Per `judge:<provider>` principal: agent checks it stamped that a human
later flipped to fail. Requires the pen tend lacks today, `--refute` on an agent check
signing `human:<name>`. Feeds `--cast auto`'s judge choice beside the anti-collusion rule.

## 4. Faces

```
tend next                    the three hot-spot lists under "gone stale", capped
tend calibration [--json]    the full tables: bands, rules per repo, judges
tend_context                 the file's own rows
```

No dashboard, no server, no exporter. Files reduced on read.

## 5. Who builds what

- tend: the two Tried line kinds, the grading step in `verify`, the refute pen on agent
  checks, the folds and the two faces.
- weeder: the friction emitter for blocked and allowed findings.
- pleach: keep the smoke SARIF and friction journal beside the receipt, an additive
  `artifactSha` in the envelope, a `gate-artifact` journal event.
- contracts: nothing beyond the friction profile already on its loop.

## 6. Order

1. weeder's emitter and pleach's kept artifacts: cheap, and they make the allowance fold
   possible on the garden's own history within a week of running.
2. The allowance fold in `next`.
3. The `predict:` and `graded:` lines; then the prediction fold.
4. The refute pen; then judge agreement.

## 7. Kill criteria

- If, after one season on the garden's own repositories, no rule shows an allowed share
  above the bar and no judge disagrees with a human more than once, the folds come out. The
  refute pen stays: a person needs it regardless.
- If, after fifty graded predictions, calibration is within noise of "always predict
  stamped", the prediction line is ceremony and is withdrawn from FORMAT.
- If any fold needs a model to compute, it is not this plan. Counting is the whole method.
