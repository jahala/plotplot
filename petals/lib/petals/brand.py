"""The brand, read once from its markdown into one model.

Brand(files) is pure: it takes {path inside the brand folder: text} and holds
every fact the check, the tokens, the marks and the review page use. Nothing
else in petals parses a brand file, so two commands cannot read one table two
ways.
"""
import os
import re
from collections import namedtuple
from functools import cached_property

from . import colour, css, cssvalues, markdown

Accent = namedtuple("Accent", "product light night plate")
Recipe = namedtuple("Recipe", "name value night")
Face = namedtuple("Face", "role family weights styles synthesis")
# One contrast pair as its row states it; kind is reading, large, decorative or "".
Pairing = namedtuple("Pairing", "foreground background kind stated")
# A component may be built in more than one place: homes has one Home for each.
Contract = namedtuple("Contract", "path homes")
Home = namedtuple("Home", "file names covers")

_LIGHT_ROOT = re.compile(r":root|html|:host|\.light|(?:html|:root)?\[data-theme=[\"']?light[\"']?\]")
_SYSTEM_FACE = re.compile(r"(inherit|initial|unset|revert|serif|sans-serif|monospace|cursive|fantasy|emoji|math"
                          r"|system-ui|ui-[a-z-]+|-apple-system|blinkmacsystemfont)$", re.I)
_EM_DASH_BAN = re.compile(r"no em dash|em dashes? (?:are|is) (?:banned|forbidden)|never (?:use )?(?:an )?em dash", re.I)
_LOWERCASE_NAMES = re.compile(r"product names?\b[^.\n|]*\blowercase", re.I)
_UNIT = (re.compile(r"multiples?\s+of\s+(\d+(?:\.\d+)?)\s*px", re.I),
         re.compile(r"(\d+(?:\.\d+)?)\s*px\s+(?:base\s+)?(?:unit|grid)\b", re.I),
         re.compile(r"\bbase\s+(?:unit|grid)\s*(?:is|of|:)?\s*(\d+(?:\.\d+)?)\s*px", re.I))


class BrandError(ValueError):
    """The brand folder does not say something petals needs, or says it twice."""


def is_brand_file(name):
    """Whether petals reads this file of a brand folder."""
    return name.endswith(".md") or name.rsplit("/", 1)[-1] in ("tokens.css", "tokens.json")


def read_folder(path):
    """The files of a brand folder that petals reads, as {relative path: text}."""
    files = {}
    for folder, _, names in os.walk(path):
        for name in names:
            if is_brand_file(name):
                full = os.path.join(folder, name)
                with open(full, encoding="utf-8", errors="replace") as f:
                    files[os.path.relpath(full, path).replace(os.sep, "/")] = f.read()
    return files


def is_system_face(family):
    """A CSS generic or a system stack: the operating system supplies it."""
    return bool(_SYSTEM_FACE.match(family.strip().strip("'\"")))


def _is_light(chain):
    """Whether a block is the light theme: the root itself, inside no @media."""
    return "{" not in chain and all(_LIGHT_ROOT.fullmatch(part) for part in css.split_list(chain))


class Brand:
    def __init__(self, files, product=""):
        self.files = files
        self.product = product or ""

    def text(self, name):
        return self.files.get(name, "")

    def _layered(self, name):
        """A file of the umbrella followed by the product layer's own."""
        return [t for t in (self.text(name), self.text("products/%s/%s" % (self.product, name)) if self.product else "") if t]

    def _rows(self, name, heading, *columns):
        return [row for text in self._layered(name) for t in markdown.tables_under(text, heading) for row in t.pairs(*columns)]

    # ---- identity ---------------------------------------------------------------------------------

    @cached_property
    def layers(self):
        """The product layers this brand folder holds, by name."""
        return sorted({p.split("/")[1] for p in self.files if p.startswith("products/") and p.count("/") > 1})

    def _identity(self, field):
        for table in markdown.tables(self.text("identity.md")):
            for row in [table.header] + table.rows:
                if len(row) > 1 and row[0].lower() == field and row[1]:
                    return row[1]
        return ""

    @cached_property
    def name(self):
        return self._identity("brand name") or "brand"

    @cached_property
    def version(self):
        m = re.search(r"v?\d+\.\d+\.\d+", self._identity("brand version"))
        return m.group(0) if m else ""

    # ---- colours ----------------------------------------------------------------------------------

    @cached_property
    def _colour_css(self):
        """Every block of colors.md's own CSS. Raises when one cannot be read."""
        blocks = []
        for body in markdown.fences(self.text("colors.md")):
            sheet = css.parse(body)
            for kind, selector in sheet.problems:
                raise BrandError("a CSS block in colors.md closes a brace it never opened" if kind == "unopened"
                                 else "the %s block in colors.md opens a brace it never closes" % selector)
            blocks += [b for b in sheet.blocks if any(d.name.startswith("--") for d in b.declarations)]
        for b in blocks:
            if not b.selector:
                first = next(d for d in b.declarations if d.name.startswith("--"))
                raise BrandError("colors.md declares %s in %s outside any selector" % (first.name, b.levels[-1]))
        return blocks

    @cached_property
    def prefix(self):
        """The "--<word>-" every custom property in colors.md's CSS shares.
        Never guessed: BrandError says why there is not one."""
        if "colors.md" not in self.files:
            raise BrandError("colors.md is missing, so the brand's token prefix is unknown")
        found = []
        for b in self._colour_css:
            for d in b.declarations:
                m = re.match(r"--[A-Za-z0-9]+-", d.name)
                if d.name.startswith("--") and (m.group(0) if m else d.name) not in found:
                    found.append(m.group(0) if m else d.name)
        if not found:
            raise BrandError("colors.md declares no custom properties in a CSS :root block, so the brand's token prefix is unknown")
        if len(found) > 1:
            raise BrandError("colors.md uses more than one token prefix in its CSS blocks (%s); a brand declares one, such as --acme-"
                             % ", ".join(found))
        return found[0]

    def owns(self, name):
        """Whether a custom property is under the brand's prefix. A brand
        without one prefix owns none: no name can be told to be its own."""
        try:
            return name.startswith(self.prefix)
        except BrandError:
            return False

    @cached_property
    def dark_selectors(self):
        """The brand's own dark-theme selectors, as colors.md writes them; none
        without a dark theme. Two blocks with equal values are one theme."""
        dark = {}
        for b in self._colour_css:
            if _is_light(b.chain):
                continue
            values = dark.setdefault(b.chain, {})
            values.update((d.name, cssvalues.canonical(d.value)) for d in b.declarations if d.name.startswith("--"))
        names = list(dark)
        if any(dark[n] != dark[names[0]] for n in names[1:]):
            raise BrandError("colors.md has %d dark blocks with different values (%s and %s); petals reads one dark theme and "
                             "does not guess which. Keep one, or give them the same values" % (len(names), ", ".join(names[:-1]), names[-1]))
        return names

    def declared(self, dark=False):
        """The custom properties colors.md's CSS declares for one theme, in order."""
        out = []
        for b in self._colour_css:
            if _is_light(b.chain) != dark:
                out += [(d.name, d.value) for d in b.declarations if d.name.startswith("--")]
        return out

    @cached_property
    def table_colours(self):
        """Every colour colors.md states in a table row. A row's hex is its
        colour; a notation beside it is that same colour written again."""
        found = []
        for table in markdown.tables(self.text("colors.md")):
            for row in table.rows:
                found += _stated(" ".join(row))
        return set(found)

    @cached_property
    def palette(self):
        """Every colour colors.md states: the Primary first, then in hex order."""
        found = self.table_colours | set(_hexes(markdown.content(self.text("colors.md"))))
        for body in markdown.fences(self.text("colors.md")):
            found |= {c.hex for c in map(colour.parse, colour.FUNCTION.findall(body)) if c and c.hex}
        primary = self._primary
        return ([primary] if primary in found else []) + sorted(found - {primary})

    @cached_property
    def _primary(self):
        for table in markdown.tables_under(self.text("colors.md"), "Primary Palette"):
            for row in table.rows:
                if row and row[0].lower().startswith("primary"):
                    return next(iter(_stated(" ".join(row))), None)
        return None

    @cached_property
    def roles(self):
        """Roles a brand gives to a token of another name: colors.md, Token Roles."""
        return {role.lower(): token for role, token in self._rows("colors.md", "Token Roles", "role", "token")}

    def token(self, role):
        """The custom property that plays a role: the brand's own mapping, else
        the prefix and the role."""
        return self.roles.get(role, self.prefix + role)

    @cached_property
    def accents(self):
        """The Product Accents table, its columns found by header."""
        out = []
        for table in markdown.tables_under(self.text("colors.md"), "Product Accents"):
            who = table.column("product", "tool", "name")
            night, plate = table.column("soil-night", "night", "dark"), table.column("plate text")
            if who is None:
                continue
            for row in table.rows:
                if len(row) <= who or not row[who]:
                    continue
                hexes = [h for i, cell in enumerate(row) if i != night for h in _stated(cell)]
                if hexes:
                    dark = _stated(row[night]) if night is not None and len(row) > night else []
                    out.append(Accent(row[who], hexes[0], dark[0] if dark else hexes[0],
                                      row[plate].lower() if plate is not None and len(row) > plate else ""))
        return out

    @cached_property
    def accent_owners(self):
        """{hex: the products it marks}; two products may share an accent."""
        owners = {}
        for a in self.accents:
            for h in {a.light, a.night}:
                owners.setdefault(h, []).append(a.product)
        return owners

    @cached_property
    def pairings(self):
        """Every row of Contrast Pairings that names two colours."""
        out = []
        for table in markdown.tables_under(self.text("colors.md"), "Contrast Pairings"):
            ratio = table.column("ratio", "contrast")
            for row in table.rows:
                hexes = _stated(" ".join(row))
                if len(hexes) >= 2 and " on " in " ".join(row):
                    out.append(Pairing(hexes[0], hexes[1], _pair_class(row[-1]), row[ratio] if ratio is not None and len(row) > ratio else ""))
        return out

    @cached_property
    def pairs(self):
        """{(foreground, background): class} from Contrast Pairings."""
        return {(p.foreground, p.background): p.kind for p in self.pairings}

    # ---- layout and surface -----------------------------------------------------------------------

    @cached_property
    def root_px(self):
        """The root font size typography.md states, else the browser's 16px."""
        m = re.search(r"html\s*\{[^}]*font-size:\s*([\d.]+)px", self.text("typography.md"))
        return float(m.group(1)) if m else 16.0

    def _px_rows(self, name, heading, column, read):
        found = [read(value, self.root_px) for _, value in self._rows(name, heading, ("token", "name"), column)]
        return sorted({v for v in found if v is not None})

    @cached_property
    def spacing(self):
        """The spacing steps layout.md lists, in px."""
        return self._px_rows("layout.md", "Spacing Scale", "value", cssvalues.px)

    @cached_property
    def spacing_unit(self):
        """The base unit layout.md states in words, in px, or None."""
        text = re.sub(r"[`*]", "", markdown.section(self.text("layout.md"), "Spacing Scale"))
        return next((float(m.group(1)) for m in (p.search(text) for p in _UNIT) if m), None)

    @cached_property
    def breakpoints(self):
        found = {cssvalues.px(re.sub(r"^[<>=\s]+|\+$", "", cell), self.root_px)
                 for (cell,) in self._rows("layout.md", "Breakpoints", ("breakpoint", "value", "width"))}
        return sorted(v for v in found if v)

    @cached_property
    def radii(self):
        return self._px_rows("components.md", "Radius Scale", "value",
                             lambda text, root: cssvalues.radius_px(cssvalues.as_radius(text) or "", root))

    @cached_property
    def strokes(self):
        return self._px_rows("components.md", "Border Strokes", "value",
                             lambda text, root: cssvalues.px(cssvalues.as_stroke(text) or "", root))

    @cached_property
    def shadows(self):
        out = []
        for table in markdown.tables_under(self.text("components.md"), "Shadow Recipes"):
            name, value, night = table.column("token", "name"), table.column("value"), table.column("night")
            for row in table.rows:
                if value is None or len(row) <= value or not cssvalues.as_shadow(row[value]):
                    continue
                dark = cssvalues.as_shadow(row[night]) if night is not None and len(row) > night else None
                out.append(Recipe(row[name] if name is not None else "", cssvalues.as_shadow(row[value]), dark))
        return out

    @cached_property
    def shadow_tints(self):
        """Colours the Shadow Recipes section names: a shadow may use one even
        when the palette does not hold it. "rgba(5, 8, 6, …)" leaves alpha open."""
        text = markdown.section(self.text("components.md"), "Shadow Recipes")
        triples = re.findall(r"rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)", text)
        functions = {c.hex for c in map(colour.parse, colour.FUNCTION.findall(text)) if c and c.hex}
        return functions | set(_hexes(text)) | {"#%02X%02X%02X" % tuple(map(int, t)) for t in triples if max(map(int, t)) <= 255}

    @cached_property
    def easings(self):
        """The easings the Motion Tokens table states, in canonical form."""
        return {cssvalues.canonical(value) for (value,) in self._rows("components.md", "Motion Tokens", "value") if cssvalues.EASE.fullmatch(value)}

    # ---- type -------------------------------------------------------------------------------------

    @cached_property
    def faces(self):
        out = []
        for text in self._layered("typography.md"):
            for table in markdown.tables_under(text, "Font Families"):
                role, family = table.column("role"), table.column("font family", "family", "font")
                weight, style, synthesis = table.column("weight", "weights"), table.column("style", "styles"), table.column("synthesis")
                if role is None or family is None:
                    continue
                for row in table.rows:
                    cells = [row[at] if at is not None and len(row) > at else "" for at in (role, family, weight, style, synthesis)]
                    if cells[1]:
                        out.append(Face(cells[0], cells[1].strip("'\""), cells[2], cells[3], cells[4].lower()))
        return out

    @cached_property
    def families(self):
        """The brand's families, each once, in the order typography.md names them."""
        seen = {}
        for f in self.faces:
            seen.setdefault(f.family.lower(), f.family)
        return seen

    @cached_property
    def type_sizes(self):
        """Every size the type scale lists, in px, the ends of a clamp() included."""
        found = set()
        for (value,) in self._rows("typography.md", "Type Scale", "size"):
            inside = re.sub(r"^(?:clamp|min|max)\((.*)\)$", r"\1", value)
            found |= {size for size, _ in cssvalues.lengths(inside, self.root_px)}
        return sorted(found)

    # ---- words ------------------------------------------------------------------------------------

    @cached_property
    def forbidden_terms(self):
        return [(term, use) for term, use in self._rows("voice.md", "Forbidden Terms", "term", "use instead") if term]

    @cached_property
    def terminology(self):
        """(word to avoid, the canonical term) pairs."""
        return [(word.strip().strip("\"“”"), use) for use, words in self._rows("voice.md", "Terminology", "use", "not")
                for word in words.split(",") if word.strip().strip("\"“”")]

    @cached_property
    def bans_em_dashes(self):
        return any(_EM_DASH_BAN.search(t) for t in self._layered("voice.md"))

    @cached_property
    def lowercase_products(self):
        """The product names, when voice.md says they are written in lowercase."""
        if not any(_LOWERCASE_NAMES.search(re.sub(r"[*`]", "", t)) for t in self._layered("voice.md")):
            return []
        return sorted({a.product.lower() for a in self.accents})

    # ---- components -------------------------------------------------------------------------------

    @cached_property
    def contracts(self):
        """The contracts that cover an element."""
        out = []
        for path in sorted(p for p in self.files if p.startswith("components/")):
            homes = [Home(file, [n.strip() for n in names.split(",") if n.strip()], [c for c in css.split_list(covers) if c])
                     for table in markdown.tables_under(self.text(path), "Home") for file, names, covers in table.pairs("file", "class", "covers") if file]
            if any(h.covers for h in homes):
                out.append(Contract(path, homes))
        return out

    @cached_property
    def garden_row(self):
        """The reference garden footer's HTML from components.md, or ''."""
        return next((f for f in markdown.fences(self.text("components.md")) if 'class="gf-garden"' in f and "<nav" in f), "")

    # ---- the committed tokens ---------------------------------------------------------------------

    @cached_property
    def tokens(self):
        """tokens.css as ({name: value}, {name: value}): light, and the dark
        theme's overrides."""
        light, dark = {}, {}
        for b in css.parse(self.text("tokens.css")).blocks:
            into = light if _is_light(b.chain) else dark
            into.update((d.name, d.value) for d in b.declarations if d.name.startswith("--"))
        return light, dark


def _hexes(text):
    return [colour.parse(m.group(0)).hex for m in re.finditer(colour.HEX.pattern + r"(?![\w-])", text)]


def _stated(text):
    """The colours a row or a cell states, in order: its hexes, else what its
    colour functions come to."""
    return _hexes(text) or [c.hex for c in map(colour.parse, colour.FUNCTION.findall(text)) if c and c.hex]


def _pair_class(cell):
    return next((name for name in ("decorative", "large", "reading") if name in cell.lower()), "")
