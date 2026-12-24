"""Inventing a brand: one direction request becomes a full design system.

When a project has no brand, the agent drafts three short directions from the owner's brief
(docs/plans/2026-11-11-invent-a-brand.md). This script does the arithmetic for one of them, once
and exactly: every colour role in a light and a dark theme, the contrast pairs the brand will
document, and the type, spacing, radius and motion scales. There are no preset palettes or
themes: every value comes from the request and the rules below.

  petals system <request.json>   print the system as JSON on stdout

The request is one JSON object, every field required:
  name       lowercase letters and digits, starting with a letter; the token prefix is --<name>-
  key        {"hex": "#RRGGBB", "hold": "exact" | "bounded" | "flexible", "within": <distance>}
             the owner's colour; "within" (a CIEDE2000 distance) is given for a bounded hold only.
             Or {"hue": <0 to 360>} when the owner gave no colour: the hue of the familiar colour
             wheel (HSL), 0 red, 120 green, 240 blue
  loudness   quiet | balanced | loud     how saturated the palette is, and how far the type steps
  neutrals   warm | neutral | cool       the tint of the greys
  contrast   standard | high             the floors below
  shape      sharp | soft | round        the radius scale
  density    compact | roomy             the spacing unit, line heights and motion durations
  faces      {"heading": <family>, "body": <family>, "code": <family>}: open-licensed families
             from data/fonts.tsv, so every weight the system asks for exists
A bad request exits 2 with one line naming the field and why. A request whose rules cannot all
hold (a role no shade of which reaches its floor) exits 1 naming the role.

The rules the arithmetic holds:
  contrast   WCAG 2.x, from colour.py, which the check uses too. Floors by class:
               standard  reading 4.5:1, large 3:1
               high      reading 7:1, large 4.5:1
             Text, soft text, words in the primary colour and the status colours are reading
             pairs on bg and surface; the accent is a large pair, for type from 24px and for marks; text on a primary fill
             (on-primary) is reading: bg or text when one reaches the floor, else a shade pushed
             toward white or black. On a seed that keeps its value no colour may reach 7:1; then
             the pair is large, which white or black always reaches. A primary that cannot
             carry words is decorative on bg, or large when it reaches that floor.
  the seed   exact: the seed is the primary in both themes, never changed. When it cannot be
             words on bg or surface, it keeps its role for fills and marks, and words in the
             primary colour take a derived shade, primary-text, in both themes (where the seed
             passes, primary-text is the seed). bounded: the primary moves along its lightness
             no further than "within" from the seed; when that cannot reach the floor it stays
             the seed and takes primary-text as an exact seed does. flexible: the seed is where
             the lightness walk starts.
  apart      primary, accent and the four status colours should look different in both themes. Each
             is placed ALIKE from the ones before it (colour.py; the measure and the limit come from
             the owner's verdicts in docs/research/telling-colours-apart.md), or as far as it goes.
             A pair that ends up closer is listed under "look": people may take the two for one
             colour, so look at it, and always give a status an icon or a word too. A status colour
             starts at the hue its meaning carries (error red, warning amber, success green, info
             blue) and turns no more than 12 degrees from it, or moves up to 0.08 further from the
             background in lightness: larger moves got more pairs past ALIKE, but turned error peach
             and info purple. The receipt says how far. The accent starts opposite the primary and
             turns up to 60 degrees.
  determinism  the same request prints the same bytes: no clock, no randomness, a fixed walk.

How a colour is found: OKLCH (a perceptual lightness, chroma, hue space) gives each role a start;
the walk changes only the lightness, in steps of 0.002, toward the dark end in the light theme and
the light end in the dark theme, keeping the hue and as much chroma as sRGB allows, and takes the
first hex that meets every floor. Every check runs on the final six-digit hex. A colour whose
chroma did not fit sRGB says so in the receipt.

The scales: type steps from a 16px body by a ratio (quiet 1.2, balanced 1.25, loud 1.333), with
line heights by density; spacing is multiples of 4px (compact on a 4px unit, roomy on 8px), as
the check's spacing rule wants; the radius scale by shape; motion durations by density, with one
easing that settles and never overshoots. Headings take the weight nearest to 500, 600 or 700
(quiet, balanced, loud) that their face ships; body text takes 400, and 600 for emphasis. Shadows
are tinted with the text colour by day and with the background by night.

The output: name, prefix, the request, floors, look, light and dark palettes (the roles
colors.md names, plus on-primary and, when needed, primary-text), pairs as
{fg, bg, theme, class, ratio} with role names, the type, space, radius, stroke, shadow, layout
and motion scales, the faces with the weights to load, and a receipt of every seed, hold and value
a rule moved, with why.
"""
import json
import math
import re
from collections import namedtuple

from .colour import ALIKE, apart, contrast, delta_e, fit, hex_to_oklch, luminance, rgb, wheel_to_oklch_hue

FLOORS = {"standard": {"reading": 4.5, "large": 3.0}, "high": {"reading": 7.0, "large": 4.5}}
ROUNDING = 0.005  # the chroma a six-digit hex may lose without it being a loss
STEP = 0.002  # one step of the lightness walk, in OKLCH lightness

FIELDS = ["name", "key", "loudness", "neutrals", "contrast", "shape", "density", "faces"]
CHOICES = {
    "loudness": ["quiet", "balanced", "loud"],
    "neutrals": ["warm", "neutral", "cool"],
    "contrast": ["standard", "high"],
    "shape": ["sharp", "soft", "round"],
    "density": ["compact", "roomy"],
}
THEMES = ("light", "dark")
# the walk's direction: away from the background
AWAY = {"light": -1, "dark": 1}

# Where each role's lightness walk starts, in OKLCH lightness, and the chroma of the neutral tint.
NEUTRAL_START = {
    "light": {"bg": 0.985, "surface": 0.955, "border": 0.87, "text": 0.25, "text-soft": 0.50},
    "dark": {"bg": 0.18, "surface": 0.225, "border": 0.35, "text": 0.94, "text-soft": 0.76},
}
NEUTRAL_CHROMA = {"bg": 0.008, "surface": 0.010, "border": 0.014, "text": 0.014, "text-soft": 0.018}
# The temperature of the greys, as a wheel hue: warm leans orange, cool leans blue.
NEUTRAL_HUE = {"warm": 35, "cool": 220}
COLOUR_START = {"light": 0.55, "dark": 0.74}
# OKLCH chroma by loudness, for a primary from a hue, the accent and the status colours.
CHROMA = {"quiet": 0.07, "balanced": 0.12, "loud": 0.17}
STATUS_CHROMA = {"quiet": 0.09, "balanced": 0.13, "loud": 0.16}
# The hue each status meaning carries, on the familiar wheel.
STATUS_HUE = {"error": 0, "warning": 40, "success": 130, "info": 210}
STATUS = ["error", "warning", "success", "info"]
STATUS_TURN = 12  # how far a status hue may turn from its meaning, in OKLCH degrees
ACCENT_TURN = 180  # the accent sits opposite the primary on the wheel

TYPE_RATIO = {"quiet": 1.2, "balanced": 1.25, "loud": 1.333}
RADIUS = {"sharp": [0, 2, 4, 6], "soft": [2, 4, 8, 12], "round": [4, 8, 16, 24]}

FACES = ("heading", "body", "code")
HEADING_WEIGHT = {"quiet": 500, "balanced": 600, "loud": 700}
FALLBACK = {"Serif": "Georgia, serif", "Monospace": "ui-monospace, monospace"}

# One family of data/fonts.tsv; upright and italic are weights cells, "100..900" or "400,700".
Family = namedtuple("Family", "name category upright italic")


class RequestError(Exception):
    """The request breaks the interface; the message names the field."""

    def __init__(self, field, why):
        super().__init__("%s: %s" % (field, why))


class RuleError(Exception):
    """The rules cannot all hold for this request."""


# ---- the walk -------------------------------------------------------------------------------------

def walk(start, theme, ok, limit=None, extra=0):
    """Walk an OKLCH colour's lightness away from the theme's background, from its own value, and
    return the first hex for which ok(hex) holds, then `extra` steps further while ok still holds.
    limit(hex) false stops the walk. None when no lightness passes."""
    L0, C, h = start
    d = AWAY[theme]
    steps = int(math.ceil((L0 if d < 0 else 1 - L0) / STEP))
    for i in range(steps + 1):
        hx = _hex(L0 + d * i * STEP, C, h)
        if limit is not None and not limit(hx):
            return None
        if ok(hx):
            if extra:
                j = i + extra
                further = _hex(L0 + d * j * STEP, C, h)
                while not ok(further) and j < steps:
                    j += 1
                    further = _hex(L0 + d * j * STEP, C, h)
                return further if ok(further) else hx
            return hx
    return None


def _hex(L, C, h):
    return fit(L, C, h).hex


def floor_ok(floor, *bgs):
    return lambda hx: all(contrast(hx, b) >= floor for b in bgs)


def _clear(cand, pal, others):
    """How far a candidate, one hex for each theme, stays from the nearest of
    these roles. 0 when a theme has no candidate."""
    return min(apart(cand[t], pal[t][o]) if cand[t] else 0 for t in THEMES for o in others)


def fmt(r):
    return "%.2f:1" % r


# ---- the request ----------------------------------------------------------------------------------

def is_number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)


def families(table):
    """data/fonts.tsv as {lowercase name: Family}."""
    rows = [line.split("\t") for line in table.split("\n") if line and not line.startswith("#")]
    return {row[0].lower(): Family(*row) for row in rows}


def ships(cell, want):
    """The weight nearest to this one that a weights cell holds, or None."""
    if ".." in cell:
        low, high = cell.split("..")
        return min(max(want, int(low)), int(high))
    return min((int(w) for w in cell.split(",") if w), key=lambda w: (abs(w - want), w), default=None)


def parse_request(text, known):
    """The request, checked. known is what families() returns."""
    try:
        req = json.loads(text)
    except ValueError as exc:
        raise RequestError("request", "not valid JSON (%s)" % exc) from exc
    if not isinstance(req, dict):
        raise RequestError("request", "must be a JSON object")
    for k in req:
        if k not in FIELDS:
            raise RequestError(k, "not a field of a direction request (fields: %s)" % ", ".join(FIELDS))
    for k in FIELDS:
        if k not in req:
            raise RequestError(k, "missing")
    name = req["name"]
    if not isinstance(name, str) or not re.fullmatch(r"[a-z][a-z0-9]*", name):
        raise RequestError("name", "must be lowercase letters and digits, starting with a letter")
    for k, allowed in CHOICES.items():
        if req[k] not in allowed:
            raise RequestError(k, "must be %s or %s (got %s)" % (", ".join(allowed[:-1]), allowed[-1], json.dumps(req[k])))
    key = req["key"]
    if not isinstance(key, dict):
        raise RequestError("key", "must be an object: {\"hex\", \"hold\"} or {\"hue\"}")
    if "hue" in key and "hex" in key:
        raise RequestError("key", "gives both a hue and a hex; give one")
    if "hue" in key:
        extra = sorted(set(key) - {"hue"})
        if extra:
            raise RequestError("key." + extra[0], "a hue key carries only the hue")
        if not is_number(key["hue"]) or not 0 <= key["hue"] <= 360:
            raise RequestError("key.hue", "must be a number from 0 to 360")
        out_key = {"hue": key["hue"]}
    elif "hex" in key:
        extra = sorted(set(key) - {"hex", "hold", "within"})
        if extra:
            raise RequestError("key." + extra[0], "not a field of a hex key (hex, hold, within)")
        if not isinstance(key["hex"], str) or not re.fullmatch(r"#[0-9A-Fa-f]{6}", key["hex"]):
            raise RequestError("key.hex", "must be a six-digit hex such as #2F6B4F")
        hold = key.get("hold")
        if hold not in ("exact", "bounded", "flexible"):
            raise RequestError("key.hold", "must be exact, bounded or flexible (got %s)" % json.dumps(hold))
        if hold == "bounded":
            if "within" not in key:
                raise RequestError("key.within", "a bounded hold needs the CIEDE2000 distance the seed may move")
            if not is_number(key["within"]) or key["within"] <= 0:
                raise RequestError("key.within", "must be a positive number (a CIEDE2000 distance)")
        elif "within" in key:
            raise RequestError("key.within", "applies to a bounded hold only")
        out_key = {"hex": key["hex"].upper(), "hold": hold}
        if hold == "bounded":
            out_key["within"] = key["within"]
    else:
        raise RequestError("key", "needs a hex and a hold, or a hue")
    out = {"name": name, "key": out_key}
    for k in FIELDS[2:-1]:
        out[k] = req[k]
    faces = req["faces"]
    if not isinstance(faces, dict) or set(faces) != set(FACES):
        raise RequestError("faces", "must name a family for each of heading, body and code")
    for role in FACES:
        if not isinstance(faces[role], str) or faces[role].lower() not in known:
            raise RequestError("faces." + role, "%s is no open-licensed family petals knows (data/fonts.tsv)" % json.dumps(faces[role]))
        if known[faces[role].lower()].upright == "":
            raise RequestError("faces." + role, "%s ships no upright style" % faces[role])
    out["faces"] = {role: known[faces[role].lower()]._asdict() for role in FACES}
    return out


# ---- the system -----------------------------------------------------------------------------------

def build(req):
    floors = FLOORS[req["contrast"]]
    reading, large = floors["reading"], floors["large"]
    receipt = []
    pal = {t: {} for t in THEMES}

    def note(role, theme, frm, to, why, chroma=0.0):
        """chroma is what was asked for; the receipt says when sRGB holds less."""
        held = hex_to_oklch(to)[1]
        if chroma - held > ROUNDING:
            why += "; sRGB holds %.3f of the %.3f chroma asked for at this lightness" % (held, chroma)
        receipt.append({"role": role, "theme": theme, "from": frm, "to": to, "why": why})

    # neutrals: bg, surface and border sit where they start; text and soft text walk to the floor
    tint = req["neutrals"]
    nhue = wheel_to_oklch_hue(NEUTRAL_HUE[tint]) if tint in NEUTRAL_HUE else 0.0
    for t in THEMES:
        for role in ("bg", "surface", "border"):
            pal[t][role] = _hex(NEUTRAL_START[t][role], NEUTRAL_CHROMA[role] if tint in NEUTRAL_HUE else 0.0, nhue)
        for role in ("text", "text-soft"):
            start = (NEUTRAL_START[t][role], NEUTRAL_CHROMA[role] if tint in NEUTRAL_HUE else 0.0, nhue)
            first = _hex(*start)
            hx = walk(start, t, floor_ok(reading, pal[t]["bg"], pal[t]["surface"]))
            if hx is None:
                raise RuleError("%s cannot reach %s:1 on the %s background" % (role, reading, t))
            pal[t][role] = hx
            if hx != first:
                note(role, t, first, hx, "%s to reach the %s:1 reading floor on bg and surface (now %s on bg)"
                     % ("darkened" if t == "light" else "lightened", reading, fmt(contrast(hx, pal[t]["bg"]))))

    # the primary
    key = req["key"]
    words = {t: floor_ok(reading, pal[t]["bg"], pal[t]["surface"]) for t in THEMES}
    needs_text = False
    if "hue" in key:
        ph = wheel_to_oklch_hue(key["hue"])
        for t in THEMES:
            start = (COLOUR_START[t], CHROMA[req["loudness"]], ph)
            first = _hex(*start)
            hx = walk(start, t, words[t])
            if hx is None:
                raise RuleError("the primary cannot reach %s:1 on the %s background" % (reading, t))
            pal[t]["primary"] = hx
            note("primary", t, first, hx, "from wheel hue %s at %s chroma; %s to reach the %s:1 reading floor on bg and surface (now %s on bg)"
                 % (key["hue"], req["loudness"], "darkened" if t == "light" else "lightened", reading, fmt(contrast(hx, pal[t]["bg"])))
                 if hx != first else "from wheel hue %s at %s chroma; meets the %s:1 reading floor where it starts" % (key["hue"], req["loudness"], reading),
                 CHROMA[req["loudness"]])
    else:
        seed, hold = key["hex"], key["hold"]
        sl = hex_to_oklch(seed)
        ph = sl[2]
        for t in THEMES:
            if words[t](seed):
                pal[t]["primary"] = seed
                note("primary", t, seed, seed, "seed held %s; it meets the %s:1 reading floor on bg and surface as it is (%s on bg)"
                     % (hold, reading, fmt(contrast(seed, pal[t]["bg"]))))
                continue
            hx = None
            if hold == "flexible":
                hx = walk(sl, t, words[t])
            elif hold == "bounded":
                hx = walk(sl, t, words[t], limit=lambda c: delta_e(c, seed) <= key["within"])
            if hx is not None:
                pal[t]["primary"] = hx
                note("primary", t, seed, hx, "seed held %s%s; %s from %s to %s to reach the %s:1 reading floor on bg and surface (now %s on bg, %.2f from the seed)"
                     % (hold, " within %s" % key["within"] if hold == "bounded" else "",
                        "darkened" if t == "light" else "lightened", seed, hx, reading, fmt(contrast(hx, pal[t]["bg"])), delta_e(hx, seed)), sl[1])
            else:
                pal[t]["primary"] = seed
                needs_text = True
                note("primary", t, seed, seed, "seed held %s%s; at %s on bg it cannot carry words%s, so it keeps its role for fills and marks"
                     % (hold, " within %s" % key["within"] if hold == "bounded" else "", fmt(contrast(seed, pal[t]["bg"])),
                        " within the bound" if hold == "bounded" else ""))
        if needs_text:
            for t in THEMES:
                p = pal[t]["primary"]
                if words[t](p):
                    pal[t]["primary-text"] = p
                    note("primary-text", t, p, p, "words in the primary colour use the primary itself in this theme (%s on bg)" % fmt(contrast(p, pal[t]["bg"])))
                else:
                    hx = walk(hex_to_oklch(p), t, words[t])
                    if hx is None:
                        raise RuleError("no shade of the primary reaches %s:1 on the %s background" % (reading, t))
                    pal[t]["primary-text"] = hx
                    note("primary-text", t, p, hx, "words in the primary colour take this shade of the seed, %s to reach the %s:1 reading floor on bg and surface (now %s on bg)"
                         % ("darkened" if t == "light" else "lightened", reading, fmt(contrast(hx, pal[t]["bg"]))))

    # on-primary: the text on a primary fill
    on_class = {}
    for t in THEMES:
        p = pal[t]["primary"]
        best = max((pal[t]["bg"], pal[t]["text"]), key=lambda c: contrast(c, p))
        if contrast(best, p) >= reading:
            name = "bg" if best == pal[t]["bg"] else "text"
            pal[t]["on-primary"] = best
            on_class[t] = "reading"
            note("on-primary", t, None, best, "text on a primary fill takes %s, %s on the primary" % (name, fmt(contrast(best, p))))
            continue
        # neither neutral reaches the floor: walk each, the better first, further from the
        # primary, toward white or black ("dark" walks toward white, "light" toward black)
        found = None
        for c in sorted((pal[t]["bg"], pal[t]["text"]), key=lambda c: -contrast(c, p)):
            found = walk(hex_to_oklch(c), "dark" if luminance(c) > luminance(p) else "light", lambda x, p=p: contrast(x, p) >= reading)
            if found is not None:
                pal[t]["on-primary"] = found
                on_class[t] = "reading"
                note("on-primary", t, c, found, "text on a primary fill: no neutral reaches %s:1 on the primary, so this shade is pushed to %s"
                     % (reading, fmt(contrast(found, p))))
                break
        if found is not None:
            continue
        hx = max(("#FFFFFF", "#000000"), key=lambda c: contrast(c, p))
        if contrast(hx, p) < large:
            raise RuleError("no text colour reaches %s:1 on the primary %s" % (large, p))
        pal[t]["on-primary"] = hx
        on_class[t] = "large"
        note("on-primary", t, None, hx, "text on a primary fill: no colour reaches the %s:1 reading floor on the primary; %s reaches %s, so a primary fill carries large and large type only"
             % (reading, hx, fmt(contrast(hx, p))))

    family = ["primary"] + (["primary-text"] if "primary-text" in pal["light"] else [])

    # the accent: opposite the primary, walked to the large floor, turned until it stands apart
    achroma = CHROMA[req["loudness"]]
    tried = []
    for turn in [ACCENT_TURN + d for d in (0, 15, -15, 30, -30, 45, -45, 60, -60)]:
        cand = {}
        for t in THEMES:
            cand[t] = walk((COLOUR_START[t], achroma, (ph + turn) % 360), t, floor_ok(large, pal[t]["bg"], pal[t]["surface"]))
        tried.append((_clear(cand, pal, family), cand, turn))
        if tried[-1][0] >= ALIKE:
            break
    clear, cand, turn = max(tried, key=lambda x: x[0])
    if not clear:
        raise RuleError("no accent reaches %s:1 in both themes" % large)
    for t in THEMES:
        pal[t]["accent"] = cand[t]
        note("accent", t, None, cand[t], "%s degrees round from the primary at %s chroma; meets the %s:1 large floor on bg and surface (%s on bg, %.2f from the primary)"
             % (turn, req["loudness"], large, fmt(contrast(cand[t], pal[t]["bg"])), apart(cand[t], pal[t]["primary"])), achroma)

    # status colours: the hue of their meaning, turned or stepped a little to stand clear of the others
    schroma = STATUS_CHROMA[req["loudness"]]
    turns = [0]
    for d in range(6, STATUS_TURN + 1, 6):
        turns += [d, -d]
    tries = sorted(((abs(tn) / 6 + ex / 20, i, tn, ex) for i, tn in enumerate(turns) for ex in (0, 20, 40)))
    for s in STATUS:
        anchor = wheel_to_oklch_hue(STATUS_HUE[s])
        others = family + ["accent"] + [x for x in STATUS if x in pal["light"]]
        tried = []
        for _, _, tn, ex in tries:
            cand = {}
            for t in THEMES:
                cand[t] = walk((COLOUR_START[t], schroma, (anchor + tn) % 360), t, words[t], extra=ex)
            tried.append((_clear(cand, pal, others), cand, tn, ex))
            if tried[-1][0] >= ALIKE:
                break
        clear, cand, tn, ex = max(tried, key=lambda x: x[0])
        if not clear:
            raise RuleError("no shade of %s reaches %s:1 in both themes" % (s, reading))
        for t in THEMES:
            pal[t][s] = cand[t]
            near = min(others, key=lambda o: apart(cand[t], pal[t][o]))
            how = "at the hue of its meaning" if tn == 0 else "turned %+d degrees from the hue of its meaning" % tn
            if ex:
                how += ", %.2f further from the background in lightness" % (ex * STEP)
            note(s, t, None, cand[t], "%s; meets the %s:1 reading floor on bg and surface (%s on bg); nearest role %s at %.2f"
                 % (how, reading, fmt(contrast(cand[t], pal[t]["bg"])), near, apart(cand[t], pal[t][near])), schroma)

    # what the numbers cannot settle: two of these a person may take for one colour
    roles = family + ["accent"] + STATUS
    look = [{"theme": t, "roles": [a, b], "apart": round(apart(pal[t][a], pal[t][b]), 1)} for t in THEMES
            for i, a in enumerate(roles) for b in roles[i + 1:] if {a, b} != {"primary", "primary-text"} and apart(pal[t][a], pal[t][b]) < ALIKE]

    # the documented pairs
    pairs = []

    def pair(t, fg, bg, cls):
        pairs.append({"fg": fg, "bg": bg, "theme": t, "class": cls, "ratio": float("%.2f" % contrast(pal[t][fg], pal[t][bg]))})

    for t in THEMES:
        for fg in ("text", "text-soft"):
            for bg in ("bg", "surface"):
                pair(t, fg, bg, "reading")
        for bg in ("bg", "surface"):
            r = min(contrast(pal[t]["primary"], pal[t][x]) for x in ("bg", "surface"))
            pair(t, "primary", bg, "reading" if r >= reading else "large" if r >= large else "decorative")
        if "primary-text" in pal[t]:
            for bg in ("bg", "surface"):
                pair(t, "primary-text", bg, "reading")
        pair(t, "on-primary", "primary", on_class[t])
        for bg in ("bg", "surface"):
            pair(t, "accent", bg, "large")
        for s in ("error", "success", "warning", "info"):
            for bg in ("bg", "surface"):
                pair(t, s, bg, "reading")
    seen = {}
    for p in pairs:
        k = (pal[p["theme"]][p["fg"]], pal[p["theme"]][p["bg"]])
        if seen.setdefault(k, p["class"]) != p["class"]:
            raise RuleError("%s on %s would be documented as both %s and %s" % (k[0], k[1], seen[k], p["class"]))

    order = ["primary", "primary-text", "on-primary", "accent", "text", "text-soft", "bg", "surface", "border",
             "error", "success", "warning", "info"]
    palettes = {t: {r: pal[t][r] for r in order if r in pal[t]} for t in THEMES}

    # the faces: only weights each family ships
    faces = {}
    for role in FACES:
        family = Family(**req["faces"][role])
        wanted = {"heading": [HEADING_WEIGHT[req["loudness"]]], "body": [400, 600], "code": [400]}[role]
        faces[role] = {"family": family.name, "weights": sorted({ships(family.upright, w) for w in wanted}),
                       "italic": role == "body" and ships(family.italic, 400) == 400,
                       "fallback": FALLBACK.get(family.category, "system-ui, sans-serif")}

    # the scales
    ratio_t = TYPE_RATIO[req["loudness"]]
    compact = req["density"] == "compact"
    body_line = 1.45 if compact else 1.6
    head_line = 1.15 if compact else 1.2
    levels = [("h1", 4, head_line - 0.05), ("h2", 3, head_line), ("h3", 2, head_line),
              ("body", 0, body_line), ("small", -0.5, body_line - 0.05), ("caption", -1, body_line - 0.1)]
    type_scale = {"base": "16px", "ratio": ratio_t,
                  "levels": [{"level": lv, "size": "%dpx" % math.floor(16 * ratio_t ** e + 0.5), "line": round(ln, 2)}
                             for lv, e, ln in levels]}
    unit = 4 if compact else 8
    steps = [1, 2, 3, 4, 6, 8, 12, 16] if compact else [0.5, 1, 2, 3, 4, 6, 8, 12]
    names = ["2xs", "xs", "sm", "md", "lg", "xl", "2xl", "3xl"]
    space = {"unit": "%dpx" % unit, "scale": {n: "%dpx" % int(unit * s) for n, s in zip(names, steps)}}
    radius = {"radius-%s" % n: "%dpx" % v for n, v in zip(("xs", "sm", "md", "lg"), RADIUS[req["shape"]])}
    radius["radius-full"] = "999px"
    motion = {"ease": "cubic-bezier(0.2, 0, 0, 1)",
              "dur-micro": "0.1s" if compact else "0.15s",
              "dur-entrance": "0.2s" if compact else "0.3s",
              "stagger-step": "0.03s" if compact else "0.05s"}

    shadow = {}
    for t, ink, strength in (("light", pal["light"]["text"], (0.08, 0.12, 0.16)), ("dark", _hex(0.13, 0.02, hex_to_oklch(pal["dark"]["bg"])[2]), (0.4, 0.5, 0.6))):
        shadow[t] = {n: "%s rgba(%d, %d, %d, %s)" % (box, *rgb(ink), a)
                     for n, box, a in zip(("shadow-rest", "shadow-lift", "shadow-float"), ("0 1px 2px", "0 4px 16px", "0 12px 32px"), strength)}

    seeds = [{"role": "seed", "theme": None, "from": key["hex"], "to": key["hex"],
              "why": "the owner's colour, hold %s%s" % (key["hold"], " within %s" % key["within"] if key["hold"] == "bounded" else "")}] \
        if "hex" in key else [{"role": "seed", "theme": None, "from": None, "to": None,
                               "why": "no colour given; the primary comes from wheel hue %s" % key["hue"]}]
    return {
        "name": req["name"],
        "prefix": "--%s-" % req["name"],
        "request": req,
        "floors": floors,
        "look": look,
        "light": palettes["light"],
        "dark": palettes["dark"],
        "pairs": pairs,
        "type": type_scale,
        "space": space,
        "radius": radius,
        "stroke": {"stroke-hairline": "1px", "stroke-emphasis": "2px", "stroke-rule": "3px"},
        "shadow": shadow,
        "layout": {"container": "1120px" if compact else "1200px", "gutter": "16px" if compact else "24px", "measure": "65ch",
                   "breakpoints": {"narrow": "640px", "wide": "1024px"}},
        "motion": motion,
        "faces": faces,
        "receipt": seeds + receipt,
    }
