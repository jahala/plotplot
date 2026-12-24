"""The project around the page: its root, its .petalsrc and its .brand folder."""
import json
import os
import re
from fnmatch import fnmatchcase

from .brand import Brand, read_folder

RC = ".petalsrc"
FOLDER = ".brand"


class UsageError(Exception):
    """The command line asks for something petals cannot do. Exit 2."""


class CannotJudge(Exception):
    """There is no brand, or no file, to judge by. Exit 3."""


def find_root(start):
    """The nearest folder, walking up, that holds .petalsrc or .brand/, or None."""
    here = os.path.abspath(start)
    while True:
        if os.path.isfile(os.path.join(here, RC)) or os.path.isdir(os.path.join(here, FOLDER)):
            return here
        above = os.path.dirname(here)
        if above == here:
            return None
        here = above


# ---- .petalsrc ------------------------------------------------------------------------------------

def _scalar(text):
    text = text.strip()
    m = re.match(r"\"((?:\\.|[^\"])*)\"|'([^']*)'", text)
    if m:
        return m.group(1) if m.group(1) is not None else m.group(2)
    if text[:1] in "[{":
        try:
            return json.loads(text)
        except ValueError:
            pass
    text = re.sub(r"\s+#.*$", "", text)
    return None if text in ("", "null", "~") else text


def parse_rc(text):
    """.petalsrc as nested dicts and lists: the YAML it uses, which is maps,
    lists of plain values, quotes and comments."""
    lines = [(len(l) - len(l.lstrip()), l.strip()) for l in text.split("\n") if l.strip() and not l.strip().startswith("#")]

    def block(at, indent):
        if at < len(lines) and lines[at][1].startswith("- "):
            out = []
            while at < len(lines) and lines[at][0] == indent and lines[at][1].startswith("- "):
                out.append(_scalar(lines[at][1][2:]))
                at += 1
            return out, at
        out = {}
        while at < len(lines) and lines[at][0] == indent:
            m = re.match(r"([\w.$-]+)\s*:(?:\s+(.*))?$", lines[at][1])
            if not m:
                raise UsageError("%s: cannot read \"%s\"" % (RC, lines[at][1]))
            key, value, at = m.group(1), _scalar(m.group(2) or ""), at + 1
            if value is None and at < len(lines) and (lines[at][0] > indent or (lines[at][0] == indent and lines[at][1].startswith("- "))):
                value, at = block(at, lines[at][0])
            out[key] = value
        if at < len(lines) and lines[at][0] > indent:
            raise UsageError("%s: cannot place \"%s\"" % (RC, lines[at][1]))
        return out, at

    if not lines:
        return {}
    out, at = block(0, lines[0][0])
    if at < len(lines) or not isinstance(out, dict):
        raise UsageError("%s: cannot place \"%s\"" % (RC, lines[min(at, len(lines) - 1)][1]))
    return out


def setting(rc, *path):
    """One value of a parsed .petalsrc, or None."""
    for key in path:
        rc = rc.get(key) if isinstance(rc, dict) else None
    return rc


def patterns(rc, *path):
    return [p for p in setting(rc, *path) or [] if p]


def matches(path, globs):
    """Whether a path matches one of these; * crosses folders, as in a shell's ==."""
    return any(fnmatchcase(path, g) for g in globs)


def stage_of(path, rc):
    return "mockup" if matches(path, patterns(rc, "stages", "mockup")) else "production"


def read_rc(root):
    path = os.path.join(root, RC) if root else ""
    if not os.path.isfile(path):
        return {}
    with open(path, encoding="utf-8") as f:
        return parse_rc(f.read())


# ---- the brand ------------------------------------------------------------------------------------

def choose_product(brand, asked, rc):
    """(the product to judge by, where that came from). "-" asks for the
    umbrella alone. UsageError for a product the brand does not know, or with
    several layers and none chosen: nothing is guessed."""
    named, source = (asked, "--product") if asked else (setting(rc, "brand", "product"), RC)
    if named == "-":
        return "", source + " -"
    if named:
        known = sorted(set(brand.layers) | {a.product.lower() for a in brand.accents})
        if named not in known:
            raise UsageError("this brand has no product \"%s\" (%s). It has: %s." % (named, source, ", ".join(known) or "none"))
        return named, source
    if len(brand.layers) == 1:
        return brand.layers[0], "the only layer"
    if brand.layers:
        raise UsageError("this brand has %d product layers (%s) and none is chosen. Name one with --product <name> or in %s under brand: product:, "
                         "or write - there for the umbrella alone." % (len(brand.layers), ", ".join(brand.layers), RC))
    return "", ""


def need_umbrella(files, where):
    """The files, or CannotJudge when only a product's own layer is there."""
    if "colors.md" not in files:
        raise CannotJudge("%s has no colors.md, so there is no brand to judge by. Fetch it with petals fetch <source>." % where)
    return files


def load_brand(folder, asked="", root=None):
    """(Brand, where its product came from) from a brand folder on disk. The
    project's .petalsrc speaks of the project's own brand folder only."""
    if not os.path.isdir(folder):
        raise CannotJudge("no brand at %s. Run /petals init first." % folder)
    files = need_umbrella(read_folder(folder), folder)
    own = root and os.path.realpath(folder) == os.path.realpath(os.path.join(root, FOLDER))
    product, source = choose_product(Brand(files), asked, read_rc(root) if own else {})
    return Brand(files, product), source


def describe(brand, folder, source):
    """What was judged by, in the parts a report shows."""
    return {"brand": brand.name, "version": brand.version, "folder": folder, "product": brand.product, "productFrom": source}
