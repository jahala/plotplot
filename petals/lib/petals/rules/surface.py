"""surface: radii, strokes, shadows and easings, and the family's garden row."""
import re

from .. import cssvalues
from ..findings import did_you_mean, error, scale_neighbours, warning
from ..page import Page

_RADIUS = re.compile(r"border(?:-[a-z]+)*-radius")
_STROKE = re.compile(r"(border|outline)(?:-(?:top|right|bottom|left|block|inline)(?:-(?:start|end))?)?(?:-width)?")
_EASING = re.compile(r"cubic-bezier\(([^()]*)\)")
_NAMED_BOUNCE = re.compile(r"bounce|elastic|ease-.*-back")
_KEYWORDS = ("none", "inherit", "initial", "unset", "revert")


def check(subject):
    page, brand = subject.page, subject.brand
    for d, block in page.declarations:
        line = page.line(d.start)
        if _RADIUS.fullmatch(d.name):
            yield from _radius(d, line, brand)
        elif _STROKE.fullmatch(d.name):
            yield from _stroke(d, line, brand)
        elif d.name == "box-shadow" or _names_a_shadow(d.name, brand):
            yield from _shadow(d, line, subject.themes, block, brand)
        yield from _motion(d, line, brand)
    yield from _garden_row(page, brand)


# ---- radius and stroke ----------------------------------------------------------------------------

def _radius(d, line, brand):
    pill = cssvalues.PILL in brand.radii
    sizes = [(cssvalues.radius_px(text, brand.root_px), text) for _, text in cssvalues.lengths(d.value, brand.root_px)]
    for size, _ in sizes:
        if size and brand.radii and size not in brand.radii:
            near = [s for s in scale_neighbours(size, [r for r in brand.radii if r != cssvalues.PILL]) if s is not None]
            hint = " or ".join("%spx" % cssvalues.number(s) for s in near)
            shown = "a pill" if size == cssvalues.PILL else "%spx" % cssvalues.number(size)
            yield warning("surface/radius", line, "%s is off the radius scale.%s" % (shown, did_you_mean(hint)), hint)
    if "infinity" in d.value and brand.radii and not pill:
        yield warning("surface/radius", line, "a pill is off the radius scale (components.md lists none).")


def _stroke(d, line, brand):
    kind = "outline" if d.name.startswith("outline") else "border"
    for size, _ in cssvalues.lengths(d.value, brand.root_px):
        yield from _judge_width(size, kind, line, brand)


def _judge_width(size, kind, line, brand):
    if size and brand.strokes and size not in brand.strokes:
        near = "%spx" % cssvalues.number(min(brand.strokes, key=lambda s: abs(s - size)))
        yield warning("surface/stroke", line, "%spx %s is off the stroke tokens.%s (components.md Border Strokes)"
                      % (cssvalues.number(size), kind, did_you_mean(near)), near)


# ---- shadow ---------------------------------------------------------------------------------------

def _names_a_shadow(name, brand):
    """A custom property under the brand's prefix that names a shadow the
    brand's tokens do not hold: judged as the box-shadow it will be."""
    return brand.owns(name) and re.match(r"--[A-Za-z0-9]+-shadow", name) is not None and name not in brand.tokens[0]


def _shadow(d, line, themes, block, brand):
    text = d.value.replace("!important", "").strip()
    if not brand.shadows or text.lower() in _KEYWORDS or text.startswith("var("):
        return
    layers = cssvalues.shadow(text, brand.root_px)
    # an inset ring with no offset and no blur is a stroke drawn without
    # moving layout: its width is judged as a stroke
    if layers and all(l.inset and l.lengths[:3] == (0, 0, 0) for l in layers):
        for layer in layers:
            yield from _judge_width(layer.lengths[3], "ring", line, brand)
        return
    theme = themes.of(block)
    if theme == "dark" and themes.brand_dark is None:
        return  # the brand's night recipes cannot be told; check.brand_warnings says so
    # a Night column means nothing in a brand without a dark theme
    recipes = [(r, cssvalues.shadow(r.value, brand.root_px), cssvalues.shadow(r.night, brand.root_px) if r.night and themes.brand_dark else None)
               for r in brand.shadows]
    documented = [shape for _, light, night in recipes for shape in (light, night) if shape]
    if layers in documented:
        if theme == "dark" and layers not in [night for _, _, night in recipes]:
            for recipe, light, night in recipes:
                if light == layers and night:
                    yield warning("surface/shadow", line, "box-shadow in the dark theme is %s light recipe. Its night recipe is %s (components.md Shadow "
                                  "Recipes, Night)." % ("%s's" % recipe.name if recipe.name else "a", recipe.night))
                    return
        return
    if layers and _black(layers) and not any(_black(shape) for shape in documented):
        yield warning("surface/shadow", line, "shadow uses pure black. Brand shadows are ink-tinted (components.md Shadow Recipes).")
    else:
        yield warning("surface/shadow", line, "box-shadow matches no shadow recipe. Use a shadow token or a recipe from components.md Shadow Recipes.")


def _black(layers):
    return any(layer.colour and layer.colour[0] == "#000000" for layer in layers)


# ---- motion ---------------------------------------------------------------------------------------

def _motion(d, line, brand):
    for m in _EASING.finditer(d.value):
        if cssvalues.canonical(m.group(0)) in brand.easings:
            continue
        numbers = [float(n) for n in re.findall(r"-?(?:\d+\.?\d*|\.\d+)", m.group(1))]
        if any(not -0.0001 <= n <= 1.0001 for n in numbers):
            yield warning("surface/motion", line, "cubic-bezier with overshoot parameters. Brand motion settles and never bounces (components.md).")
    if re.match(r"transition|animation", d.name) and _NAMED_BOUNCE.search(d.value):
        yield warning("surface/motion", line, "bounce/elastic easing. Brand motion settles and never bounces (components.md).")


# ---- the garden row -------------------------------------------------------------------------------

def _pills(page):
    """(the row's line, its pills as (name, bloom, current, line)), or None."""
    nav = next((t for t in page.live_tags if "gf-garden" in t.classes and not t.closing), None)
    if nav is None:
        return None
    end = next((t.start for t in page.live_tags if t.closing and t.name == nav.name and t.start > nav.start), len(page.text))
    pills, holder = [], None
    for tag in page.live_tags:
        if not nav.end <= tag.start < end or tag.closing:
            continue
        if "gf-dot" not in tag.classes:
            holder = tag
            continue
        m = re.compile(r"[^<]*</[\w-]+>\s*([\w-]+)").match(page.markup, tag.end)
        style = holder.get("style") or "" if holder else ""
        bloom = re.search(r"--bloom:\s*var\(\s*(--[\w-]+)", style)
        if m:
            pills.append((m.group(1), bloom.group(1) if bloom else "", bool(holder) and "is-current" in holder.classes, page.line(tag.start)))
    return page.line(nav.start), pills


def _garden_row(page, brand):
    """The reference row in components.md names the beds, in order. A page's own
    row lists exactly those, each in its own bloom, and a product page (one with
    the .gf-plot band) marks exactly one of them current."""
    found, reference = _pills(page), _pills(Page("row.html", brand.garden_row))
    if not found or not reference:
        return
    row, pills = found
    blooms = {name: bloom for name, bloom, _, _ in reference[1]}
    beds = list(blooms)
    listed = [name for name, _, _, _ in pills]
    said = " ".join(beds)
    for name, bloom, _, line in pills:
        own = blooms.get(name)
        if bloom and own and bloom != own:
            yield error("surface/garden-row", line, "the garden row gives \"%s\" the bloom of \"%s\". Each pill carries its own %s."
                        % (name, bloom.split("-", 3)[-1], own))
        if name not in beds:
            yield error("surface/garden-row", line, "the garden row lists \"%s\", which is not one of the brand's beds (components.md: %s)." % (name, said))
    missing = [b for b in beds if b not in listed]
    for name in missing:
        yield error("surface/garden-row", row, "the garden row is missing \"%s\" (components.md lists the full garden)." % name)
    if not missing and len(listed) == len(beds) and listed != beds:
        yield error("surface/garden-row", row, "the garden row is out of the brand's order (components.md: %s)." % said)
    current = sum(1 for p in pills if p[2])
    if current != 1 and any("gf-plot" in t.classes for t in page.live_tags):
        yield error("surface/garden-row", row, "a product page marks exactly one current pill in the garden row (found %d)." % current)
