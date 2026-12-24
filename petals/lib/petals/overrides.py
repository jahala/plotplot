"""Project overrides: what .petalsrc changes in the fetched brand.

apply() is pure: brand files and the overrides map in, the changed files and an
account of each key out. A key that matches nothing is skipped with a reason,
never reported as applied.
"""
import re
from collections import namedtuple

from . import colour, css, markdown
from .brand import Brand, BrandError

Outcome = namedtuple("Outcome", "files applied skipped")


class _Skip(Exception):
    pass


def flatten(overrides, lead=""):
    """{"colors.primary": value}, from nested maps or dotted keys."""
    out = {}
    for key, value in (overrides or {}).items():
        if isinstance(value, dict):
            out.update(flatten(value, lead + key + "."))
        else:
            out[lead + key] = value
    return out


def apply(files, overrides):
    files, applied, skipped = dict(files), [], []
    for key, value in flatten(overrides).items():
        try:
            if value is None:
                raise _Skip("null: inherits from the central brand")
            area, _, name = key.partition(".")
            change = {"colors": _colour, "typography": _family}.get(area) or (_terms if key == "voice.terms" else None)
            if change is None:
                raise _Skip("no such override; petals knows colors.<role>, typography.<role> and voice.terms")
            files.update(change(files, name, value))
            applied.append(key)
        except (_Skip, BrandError) as why:
            skipped.append({"key": key, "reason": str(why)})
    return Outcome(files, applied, skipped)


def _need(files, name):
    if name not in files:
        raise _Skip("%s is not in the brand folder" % name)
    return files[name]


def _colour(files, role, value):
    """A role's light colour, everywhere colors.md states it: the tables, their
    rgb() columns and the CSS block the tokens derive from."""
    text, brand = _need(files, "colors.md"), Brand(files)
    new = colour.parse(str(value))
    if new is None or new.hex is None or new.alpha < 1:
        raise _Skip("%s is not an opaque sRGB colour" % value)
    declared = dict(brand.declared())
    if brand.token(role) not in declared:
        raise _Skip("colors.md declares no %s" % brand.token(role))
    old = colour.parse(declared[brand.token(role)])
    if old is None or old.hex is None:
        raise _Skip("colors.md gives %s no colour value" % brand.token(role))
    text = re.sub(re.escape(old.hex) + r"(?![\w-])", new.hex, text, flags=re.I)
    text = re.sub(r"rgb\(\s*%d\s*,\s*%d\s*,\s*%d\s*\)" % colour.rgb(old.hex), "rgb(%d,%d,%d)" % colour.rgb(new.hex), text)
    if colour.parse(dict(Brand({"colors.md": text}).declared())[brand.token(role)]).hex != new.hex:
        raise _Skip("colors.md writes %s as %s, which petals does not rewrite; state it as a hex" % (brand.token(role), declared[brand.token(role)]))
    return {"colors.md": _restated(text, new.hex)}


def _restated(text, changed):
    """colors.md with the measured ratio in every contrast pair of this colour."""
    for pair in Brand({"colors.md": text}).pairings:
        if changed in (pair.foreground, pair.background):
            row = re.compile(r"^(\s*\|[^|\n]*%s[^|\n]* on [^|\n]*%s[^|\n]*\|\s*~?)\d+(?:\.\d+)?" % (pair.foreground, pair.background), re.M | re.I)
            text = row.sub(r"\g<1>%.2f" % colour.contrast(pair.foreground, pair.background), text)
    return text


def _family(files, role, value):
    """A role's family: its Font Families row and its fallback stack."""
    text = _need(files, "typography.md")
    face = next((f for f in Brand({"typography.md": text}).faces if f.role.lower().rstrip("s") == role.lower().rstrip("s")), None)
    if face is None:
        raise _Skip("typography.md has no Font Families row for %s" % role)
    row = re.compile(r"^(\s*\|\s*%s\s*\|\s*)[^|]*?(\s*\|)" % re.escape(face.role), re.M)
    text = row.sub(lambda m: m.group(1) + str(value) + m.group(2), text, 1)

    def stack(m):
        rest = css.split_list(m.group(2))[1:]
        return m.group(1) + ", ".join(["'%s'" % value] + rest)
    text = re.sub(r"(--font-%s\s*:\s*)([^;]+)" % re.escape(face.role.lower().rstrip("s")), stack, text)
    return {"typography.md": text}


def _terms(files, _, value):
    """Project-specific forbidden terms, added to the table's end."""
    text = _need(files, "voice.md")
    if not isinstance(value, list) or not all(isinstance(t, dict) and {"term", "reason", "use_instead"} <= set(t) for t in value):
        raise _Skip("voice.terms must be a JSON list of {term, reason, use_instead}")
    known = {term.lower() for term, _ in Brand({"voice.md": text}).forbidden_terms}
    rows = ["| %s | %s | %s |" % (t["term"], t["reason"], t["use_instead"]) for t in value if t["term"].lower() not in known]
    if not rows:
        raise _Skip("voice.md forbids these terms already")
    lines = text.split("\n")
    table = [i for i, line in enumerate(lines) if line.lstrip().startswith("|") and _in_forbidden(lines, i)]
    if not table:
        raise _Skip("voice.md has no Forbidden Terms table")
    lines[table[-1] + 1:table[-1] + 1] = rows
    return {"voice.md": "\n".join(lines)}


def _in_forbidden(lines, at):
    return bool(markdown.section("\n".join(lines[:at + 1]), "Forbidden Terms").strip().endswith(lines[at].strip()))
