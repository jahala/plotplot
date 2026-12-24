"""The page: one file taken apart once, so every rule reads the same parts.

Page(name, text) is pure. It finds the comments, the stylesheets, the tags with
their attributes, the inline styles, the words people read and the colours
written outside CSS. Every part keeps its offset in the file, and line() turns
an offset into the line number a finding names.
"""
import bisect
import re
from collections import namedtuple
from functools import cached_property

from . import colour, css, templates, utilities

Attribute = namedtuple("Attribute", "value start braced")
Style = namedtuple("Style", "declarations start")
# A colour written somewhere: its text, its place, and the property it is set on.
Literal = namedtuple("Literal", "text start property")
Use = namedtuple("Use", "name start fallback")
# The file split up: comments and sheets as (offset, text), scripts as ranges,
# and markup, the file with all of those blanked.
Parts = namedtuple("Parts", "comments sheets scripts markup")

KINDS = {
    "markup": ("html", "htm", "svg", "xhtml"),
    "component": ("vue", "svelte", "astro"),
    "css": ("css", "scss", "less"),
    "script": ("jsx", "tsx", "js", "ts", "mjs"),
    "markdown": ("md", "markdown"),
}
# Attributes that name or address things, so a "#abc" in one is never a colour.
_NAMING = re.compile(r"(?:xlink:)?href|id|class|className|src|srcset|name|for|htmlFor|action|alt|title|content|value"
                     r"|placeholder|key|rel|type|role|d|points|transform|aria-[\w-]+|data-[\w-]+|on[A-Z:].*", re.I)
# Attributes a person reads or follows, for the content rules.
_READ = ("href", "placeholder", "alt", "title", "value", "aria-label", "content")
_QUOTED = ("pre", "code", "kbd", "samp")
_INLINE = ("a", "abbr", "b", "bdi", "cite", "em", "i", "mark", "q", "s", "small", "span", "strong", "sub", "sup", "time", "u", "wbr")
_VOID = ("area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr")
_UNITLESS = ("line-height", "font-weight", "opacity", "z-index", "flex", "flex-grow", "flex-shrink", "order", "zoom")
_BREAK = "\0"  # stands where a block tag was, so no phrase is read across it

_HTML_COMMENT = re.compile(r"<!--.*?(?:-->|\Z)", re.S)
_EMBEDDED = re.compile(r"(<!--.*?(?:-->|\Z))|(<(style|script)\b(?:[^>\"']|\"[^\"]*\"|'[^']*')*>)(.*?)(?=</\3\s*>|\Z)", re.S | re.I)
_TAG = re.compile(r"<(/?)([A-Za-z][\w.:-]*)(?=[\s/>])")
_ATTRIBUTE = re.compile(r"\s*([^\s=/>{}\"']+)(?:\s*=\s*(\"[^\"]*\"|'[^']*'|(?=\{)|[^\s>{\"']+))?")
_STRING = re.compile(r"\"((?:\\.|[^\"\\\n])*)\"|'((?:\\.|[^'\\\n])*)'|`((?:\\.|[^`\\])*)`", re.S)
_ADDRESS = re.compile(r"(?:\bhash\s*=+\s*|\b(?:querySelector(?:All)?|closest|matches|\$)\(\s*|\b(?:href|to|id|url)\s*[:=]\s*)"
                      r"(?:\"[^\"\n]*\"|'[^'\n]*'|`[^`]*`)|\b(?:from|import|require\()\s*(?:\"[^\"\n]*\"|'[^'\n]*')")
_URL = re.compile(r"url\((?:\"[^\"]*\"|'[^']*'|[^)]*)\)|data:[^\"'()\s]*", re.I)
_LITERAL = re.compile(r"(?<![\w&-])" + colour.HEX.pattern + r"(?![\w-])|(?<![\w-])" + colour.FUNCTION.pattern, re.I)
# A word is a colour only where CSS takes one: "tan" is also a font and "red" a class.
_NAMED = re.compile(r"(?<![\w-])(?:%s)(?![\w(-])" % "|".join(colour.NAMED), re.I)
_PAINTED = re.compile(r"color|fill|stroke|(?:[\w-]+-)?color|background(?:-image)?|border(?:-(?:top|right|bottom|left|block|inline)(?:-(?:start|end))?)?"
                      r"|outline|column-rule|(?:box|text)-shadow|text-decoration|text-emphasis")
_PAINTED_ATTRIBUTE = re.compile(r"fill|stroke|stop-?color|flood-?color|lighting-?color", re.I)
_CSS_STRING = re.compile(r"\"[^\"]*\"|'[^']*'")
_VAR = re.compile(r"var\(\s*(--[\w-]+)\s*(,)?")


class Tag(namedtuple("Tag", "name attributes start end closing selfclosing quoted spread")):
    """One tag. quoted is True inside <pre>, <code>, <kbd> or <samp>; spread is
    True when {...props} may set attributes the source does not show."""

    def get(self, *names):
        """The value of the first of these attributes, or None. Vue writes a
        bound one with a colon in front."""
        return next((self.attributes[n].value for name in names for n in (name, ":" + name) if n in self.attributes), None)

    @property
    def classes(self):
        return (self.get("class", "className") or "").split()


def keep(text, ranges):
    """The text with only these ranges left; the rest is blanked, so offsets
    and lines hold."""
    out, at = [], 0
    for start, end in sorted(ranges):
        start = max(start, at)
        if end > start:
            out += [css.blank(text[at:start]), text[start:end]]
            at = end
    return "".join(out) + css.blank(text[at:])


def without(text, ranges):
    """The text with these ranges blanked."""
    out, at = [], 0
    for start, end in sorted(ranges):
        start = max(start, at)
        if end > start:
            out += [text[at:start], css.blank(text[start:end])]
            at = end
    return "".join(out) + text[at:]


def kind_of(name):
    ending = name.rsplit(".", 1)[-1].lower()
    return next((kind for kind, endings in KINDS.items() if ending in endings), "text")


class Page:
    def __init__(self, name, text):
        self.name = name
        self.text = text.replace("\r\n", " \n")
        self.kind = kind_of(name)
        self._starts = [0] + [m.end() for m in re.finditer("\n", self.text)]
        # A file other files style or feed: what it uses may be defined elsewhere.
        self.is_fragment = self.kind not in ("markup", "markdown", "text")

    def line(self, offset):
        return bisect.bisect_right(self._starts, offset)

    def line_text(self, number):
        end = self._starts[number] if number < len(self._starts) else len(self.text)
        return self.text[self._starts[number - 1]:end]

    # ---- the parts of the file --------------------------------------------------------------------

    @cached_property
    def _parts(self):
        text = self.text
        if self.kind == "css":
            code, comments = css.split_comments(text, self.name.endswith(("scss", "less")))
            return Parts(comments, [(0, code)], [], css.blank(text))
        if self.kind == "script":
            code, comments = css.split_comments(text, True)
            found = templates.stylesheets(code)
            markup = without(code, [r for sheet in found for r in sheet.ranges])
            return Parts(comments, [(sheet.start, sheet.text) for sheet in found], [(0, len(text))], markup)
        comments, styles, scripts = [], [], []
        if self.kind == "markdown":
            text = _blank_code(text)
        front = re.match(r"\s*---\n.*?\n---", text, re.S) if self.name.endswith(".astro") else None
        if front:
            scripts.append(front.span())
        for m in _EMBEDDED.finditer(text, front.end() if front else 0):
            if m.group(1):
                comments.append((m.start(), m.group(1)))
                continue
            into = styles if m.group(3).lower() == "style" else scripts
            into.append(m.span(4))
        sheets = []
        for ranges, slashes in ((styles, 'lang="scss"' in text), (scripts, True)):
            for start, end in ranges:
                code, found = css.split_comments(text[start:end], slashes)
                comments += [(start + at, body) for at, body in found]
                if ranges is styles:
                    sheets.append((start, code))
        gone = [(at, at + len(body)) for at, body in comments]
        return Parts(sorted(comments), sheets, scripts, without(text, gone + styles + scripts))

    @property
    def comments(self):
        """Every comment, as (offset, text)."""
        return self._parts.comments

    @property
    def sheets(self):
        """Every stylesheet in the file, as (offset, text without comments)."""
        return self._parts.sheets

    @property
    def markup(self):
        """The file without its comments, stylesheets and scripts."""
        return self._parts.markup

    # ---- tags -------------------------------------------------------------------------------------

    @cached_property
    def tags(self):
        """Every tag in the markup, in order, attributes parsed."""
        out, at, quoted = [], 0, []
        while True:
            m = _TAG.search(self.markup, at)
            if not m:
                return out
            closing, name = bool(m.group(1)), m.group(2)
            attributes, spread, end = _attributes(self.markup, m.end())
            closed = self.markup[:end].endswith("/>")
            if closing and quoted and quoted[-1] == name.lower():
                quoted.pop()
            out.append(Tag(name, attributes, m.start(), end, closing, closed, bool(quoted), spread))
            if not closing and not closed and name.lower() in _QUOTED:
                quoted.append(name.lower())
            at = end

    @cached_property
    def live_tags(self):
        """The tags that are part of the page, quoted markup left out."""
        return [t for t in self.tags if not t.quoted]

    # ---- styles -----------------------------------------------------------------------------------

    @cached_property
    def blocks(self):
        """Every CSS block of every stylesheet in the file."""
        return [b for start, text in self.sheets for b in templates.blocks(text, start)]

    @cached_property
    def inline_styles(self):
        """Every style attribute, HTML's and JSX's, as declarations."""
        out = []
        for tag in self.tags:
            style = tag.attributes.get("style")
            if style and style.value:
                read = _object_declarations if style.braced else css.declarations
                out.append(Style(read(style.value, style.start), tag.start))
        return out

    @cached_property
    def declarations(self):
        """Every declaration in the file with the block it sits in, or None."""
        return ([(d, b) for b in self.blocks for d in b.declarations]
                + [(d, None) for s in self.inline_styles for d in s.declarations]
                + [(d, None) for d in self.utilities])

    @cached_property
    def utilities(self):
        """What the arbitrary values in utility classes set, p-[13px] for one."""
        return [css.Declaration(name, value, at, at + inside) for at, word in self.classes
                for name, value, inside in utilities.arbitrary(word)]

    @cached_property
    def colours(self):
        """Every colour written in the file, custom property values among them."""
        out = [Literal(m.group(0), d.value_start + m.start(), d.name)
               for d, _ in self.declarations for m in (*_LITERAL.finditer(_blank_urls(d.value)), *_named(d))]
        for tag in self.tags:
            for name, a in tag.attributes.items():
                if name != "style" and a.value and not _NAMING.fullmatch(name) and not (self.kind == "script" and a.braced):
                    out += [Literal(m.group(0), a.start + m.start(), name) for m in _LITERAL.finditer(_blank_urls(a.value))]
                    if _PAINTED_ATTRIBUTE.fullmatch(name) and a.value.strip().lower() in colour.NAMED:
                        out.append(Literal(a.value.strip(), a.start + a.value.index(a.value.strip()), name))
        if self.kind in ("script", "component"):
            out += self._script_colours()
        elif self.kind in ("markdown", "text"):
            out += [Literal(m.group(0), m.start(), "") for m in _LITERAL.finditer(without(self.markup, [(t.start, t.end) for t in self.tags]))
                    if not re.fullmatch(r"#\d{3,4}", m.group(0)) and self.markup[m.start() - 1:m.start()] not in ("(", "/")]
        return sorted(out, key=lambda c: c.start)

    def _script_colours(self):
        """Colours in program text: a constant, a style object. The colours of
        a page's own <script> are data, so only files that are script count."""
        taken = [(a.start, a.start + len(a.value)) for t in self.tags for n, a in t.attributes.items()
                 if a.value and (n == "style" or not a.braced or _NAMING.fullmatch(n))]
        gone = taken + [(at, at + len(body)) for at, body in self.comments]
        # a script file's own text is its markup: its stylesheets are read as CSS
        text = without(self.markup if self.kind == "script" else keep(self.text, self._parts.scripts), gone)
        text = _blank_urls(_ADDRESS.sub(lambda m: css.blank(m.group(0)), text))
        out = []
        for m in _LITERAL.finditer(text):
            before = re.split(r"[;{\"'`\n]", text[max(0, m.start() - 200):m.start()].rstrip("\"'`"))[-1]
            out.append(Literal(m.group(0), m.start(), re.sub(r"\s*[:=].*", "", before, flags=re.S).strip()))
        return out

    # ---- custom properties ------------------------------------------------------------------------

    @cached_property
    def defined(self):
        """Every custom property the file defines, in CSS or from a script."""
        names = {d.name for d, _ in self.declarations if d.name.startswith("--")}
        names |= {m.group(1) for b in self.blocks for m in [re.match(r"@property\s+(--[\w-]+)", b.levels[-1])] if m}
        for start, end in self._parts.scripts:
            names |= set(re.findall(r"[\"'`](--[\w-]+)[\"'`]", self.text[start:end]))
        return names

    @cached_property
    def var_uses(self):
        """Every var(--name) in the file's styles and attributes."""
        spots = [(d.value, d.value_start) for d, _ in self.declarations]
        spots += [(a.value, a.start) for t in self.tags for n, a in t.attributes.items() if a.value and n != "style"]
        uses = [Use(m.group(1), at + m.start(), bool(m.group(2))) for text, at in spots for m in _VAR.finditer(text)]
        return sorted(uses, key=lambda u: u.start)

    @cached_property
    def loads_styles(self):
        """Whether the file takes styles from another one, web fonts aside."""
        links = [t.get("href") or "" for t in self.live_tags if t.name == "link" and "stylesheet" in (t.get("rel") or "")]
        links += [href for _, text in self.sheets for href in re.findall(r"@import\s+(?:url\()?[\"']?([^\"')\s;]+)", text)]
        return self.is_fragment or any(not re.search(r"fonts\.(?:googleapis|bunny|gstatic)", href) for href in links)

    @cached_property
    def font_urls(self):
        """Every stylesheet URL that names font families, as (offset, url)."""
        spots = [(a.start, a.value) for t in self.live_tags if t.name == "link" for n, a in t.attributes.items() if n == "href" and a.value]
        spots += [(start + m.start(), m.group(0)) for start, text in self.sheets for m in re.finditer(r"@import[^;]+", text)]
        return [(at, url) for at, url in spots if "family=" in url]

    # ---- utility classes --------------------------------------------------------------------------

    @cached_property
    def classes(self):
        """Every class name in the markup, as (offset, name)."""
        out = []
        for tag in self.live_tags:
            for name in ("class", "className"):
                a = tag.attributes.get(name)
                if not a or not a.value:
                    continue
                spots = [(m.start(m.lastindex), m.group(m.lastindex)) for m in _STRING.finditer(a.value)] if a.braced else [(0, a.value)]
                out += [(a.start + at + m.start(), m.group(0)) for at, text in spots for m in re.finditer(r"\S+", text)]
        return out

    # ---- words ------------------------------------------------------------------------------------

    @cached_property
    def words(self):
        """The words people read, everything else blanked: text between tags,
        and in a script file the strings too. Quoted output and commands
        (<pre>, <code>, <kbd>, <samp>, class="cmd") are not copy."""
        if self.kind == "css":
            return keep(self.text, [(m.start(), m.end()) for d, _ in self.declarations if d.name == "content"
                                    for m in [re.compile(re.escape(d.value)).search(self.text, d.value_start)] if m])
        spots, breaks, at, quoted, depth = [], [], 0, None, 0
        braces = self.kind in ("script", "component")
        for tag in self.tags + [None]:
            end = tag.start if tag else len(self.markup)
            if quoted is None and (self.kind != "script" or depth > 0):
                spots += _outside_braces(self.markup, at, end) if braces else [(at, end)]
            if tag is None:
                break
            at, name = tag.end, tag.name.lower()
            if name not in _INLINE:
                breaks.append(tag.start)
            step = 0 if tag.start not in self._elements else -1 if tag.closing else 1
            depth += step
            if quoted is not None:
                quoted = (quoted[0], quoted[1] + step) if name == quoted[0] else quoted
                quoted = quoted if quoted[1] > 0 else None
            elif step == 1 and (name in _QUOTED or "cmd" in tag.classes):
                quoted = (name, 1)
        if self.kind == "script":
            spots += self._strings()
        out = list(keep(self.markup, spots))
        for b in breaks:
            out[b] = _BREAK
        return "".join(out)

    @cached_property
    def _elements(self):
        """The offsets of tags that open or close an element: a tag whose other
        half is in the file. A TypeScript generic such as <string> has none."""
        found, open_tags = set(), []
        for tag in self.tags:
            if not tag.closing:
                if not tag.selfclosing and tag.name.lower() not in _VOID:
                    open_tags.append(tag)
                continue
            for i in range(len(open_tags) - 1, -1, -1):
                if open_tags[i].name == tag.name:
                    found |= {open_tags[i].start, tag.start}
                    del open_tags[i:]
                    break
        return found

    def _strings(self):
        """The string literals of a script that can be copy."""
        named = [(a.start, a.start + len(a.value)) for t in self.tags for n, a in t.attributes.items()
                 if a.value and n not in _READ]
        text = _ADDRESS.sub(lambda m: css.blank(m.group(0)), without(self.markup, named))
        return [m.span(m.lastindex) for m in _STRING.finditer(text) if m.lastindex]

    @cached_property
    def shown_attributes(self):
        """The attribute values a person reads or follows, as (offset, text, name)."""
        return [(a.start, a.value, n) for t in self.live_tags for n, a in t.attributes.items() if n in _READ and a.value and not a.braced]

    @cached_property
    def spoken_attributes(self):
        """The copy among them: what a screen reader, a tooltip, an empty field
        or a search result says, as (offset, text)."""
        out = []
        for tag in self.live_tags:
            described = tag.name.lower() == "meta" and re.search(r"(?:^|:)(?:description|title|image:alt)$", tag.get("name", "property") or "", re.I)
            out += [(a.start, a.value) for n, a in tag.attributes.items()
                    if a.value and not a.braced and (n in ("alt", "title", "placeholder", "aria-label") or (described and n == "content"))]
        return out


# ---- parsing helpers ------------------------------------------------------------------------------

def _named(d):
    """The colour words in a declaration. A custom property can hold any word,
    so there the word has to be the whole value."""
    if d.name.startswith("--"):
        return [m for m in _NAMED.finditer(d.value) if m.group(0) == d.value.strip()]
    if not _PAINTED.fullmatch(d.name):
        return []
    return _NAMED.finditer(_CSS_STRING.sub(lambda m: css.blank(m.group(0)), _blank_urls(d.value)))


def _blank_urls(text):
    return _URL.sub(lambda m: css.blank(m.group(0)), text)


def _blank_code(text):
    """Markdown with its fenced blocks and inline code blanked."""
    out, mark = [], None
    for line in text.split("\n"):
        m = re.match(r"\s*(```+|~~~+)", line)
        if m and (mark is None or m.group(1).startswith(mark)):
            mark = m.group(1) if mark is None else None
            line = css.blank(line)
        elif mark is not None:
            line = css.blank(line)
        else:
            line = re.sub(r"(`+)(?!`).*?(?<!`)\1(?!`)", lambda c: css.blank(c.group(0)), line)
        out.append(line)
    return "\n".join(out)


def _braces_end(text, at):
    """The offset after the brace that closes the one at this offset."""
    depth = 0
    for m in re.compile(r"\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`|[{}]", re.S).finditer(text, at):
        depth += {"{": 1, "}": -1}.get(m.group(0), 0)
        if depth == 0:
            return m.end()
    return len(text)


def _attributes(text, at):
    """({name: Attribute}, whether props are spread, the offset after the tag)."""
    found, spread = {}, False
    while at < len(text):
        gap = re.compile(r"[\s/]*").match(text, at)
        at = gap.end()
        if text[at:at + 1] == ">":
            return found, spread, at + 1
        if text[at:at + 1] == "{":
            end = _braces_end(text, at)
            spread = spread or "..." in text[at:end]
            at = end
            continue
        m = _ATTRIBUTE.match(text, at)
        if not m or text[at:at + 1] == "<":
            return found, spread, max(at, gap.start())
        value, end = m.group(2), m.end()
        if value == "":
            end = _braces_end(text, m.end())
            found.setdefault(m.group(1), Attribute(text[m.end() + 1:end - 1], m.end() + 1, True))
        elif value is None:
            found.setdefault(m.group(1), Attribute("", m.end(), False))
        else:
            bare = value[1:-1] if value[0] in "\"'" else value
            found.setdefault(m.group(1), Attribute(bare, m.start(2) + (value[0] in "\"'"), False))
        at = end
    return found, spread, at


def _object_declarations(text, offset):
    """The declarations of a JSX style object, named and sized as CSS is."""
    out = []
    body = text.strip()
    at = offset + text.find("{") + 1 if body.startswith("{") else offset
    inner = text[at - offset:text.rfind("}")] if body.startswith("{") else ""
    for m in re.finditer(r"([\w$]+|[\"']--?[\w-]+[\"'])\s*:\s*(\"[^\"]*\"|'[^']*'|`[^`]*`|[^,{}]+)", inner):
        name, value, start = m.group(1).strip("\"'"), m.group(2).strip(), at + m.start(2)
        if not name.startswith("-"):
            name = re.sub(r"[A-Z]", lambda c: "-" + c.group(0).lower(), name)
        if value[0] in "\"'`":
            value, start = value[1:-1], start + 1
        elif re.fullmatch(r"-?[\d.]+", value):
            value += "px" if name not in _UNITLESS and float(value) != 0 else ""
        else:
            continue
        out.append(css.Declaration(name, value, at + m.start(1), start))
    return out


def _outside_braces(text, start, end):
    """The parts of a stretch of JSX text that lie outside {expressions}. An
    expression may open before the stretch, or close after it."""
    spots, at, depth = [], start, 0
    for m in re.compile(r"[{}]").finditer(text, start, end):
        if m.group(0) == "{":
            if depth == 0:
                spots.append((at, m.start()))
            depth += 1
        elif depth == 0:
            spots, at = [], m.end()
        else:
            depth -= 1
            at = m.end()
    return spots + ([(at, end)] if depth == 0 else [])
