"""Reading the brand's markdown: headings, tables and code fences.

Every reader of a brand file goes through these functions, so one table is
never read two ways. Tables are read by their header names, never by column
position. HTML comments (the templates' guidance) are not content.
"""
import re
from collections import namedtuple

_COMMENT = re.compile(r"<!--.*?-->", re.S)
_HEADING = re.compile(r"(#{1,6})\s+(.*?)\s*#*\s*$")
_FENCE = re.compile(r"\s*(```+|~~~+)")
_CELL = re.compile(r"(?<!\\)\|")


class Table(namedtuple("Table", "header rows")):
    """header holds lowercased names; each row is a list of cell texts."""

    def column(self, *names):
        """The index of the first of these header names the table has, or None."""
        return next((self.header.index(n) for n in names if n in self.header), None)

    def pairs(self, *columns):
        """One tuple of cells per row, for columns given as names or tuples of
        alternative names. Empty when a column is missing from the header."""
        at = [self.column(*(c if isinstance(c, tuple) else (c,))) for c in columns]
        if None in at:
            return []
        return [tuple(row[i] for i in at) for row in self.rows if len(row) > max(at)]


def content(md):
    """The text without its HTML comments; line numbers stay."""
    return _COMMENT.sub(lambda m: "\n" * m.group(0).count("\n"), md)


def fences(md):
    """The body of every code fence, in order."""
    out, body, mark = [], None, ""
    for line in content(md).split("\n"):
        m = _FENCE.match(line)
        if body is None and m:
            body, mark = [], m.group(1)
        elif m and m.group(1).startswith(mark):
            out.append("\n".join(body) + "\n")
            body = None
        elif body is not None:
            body.append(line)
    if body:
        out.append("\n".join(body) + "\n")
    return out


def _outside_fences(md):
    mark = None
    for line in content(md).split("\n"):
        m = _FENCE.match(line)
        if mark is None and m:
            mark = m.group(1)
            yield ""
        elif mark is not None:
            if m and m.group(1).startswith(mark):
                mark = None
        else:
            yield line


def section(md, heading):
    """The text under the first heading that starts with these words, down to
    the next heading of its own level or higher, code fences left out."""
    level, lines = 0, []
    for line in _outside_fences(md):
        m = _HEADING.match(line)
        if m and level and len(m.group(1)) <= level:
            break
        if m and not level and m.group(2).lower().startswith(heading.lower()):
            level = len(m.group(1))
        elif level:
            lines.append(line)
    return "\n".join(lines)


def _cells(line):
    parts = _CELL.split(line.strip())
    parts = parts[1:] if parts and not parts[0].strip() else parts
    parts = parts[:-1] if parts and not parts[-1].strip() else parts
    return [p.replace("\\|", "|").replace("`", "").strip() for p in parts]


def _is_rule(cells):
    return any(cells) and all(re.fullmatch(r":?-+:?", c) for c in cells if c)


def tables(text):
    """Every table in this text."""
    out, block = [], []
    for line in list(_outside_fences(text)) + [""]:
        if line.lstrip().startswith("|"):
            block.append(_cells(line))
        elif block:
            if len(block) >= 2:
                out.append(Table([c.lower() for c in block[0]], [r for r in block[1:] if not _is_rule(r)]))
            block = []
    return out


def tables_under(md, heading):
    return tables(section(md, heading))
