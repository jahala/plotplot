# Judging a colour finding

`petals check` finds and measures colours. This guide says what its findings mean and what stays yours.

## What counts as a palette colour

- Every colour `.brand/colors.md` states is in the palette, in any notation: hex, `rgb()`, `hsl()`, `oklch()`, `oklab()` or a CSS name such as `white`. Each is compared as its sRGB hex. Transparency does not change which colour it is.
- A shadow may also use a colour that Shadow Recipes in `components.md` names.
- A colour in a theme file, a Tailwind class (`bg-red-500`, `bg-[#ff0000]`) or an inline style counts like one in CSS.
- Colours in quoted output (`<pre>`, `<code>`, markdown code), data URIs, links and ids are not judged.
- A value built from `calc()` or `oklch(from …)` cannot be read without running the page, so it is not judged.

## Off the palette

Every off-palette colour is an error. The suggestion is the nearest palette colour by RGB distance, and the Primary wins a tie. The nearest colour can be the wrong role: pick by what the colour does on the page, and use its token.

A colour outside sRGB is an error without a suggestion. Choose a palette colour; never clip it to find one.

## Contrast

Where a rule states both a text colour and its background, the check measures the pair in the light and the dark theme. Contrast Pairings in `colors.md` gives known pairs a class:

| Class | Minimum | For |
|---|---|---|
| reading | 4.5:1 | Any text under 24px, or under 18.66px in bold: copy, captions, labels |
| large | 3.0:1 | Text from 24px, or from 18.66px in bold |
| decorative | none | Marks, fills and washes, never words |

Below the minimum is an error. A pair between 3.0:1 and 4.5:1 is a warning when the page's source does not state the text size: look at the size and decide. A pair the check cannot see, such as text on a picture or on a parent's background, is yours to look at in the browser.
