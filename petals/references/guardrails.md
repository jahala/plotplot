# Guardrails: while editing, at commit, at merge

The skill works while the agent builds. These three hold the result.

## While editing

A Claude Code hook can check each edited UI file and hand the findings back to the agent. In `.claude/settings.json`:

```json
{
  "hooks": {
    "PostToolUse": [{
      "matcher": "Edit|Write",
      "hooks": [{ "type": "command", "command": "sh .claude/hooks/petals-check.sh" }]
    }]
  }
}
```

The hook gets the edit as JSON on stdin. `.claude/hooks/petals-check.sh`:

```sh
#!/bin/sh
file=$(jq -r '.tool_input.file_path')
case $file in *.html|*.css|*.scss|*.jsx|*.tsx|*.vue|*.svelte|*.astro) ;; *) exit 0 ;; esac
found=$(petals check "$file" 2>&1)
case $? in
  0) exit 0 ;;
  1) printf '%s\n' "$found" | grep -E '^(ERROR|WARNING)' >&2 ;;
  *) printf 'petals did not judge %s: %s\n' "$file" "$found" >&2 ;;
esac
exit 2   # exit 2 shows stderr to the agent; the edit stands
```

A clean page says nothing. When petals could not judge the page, the hook says so, because silence would read as a pass.

## At commit

`petals guard <hook>` is what a git hook calls. `petals guard pre-commit` judges what will be committed, which may differ from the files on disk. `petals guard commit-msg <message-file>` judges it again with that message's `Petals-allow:` trailers. Exit 0 lets the commit through. Anything else refuses it, with each finding on stderr. Other hooks pass.

## At merge

`petals gate [--base <ref>] [--format text|sarif]` judges the UI files a change touches and writes one report. With `--base` it judges what changed since that ref; without it, everything not yet committed. The brand and `.petalsrc` are read as the base has them, so a change cannot loosen its own rules.

A `.ts`, `.js` or `.mjs` file counts as a UI file when it keeps a stylesheet in a template string, as in ``export const CSS = `.card { … }` ``. petals reads that string as CSS. A value the script fills in (`${size}`) is not judged. Neither is a stylesheet joined from several strings with `+`: keep it in one template, or in a `.css` file. Other program files are left alone, since the colours in them are often data.

```yaml
- uses: actions/checkout@v6
  with: { fetch-depth: 0 }
- run: git clone --quiet --depth 1 --branch <version> https://github.com/jahala/petals "$RUNNER_TEMP/petals"
- run: |
    "$RUNNER_TEMP/petals/petals/bin/petals" fetch <brand source> --ref <brand version>
    "$RUNNER_TEMP/petals/petals/bin/petals" gate --base "origin/$GITHUB_BASE_REF"
```

Run the job on pull requests, and give it a `paths:` filter for your UI files and a `timeout-minutes:`. It tests the change in front of it, which is what GitHub's terms allow Actions for. Do not put petals on a timer there: to learn whether the brand moved on, run `petals drift` when you start work.

The fetch is there because git ignores a fetched brand; leave it out when the project commits its `.brand/`. Exit 1 means at least one error, and 3 means there was no brand to judge by.

## Letting a finding through

To allow one finding in a page, name its rule and the reason in a comment. On a line of its own the comment covers the next line; beside other code it covers its own line. CSS and JSX use `/* … */`.

```html
<!-- petals-allow color/off-palette: the partner's logo keeps its own red -->
<path fill="#ff0000" d="…"/>
```

To allow a rule for a whole change, add a trailer to the commit message:

```
Petals-allow: color/off-palette the partner's logo keeps its own red
```

Either way the finding stays in the log as a note with the reason, and without a reason nothing is allowed. `petals rules` lists the rule ids. For a trailer, `--strict` counts the finding again.

## Where a planted repository gets petals

The plotplot stem plants petals from a release: one file named `petals` that carries everything it needs. On its first run it unpacks into a cache folder named for its content, and a newer version puts the older copy in the trash. `scripts/build-release.sh <dir>` in the petals repository builds it.
