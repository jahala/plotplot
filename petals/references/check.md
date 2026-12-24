# /petals check `<file>`

Run the check first:

```
petals check <file>                  # text
petals check <file> --format sarif   # one SARIF 2.1.0 log
```

It judges colour, type (families, weights, sizes), layout, surface, voice terms, content, tokens, reuse (a control rebuilt where a component contract covers it) and the accessibility a page's source shows. It takes milliseconds and uses no model. Every message says what to change, and `petals rules` lists every rule.

| Exit | Meaning |
|---|---|
| 0 | Clean, or warnings only |
| 1 | At least one error |
| 2 | The command cannot run as typed, or the brand has several products and none is chosen |
| 3 | No brand, or no file, to judge by |
| 4 | The brand contradicts itself, or petals failed |

Only 0 is a pass.

The check cannot judge four things. They are your part, after it runs.

## Typography roles

The check knows which faces a page uses. It does not know whether each is in the right place:

1. Read the heading and body faces from Font Families in `.brand/typography.md`.
2. In the file, look at each `font-family`, and at what it applies to. Headings are `h1` to `h6` and classes named for a title or headline. Everything else is body text when nothing says otherwise.
3. Body text in the heading face is an **error**. A heading in the body face is a **warning**.

```
ERROR [typography] line 12: "Raleway" is the heading face, used here for body text. Body text uses "Open Sans".
```

## Tone

Read the copy against the tone rules in `.brand/voice.md`, following steps 2 to 4 of `references/voice-guide.md`. Report tone findings as warnings. Also dismiss a forbidden-term finding inside quoted output that the check did not recognise as quoted, and say why.

## Chart series order

A categorical series that does not follow the order in colors.md's "Data Visualization" section is a warning. The check holds each chart colour to the palette, not to the order.

## The brand book

`.brand/book.html` is generated from the brand's markdown, so check that it is current before you check the page:

```bash
cat .brand/*.md .brand/products/*/*.md 2>/dev/null | shasum -a 256
```

The result has to equal the hash in the book's `source-fingerprint` meta tag. When it does not, report `ERROR [book] book.html is out of date. Make it again with /petals book.` and stop there: a new book repairs everything at once. When it does, run `petals check .brand/book.html`, which also reports a brand token written with another value.

## Letting a finding through

A finding can go through on the record with a `Petals-allow: <rule> <reason>` trailer on the commit. It stays in the log as a note with its reason. A trailer without a reason allows nothing. See `references/guardrails.md` for the gate and the hooks.
