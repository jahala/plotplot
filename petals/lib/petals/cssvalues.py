"""Reading single CSS values: lengths, radii, strokes, shadows and motion.

A value is a CSS value or it is None: prose in a brand table is never guessed.
"""
import math
import re
from collections import namedtuple

from . import colour, css

# One layer of a box-shadow: inset, four lengths in px, and a colour.
Layer = namedtuple("Layer", "inset lengths colour")
PILL = math.inf  # the radius of a full pill, however large the brand writes it

_NUM = r"-?(?:\d+\.?\d*|\.\d+)"
LENGTH = _NUM + r"(?:px|rem|em|vw|vh|ch|%)?"
_NAMED_TINT = re.compile(r"var\([^()]*(?:\([^()]*\)[^()]*)*\)|\bcurrentcolor\b", re.I)
_FUNCTION = re.compile(r"[\w-]+\([^()]*(?:\([^()]*\)[^()]*)*\)")
_SIZED = re.compile(r"(?<![\w.#-])(" + _NUM + r")(px|rem)\b", re.I)
_INFINITY = re.compile(r"calc\(\s*infinity\s*\*\s*1(?:px|rem)\s*\)", re.I)
EASE = re.compile(r"cubic-bezier\(\s*-?[\d.]+\s*(?:,\s*-?[\d.]+\s*){3}\)|ease|ease-in|ease-out|ease-in-out|linear")
DURATION = re.compile(r"(?:\d+\.?\d*|\.\d+)(?:ms|s)")


def number(x):
    """A number as people write it: 8, not 8.0."""
    return format(round(float(x), 4), "g")


# ---- lengths --------------------------------------------------------------------------------------

def px(text, root):
    """One length in px, or None for a unit whose size the source cannot tell."""
    m = re.fullmatch(r"(" + _NUM + r")(px|rem)?", text.strip(), re.I)
    if not m or (m.group(2) is None and float(m.group(1)) != 0):
        return None
    return round(float(m.group(1)) * (root if (m.group(2) or "").lower() == "rem" else 1), 4)


def lengths(value, root):
    """Every px or rem length written plainly in a value, as (px, as written).
    What sits inside calc(), var() or another function is not judged."""
    plain = _FUNCTION.sub(" ", value)
    return [(px(m.group(0), root), m.group(0)) for m in _SIZED.finditer(plain)]


# ---- values as a brand table states them ----------------------------------------------------------

def as_length(text):
    return text if re.fullmatch(LENGTH, text) else None


def as_size(text):
    """A type size: a length, or a clamp(), min() or max() of lengths."""
    if as_length(text):
        return text
    return css.one_line(text) if re.fullmatch(r"(?:clamp|min|max)\([^()]*\)", text) else None


def as_radius(text):
    # "999px / 50%" lists alternatives; the first one is the token's value.
    first = text.split(" / ")[0].strip()
    return first if _INFINITY.fullmatch(first) else as_length(first)


def radius_px(text, root):
    """A radius in px. calc(infinity * 1px) and anything from 999px up is a pill."""
    if _INFINITY.fullmatch(text.strip()):
        return PILL
    size = px(text, root)
    return PILL if size is not None and size >= 999 else size


def as_stroke(text):
    m = re.fullmatch(r"(" + LENGTH + r")(?:\s+(?:solid|dashed|dotted|double|none))?", text)
    return m.group(1) if m else None


def as_shadow(text):
    return css.one_line(text) if shadow(text) else None


def as_motion(text):
    """(value, DTCG type) or None."""
    if EASE.fullmatch(text):
        return text, "cubicBezier"
    return (text, "duration") if DURATION.fullmatch(text) else None


# ---- shadows --------------------------------------------------------------------------------------

def shadow(text, root=16):
    """The layers of a box-shadow, or None when it is not one written out in
    full. Two spellings of one shadow give equal layers. A tint given by name,
    var(--x), stays that name."""
    layers = []
    for part in css.split_list(text.replace("!important", "")):
        found = [m for m in (_NAMED_TINT.search(part), colour.FUNCTION.search(part), colour.HEX.search(part)) if m]
        named = found and _NAMED_TINT.fullmatch(found[0].group(0))
        tint = colour.Colour(css.one_line(found[0].group(0)), 1.0) if named else colour.parse(found[0].group(0)) if found else None
        if found and tint is None:
            return None
        rest = part.replace(found[0].group(0), " ") if found else part
        words = rest.split()
        inset = "inset" in words
        sizes = [_shadow_length(w, root) for w in words if w != "inset"]
        if not 2 <= len(sizes) <= 4 or None in sizes:
            return None
        layers.append(Layer(inset, tuple(sizes + [0.0] * (4 - len(sizes))),
                            (tint.hex, round(tint.alpha, 3)) if tint else None))
    return tuple(layers) or None


def _shadow_length(word, root):
    m = re.fullmatch(r"(" + _NUM + r")em", word)
    return float(m.group(1)) * root if m else px(word, root)


# ---- comparing two spellings of one value ---------------------------------------------------------

def canonical(value, kind=None):
    """A form that ignores spacing, quoting, hex case and units that mean the
    same thing (0.8s and 800ms). Accepts the lists a DTCG file may hold."""
    if isinstance(value, list):
        if kind == "cubicBezier":
            return "cubic-bezier(" + ",".join(number(x) for x in value) + ")"
        return ",".join(str(x).strip().strip("'\"") for x in value).lower()
    text = css.one_line(str(value))
    m = re.fullmatch(r"(\d*\.?\d+)(ms|s)", text)
    if m:
        return number(float(m.group(1)) * (1 if m.group(2) == "ms" else 1000)) + "ms"
    m = re.fullmatch(r"cubic-bezier\(([^()]*)\)", text)
    if m:
        return "cubic-bezier(" + ",".join(number(x) for x in m.group(1).split(",")) + ")"
    read = colour.parse(text)
    if read and read.hex:
        return "%s@%s" % (read.hex, number(round(read.alpha, 3)))
    layers = shadow(text)
    if layers:
        return repr(layers)
    return re.sub(r"\s*([,()/])\s*", r"\1", text).replace('"', "").replace("'", "").lower()
