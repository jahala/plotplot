# Agent step: a step an agent does, and the cases that hold it

Some steps need an agent: sorting reports, choosing a quote, writing a first draft. An agent's answer can change from one run to the next, so a bed keeps each such step in one folder: the instructions, the shape of the answer, the model with its settings, and test cases. A runner reads the folder, runs every case several times and grades the answers. Code decides whether the step is good enough to use.

Schema: `contracts/agent-step.schema.json`. Fixtures: `contracts/fixtures/agent-step/`. Test: `contracts/test/agent-step.test.sh`. Runner: pleach (jahala/pleach 187). Each bed keeps its own steps in its own repository.

## The folder

```
<step>/
  brief.md                        the instructions
  answer.schema.json              the shape code checks
  settings.json                   the model, its settings and its tools
  cases/<case>/
    case.json                     what the case shows, how often it runs, what a run may cost
    input.json                    the step's input, as it receives it
    fixtures/files/               files the run starts with, if any
    fixtures/tools/<tool>.jsonl   what a tool gives back, one call per line, if the step has tools
    graders/<check>.json          one check each
```

The folder's name is the step's name. Names of cases and graders are lowercase letters, digits and dashes. The format has no other files, so a misspelt folder is an error and never a check that silently did not run.

**`brief.md`** starts with the line `version: <n>`. A change to the text raises the number. The brief holds the expert's method as numbered steps, what to refuse, and one worked example of a good answer. The whole file is sent as the instructions, and `input.json` as the message.

**`answer.schema.json`** is a JSON Schema, draft 2020-12.

**`settings.json`** (`settings` in the schema) names the provider, the model, every setting sent with the call, and the tools the step may call. `provider` is who made the model, so a model reached through a reseller still names its maker.

**`case.json`** (`case`) holds `says`, `runs` and `max_cost_usd`.

## A run

1. The runner reads the whole folder first. If anything is wrong, it runs nothing and names every problem by its file.
2. It works out the most the run can cost and says so before it starts: for each case, `runs` times `max_cost_usd` plus each rubric grader's `max_cost_usd`.
3. Each run starts fresh, in an empty folder holding only a copy of `fixtures/files/`. It remembers nothing of another run.
4. Each run reserves its cap through well before it sends anything, and settles what it was charged (`contracts/ledger.md`). The cap covers the retry below.
5. A tool call is answered from the tool's file: the first line whose `args` equal the call's, as JSON values. A call with no such line fails the run. A stand-in never invents an answer, and no real tool is called.
6. An answer that does not match `answer.schema.json` goes back once, with the reason. If the second one does not match either, the run fails.
7. Every grader grades every run, except `agreement`, which grades the case's runs together.
8. The log of each run names the step, the brief's version, the provider, the model and the settings.

A case passes only when every run passes every grader. A step passes when every case does.

## The graders

Each file in `graders/` holds one check. It has a `type` and `says`, a sentence on what the check protects.

| `type` | Fields | Passes when |
|---|---|---|
| `schema` | `schema` | the answer matches this schema too: a narrower one than `answer.schema.json`, such as the one right choice for this case |
| `pattern` | `pattern`, `present` | the regular expression is found in the answer's text as the model wrote it, or is not found when `present` is false |
| `quoted` | `of`, `field` | every quote is found, character for character, inside one text the step was given: a string in `input.json`, a file in `fixtures/files/`, or what a tool gave back in this run. `of` names the list that holds the quotes, as in `agreement` |
| `tool-used` | `tool`, `used` | the step called the tool at least once, or never when `used` is false |
| `file-written` | `path` | the run's folder holds the file and it is not empty |
| `agreement` | `of`, `by`, `at_least` | any two runs share enough items, as below |
| `rubric` | `rubric`, `provider`, `model`, `settings`, `max_cost_usd` | a model from another maker says the answer passes the written rubric |

**Agreement** compares facts and choices, never wording. `of` names a list in the answer. Two items are the same when every field in `by` is equal. For two runs, the share is the number of items they have in common, divided by the number in the longer list; an item that appears twice in a list counts once. Two empty lists agree fully. The grader passes when the lowest share among all pairs of runs is at least `at_least`. Without `of`, the whole answer is the one item, so the share is 1 or 0. A case with an agreement grader has at least two runs, and three show more.

*Example.* Three runs each choose three quotes. Runs one and two share all three, and the third shares two with each. The lowest share is 2 of 3, so `at_least: 0.6` passes and `at_least: 1` fails.

**A rubric is graded blind.** The grader sees the case's input, the answer and the rubric. It is not told the step, the model, or which run it is reading. It answers pass or fail, with a reason, and the reason goes in the report. Prefer a check in code wherever code can decide.

## A typed decision

A step may answer with a yes or no, a choice or a score, each with a confidence. Its `settings.json` then has a `decision`: the field that holds the `answer`, the field that holds the `confidence`, the `threshold`, and who gets an `unclear` answer, an `agent` or a `person`. Code picks the route. An answer below the threshold is unclear and goes to that agent or person, and is never treated as a guess worth using. The threshold is a dial: report how the step does across its range before settling on a value.

## What a reader checks beyond the schema

The schema holds each file's shape. These hold between files, and `broken.json` has a break for each. It lists single changes to the valid folder, with the files each problem must be named in, so a runner can hold its own reader to the same list.

- The brief starts with its version.
- `answer.schema.json` and every `schema` grader's schema compile, and every `pattern` is a regular expression.
- A `decision` names fields that `answer.schema.json` requires.
- There is at least one case, and every case has an input and at least one grader.
- `tool-used` graders and tool files name tools that `settings.json` gives the step.
- A case with an `agreement` grader runs at least twice.
- A `rubric` grader's provider is not the step's own.
