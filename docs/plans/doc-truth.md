# Doc truth: plan

Documents that stay true to the code they describe, as a check that fails when they do not.
The direction memo ranked this the third harness gap; the review absorbed graft as a skill
plus one weeder rule. This plan is what that looks like built, and what an audit of another
repository on 2026-09-08 showed it must also cover.

Status: plan, 2026-09-08. Moved from the website's repository on 2026-12-25. No bed. A skill in the practices pack, weeder's R1 with two
refinements already filed, and one tend authoring rule.

## 1. Three kinds of doc rot, and who catches each

| Rot | Example from the audit | Catcher |
|---|---|---|
| A cited path, symbol, command or line no longer exists | a document labelled current ground truth citing deleted files and a line past the end of a file | weeder R1, with lines checked and symbols anchored (weeder issues 15) |
| A claim about behaviour is false | "the cache is shared between workers" after a refactor that split it | a tend check: the claim becomes a `(code)` line with evidence, or it is prose |
| A rule contradicts a later record in the same document | "never remove the retry wrapper" two screens above the entry recording its removal | the skill, at the moment the document changes |

The first is mechanical and shipped. The second is the loop format applied to prose: a
document may assert only what a check somewhere proves, and the narrative-scope lint
(FORMAT §7.13) already reports a section no check covers. The third is judgement and stays
a skill, because deciding that two sentences contradict is not a shape.

## 2. The skill

`graft` as a practice, run by the agent on a document it is about to change and on request
over a whole document set. Its work order:

1. Read the document and list every claim that names a behaviour, a number, or a rule.
2. For each, propose an anchor: a path and symbol tilth resolves, a command whose output
   states the fact, or a tend check that proves it. A claim with no possible anchor is
   flagged as prose and rewritten to say so, or cut.
3. Read the document against itself: a rule in one section and a record in another that
   contradict are listed as a pair, with the later date named. The skill proposes which one
   is true from the tree; the human lands the edit.
4. Emit the proposed rewrite as a diff. Only the human lands it. The skill never writes a
   stamp and never edits a hard-limits section, which C1 guards.

## 3. The authoring rule

tend FORMAT, additive: a page's narrative that states a number or a threshold SHOULD name
the check that proves it in the same sentence, by check ordinal, so the narrative-scope lint
can tie the two. This is the smallest change that turns "the parser answers in 3 ms" from
a claim into a citation.

## 4. Generated over maintained

The audit's clearest lesson: a hand-maintained "ground truth" document was wrong within a
week of the refactor it described, and its author kept adding to it. Anything a command can
regenerate should be regenerated on read, never edited: entry points that run, modules
reachable, tests hidden, claims decided. That is `tend next`, `weeder scan`, and the orient
experiment's briefing. The skill's last step is to ask whether the document it is fixing
should exist at all.

## 5. Kill criterion

The direction memo's: if under thirty percent of the claims in the garden's own documents can
be anchored mechanically, the skill is proposing prose to prose and is withdrawn; R1 and the
authoring rule stay, because they cost nothing and catch the first kind of rot regardless.
