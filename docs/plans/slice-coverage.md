# Slice coverage: plan

Does a change extend a path that runs, or add a layer nothing reaches? The vertical slice is
the one of the four dimensions no deterministic rule covers today. This plan places it: the
walking skeleton is tend's integration check, reachability is weeder's R6, and "did a test
execute the lines this diff changed" is a rule in weeder's bite family that waits on the same
premise bite waits on.

Status: plan, 2026-09-08. Moved from the website's repository on 2026-12-25. Blocked on pleach committing the test phase separately, which the
umbrella already sequenced before bite.

## 1. Three questions, three homes

| Question | Home | Status |
|---|---|---|
| Is there an end-to-end path that must stay green? | tend: a parent loop's integration check (FORMAT rule 2) | exists |
| Does anything reach the module this change added? | weeder R6 (issue 12) | filed |
| Did any test execute the production lines this change touched? | weeder B2, bite family | this plan |

## 2. B2: changed production lines no test executed

`bite` runs a test command over two states of a repository and is the one judgement weeder
reaches by running something. B2 runs the same command once, with coverage on, and reads the
per-line report against the diff's added and changed production lines. A hunk none of the
run's tests executed is the finding:

```
src/reports/legacy.py:40-58 was changed and no test executed it in this run. the suite is green over lines it never reached. add a case that runs the change, or say why not in a Weeder-allow trailer.
```

Warn by default. Coverage is a fact about one run, and a hunk can be reached by a test the
command did not select, so it never blocks.

## 3. What it stands on

- Per-language coverage tools the lockfile can pin: `pytest --cov` with `coverage.py`'s JSON
  report, `c8` or istanbul's JSON for ts, `cargo llvm-cov --json`, `go test -coverprofile`.
  weeder reads the report; it never instruments anything itself.
- weeder's diff model, which already knows added and changed lines per file and the file's
  kind.
- pleach's test-phase commit, so the command and the tests that ran are the ones the change
  came with, and B1 and B2 read the same run.

## 4. Fixtures and calibration

`fixtures/adversarial/B2/<lang>/{fire,silent}` under each language's real runner, as the
`bite` fixtures already are: fire changes a production line no test reaches; silent changes
one a test executes. A machine without a runner skips that language and says so. Recall by
planting: cut the one test that reaches a hunk. Calibration on the corpus at warn, so the
share it moves is the allowance rate, not the block rate.

## 5. Kill criteria

- If a coverage tool cannot be pinned by checksum for any of the four languages, that
  language is reported as unmeasurable rather than approximated, and if two of four are, B2
  is not deterministic enough to ship.
- If, on the garden's own repositories, unexecuted hunks are not over-represented among
  later-reverted or later-edited hunks, the rule is noise and comes out; R6 and the
  integration check already carry the slice question well enough.
