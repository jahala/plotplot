"""Stylesheets kept in a script's template strings.

A template is read as CSS when it parses as one: every block closed, every
prelude a selector or an at-rule, at least one declaration. An html template
gives the <style> elements in it. What a script fills in, ${…}, is unknown
here, so a value with a hole in it is read as a variable nobody defined, and no
rule judges the half that shows.
"""
import re
from collections import namedtuple

from . import css

HOLE = "\ufffc"  # stands where a script fills something in
_FILLED_IN = "var(%s)" % HOLE

# text is as long as the source it came from, its holes marked. ranges are the
# parts of the file that are CSS, so what a hole computes stays program text.
Sheet = namedtuple("Sheet", "start text ranges")
_Template = namedtuple("_Template", "start holes")

_CODE = re.compile(r"\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|[`{}]", re.S)
_TEXT = re.compile(r"\\.|`|\$\{", re.S)
_STYLE = re.compile(r"<style\b[^>]*>(.*?)(?=</style|\Z)", re.S | re.I)
_LONE_HOLE = re.compile(r"^([ \t]*)%s(?=[ \t]*;?[ \t]*$)" % HOLE, re.M)
_CSS_STRING = re.compile(r"\"[^\"]*\"|'[^']*'|url\([^)]*\)")
_BRACKETS = re.compile(r"\[[^\]]*\]|\([^()]*\)")


def stylesheets(code):
    """Every stylesheet in this program text, its comments already blanked."""
    out = []
    for start, end, holes in _templates(code):
        text = _marked(code, start, end, holes)
        found = [(0, len(text))] if _is_css(text) else [m.span(1) for m in _STYLE.finditer(text) if _is_css(m.group(1))]
        out += [Sheet(start + a, text[a:b], _around(holes, start + a, start + b)) for a, b in found]
    return out


def blocks(sheet_text, start):
    """The CSS blocks of a stylesheet, a filled-in value made unknown."""
    found = css.parse(sheet_text, start).blocks
    for block in found:
        block.declarations[:] = [d._replace(value=_FILLED_IN) if HOLE in d.value else d for d in block.declarations]
    return found


def _templates(code):
    """(start, end, [(start, end) of each hole]) of every template string,
    those inside another one's holes too."""
    out, stack, at = [], [], 0  # stack: a _Template, the offset of a "${", or None for a plain brace
    while True:
        in_text = bool(stack) and isinstance(stack[-1], _Template)
        m = (_TEXT if in_text else _CODE).search(code, at)
        if not m:
            return out
        at, token = m.end(), m.group(0)
        if token == "`" and in_text:
            template = stack.pop()
            out.append((template.start, m.start(), template.holes))
        elif token == "`":
            stack.append(_Template(at, []))
        elif token == "${":
            stack.append(m.start())
        elif token == "{":
            stack.append(None)
        elif token == "}" and stack:
            opened = stack.pop()
            if opened is not None:
                stack[-1].holes.append((opened, at))


def _marked(code, start, end, holes):
    """The template's text, each hole a mark and spaces. One alone on its line
    stands for whole declarations or rules, so nothing is left of it."""
    out, at = [], start
    for a, b in holes:
        out += [code[at:a], HOLE, css.blank(code[a + 1:b])]
        at = b
    return _LONE_HOLE.sub(r"\1 ", "".join(out) + code[at:end])


def _around(holes, start, end):
    """The ranges from start to end that lie between the holes."""
    inside = [(a, b) for a, b in holes if start <= a and b <= end]
    return list(zip([start] + [b for _, b in inside], [a for a, _ in inside] + [end]))


def _is_css(text):
    if "{" not in text or re.search(r"<[a-z/!]", _CSS_STRING.sub("", text), re.I):
        return False
    sheet = css.parse(text)
    return (not sheet.problems and any(b.declarations for b in sheet.blocks)
            and all(_is_prelude(b.levels[-1]) for b in sheet.blocks))


def _is_prelude(text):
    """Whether this can stand before a brace in CSS. Code such as "x = {" or
    "f({" cannot."""
    while _BRACKETS.search(text):
        text = _BRACKETS.sub("_", text)
    return bool(text) and not re.search(r"[=()\[\]]", text)
