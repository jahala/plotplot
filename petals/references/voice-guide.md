# /petals voice `<text-or-file>`

Checks copy against `.brand/voice.md`, and the product layer's `voice.md` when there is one. `/petals check` uses steps 2 to 4 for the tone part.

If there is no brand, say `No brand configured. Run /petals init first.` and stop. If the brand has no `voice.md`, say that voice was not checked. That is a gap in the brand, never a finding about the copy.

## 1. Words: let petals find them

Run `petals check <file>`. For text given in the chat, save it as `.html` or `.md` in your scratch folder first. petals reports:

- a term from Forbidden Terms, in any form ("leveraging" for "leverage"): an **error**, with its replacement
- a synonym from the Terminology table: a **warning** naming the brand's word
- a product name in the wrong case, or an em dash in copy, when the brand has a rule for it

## 2. Know what kind of text it is

The Tone Spectrum gives each context its own tone. Page copy is marketing. Buttons, labels and messages in the product are UI microcopy. Markdown is documentation. Text that tells someone what went wrong is an error message.

## 3. Tone

Report these as warnings, each with a better sentence:

- Copy that is more formal, colder or less direct than its row in the Tone Spectrum.
- Three or more buzzwords in one passage, also when none is on the forbidden list.
- A sentence longer than the brand's limit, or passive voice where the brand asks for active.

## 4. Capitals and microcopy

Only where `voice.md` has the rule: Title Case where it asks for sentence case, a button that does not start with a verb or runs past the word limit, an exclamation mark in the interface.

## 5. Report

One line per finding, in the form petals uses:

```
ERROR [voice] line 1: "leverage" is a forbidden term. Use "use" instead.
WARNING [voice] line 2: this sentence has 31 words. Split it at "because".
```

When the copy is clean, say so in one line.
