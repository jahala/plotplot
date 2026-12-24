# Brand Identity: {{BRAND_NAME}}

<!--
  Template: identity.md
  All fields come from explicit source statements.
  "not specified" is preferred over invented values.
  petals names the token files after Brand Name, and petals drift reads Brand
  Version (v1.2.3).
  A section marked Optional stays only when the brand needs it.
-->

| Field | Value |
|-------|-------|
| Brand Name | {{BRAND_NAME}} |
| Tagline | {{BRAND_TAGLINE}} |
| Mission | {{BRAND_MISSION}} |
| Audience | {{BRAND_AUDIENCE}} |
| Founded | {{FOUNDED}} |
| Industry | {{INDUSTRY}} |
| Website | {{WEBSITE}} |
| Brand Version | {{BRAND_VERSION}} |

## Story

{{BRAND_STORY}}

## Positioning

### Value Proposition
{{VALUE_PROPOSITION}}

### Differentiators
- {{DIFFERENTIATOR_1}}
- {{DIFFERENTIATOR_2}}
- {{DIFFERENTIATOR_3}}

## Marks

<!-- Optional: only for a brand with a logo or mark. One row per file in
     assets/. petals finds the umbrella's mark by its name,
     assets/<name>-mark.svg; petals marks derives the -night file from it.
     /petals logo hands these rules out with the file. -->

| File | Use | Ink | Smallest size | Clear space |
|------|-----|-----|---------------|-------------|
| {{MARK_FILE}} | {{MARK_USE}} | {{MARK_INK}} | {{MARK_MIN_SIZE}} | {{MARK_CLEAR_SPACE}} |

<!-- For a family that draws its products' marks to one set of rules: petals
     marks reads them from the sentences below, so keep the wording and change
     the numbers. Delete the paragraph otherwise. -->

A {{MARK_GRID}}-unit square. Lines are {{MARK_STROKE}} units. A product's mark sits on a tile of its accent (radius {{MARK_RADIUS}}, the drawing scaled to {{MARK_SCALE}} percent).

## Icon Set

<!-- Optional: only when the product's code imports an icon library. It is a
     fact about the brand, like its fonts. Draw the mark of a tool or a
     feature from an icon in this set, on the grid stated here, so the marks
     and the icons inside the product look like one hand. The brand's own logo
     stays its own. The licence's notice travels with every copied icon. -->

| Package | Version | Licence | Grid | Stroke |
|---------|---------|---------|------|--------|
| {{ICON_PACKAGE}} | {{ICON_VERSION}} | {{ICON_LICENCE}} | {{ICON_GRID}} | {{ICON_STROKE}} |

## Notes

- Fields marked "not specified" were not found in the source materials.
- To update these values, edit the source brand assets and re-run `/petals init`.
