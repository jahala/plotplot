"""Colour: every CSS notation petals reads, and the arithmetic on colours.

One home for the maths. The check, the token deriver and the brand system all
call these functions, so they cannot disagree. Pure: text and numbers in,
values out.
"""
import math
import re
from collections import namedtuple
from functools import lru_cache

# hex is "#RRGGBB", or None when the colour lies outside sRGB. alpha is 0 to 1.
Colour = namedtuple("Colour", "hex alpha")
# clipped is True when the asked-for chroma did not fit sRGB; chroma is what is left.
Fitted = namedtuple("Fitted", "hex clipped chroma")

# WCAG AA: the least contrast for text to read, and for large text.
READING, LARGE = 4.5, 3.0
HEX = re.compile(r"#(?:[0-9A-Fa-f]{8}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{4}|[0-9A-Fa-f]{3})")
FUNCTION = re.compile(r"(?:rgba?|hsla?|oklch|oklab)\([^()]*\)", re.I)
_NUMBER = re.compile(r"[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?")

# CSS Color 4's 148 colour names, each before its hex.
_WORDS = """
aliceblue F0F8FF antiquewhite FAEBD7 aqua 00FFFF aquamarine 7FFFD4 azure F0FFFF beige F5F5DC bisque FFE4C4 black 000000
blanchedalmond FFEBCD blue 0000FF blueviolet 8A2BE2 brown A52A2A burlywood DEB887 cadetblue 5F9EA0 chartreuse 7FFF00 chocolate D2691E
coral FF7F50 cornflowerblue 6495ED cornsilk FFF8DC crimson DC143C cyan 00FFFF darkblue 00008B darkcyan 008B8B darkgoldenrod B8860B
darkgray A9A9A9 darkgreen 006400 darkgrey A9A9A9 darkkhaki BDB76B darkmagenta 8B008B darkolivegreen 556B2F darkorange FF8C00
darkorchid 9932CC darkred 8B0000 darksalmon E9967A darkseagreen 8FBC8F darkslateblue 483D8B darkslategray 2F4F4F darkslategrey 2F4F4F
darkturquoise 00CED1 darkviolet 9400D3 deeppink FF1493 deepskyblue 00BFFF dimgray 696969 dimgrey 696969 dodgerblue 1E90FF firebrick B22222
floralwhite FFFAF0 forestgreen 228B22 fuchsia FF00FF gainsboro DCDCDC ghostwhite F8F8FF gold FFD700 goldenrod DAA520 gray 808080
green 008000 greenyellow ADFF2F grey 808080 honeydew F0FFF0 hotpink FF69B4 indianred CD5C5C indigo 4B0082 ivory FFFFF0 khaki F0E68C
lavender E6E6FA lavenderblush FFF0F5 lawngreen 7CFC00 lemonchiffon FFFACD lightblue ADD8E6 lightcoral F08080 lightcyan E0FFFF
lightgoldenrodyellow FAFAD2 lightgray D3D3D3 lightgreen 90EE90 lightgrey D3D3D3 lightpink FFB6C1 lightsalmon FFA07A lightseagreen 20B2AA
lightskyblue 87CEFA lightslategray 778899 lightslategrey 778899 lightsteelblue B0C4DE lightyellow FFFFE0 lime 00FF00 limegreen 32CD32
linen FAF0E6 magenta FF00FF maroon 800000 mediumaquamarine 66CDAA mediumblue 0000CD mediumorchid BA55D3 mediumpurple 9370DB
mediumseagreen 3CB371 mediumslateblue 7B68EE mediumspringgreen 00FA9A mediumturquoise 48D1CC mediumvioletred C71585 midnightblue 191970
mintcream F5FFFA mistyrose FFE4E1 moccasin FFE4B5 navajowhite FFDEAD navy 000080 oldlace FDF5E6 olive 808000 olivedrab 6B8E23 orange FFA500
orangered FF4500 orchid DA70D6 palegoldenrod EEE8AA palegreen 98FB98 paleturquoise AFEEEE palevioletred DB7093 papayawhip FFEFD5
peachpuff FFDAB9 peru CD853F pink FFC0CB plum DDA0DD powderblue B0E0E6 purple 800080 rebeccapurple 663399 red FF0000 rosybrown BC8F8F
royalblue 4169E1 saddlebrown 8B4513 salmon FA8072 sandybrown F4A460 seagreen 2E8B57 seashell FFF5EE sienna A0522D silver C0C0C0
skyblue 87CEEB slateblue 6A5ACD slategray 708090 slategrey 708090 snow FFFAFA springgreen 00FF7F steelblue 4682B4 tan D2B48C teal 008080
thistle D8BFD8 tomato FF6347 turquoise 40E0D0 violet EE82EE wheat F5DEB3 white FFFFFF whitesmoke F5F5F5 yellow FFFF00 yellowgreen 9ACD32
""".split()
NAMED = dict(zip(_WORDS[::2], _WORDS[1::2]))


class _Unreadable(Exception):
    """An argument that is no plain number: var(), calc(), a misspelling."""


# ---- reading a colour -----------------------------------------------------------------------------

def parse(text):
    """The Colour a literal names, or None when the text is no colour literal."""
    text = text.strip()
    if HEX.fullmatch(text):
        return _from_hex(text)
    if text.lower() in NAMED:
        return _from_hex("#" + NAMED[text.lower()])
    if not FUNCTION.fullmatch(text):
        return None
    name, body = text[:-1].split("(", 1)
    read = {"rgb": _from_rgb, "hsl": _from_hsl, "oklab": _from_oklab, "oklch": _from_oklch}
    try:
        return read[name.lower().rstrip("a") if name.lower() in ("rgba", "hsla") else name.lower()](body)
    except _Unreadable:
        return None


def _from_hex(text):
    digits = text[1:].upper()
    if len(digits) <= 4:
        digits = "".join(d * 2 for d in digits)
    alpha = int(digits[6:], 16) / 255 if len(digits) == 8 else 1.0
    return Colour("#" + digits[:6], alpha)


def _channels(body, legacy):
    """The three channels of a function body and its alpha. legacy allows the
    comma syntax rgb() and hsl() still have."""
    body, alpha = body.strip(), ""
    if "," in body:
        if not legacy or "/" in body:
            raise _Unreadable
        parts = [p.strip() for p in body.split(",")]
        if len(parts) == 4:
            alpha = parts.pop()
    else:
        body, _, alpha = body.partition("/")
        parts = body.split()
    if len(parts) != 3:
        raise _Unreadable
    return parts, min(max(_number(alpha.strip(), 1), 0.0), 1.0) if alpha.strip() else 1.0


def _number(token, full):
    """A number or a percentage; full is what 100% stands for."""
    if token.lower() == "none":
        return 0.0
    if token.endswith("%") and _NUMBER.fullmatch(token[:-1]):
        return float(token[:-1]) / 100 * full
    if _NUMBER.fullmatch(token):
        return float(token)
    raise _Unreadable


def _angle(token):
    """A hue in degrees, from a bare number or deg, rad, grad or turn."""
    m = re.fullmatch(r"(.*?)(deg|grad|rad|turn)?", token.lower())
    scale = {None: 1, "deg": 1, "grad": 0.9, "rad": 180 / math.pi, "turn": 360}[m.group(2)]
    if m.group(1).endswith("%"):
        raise _Unreadable
    return _number(m.group(1), 360) * scale


def _from_rgb(body):
    parts, alpha = _channels(body, True)
    values = [_number(p, 255) for p in parts]
    if any(not 0 <= v <= 255 for v in values):
        return Colour(None, alpha)
    return Colour("#%02X%02X%02X" % tuple(int(v + 0.5) for v in values), alpha)


def _from_hsl(body):
    """CSS Color 4's hsl-to-rgb, worked in percent, where whole-number inputs
    stay exact, so a channel that lands on a half rounds up as browsers do."""
    parts, alpha = _channels(body, True)
    h, s, l = _angle(parts[0]) % 360, _number(parts[1], 100), _number(parts[2], 100)
    if not (0 <= s <= 100 and 0 <= l <= 100):
        return Colour(None, alpha)
    a = s * min(l, 100 - l) / 100
    out = []
    for n in (0, 8, 4):
        k = (n + h / 30) % 12
        out.append(int((l - a * max(-1, min(k - 3, 9 - k, 1))) * 255 / 100 + 0.5))
    return Colour("#%02X%02X%02X" % tuple(out), alpha)


def _from_oklab(body):
    parts, alpha = _channels(body, False)
    lightness = min(max(_number(parts[0], 1), 0.0), 1.0)
    lin = oklab_to_linear(lightness, _number(parts[1], 0.4), _number(parts[2], 0.4))
    return Colour(_linear_to_hex(lin) if in_gamut(lin) else None, alpha)


def _from_oklch(body):
    parts, alpha = _channels(body, False)
    lightness = min(max(_number(parts[0], 1), 0.0), 1.0)
    chroma, hue = max(_number(parts[1], 0.4), 0.0), math.radians(_angle(parts[2]))
    lin = oklab_to_linear(lightness, chroma * math.cos(hue), chroma * math.sin(hue))
    return Colour(_linear_to_hex(lin) if in_gamut(lin) else None, alpha)


# ---- contrast and distance ------------------------------------------------------------------------

def rgb(h):
    return int(h[1:3], 16), int(h[3:5], 16), int(h[5:7], 16)


def luminance(h):
    """WCAG 2.x relative luminance."""
    r, g, b = (c / 255 / 12.92 if c / 255 <= 0.03928 else ((c / 255 + 0.055) / 1.055) ** 2.4 for c in rgb(h))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    la, lb = luminance(a), luminance(b)
    return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)


def blend(top, alpha, below):
    """The opaque hex a translucent colour shows over an opaque one."""
    return "#%02X%02X%02X" % tuple(int(t * alpha + b * (1 - alpha) + 0.5) for t, b in zip(rgb(top), rgb(below)))


def nearest(h, palette):
    """The closest palette hex by RGB distance; the first one listed wins a tie."""
    here = rgb(h)
    return min(palette, key=lambda p: sum((x - y) ** 2 for x, y in zip(here, rgb(p))), default=None)


# ---- colour spaces --------------------------------------------------------------------------------

def to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def to_gamma(c):
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


def _cbrt(x):
    return math.copysign(abs(x) ** (1 / 3), x)


def linear_to_oklab(r, g, b):
    l_ = _cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    m_ = _cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    s_ = _cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return (0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
            1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
            0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_)


def oklab_to_linear(L, a, b):
    l_ = L + 0.3963377774 * a + 0.2158037573 * b
    m_ = L - 0.1055613458 * a - 0.0638541728 * b
    s_ = L - 0.0894841775 * a - 1.2914855480 * b
    l, m, s = l_ ** 3, m_ ** 3, s_ ** 3
    return (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)


def in_gamut(lin):
    return all(-1e-7 <= c <= 1 + 1e-7 for c in lin)


def _linear_to_hex(lin):
    return "#" + "".join("%02X" % min(255, max(0, math.floor(to_gamma(min(max(c, 0.0), 1.0)) * 255 + 0.5)))
                         for c in lin)


def hex_to_oklch(h):
    L, a, b = linear_to_oklab(*(to_linear(c / 255) for c in rgb(h)))
    return L, math.hypot(a, b), math.degrees(math.atan2(b, a)) % 360


def wheel_to_oklch_hue(hue):
    """The OKLCH hue of the fully saturated colour at this hue of the familiar (HSL) wheel."""
    h = (hue % 360) / 60
    x = 1 - abs(h % 2 - 1)
    r, g, b = [(1, x, 0), (x, 1, 0), (0, 1, x), (0, x, 1), (x, 0, 1), (1, 0, x)][int(h) % 6]
    _, a, bb = linear_to_oklab(to_linear(r), to_linear(g), to_linear(b))
    return math.degrees(math.atan2(bb, a)) % 360


def fit(L, C, h):
    """An OKLCH colour in sRGB, keeping its lightness and hue and as much of its
    chroma as sRGB holds. The result says whether chroma was lost."""
    L = min(max(L, 0.0), 1.0)
    a, b = math.cos(math.radians(h)), math.sin(math.radians(h))
    if in_gamut(oklab_to_linear(L, C * a, C * b)):
        return Fitted(_linear_to_hex(oklab_to_linear(L, C * a, C * b)), False, C)
    lo, hi = 0.0, C
    for _ in range(40):
        mid = (lo + hi) / 2
        if in_gamut(oklab_to_linear(L, mid * a, mid * b)):
            lo = mid
        else:
            hi = mid
    return Fitted(_linear_to_hex(oklab_to_linear(L, lo * a, lo * b)), True, lo)


def max_chroma(L, h):
    """The most chroma sRGB holds at this OKLCH lightness and hue."""
    return fit(L, 0.5, h).chroma


# ---- CIEDE2000 ------------------------------------------------------------------------------------

def _hex_to_lab(h):
    r, g, b = (to_linear(c / 255) for c in rgb(h))
    x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047
    y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b
    z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883

    def f(t):
        return t ** (1 / 3) if t > (6 / 29) ** 3 else t / (3 * (6 / 29) ** 2) + 4 / 29
    return 116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z))


def ciede2000(lab1, lab2):
    """CIEDE2000 colour difference of two CIELAB colours (Sharma, Wu and Dalal, 2005)."""
    L1, a1, b1 = lab1
    L2, a2, b2 = lab2
    cbar = (math.hypot(a1, b1) + math.hypot(a2, b2)) / 2
    g = 0.5 * (1 - math.sqrt(cbar ** 7 / (cbar ** 7 + 25 ** 7)))
    a1p, a2p = (1 + g) * a1, (1 + g) * a2
    c1p, c2p = math.hypot(a1p, b1), math.hypot(a2p, b2)
    h1p = 0.0 if a1p == 0 and b1 == 0 else math.degrees(math.atan2(b1, a1p)) % 360
    h2p = 0.0 if a2p == 0 and b2 == 0 else math.degrees(math.atan2(b2, a2p)) % 360
    dlp, dcp = L2 - L1, c2p - c1p
    if c1p * c2p == 0:
        dhp = 0.0
    else:
        dhp = h2p - h1p
        if dhp > 180:
            dhp -= 360
        elif dhp < -180:
            dhp += 360
    dHp = 2 * math.sqrt(c1p * c2p) * math.sin(math.radians(dhp / 2))
    lbarp, cbarp = (L1 + L2) / 2, (c1p + c2p) / 2
    if c1p * c2p == 0:
        hbarp = h1p + h2p
    elif abs(h1p - h2p) <= 180:
        hbarp = (h1p + h2p) / 2
    elif h1p + h2p < 360:
        hbarp = (h1p + h2p + 360) / 2
    else:
        hbarp = (h1p + h2p - 360) / 2
    t = (1 - 0.17 * math.cos(math.radians(hbarp - 30)) + 0.24 * math.cos(math.radians(2 * hbarp))
         + 0.32 * math.cos(math.radians(3 * hbarp + 6)) - 0.20 * math.cos(math.radians(4 * hbarp - 63)))
    dtheta = 30 * math.exp(-(((hbarp - 275) / 25) ** 2))
    rc = 2 * math.sqrt(cbarp ** 7 / (cbarp ** 7 + 25 ** 7))
    sl = 1 + 0.015 * (lbarp - 50) ** 2 / math.sqrt(20 + (lbarp - 50) ** 2)
    sc = 1 + 0.045 * cbarp
    sh = 1 + 0.015 * cbarp * t
    rt = -math.sin(math.radians(2 * dtheta)) * rc
    return math.sqrt((dlp / sl) ** 2 + (dcp / sc) ** 2 + (dHp / sh) ** 2 + rt * (dcp / sc) * (dHp / sh))


def delta_e(h1, h2):
    return ciede2000(_hex_to_lab(h1), _hex_to_lab(h2))


# ---- telling colours apart ------------------------------------------------------------------------

# Under this, people start to call two colours the same: docs/research/telling-colours-apart.md.
# It finds pairs to look at. A pair above it is not proven distinct.
ALIKE = 20.0

_XYZ = ((0.4124564, 0.3575761, 0.1804375), (0.2126729, 0.7151522, 0.0721750), (0.0193339, 0.1191920, 0.9503041))
_CONES = ((0.401288, 0.650173, -0.051461), (-0.250268, 1.204414, 0.045854), (-0.002079, 0.048952, 0.953127))
# CIECAM16's viewing conditions for a screen: sRGB's 64 lux, a mid-grey background, an average surround
_ADAPTING = 64 / math.pi * 0.2
_GREY = 0.2


def _times(rows, v):
    return [sum(a * b for a, b in zip(row, v)) for row in rows]


def _cam16_setting():
    k = 1 / (5 * _ADAPTING + 1)
    fl = k ** 4 * _ADAPTING + 0.1 * (1 - k ** 4) ** 2 * (5 * _ADAPTING) ** (1 / 3)
    d = 1 - math.exp((-_ADAPTING - 42) / 92) / 3.6
    return fl, [d * 100 / w + 1 - d for w in _times(_CONES, [100 * sum(row) for row in _XYZ])]


_FL, _GAIN = _cam16_setting()


def _cam16_response(xyz):
    out = []
    for gain, cone in zip(_GAIN, _times(_CONES, xyz)):
        t = (_FL * abs(gain * cone) / 100) ** 0.42
        out.append(math.copysign(400 * t / (t + 27.13), cone))
    return out


_WHITE = _cam16_response([100 * sum(row) for row in _XYZ])


@lru_cache(maxsize=4096)
def cam16_ucs(h):
    """A hex as (J', a', b') in CAM16-UCS (Li and others, 2017)."""
    r, g, b = _cam16_response([100 * v for v in _times(_XYZ, [to_linear(c / 255) for c in rgb(h)])])
    red, yellow = r - 12 * g / 11 + b / 11, (r + g - 2 * b) / 9
    hue = math.atan2(yellow, red)
    j = 100 * ((2 * r + g + b / 20) / (2 * _WHITE[0] + _WHITE[1] + _WHITE[2] / 20)) ** (0.69 * (1.48 + math.sqrt(_GREY)))
    t = 50000 / 13 * 0.725 * _GREY ** -0.2 * 0.25 * (math.cos(hue + 2) + 3.8) * math.hypot(red, yellow) / (r + g + 21 * b / 20 + 0.305)
    colourfulness = t ** 0.9 * math.sqrt(j / 100) * (1.64 - 0.29 ** _GREY) ** 0.73 * _FL ** 0.25
    size = math.log(1 + 0.0228 * colourfulness) / 0.0228
    return 1.7 * j / (1 + 0.007 * j), size * math.cos(hue), size * math.sin(hue)


def apart(h1, h2):
    """How different two colours look: their distance in CAM16-UCS."""
    return math.dist(cam16_ucs(h1), cam16_ucs(h2))
