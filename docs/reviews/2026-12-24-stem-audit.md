# The stem, audited: 2026-12-24

Scope: the `plotplot` binary (`src/`, `build.rs`, `tests/`, `npm/`), its workflows, and the open
issues that concern it. The contracts, the brand and the map were read where the stem meets them
and not audited in their own right.

CONFIRMED means the failure was reproduced, or the exact line was read and traced. PLAUSIBLE
names what would confirm it.

## 1. Verdict

The stem is on track: it does what the plan says, it is well tested, and its design holds up.
The faults that mattered sat at its edges, where a guard could be walked around, a pin could move
unnoticed, or a workflow ran for the wrong tag; those are fixed, and what is left is mostly
decisions.

## 2. Scoreboard

| What | Measured | How |
|---|---|---|
| Tests | 704 pass, 0 skipped: 499 unit, 205 against the built binary | the `gate` job of pull request 316 |
| Linting | clippy clean with warnings as errors, format clean | the same job |
| Failing runs since 2026-11-06 | release 9 of 16, contracts 1 of 26, stem 0 of 76, garden 0 of 68 | `gh run list --limit 200` |
| Workflows on a timer | 0 | `grep -l 'schedule:' .github/workflows/*` |
| Jobs with a time limit | 7 of 8, the gate has none | `grep -c timeout-minutes .github/workflows/*.yml` |
| Runners on the owner's machine | 0 | `grep -l self-hosted .github/workflows/*` |
| Largest file of production code | 1,220 lines before, 737 after | lines above `#[cfg(test)]` |
| Releases | none yet, the first tag is the owner's | issue 225 |

All nine failed release runs came from one cause, finding 3.

## 3. Findings, ranked

**1. The write guard could be walked around. CONFIRMED, fixed in 307.** `src/deny.rs`. The guard
that keeps `garden.lock`, `.githooks/` and the fetched judges out of an agent's hands judged a
path against the session's folder. From a subfolder, or with several ordinary ways of writing a
shell command, the write went through. Fix: paths are judged against the checkout
(`src/checkout.rs`), and one shell reader serves every face (`src/shell.rs`).

**2. A moved pin kept the old judge. CONFIRMED, fixed in 307.** `src/lock/judges.rs`. When
`garden.lock` moved a judge pinned through npm or by commit, `lock verify` accepted the one
already placed, so the version that judged was not the version the lock named. Fix: one function,
`pinned_as`, answers "is this the pinned one" for `lock verify`, `check` and `doctor`.

**3. Every brand tag started a stem release. CONFIRMED, fixed in 307.**
`.github/workflows/release.yml`. Tags such as v1.15.4 belong to the brand, and each one started a
five-platform build that then failed. Fix: the stem releases on `plotplot-v<version>` only.

**4. The gate stayed off without a word. CONFIRMED, fixed in 309 (issue 303).** `src/platform/`.
GitHub now blocks the trigger our gate uses on public repositories unless a policy allows it.
`init --github` would have required a check that could never run. Fix: it creates the policy
first, stops if GitHub refuses, and `doctor --platform` reads the policy back. Creating the
policy has not been tried against GitHub itself.

**5. A dependency update was not built for the platforms we ship to. CONFIRMED, fixed in 311.**
`.github/workflows/release.yml`. A change to `Cargo.lock` ran only on one system, and one of the
waiting updates brings in a library written in C. The cache action was also pinned to a commit
that was never released.

**6. Ordinary paths were blanked as secrets. CONFIRMED, fixed in 307 (issue 290).**
`src/redact.rs`. Fix: a dated path made of words is kept. In about 91,000 random tokens of
six shapes, one more got through than before.

**7. Moving a judge to a version that guards `garden.lock` closes the door behind it. CONFIRMED,
open: pull request 317.** The gate runs weeder in strict mode, where a written allowance does not
count. weeder 0.6.0 guards `garden.lock`, so after that pin the next pin move can never pass. Fix:
the gate hands weeder the pull request's reviews first.

**8. Session drafts pile up and are never sealed. CONFIRMED, open: decision B.**
`src/plant/githooks.rs`, `src/receipt.rs`. The planted `post-commit` hook seals a receipt if the
stem is at `.plotplot/bin/plotplot`, and nothing ever puts it there. That agrees with the
decision of 2026-09-10 that sealing is an explicit act, so the hook's block is dead code. The
drafts are still written: 30 wait in the workspace of this audit, and the first seal would fold
all 30 sessions into one commit's receipt.

**9. Helpers were copied and five files did too much. CONFIRMED, fixed in 316.** File
reading, git calls, waiting for a child process and table printing each existed several times
with small differences. Fix: one home each, and `platform`, `receipt`, `friction`, `init` and
`lock` split into parts. The merged helpers changed two small things for the better: copying a
file repairs a lost executable bit, and a git command that fails without a word now names its
exit code everywhere.

**10. The gate has no time limit. CONFIRMED, open: decision A.**
`.github/workflows/plotplot-check.yml`. A hung job would hold a runner for GitHub's own limit of
six hours. Issue 304 holds it.

**11. The hooks may not run in every kind of session. PLAUSIBLE.** `doctor` reports every hook
entry in place in the audit's workspace, yet its friction journal ends on 2026-11-06 and holds
nothing from the audit's own session. Confirm with `plotplot doctor --live` from the same kind of
session. If it is so, the write guard is not running there either.

**12. The monthly friction journals are never removed. PLAUSIBLE as harm.** `src/friction.rs`.
The largest here is 31 KB for a month, so it is a rule to write down before it is a problem.

## 4. GitHub's terms for Actions

This repository keeps to them. Every workflow builds, tests, checks or publishes its own code, as
GitHub's [additional product terms](https://docs.github.com/en/site-policy/github-terms/github-terms-for-additional-products-and-features#actions)
ask. Nothing runs on a timer, nothing calls out to other sites on a schedule, the default token
reads only, and dependency updates arrive once a month. The two weak points were the release runs
that had no reason to start (finding 3) and the missing limit on the gate (finding 10).

## 5. What is good, and should survive any refactor

- Decisions are pure functions over text and values, with the reading and writing at the edge.
  That is why most of the 499 unit tests need no fixture repository.
- Failure is a value that names the file or the command. Nothing panics on input.
- Nothing fetched is trusted before its digest matches, the npm installer included.
- The gate runs the base branch's stem and judges, so a pull request cannot choose who judges it.
- Comments say why and cite the issue. Several of them stopped this audit from "fixing" a
  decision.

## 6. Gap register

Executable now:

| Gap | Done when | Where |
|---|---|---|
| Findings shown in the pull request | the gate's job summary lists them as a table | issue 8 |
| Fit claim F6 for weeder | the claim reads the page where it lives now, and holds | `scripts/fit/weeder.sh`, 317 |
| Finding 11 | `doctor --live` has run in that kind of session, and its answer is on the stem loop | the stem loop |

Waiting on something else:

| Gap | Waits on | Issue |
|---|---|---|
| The lock pins the conductor, the verifier and the runner | those tools shipping files with checksums | 39 (plan agreed there), 267 |
| Installing without Rust | the owner: npm's trusted publisher, then the tag `plotplot-v0.1.0` | 225 |

Decisions, each with what happens if nobody answers:

| | Question | If silent |
|---|---|---|
| A | May the gate file change: a time limit, and weeder reading the pull request's reviews? | It stays as it is, and weeder stays at 0.2.4 |
| B | Should every commit be sealed with a receipt, or should the drafts and the dead hook block go? | Nothing changes, and drafts keep collecting on disk |
| C | Who writes `garden.lock` when a pin moves? The guard says a person; `docs/engineering.md` tells the agent to | A person does, as the guard says |

The lead of this repository settled one more on the day: issue 7 is closed, with its weekly clock,
its code-scanning upload and its push ruleset dropped, and issues 8 and 10 carry what is alive.

## 7. Refuted, for the next audit's calibration

- "`init --lock` is ignored when a lock exists." True, and on purpose: the test
  `an_existing_lock_is_verified_and_never_replaced_by_the_template` holds it.
- "Receipts are broken because nothing seals them." Sealing was decided to be explicit. What is
  wrong is the leftover hook block and the growing drafts, finding 8.
- "The lock needs a role for each tool" (issue 39). A tool's `garden.json` already says whether
  it is a gate.
- "Git calls inside a hook pick up the hook's own git settings." No stem code runs inside a git
  hook today, so there is nothing to pick them up. It returns if decision B goes to sealing.
- "The circles between modules are all bad." Those left are between the command line's argument
  types and the commands that take them, plus `error` with `harness`. Breaking them would add
  code and change nothing for anybody.
