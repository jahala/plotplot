"""layout: spacing against the scale, media queries against the breakpoints."""
import math
import re

from .. import cssvalues
from ..findings import did_you_mean, scale_neighbours, warning

_SPACING = re.compile(r"(?:scroll-)?(?:padding|margin)(?:-[a-z-]+)?|(?:row-|column-|grid-)?gap")
_WIDTH = re.compile(r"(\d+(?:\.\d+)?)(px|r?em)\b")


def check(subject):
    yield from _spacing(subject.page, subject.brand)
    yield from _breakpoints(subject.page, subject.brand)


def _spacing(page, brand):
    if not brand.spacing and not brand.spacing_unit:
        return
    for d, _ in page.declarations:
        if not _SPACING.fullmatch(d.name):
            continue
        for size, _ in cssvalues.lengths(d.value, brand.root_px):
            size = abs(size)
            if not _on_scale(size, brand):
                near = " or ".join("%spx" % cssvalues.number(s) for s in _neighbours(size, brand) if s is not None)
                yield warning("layout/spacing", page.line(d.start), "%spx is outside the spacing scale.%s"
                              % (cssvalues.number(size), did_you_mean(near)), near)


def _on_scale(size, brand):
    """A listed step, a multiple of the unit layout.md states, or a stroke's
    width, which is a hairline seam."""
    unit = brand.spacing_unit
    return size == 0 or size in brand.spacing or size in brand.strokes or bool(unit and size % unit == 0)


def _neighbours(size, brand):
    steps, unit = set(brand.spacing), brand.spacing_unit
    if unit:
        steps |= {math.floor(size / unit) * unit, math.ceil(size / unit) * unit}
    return scale_neighbours(size, steps)


def _breakpoints(page, brand):
    if not brand.breakpoints:
        return
    for block in page.blocks:
        query = block.levels[-1]
        if not query.startswith("@media"):
            continue
        for number, unit in dict.fromkeys(_WIDTH.findall(query)):
            # em and rem in a media query are the browser's 16px, whatever the page sets
            width = float(number) * (1 if unit == "px" else 16)
            if width not in brand.breakpoints:
                yield warning("layout/breakpoint", page.line(block.start), "%s%s is not a documented breakpoint (layout.md: adapt within the "
                              "brand breakpoints)." % (number, unit))
