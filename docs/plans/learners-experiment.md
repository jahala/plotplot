# Learners: three experiments, none of them a bed

Small statistical models fitted on a repository's own history: which changes come back to
bite, which hunks are unlike the code around them, which outputs the owner sends back.
Each is cheap to fit and each fails the garden's filter as a bed, because a probability is
not a shape and the anti-goals exclude model-extracted memory. So they are experiments,
run with copeca's discipline, with the baseline named first and the kill criterion written
before the first fit.

Status: experiment plan, 2026-09-08. Moved from the website's repository on 2026-12-25. Nothing here ships as a rule or a face until it beats
its baseline on three repositories by more than the interval.

## 1. The rule for all three

- The baseline is a size-only model (lines changed, files touched). Every learner must beat
  it, on held-out history, with the interval copeca reports.
- Labels come from the repository, never from a model: a revert, a hotfix touching the same
  lines within thirty days, a human `--refute`, an owner rewrite of an agent's output.
- The fit is deterministic: counts, logistic regression, isotonic calibration. If a model
  needs a GPU or a prompt, it is not this plan.
- The data is scaffolded from history the way `copeca init` scaffolds a corpus, per
  repository, and pinned by commit so a number is reproducible.

## 2. Change fate

Does a change generate a revert, a hotfix, or a ticket? Features: weeder's findings on the
diff (counts per rule, warnings included), files' kinds, paths touched, the reachability walk
(does the change extend a reachable path), and size. The 2026 review-effort paper reached
0.96 AUC on 33,707 agent pull requests with static cues alone, cross-repository; the question
here is whether a per-repository model with weeder's features adds anything over size.

Kill: if weeder's features do not lift the held-out AUC over size-only by more than the
interval on three garden repositories, the finding is that the gate already carries the
signal and no model is needed.

## 3. Naturalness

Is a hunk unlike the code around it? A per-repository n-gram over source tokens; the score is
the hunk's cross-entropy under it. Ray and colleagues (2016) showed buggy lines are less
natural under a project model at a cost-effectiveness comparable to static analyzers. This is
the one learner with a deterministic core small enough to be a weeder scan rule at warn, if
it earns it.

Kill: if high-entropy hunks are not over-represented among later-reverted or later-edited
hunks by more than the interval, the rule is not written. If they are, it enters weeder's
calibration corpus like any rule and must clear the same precision bar.

## 4. The owner's hand

Which agent outputs does the owner send back? Labels: a human refute on a tend check, an
owner edit of an agent-written document or message before it landed. Features: weeder's
findings, prose-tell counts from the owner's own writing rules (negative parallelism,
significance narration, stacked hedges), size, and file kind.

Kill: if the model does not beat "everything long gets sent back" on held-out history, the
owner's taste is not in the features and the experiment ends. If it does, the model runs as
a pre-presentation note, never a block, and its calibration is graded like any prediction in
the calibration ledger.

## 5. What is built

One script per experiment in the proof repository, reading pinned history and writing a
copeca-shaped artifact with intervals. No new repository, no service, no face on any bed
until a kill criterion is survived.
