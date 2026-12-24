"""typography: the families a page loads and names, and the weights and styles
those faces really have. Which role a text plays stays with the agent."""
import re

from .. import css, cssvalues
from ..brand import is_system_face
from ..findings import error, scale_neighbours, warning, did_you_mean

_BOLD_BY_DEFAULT = re.compile(r"(?:^|[ ,>+~])(?:h[1-6]|b|strong|th)(?=[ ,.:#\[>+~]|$)")
_HEADING = re.compile(r"(?:^|[ ,>+~])(h[1-6])(?=[ ,.:#\[>+~]|$)")
_ROLES = (("heading", r"head|display"), ("code", r"code|mono"), ("interface", r"interface|\bui\b|-ui"), ("body", r"body|text|sans"))
_WEIGHTS = {"normal": 400, "bold": 700}


def check(subject):
    page, brand = subject.page, subject.brand
    if not brand.families:
        return
    loaded, findings = _families(page, brand)
    yield from findings
    if loaded:
        for key, family in brand.families.items():
            if key not in loaded and _stated(family) and not is_system_face(family):
                yield warning("typography/unloaded-family", 0, "typography.md names \"%s\" but the page never loads it." % family)
    yield from _faux(page, brand)
    yield from _sizes(page, brand)


def _stated(cell):
    return bool(cell) and "not specified" not in cell.lower()


# ---- families -------------------------------------------------------------------------------------

def _first_family(value):
    """The family a stack asks for first, or '' when it names none itself."""
    first = css.split_list(value.replace("!important", ""))[0].strip("\"'` ")
    return "" if not first or first.lower().startswith("var(") or re.match(r"[\d.]", first) or is_system_face(first) else first


def _families(page, brand):
    """(the families the page loads, findings on families outside the brand)."""
    loaded, found, known = set(), [], ", ".join(brand.families.values())
    for at, url in page.font_urls:
        for name in re.findall(r"family=([A-Za-z0-9+%]+)", url):
            name = name.replace("+", " ").replace("%20", " ")
            loaded.add(name.lower())
            if name.lower() not in brand.families:
                found.append(error("typography/family", page.line(at), "loads \"%s\", which is not a typography.md family (%s)." % (name, known)))
    named = []
    for d, block in page.declarations:
        # a custom property is a font stack only when it holds a list or a quoted name
        if d.name == "font-family" or (d.name.startswith("--") and "font" in d.name and re.search(r"[,\"']", d.value)):
            name = _first_family(d.value)
            named.append((d.start, name))
            if name and block and block.levels[-1].startswith("@font-face"):
                loaded.add(name.lower())
    if page.kind in ("script", "component"):
        inline = [(s.declarations[0].start, s.declarations[-1].value_start) for s in page.inline_styles if s.declarations]
        named += [(m.start(), _first_family(m.group(1))) for m in re.finditer(r"\bfontFamily\s*:\s*[\"'`]([^\n]+?)[\"'`]\s*[,}\n]", page.text)
                  if not any(a <= m.start() <= b for a, b in inline)]
    for at, name in named:
        if name and name.lower() not in brand.families:
            found.append(error("typography/family", page.line(at), "\"%s\" is not a typography.md family (%s)." % (name, known)))
    return loaded, found


# ---- weights and styles ---------------------------------------------------------------------------

def _role_of(text):
    return next((role for role, pattern in _ROLES if re.search(pattern, text.lower())), None)


def _allows(cells, weight):
    """Whether any weights cell holds this weight. A face whose weights are not
    stated, or are the system's, is never called short of one."""
    for cell in cells:
        if not _stated(cell):
            return True
        for low, high in re.findall(r"(\d+)(?:\s*(?:\.\.|-|–)\s*(\d+))?", cell):
            if int(low) <= weight <= int(high or low):
                return True
    return False


def _weight(block):
    text = (block.value("font-weight") or "").replace("!important", "").strip().lower()
    return _WEIGHTS.get(text, int(text) if text.isdigit() else None)


def _faux(page, brand):
    synthesis_off = any(d.name == "font-synthesis" and d.value.startswith("none") for d, _ in page.declarations)
    faces = {}
    for face in brand.faces:
        faces.setdefault(face.family.lower(), []).append(face)
    by_role = {}
    for face in brand.faces:
        by_role.setdefault(_role_of(face.role), face)
    headings = {level: b for b in page.blocks if b.value("font-family") for level in _HEADING.findall(b.selector)}
    asked = set()
    for block in page.blocks:
        family = block.value("font-family")
        levels = _HEADING.findall(block.selector)
        if block.levels[-1].startswith("@"):
            continue
        if family is None and levels and _weight(block) and not any(level in headings for level in levels):
            face = by_role.get("heading")  # headings take the heading face unless the page says otherwise
        else:
            face = _face(family, faces, by_role)
        if face is None or is_system_face(face.family):
            continue
        line, rows = page.line(block.start), faces[face.family.lower()]
        strict = any(f.synthesis in ("none", "off", "no") for f in rows)
        if strict and not synthesis_off and not page.loads_styles and face.family not in asked:
            asked.add(face.family)
            yield error("typography/faux-style", line, "\"%s\" is used without font-synthesis: none, which typography.md asks for. Set it on html." % face.family)
        if synthesis_off and not strict:
            continue
        weight = _weight(block) or (700 if _BOLD_BY_DEFAULT.search(block.selector) and "font-weight" not in {d.name for d in block.declarations} else None)
        if weight and not _allows([f.weights for f in rows], weight):
            yield error("typography/faux-style", line, "\"%s\" has no weight %d (typography.md: %s), so the browser fakes it. Ask for a weight it has, or set "
                        "font-synthesis: none." % (face.family, weight, ", ".join(f.weights for f in rows)))
        elif weight and levels and by_role.get("heading") is face and not _allows([face.weights], weight):
            yield error("typography/role-weight", line, "headings are set in %s (typography.md), not %d." % (face.weights, weight))
        styles = [f.styles for f in rows]
        if re.match(r"italic|oblique", block.value("font-style") or "") and all(_stated(s) and "italic" not in s.lower() for s in styles):
            yield error("typography/faux-style", line, "\"%s\" has no italic (typography.md: %s), so the browser fakes it. Drop the italic, or set "
                        "font-synthesis: none." % (face.family, ", ".join(styles)))


def _face(family, faces, by_role):
    if family is None:
        return None
    if family.strip().startswith("var("):
        return by_role.get(_role_of(re.sub(r"^var\(\s*--[a-z0-9]+-", "", family.strip().split(",")[0])))
    return next(iter(faces.get(_first_family(family).lower(), [])), None)


# ---- type sizes -----------------------------------------------------------------------------------

def _sizes(page, brand):
    """Arbitrary sizes in utility classes, text-[13px], against the type scale."""
    if not brand.type_sizes:
        return
    for d in page.utilities:
        if d.name == "font-size":
            for size, _ in cssvalues.lengths(d.value, brand.root_px):
                if size not in brand.type_sizes:
                    near = " or ".join("%spx" % cssvalues.number(s) for s in scale_neighbours(size, brand.type_sizes) if s is not None)
                    yield warning("typography/type-scale", page.line(d.start), "%spx is off the type scale (typography.md Type Scale).%s"
                                  % (cssvalues.number(size), did_you_mean(near)), near)
