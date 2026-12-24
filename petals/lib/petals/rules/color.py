"""color: every colour against the palette, every pair against its minimum."""
import re

from .. import colour, css, cssvalues, utilities
from ..findings import did_you_mean, error, warning

LARGE_PX, LARGE_BOLD_PX = 24, 18.66  # WCAG 2.x: 18pt, or 14pt bold


def check(subject):
    yield from _palette(subject)
    yield from _utility_palette(subject)
    yield from _contrast(subject)


# ---- palette --------------------------------------------------------------------------------------

def _palette(subject):
    page, brand = subject.page, subject.brand
    if not brand.palette:
        return
    light, dark = brand.tokens
    for literal in page.colours:
        if literal.property in light or literal.property in dark:
            continue  # an inlined brand token: rules/tokens.py holds it to its own value
        read = colour.parse(literal.text)
        if read is None or read.alpha == 0:
            continue
        line = page.line(literal.start)
        if read.hex is None:
            yield error("color/off-palette", line, "%s is outside sRGB, so it is not in the palette (every palette colour is an sRGB hex). "
                        "Use a palette colour." % literal.text)
        elif read.hex in brand.palette:
            yield from _other_accent(brand, literal, read.hex, line)
        elif not ("shadow" in literal.property.lower() and read.hex in brand.shadow_tints):
            near = colour.nearest(read.hex, brand.palette)
            owners = brand.accent_owners.get(near)
            suggestion = near + (" (%s product accent)" % _possessive(owners) if owners else "")
            shown = literal.text if literal.text.startswith("#") else "%s (%s)" % (literal.text, read.hex)
            yield error("color/off-palette", line, "%s is not in the palette.%s" % (shown, did_you_mean(suggestion)), suggestion)


def _other_accent(brand, literal, hexed, line):
    owners = brand.accent_owners.get(hexed)
    if brand.product and owners and brand.product not in owners and not literal.property.startswith("--"):
        yield warning("color/product-accent", line, "%s is %s product accent. Product accents mark products, not %s UI (products/%s/colors.md)."
                      % (hexed, _possessive(owners), brand.product, brand.product))


def _possessive(names):
    return " and ".join("%s's" % n for n in names)


def _utility_palette(subject):
    tokens = set(subject.brand.tokens[0]) | subject.page.defined
    for at, word in subject.page.classes:
        name = utilities.palette_name(word)
        if name and not any(t.endswith("-" + name) for t in tokens):
            yield error("color/off-palette", subject.page.line(at), "%s is Tailwind's own %s, so it is not in the palette. "
                        "Use a class or token the brand defines." % (word, name))


# ---- contrast -------------------------------------------------------------------------------------

def _contrast(subject):
    page, themes = subject.page, subject.themes
    for block in page.blocks:
        yield from _pair(subject, block, page.line(block.start), themes.of(block))
    for style in page.inline_styles:
        yield from _pair(subject, css.Block(("",), style.declarations, style.start), page.line(style.start), "light")


def _pair(subject, block, line, theme):
    text = block.value("color")
    ground = block.value("background-color", "background")
    if text is None or ground is None:
        return
    themes = subject.themes
    names = ("dark",) if theme == "dark" else ("light", "dark") if themes.has_dark else ("light",)
    seen = {}
    for name in names:
        fg, bg = themes.colour(text, name, block), themes.colour(ground, name, block)
        # A see-through background takes its look from what lies under it,
        # which the source does not say.
        if fg and bg and fg.hex and bg.hex and bg.alpha == 1:
            seen[name] = (fg.hex, fg.alpha, bg.hex)
    if len(set(seen.values())) == 1 and theme != "dark":
        seen = {"": next(iter(seen.values()))}
    large = _is_large(block, themes, subject.brand.root_px)
    for name, (fg, alpha, bg) in seen.items():
        tag = " (%s theme)" % name if name and themes.has_dark else ""
        yield from _judge_pair(subject.brand, fg, alpha, bg, large, line, tag)


def _is_large(block, themes, root):
    """True or False for text whose size the rule states, None when it does not."""
    size = block.value("font-size")
    sizes = cssvalues.lengths(themes.resolve(size, "light", block) or "", root) if size else []
    if len(sizes) != 1:
        return None
    bold = re.match(r"(bold|[789]\d\d)$", block.value("font-weight") or "")
    return sizes[0][0] >= (LARGE_BOLD_PX if bold else LARGE_PX)


def _judge_pair(brand, fg, alpha, bg, large, line, tag):
    kind = brand.pairs.get((fg, bg)) or brand.pairs.get((bg, fg)) or ""
    seen = colour.blend(fg, alpha, bg) if alpha < 1 else fg
    ratio = colour.contrast(seen, bg)
    shown = "%s%s on %s is %.2f:1" % (fg, " at %d%%" % round(alpha * 100) if alpha < 1 else "", bg, ratio)
    if kind == "decorative":
        yield error("color/contrast", line, "%s, a documented decorative-only pair (colors.md Contrast Pairings): never words.%s" % (shown, tag))
    elif kind == "reading" and ratio < colour.READING:
        yield error("color/contrast", line, "%s, below the 4.5:1 reading minimum (colors.md Contrast Pairings).%s" % (shown, tag))
    elif ratio < colour.LARGE:
        yield error("color/contrast", line, "%s, below the 3.0:1 minimum for any text (colors.md Contrast Pairings).%s" % (shown, tag))
    elif ratio < colour.READING and kind != "large" and not large:
        if large is False:
            yield error("color/contrast", line, "%s, below the 4.5:1 minimum for text of this size (3.0:1 starts at 24px, or 18.66px bold).%s" % (shown, tag))
        else:
            yield warning("color/contrast", line, "%s, enough for text from 24px, or 18.66px bold, only. Smaller text needs 4.5:1.%s" % (shown, tag))
