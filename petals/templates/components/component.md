# {{Component}}: contract

{{One sentence: what this component is for, in the product's words.}}

## Home

Where this component is built: one row, or one for each kind of page when the framework splits them (a React component and a stylesheet, for example). Every other file uses it from here.

| File | Class | Covers |
|------|-------|--------|
| {{src/components/Button.tsx}} | {{.btn}} | {{button, a.btn}} |

- **File** is the path from the project root.
- **Class** is the class (or component name) a use of it carries.
- **Covers** lists the raw elements it replaces, as CSS selectors (`button`, `input[type=checkbox]`). A raw one of these is a rebuild, unless it carries the class of any home or stands in a home's own file.

## Owns and does not own

- Owns: {{what this component decides: its padding, its focus ring, its states}}.
- Does not own: {{what the caller decides: its width, its placement, its copy}}.

## States

Every state the component must show. A preview shows each one.

| State | What changes | Tokens |
|-------|--------------|--------|
| default | {{}} | {{--pp-primary}} |
| hover | {{}} | {{}} |
| focus visible | {{}} | {{}} |
| active | {{}} | {{}} |
| disabled | {{}} | {{}} |

## Tokens

Every value comes from a token the brand defines in `tokens.css`. Name each one; never write a raw value. A token with an opacity, such as `bg-primary/10`, is written `--pp-primary @ 10%`.

| Use | Token |
|-----|-------|
| {{fill}} | {{--pp-primary}} |
| {{radius}} | {{--pp-radius-md}} |

## Rules

Numbered, so a test and a review can cite them.

1. {{A rule that holds for every use, citing a token where one applies.}}

## Verification

Each rule names the test that holds it, or says "Gap:" and why nothing does yet. A gap is a visible task, never a silent one.

| Rule | Held by |
|------|---------|
| 1 | {{tests/button.spec.sh}} or Gap: {{why}} |
