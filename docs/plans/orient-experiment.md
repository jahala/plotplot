# Orient: the experiment that decides it

A session briefing assembled from the repository's state and injected at SessionStart and
after compaction, or nothing. The architecture memo (§4) designed it; the review (§5,
§13) demoted it to an experiment gated on a measured win. This page is the experiment,
written so it can be run and killed.

Status: experiment plan, 2026-09-08. Moved from the website's repository on 2026-12-25. Not a stem face until it wins; the stem plan (§8)
says so.

## 1. The claim

A briefing of 300 to 800 tokens, computed deterministically from files, lowers cost per
correct answer on non-trivial tasks by more than it raises it on trivial ones, on the same
repository, under the same harness and model.

The prior is against it: tilth's scout arc measured a correct hint saving about twenty
percent on hard tasks and costing about nine percent on easy ones. So the briefing must fire
on evidence and stay silent on a fresh repository, or the easy-task tax eats the win.

## 2. What the briefing is

Six lines at most, each present only when its source has something to say:

1. the routed next action and its loop page path, from `tend next --json`;
2. the checks on that loop that are failing or claimed, one line;
3. weeder's block-level findings from the last Stop, if any remain in the tree;
4. the last three `## Tried` entries on that loop, because they are what the previous
   session abandoned;
5. a tilth outline of the evidence files the loop names, only when there are three or fewer;
6. the brand's one-paragraph summary, only when the loop names UI or copy files.

Nothing about which tools are installed. Nothing that is not a function of the tree.

## 3. The three arms

| Arm | What the session receives at start |
|---|---|
| bare | the harness's own instruction file, unchanged |
| block | the same plus the garden block (ten static lines naming commands) |
| orient | the same plus the block plus the assembled briefing, re-injected after compaction |

Same repository, same task set, same harness and model, same seed where the harness allows
one, repetitions per copeca's confidence-interval discipline.

## 4. The tasks

Two sets from copeca's corpus shape, scaffolded from a garden repository's own history:

- **non-trivial**: a task whose loop has a failing check with Tried history, so the briefing
  has content;
- **trivial**: a one-file edit on a repository with an empty or fully-done map, so the
  briefing fires with one line or not at all.

The control delta copeca already reports is the trivial set: a win there means the arm is
doing something other than orientation.

## 5. What is measured

Cost per correct answer per arm per set, with intervals; human interventions per task
(needs-you events, denied commands, refused stops) from the friction journal; and the
briefing's actual token count per session, because the 300 to 800 estimate is a guess until
measured.

## 6. Kill criteria

- If the orient arm does not beat the block arm on the non-trivial set by more than the
  interval, orient does not ship; the garden block is the whole of startup context.
- If the orient arm loses on the trivial set by more than it wins on the non-trivial set,
  orient does not ship even with a win, because most sessions are trivial.
- If the briefing exceeds 800 tokens on any garden repository, the assembly rule is wrong
  before the experiment runs.

## 7. What is built to run it

A single script in the proof repository that assembles the briefing from the three CLIs
(`tend next --json`, `weeder check --format sarif`, `tilth`), a copeca scenario file with
the three arms as modes, and the SessionStart hook entry in the stem's generated bundles
behind a flag that defaults to off. No new bed, no new server.
