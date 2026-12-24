"""Reading CSS: comments, blocks and declarations, wherever the lines break.

parse() turns a stylesheet into a flat list of blocks. Each block keeps the
selectors and at-rules around it and its own declarations, with offsets into
the text it came from, so a minified line reads the same as a formatted one.
"""
import re
from collections import namedtuple

Declaration = namedtuple("Declaration", "name value start value_start")
Problem = namedtuple("Problem", "kind selector")

_COMMENT = re.compile(r"/\*.*?(?:\*/|\Z)", re.S)
_COMMENT_OR_TEXT = (r"\"(?:\\.|[^\"\\\n])*\"", r"'(?:\\.|[^'\\\n])*'", r"url\(\s*[^\"'\s)][^)]*\)")
_SKIP = re.compile("|".join((_COMMENT.pattern,) + _COMMENT_OR_TEXT), re.S)
_SKIP_LINE = re.compile("|".join((_COMMENT.pattern, r"(?<!:)//[^\n]*") + _COMMENT_OR_TEXT), re.S)
_TOKEN = re.compile("|".join(_COMMENT_OR_TEXT + (r"#\{[^{}]*\}", r"[{};()]")), re.S)
_DECLARATION = re.compile(r"\s*([-\w$@]+)\s*:\s*(.*?)\s*\Z", re.S)
_WRAPPER = re.compile(r"@(?:layer|supports)\b", re.I)


class Block(namedtuple("Block", "levels declarations start")):
    """levels is every prelude from the outermost block to this one."""

    @property
    def selector(self):
        """The nearest prelude that is a selector, or '' inside at-rules only."""
        return next((p for p in reversed(self.levels) if not p.startswith("@")), "")

    @property
    def chain(self):
        """The block as one line, "@media (…) { :root }". @layer and @supports
        are left out: they do not change which theme a block is."""
        kept = [p for p in self.levels if not _WRAPPER.match(p)]
        return " { ".join(kept) + " }" * (len(kept) - 1)

    def value(self, *names):
        """The last value given to the first of these properties that is set."""
        for name in names:
            for d in reversed(self.declarations):
                if d.name == name:
                    return d.value
        return None


Sheet = namedtuple("Sheet", "blocks problems")


def blank(text):
    """The same length of text with everything but line breaks made spaces."""
    return re.sub(r"[^\n]", " ", text)


def split_comments(text, line_comments=False):
    """(the text with its comments blanked, [(offset, comment text)])."""
    found, out, at = [], [], 0
    for m in (_SKIP_LINE if line_comments else _SKIP).finditer(text):
        if m.group(0).startswith(("/*", "//")):
            found.append((m.start(), m.group(0)))
            out += [text[at:m.start()], blank(m.group(0))]
            at = m.end()
    return "".join(out) + text[at:], found


def one_line(text):
    return " ".join(text.split())


def declaration(text, start):
    m = _DECLARATION.match(text)
    if not m or not m.group(2):
        return None
    return Declaration(m.group(1), m.group(2), start + m.start(1), start + m.start(2))


def parse(text, offset=0, line_comments=False):
    """The blocks of a stylesheet. Offsets are moved by offset, so a <style>
    block reports places in its page."""
    text, _ = split_comments(text, line_comments)
    done, stack, problems = [], [], []
    at = parens = 0

    def take(end):
        d = declaration(text[at:end], offset + at)
        if d and stack:
            stack[-1].declarations.append(d)

    for m in _TOKEN.finditer(text):
        tok = m.group(0)
        if tok == "(":
            parens += 1
        elif tok == ")":
            parens = max(0, parens - 1)
        elif tok == "{":
            prelude = text[at:m.start()]
            lead = len(prelude) - len(prelude.lstrip())
            levels = (stack[-1].levels if stack else ()) + (one_line(prelude),)
            stack.append(Block(levels, [], offset + at + lead))
            done.append(stack[-1])
            at, parens = m.end(), 0
        elif tok == "}":
            take(m.start())
            at, parens = m.end(), 0
            if stack:
                stack.pop()
            else:
                problems.append(Problem("unopened", ""))
        elif tok == ";" and not parens:
            take(m.start())
            at = m.end()
    if stack:
        problems.append(Problem("unclosed", stack[-1].levels[-1]))
    return Sheet(done, problems)


def declarations(text, offset=0):
    """The declarations of a bare list, such as a style attribute."""
    sheet = parse("x{" + text + "}", offset - 2)
    return sheet.blocks[0].declarations if sheet.blocks else []


def split_list(text, separator=","):
    """Split at a separator that is not inside parentheses or quotes."""
    out, depth, at = [], 0, 0
    for m in re.finditer(r"\"[^\"]*\"|'[^']*'|[()]|" + separator, text):
        if m.group(0) == "(":
            depth += 1
        elif m.group(0) == ")":
            depth -= 1
        elif depth == 0 and not m.group(0).startswith(("'", '"')):
            out.append(text[at:m.start()].strip())
            at = m.end()
    return out + [text[at:].strip()]
