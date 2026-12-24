"""Writing an invented brand: the brand forms in templates/, filled from a
system (new_brand.py) and the owner's brief. Pure: texts in, {path: text} out.

fill() is the one rule for every form:
  - a line whose value petals chose ends in a "generated" mark; the owner
    replaces the value and deletes the mark. The owner's own words and seed
    carry none
  - a value nobody gave becomes "undecided", and a row or list item that is
    only that goes away
  - a placeholder numbered _1 repeats its line for each item of a list
  - a section the form calls optional goes away unless every blank in it is filled
The guidance comments are for whoever extracts a brand, so they stay behind.
"""
import json
import re

from . import colour, markdown
from .new_brand import RequestError

FORMS = ("DESIGN.md", "colors.md", "components.md", "identity.md", "layout.md", "typography.md", "voice.md")
UNDECIDED = "undecided"
MARK = "\0"  # becomes the comment once the form's own comments are gone
CSS_MARK = " /* generated */"
WEIGHTS = {300: "Light", 400: "Regular", 500: "Medium", 600: "SemiBold", 700: "Bold"}
BRIEF = {"job": str, "audience": str, "industry": str, "tagline": str, "website": str, "story": str, "tone": list, "avoid": list}

_BLANK = re.compile(r"\{\{([A-Z0-9_]+)\}\}")
_NUMBER = re.compile(r"_(\d+)$")
_OPTIONAL = re.compile(r"^## [^\n]*\n\s*<!-- Optional.*?(?=^## |\Z)", re.M | re.S)
_INTRO = "<!-- petals wrote this brand; receipt.md says from what. A line marked generated is a choice petals made: put your own value in its place and delete the mark. -->"


def parse_brief(text):
    """The owner's answers. Every field may be left out."""
    try:
        brief = json.loads(text)
    except ValueError as why:
        raise RequestError("brief", "not valid JSON (%s)" % why) from why
    if not isinstance(brief, dict):
        raise RequestError("brief", "must be a JSON object")
    for key, value in brief.items():
        if key not in BRIEF:
            raise RequestError("brief." + key, "not a field of a brief (fields: %s)" % ", ".join(BRIEF))
        if not isinstance(value, BRIEF[key]) or not value:
            raise RequestError("brief." + key, "must be %s that is not empty; leave it out when nobody decided it" % ("a list" if BRIEF[key] is list else "text"))
    if any(not isinstance(t, str) for t in brief.get("tone", [])):
        raise RequestError("brief.tone", "must be a list of words")
    if any(not isinstance(a, dict) or set(a) != {"term", "reason", "use_instead"} for a in brief.get("avoid", [])):
        raise RequestError("brief.avoid", "must be a list of {term, reason, use_instead}")
    return brief


def write(system, brief, forms):
    """{path: text} of the whole brand but its tokens, which derive from it."""
    chosen = _values(system)
    owned = _owned(system, brief, chosen)
    out = {name: fill(_prepared(name, forms[name], system), chosen, owned) for name in FORMS}
    out["receipt.md"] = _receipt(system, brief)
    return out


# ---- filling a form -------------------------------------------------------------------------------

def fill(form, chosen, owned):
    """The form with its blanks filled. chosen is what petals decided, owned
    what the owner did; a value is a text, or a list for a repeating line."""
    known = dict(chosen, **owned)
    form = _OPTIONAL.sub(lambda m: m.group(0) if all(_name(b, known)[0] in known for b in _BLANK.findall(m.group(0))) else "", form)
    out, fenced = [], False
    for line in markdown.content(form).split("\n"):
        fenced ^= line.startswith("```")
        blanks = _BLANK.findall(line)
        names = [_name(b, known) for b in blanks]
        repeats = [(n, i) for n, i in names if isinstance(known.get(n), list)]
        if not blanks:
            out.append(line)
        elif repeats:
            if repeats[0][1] == 1:
                out += [_filled(line, known, chosen, owned, i, fenced) for i in range(len(known[repeats[0][0]]))]
        elif _drops(line, [n for n, _ in names], known, fenced):
            continue
        else:
            out.append(_filled(line, known, chosen, owned, 0, fenced))
    text = re.sub(r"\n{3,}", "\n\n", "\n".join(out)).strip("\n") + "\n"
    title, _, rest = text.partition("\n")
    return "%s\n\n%s\n%s" % (title, _INTRO, _said(rest).replace(MARK, " <!-- generated -->"))


def _name(blank, known):
    """(the value's name, its number in a list or 0)."""
    if isinstance(known.get(blank), list):
        return blank, 1
    m = _NUMBER.search(blank)
    lead = blank[:m.start()] if m else blank
    return (lead, int(m.group(1))) if m and isinstance(known.get(lead), list) else (blank, 0)


def _drops(line, names, known, fenced):
    """Whether a line says nothing: a list item or CSS line with a blank nobody
    filled, or a table row that has no name of its own."""
    if all(n in known for n in names):
        return False
    first = _BLANK.search(line.split("|")[1]) if line.startswith("|") else None
    return fenced or line.startswith("- {{") or bool(first and _name(first.group(1), known)[0] not in known)


def _filled(line, known, chosen, owned, item, fenced):
    marked = False

    def value(m):
        nonlocal marked
        name, _ = _name(m.group(1), known)
        found = known.get(name, UNDECIDED)
        marked = marked or (name in chosen and name not in owned)
        return str(found[item] if isinstance(found, list) else found)
    text = _BLANK.sub(value, line)
    return text + ((CSS_MARK if fenced else MARK) if marked and not text.startswith("#") and "<link" not in text else "")


def _said(text):
    """The text with "undecided" under each heading or label that has nothing
    left. A table with a header and no rows is nothing."""
    lines = re.sub(r"^\|[^\n]*\n\|[-| ]+\|\n(?!\|)", "", text, flags=re.M).split("\n")
    out = []
    for i, line in enumerate(lines):
        out.append(line)
        if re.match(r"\*\*[^*]+:\*\*$", line) and not (lines[i + 1:] or [""])[0].strip():
            out.append(UNDECIDED)
        if line.startswith("#"):
            level = len(line) - len(line.lstrip("#"))
            following = next((x for x in lines[i + 1:] if x.strip()), "# ")
            if following.startswith("#") and len(following) - len(following.lstrip("#")) <= level:
                out += ["", UNDECIDED]
    return "\n".join(out)


# ---- what each form needs beyond its blanks -------------------------------------------------------

def _prepared(name, form, system):
    """The form with the rows a generated brand adds and its instructions to an
    extractor turned into statements. A sentence that moved raises KeyError."""
    swaps = {
        "colors.md": _colour_rows(system),
        "DESIGN.md": [("| Wide | {{BP_WIDE}} | {{LAYOUT_WIDE}} | {{COLS_WIDE}} |\n", "")],
        "layout.md": [('State the rule if the scale is generative (e.g. "multiples of 4px").', "Every step is a multiple of 4px." + MARK)],
        "components.md": [("State the shadow colour policy (for example ink-tinted, never pure black)\nand the full CSS value of each recipe.",
                           "Shadows are tinted with the text colour by day and with the background by night, never pure black." + MARK),
                          ("| Token | Value | Usage |\n|-------|-------|-------|\n| shadow-rest", "| Token | Value | Night | Usage |\n|-------|-------|-------|-------|\n| shadow-rest"),
                          ] + [("{{SHADOW_%s}} |" % n, "{{SHADOW_%s}} | {{SHADOW_%s_NIGHT}} |" % (n, n)) for n in ("REST", "LIFT", "FLOAT")],
        "typography.md": [("< {{BP_MOBILE}}", "< {{BP_TABLET}}")] + [
            ("| %s | {{WEIGHT_%s}} | {{WEIGHT_%s_USAGE}} |\n" % (n, n.upper(), n.upper()), "") for w, n in WEIGHTS.items() if w not in _weights(system)],
        "identity.md": [('- Fields marked "not specified" were not found in the source materials.\n- To update these values, edit the source brand assets and re-run `/petals init`.',
                         "- Fields that say undecided are the owner's to decide.\n- This brand has no other source: change it here, then run `petals tokens`.")],
    }.get(name, [])
    for old, new in swaps:
        if old not in form:
            raise KeyError("templates/%s no longer says: %s" % (name, old))
        form = form.replace(old, new)
    return form


def _title(role):
    return {"text-soft": "Text (soft)", "bg": "Background"}.get(role, role.replace("-", " ").capitalize())


def _colour_rows(system):
    light, dark, prefix = system["light"], system["dark"], system["prefix"]
    extra = [r for r in ("primary-text", "on-primary") if r in light]
    uses = {"primary-text": "Words in the primary colour, where the primary itself is too light or too dark to read",
            "on-primary": "Text and icons on a primary fill"}
    border = "| Border | {{COLOR_BORDER_HEX}} | {{COLOR_BORDER_RGB}} | {{COLOR_BORDER_CMYK}} | {{COLOR_BORDER_USAGE}} |\n"
    night = "| Border | {{COLOR_BORDER_HEX}} | {{BORDER_DARK}} |\n"
    css = "  --{{PREFIX}}-border: {{%s}};\n"
    signals = ["error", "success", "warning", "info"]
    return [
        (border, border + "".join("| %s | %s | %s | %s | %s |%s\n" % (_title(r), light[r], _rgb(light[r]), UNDECIDED, uses[r], MARK) for r in extra)),
        (night, night + "".join("| %s | %s | %s |%s\n" % (_title(r), light[r], dark[r], MARK) for r in extra + signals)),
        (css % "COLOR_BORDER_HEX", css % "COLOR_BORDER_HEX" + "".join("  %s%s: %s;%s\n" % (prefix, r, light[r], CSS_MARK) for r in extra)),
        (css % "BORDER_DARK", css % "BORDER_DARK" + "".join("  %s%s: %s;%s\n" % (prefix, r, dark[r], CSS_MARK) for r in extra + signals)),
    ]


# ---- the values -----------------------------------------------------------------------------------

def _rgb(h):
    return "rgb(%d,%d,%d)" % colour.rgb(h)


def _weights(system):
    return {w for face in system["faces"].values() for w in face["weights"]}


def _rem(px):
    return "%grem" % (int(px[:-2]) / 16)


def _values(system):
    """Every blank petals fills by itself."""
    light, dark = system["light"], system["dark"]
    faces, levels = system["faces"], {x["level"]: x for x in system["type"]["levels"]}
    head, body, code = faces["heading"], faces["body"], faces["code"]
    strong = body["weights"][-1]
    words = "primary-text" if "primary-text" in light else "primary"
    use = {
        "primary": "The one main action on a screen, links and selected states" if words == "primary" else "Fills and marks; words take Primary text",
        "accent": "The one thing to look at that is not an action; type from 24px, marks and fills",
        "text": "Headings and body", "text-soft": "Secondary copy and captions", "bg": "Page background", "surface": "Cards and panels", "border": "Dividers and outlines",
        "error": "Something failed or will be lost", "success": "Something worked", "warning": "Something needs care", "info": "Something to know",
    }
    out = {"BRAND_DESIGN_SYSTEM": system["name"] + ": design system", "BRAND_VERSION": "v0.1.0",
           "PRIMARY_RATIO": "a tenth", "ACCENT_USAGE": "one thing on a screen that is not an action"}
    for role, text in use.items():
        key = {"text-soft": "TEXT_SOFT"}.get(role, role.upper())
        out.update({"COLOR_%s_HEX" % key: light[role], "COLOR_" + key: light[role], "COLOR_%s_RGB" % key: _rgb(light[role]), "COLOR_%s_USAGE" % key: text, key + "_DARK": dark[role]})
    pairs = {(system[p["theme"]][p["fg"]], system[p["theme"]][p["bg"]]): p for p in system["pairs"]}
    out.update(FG_NAME=[_title(p["fg"]) for p in pairs.values()], BG_NAME=[_title(p["bg"]) for p in pairs.values()], FG_HEX=[fg for fg, _ in pairs], BG_HEX=[bg for _, bg in pairs],
               RATIO=["%.2f" % p["ratio"] for p in pairs.values()], CLASS=[p["class"] for p in pairs.values()])
    out["FORBIDDEN_COMBO"] = ["Text in a status colour on a fill of another status colour", "Accent text under 24px"]
    # type
    for key, face in (("HEADING", head), ("BODY", body), ("CODE", code)):
        out.update({"FONT_" + key: face["family"], "FONT_%s_WEIGHTS" % key: ", ".join(map(str, face["weights"])), "FONT_%s_STYLES" % key: "normal, italic" if face["italic"] else "normal",
                    "FONT_%s_SYNTHESIS" % key: "off", "FONT_%s_FALLBACK" % key: face["fallback"]})
    for weight, called in WEIGHTS.items():
        jobs = [job for job, has in (("body text", weight == body["weights"][0]), ("emphasis, buttons and labels", weight in body["weights"][1:]),
                                     ("headings", weight in head["weights"]), ("code", weight in code["weights"])) if has]
        out.update({"WEIGHT_" + called.upper(): weight, "WEIGHT_%s_USAGE" % called.upper(): ", ".join(jobs).capitalize()})
    for at, share in (("MOBILE", 0.8), ("TABLET", 0.9), ("DESKTOP", 1)):
        out.update({"SCALE_" + at: "%g" % share, "SIZE_BODY_" + at: "1rem", "SIZE_H1_" + at: _rem("%dpx" % round(int(levels["h1"]["size"][:-2]) * share))})
    for level, about in (("h1", "Page titles"), ("h2", "Section headings"), ("h3", "Subsections"), ("body", "Body text"), ("small", "Secondary text"), ("caption", "Labels and captions")):
        key, at = level.upper(), levels[level]
        out.update({"SIZE_" + key: _rem(at["size"]), "LINE_" + key: "%g" % at["line"], "WEIGHT_" + key: head["weights"][0] if level[0] == "h" else body["weights"][0], "USE_" + key: about, "TRACKING_" + key: "normal"})
    out["FONT_STYLESHEET_URL"] = stylesheet(faces)
    out.update(PAIRING_USE_1="Everything")
    # layout and surface
    space, layout = system["space"]["scale"], system["layout"]
    out.update(SPACING_TOKEN=list(space), SPACING_VALUE=list(space.values()),
               SPACING_USAGE=["Hairline gaps", "Icon to label", "Inside controls", "Inside cards", "Between related blocks", "Between groups", "Between sections", "Around page sections"])
    points = layout["breakpoints"]
    out.update(CONTAINER_MAX_WIDTH=layout["container"], CONTAINER_GUTTER=layout["gutter"], READING_MEASURE=layout["measure"], BREAKPOINT_WIDTH=list(points.values()), BREAKPOINT_TOKEN=list(points),
               BREAKPOINT_BEHAVIOR=["Two columns become possible", "The full layout, navigation beside the content"], DENSITY_PRINCIPLES="Things that belong together sit closer than things that do not.")
    for n, text in (("XS", "Tags"), ("SM", "Buttons and fields"), ("MD", "Panels"), ("LG", "Cards")):
        out.update({"RADIUS_" + n: system["radius"]["radius-" + n.lower()], "RADIUS_%s_USAGE" % n: text})
    out["RADIUS_FULL"] = system["radius"]["radius-full"]
    out.update({k.upper().replace("-", "_"): v for k, v in system["stroke"].items()})
    for n in ("rest", "lift", "float"):
        out.update({"SHADOW_" + n.upper(): "`%s`" % system["shadow"]["light"]["shadow-" + n], "SHADOW_%s_NIGHT" % n.upper(): "`%s`" % system["shadow"]["dark"]["shadow-" + n]})
    motion = system["motion"]
    out.update(MOTION_EASE=motion["ease"], MOTION_DUR_ENTRANCE=motion["dur-entrance"], MOTION_DUR_MICRO=motion["dur-micro"], MOTION_STAGGER=motion["stagger-step"],
               MOTION_PRINCIPLES="Motion explains a change. Nothing moves to get attention.", MOTION_FORBIDDEN="bounce and overshoot, looping effects, parallax.",
               COMPONENT_BUTTON_PRIMARY="Primary fill, On primary text, radius-sm, weight %s" % strong, COMPONENT_CARD="Surface fill, stroke-hairline border, radius-lg",
               COMPONENT_FOCUS="2px solid %s outline, 2px offset" % _title(words))
    # DESIGN.md repeats the parts a design tool reads
    out.update(BTN_PRIMARY_STYLE=out["COMPONENT_BUTTON_PRIMARY"], BTN_SECONDARY_STYLE="Border outline, Text words, radius-sm", BTN_STATES="Hover, focus visible, active and disabled are each drawn",
               CARD_STYLE=out["COMPONENT_CARD"], INPUT_STYLE="Background fill, stroke-hairline border, radius-sm, a visible label", SPACING_SCALE=", ".join(space.values()),
               GRID_SYSTEM="One column, up to two from %s" % points["narrow"], MAX_WIDTH=layout["container"], WHITESPACE_RHYTHM=out["DENSITY_PRINCIPLES"],
               BP_MOBILE="0", BP_TABLET=points["narrow"], BP_DESKTOP=points["wide"], LAYOUT_MOBILE="Stacked", LAYOUT_TABLET="Pairs side by side", LAYOUT_DESKTOP="Navigation beside content",
               COLS_MOBILE="1", COLS_TABLET="2", COLS_DESKTOP="2", SHADOW_0="none", SHADOW_0_USAGE="Flat content", SHADOW_1=out["SHADOW_REST"], SHADOW_1_USAGE="Resting panes",
               SHADOW_2=out["SHADOW_LIFT"], SHADOW_2_USAGE="Hover lift", SHADOW_3=out["SHADOW_FLOAT"], SHADOW_3_USAGE="Floating panels",
               DO=["Give each screen one primary action", "Say a status with an icon or a word as well as its colour", "Keep reading text within %s" % layout["measure"]],
               DONT=["Use a colour, size or radius that has no token", "Use the accent for a second action", "Fake a weight or an italic the face does not ship"])
    return out


def _owned(system, brief, chosen):
    """Every blank the owner answered."""
    out = {"BRAND_NAME": system["name"], "PREFIX": system["prefix"].strip("-")}
    for blank, field in (("BRAND_MISSION", "job"), ("BRAND_AUDIENCE", "audience"), ("INDUSTRY", "industry"), ("BRAND_TAGLINE", "tagline"), ("WEBSITE", "website"), ("BRAND_STORY", "story")):
        if field in brief:
            out[blank] = brief[field]
    if "tone" in brief:
        out.update(PERSONALITY_TRAIT=brief["tone"], VISUAL_ATTRIBUTE=brief["tone"])
    if "avoid" in brief:
        for blank, field in (("FORBIDDEN_TERM", "term"), ("FORBIDDEN_REASON", "reason"), ("FORBIDDEN_ALT", "use_instead")):
            out[blank] = [a[field] for a in brief["avoid"]]
    key = system["request"]["key"]
    for theme, blank in (("light", "COLOR_PRIMARY_HEX"), ("dark", "PRIMARY_DARK")):
        if key.get("hex") == system[theme]["primary"]:
            out.update({blank: key["hex"]})
    if "COLOR_PRIMARY_HEX" in out:
        # the whole row is the owner's: a mark there would invite an agent to change the seed
        out.update(COLOR_PRIMARY=key["hex"], COLOR_PRIMARY_RGB=_rgb(key["hex"]), COLOR_PRIMARY_USAGE=chosen["COLOR_PRIMARY_USAGE"])
    return out


def stylesheet(faces):
    """The address that loads exactly the weights the brand uses."""
    wanted = {}
    for face in faces.values():
        weights = wanted.setdefault(face["family"], set())
        weights.update((0, w) for w in face["weights"])
        weights.update({(1, 400)} if face["italic"] else ())
    parts = []
    for family, weights in wanted.items():
        slanted = any(i for i, _ in weights)
        listed = ";".join("%d,%d" % x if slanted else "%d" % x[1] for x in sorted(weights))
        parts.append("family=%s:%s@%s" % (family.replace(" ", "+"), "ital,wght" if slanted else "wght", listed))
    return "https://fonts.googleapis.com/css2?%s&display=swap" % "&".join(parts)


# ---- the receipt ----------------------------------------------------------------------------------

def _receipt(system, brief):
    lines = ["# Receipt: %s" % system["name"], "", "What this brand was made from, and every value a rule changed.", "", "## Brief", ""]
    for field in BRIEF:
        value = brief.get(field, UNDECIDED)
        if field == "avoid" and field in brief:
            value = "; ".join("%s (%s), use %s" % (a["term"], a["reason"], a["use_instead"]) for a in value)
        lines.append("- %s: %s" % (field, ", ".join(value) if isinstance(value, list) else value))
    asked = dict(system["request"], faces={role: face["family"] for role, face in system["faces"].items()})
    lines += ["", "## Direction", "", "```json", json.dumps(asked, indent=2, ensure_ascii=False), "```", "", "## Look at these", ""]
    lines += ["- %s and %s, %s theme, measure %.1f; under %d people may take two colours for one. Show an icon, a mark or a word with them."
              % (*x["roles"], x["theme"], x["apart"], colour.ALIKE) for x in system["look"]] or ["- No two roles measure as look-alikes."]
    lines += ["", "## Values", "", "| Role | Theme | From | To | Why |", "|---|---|---|---|---|"]
    lines += ["| %s | %s | %s | %s | %s |" % (x["role"], x["theme"] or "both", x["from"] or "", x["to"] or "", x["why"]) for x in system["receipt"]]
    return "\n".join(lines) + "\n"
