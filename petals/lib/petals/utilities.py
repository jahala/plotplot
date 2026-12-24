"""Tailwind's utility classes, read as the CSS they stand for.

An arbitrary value, p-[13px], is a declaration the brand's rules can judge.
A class from Tailwind's own palette, bg-blue-500, is a colour the brand did
not choose unless one of its tokens carries that name.
"""
import re

from . import colour

_HUES = ("slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet"
         "|purple|fuchsia|pink|rose")
_COLOURED = "bg|text|border(?:-[xytrblse])?|outline|ring(?:-offset)?|fill|stroke|from|via|to|accent|caret|decoration|divide|placeholder|shadow"
_PALETTE = re.compile(r"(?:%s)-((?:%s)-(?:50|[1-9]00|950))" % (_COLOURED, _HUES))
_PLAIN = re.compile(r"(?:%s)-(white|black)" % _COLOURED)
_ARBITRARY = re.compile(r"-?([a-z][a-z-]*?)-\[([^\]]+)\]")
_LENGTHS = (
    (re.compile(r"p[xytrblse]?|scroll-p[xytrbl]?"), "padding"),
    (re.compile(r"m[xytrblse]?|scroll-m[xytrbl]?"), "margin"),
    (re.compile(r"gap(?:-[xy])?|space-[xy]"), "gap"),
    (re.compile(r"rounded(?:-[a-z]{1,2})?"), "border-radius"),
    (re.compile(r"border(?:-[xytrblse])?|divide-[xy]"), "border-width"),
    (re.compile(r"outline|ring"), "outline-width"),
    (re.compile(r"text"), "font-size"),
)
_COLOUR_PROPERTY = {"bg": "background-color", "text": "color", "shadow": "shadow-color"}


def _bare(word):
    """(the class without its variants, marks and opacity, how much was cut)."""
    depth, at = 0, 0
    for i, c in enumerate(word):
        depth += {"[": 1, "(": 1, "]": -1, ")": -1}.get(c, 0)
        if c == ":" and depth == 0:
            at = i + 1
    rest = word[at:]
    lead = len(rest) - len(rest.lstrip("!"))
    return re.sub(r"(?:/[\w.%\[\]-]+)?!?$", "", rest[lead:]), at + lead


def arbitrary(word):
    """The (property, value, offset of the value) a class sets, as a list."""
    bare, cut = _bare(word)
    m = _ARBITRARY.fullmatch(bare)
    if m:
        name, value, at = m.group(1), m.group(2).replace("_", " "), cut + m.start(2)
        value = re.sub(r"^(?:length|color):", "", value)
        if name == "shadow" and " " in value:
            return [("box-shadow", value, at)]
        if colour.parse(value):
            return [(_COLOUR_PROPERTY.get(name, name + "-color"), value, at)]
        if re.match(r"-?[\d.]", value):
            return [(prop, value, at) for pattern, prop in _LENGTHS if pattern.fullmatch(name)]
        return []
    m = _PLAIN.fullmatch(bare)
    if m:
        name = bare[:m.start(1) - 1]
        return [(_COLOUR_PROPERTY.get(name, name + "-color"), {"white": "#FFFFFF", "black": "#000000"}[m.group(1)], cut)]
    return []


def palette_name(word):
    """The palette colour a class names, blue-500 for bg-blue-500, or None."""
    m = _PALETTE.fullmatch(_bare(word)[0])
    return m.group(1) if m else None
