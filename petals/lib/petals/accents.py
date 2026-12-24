"""Product accents: which ones people may take for one colour, and which
colours are still free. Pure: a Brand in, values out.

The measure finds pairs to look at. It cannot promise that two colours are
distinct: docs/research/telling-colours-apart.md.
"""
from collections import namedtuple

from . import colour

STATUS = ("error", "warning", "success", "info")
THEMES = ("light", "night")
SHOWN = 8
# What the search tries: most of the chroma sRGB holds, never the edge of it.
_LIGHTNESS = [n / 100 for n in range(36, 85, 4)]
_VIVID = 0.85

Pair = namedtuple("Pair", "products apart theme")
Free = namedtuple("Free", "hex apart nearest text ratio")


def alike(brand):
    """Every pair of accents under colour.ALIKE in either theme, the closest
    first. Products with one and the same value share it on purpose."""
    out = []
    for i, a in enumerate(brand.accents):
        for b in brand.accents[i + 1:]:
            gaps = [(colour.apart(getattr(a, t), getattr(b, t)), t) for t in THEMES if getattr(a, t) != getattr(b, t)]
            if gaps and min(gaps)[0] < colour.ALIKE:
                out.append(Pair((a.product, b.product), *min(gaps)))
    return sorted(out, key=lambda p: p.apart)


def free(brand, hues=range(0, 360, 5)):
    """The colours furthest from every accent and status colour, each unlike
    the ones listed before it. hues are degrees on the familiar wheel."""
    taken = {hx: a.product for a in brand.accents for hx in (a.light, a.night)}
    declared = {name: read.hex for name, value in brand.declared() for read in [colour.parse(value)] if read and read.hex}
    taken.update({declared[brand.token(s)]: s for s in STATUS if brand.token(s) in declared})
    grounds = {role: declared[brand.token(role)] for role in ("text", "bg", "background") if brand.token(role) in declared}
    grounds = grounds or {"black": "#000000", "white": "#FFFFFF"}
    found = []
    for wheel in hues:
        hue = colour.wheel_to_oklch_hue(wheel)
        for lightness in _LIGHTNESS:
            hx = colour.fit(lightness, _VIVID * colour.max_chroma(lightness, hue), hue).hex
            near = min(taken, key=lambda t, hx=hx: colour.apart(hx, t), default=None)
            text = max(grounds, key=lambda g, hx=hx: colour.contrast(hx, grounds[g]))
            found.append(Free(hx, colour.apart(hx, near) if near else float("inf"), taken.get(near, ""), text, colour.contrast(hx, grounds[text])))
    out = []
    for one in sorted(found, key=lambda f: -f.apart):
        if len(out) < SHOWN and one.ratio >= colour.READING and all(colour.apart(one.hex, o.hex) >= colour.ALIKE for o in out):
            out.append(one)
    return out


def text(brand, hues=range(0, 360, 5)):
    """Both lists, for a person or an agent to read."""
    pairs = alike(brand)
    limit = "closer than %d, where people start to call two colours the same" % colour.ALIKE
    out = ["%d product accents. %s" % (len(brand.accents), "%d pair(s) measure %s. Look at them:" % (len(pairs), limit) if pairs else "No two measure %s." % limit)]
    out += ["  %4.1f  %s and %s (%s)" % (p.apart, *p.products, p.theme) for p in pairs]
    out.append("Free colours, the furthest from every accent and status colour first:")
    for f in free(brand, hues):
        near = "%4.1f from %s%s, " % (f.apart, f.nearest, "" if f.apart >= colour.ALIKE else " (may look the same)") if f.nearest else ""
        out.append("  %s  %s%s on it reads %.1f:1" % (f.hex, near, f.text, f.ratio))
    return "\n".join(out + ["Look before you choose, and always show a product's mark or name with its colour."])
