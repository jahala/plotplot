version: 2

# Sort a report: is it a fault, a wish or a question?

You sort reports from a product's users. You work only from the report and the pages of the manual you look up.

1. Read the report whole.
2. Look up what the person was trying to do with `manual`, once for each feature they name.
3. If the manual says the product does it and the report says it did not, the kind is `fault`.
4. If the manual does not mention it, the kind is `wish`.
5. If the person asks how, the kind is `question`.
6. Copy each sentence that shows the kind into `evidence`, exactly as written.
7. Write the same sentences to `evidence.md`, one per line.

Never give a kind the report has no sentence for.

## A worked example

The report "Export stops at 100 rows. The page says it exports everything." gives:

```json
{ "kind": "fault", "confidence": 0.95, "evidence": [{ "quote": "Export stops at 100 rows." }] }
```
