"""Judging one page by one brand. Pure: text and a Brand in, findings out."""
import re

from . import tokens
from .brand import BrandError
from .findings import DIMENSIONS, dimension
from .page import Page
from .rules import Subject, access, color, content, layout, reuse, surface, typography, voice
from .rules import tokens as token_rules
from .themes import Themes

_RULES = (color, layout, surface, voice, typography, content, access, reuse, token_rules)
_ALLOW = re.compile(r"petals-allow\s+([\w-]+/[\w-]+)[ \t]*:?[ \t]*(.*?)\s*(?:-->|\*/|\Z)", re.S)


def judge(name, text, brand, stage="production", home=""):
    """(findings, what to tell the caller about markers that allow nothing).
    home is the file's path from the project root, as a contract names it."""
    page = Page(name, text)
    subject = Subject(page, brand, Themes(page, brand, _dark_selectors(brand)[0]), stage, home)
    found = {}
    for rule in _RULES:
        for finding in rule.check(subject):
            found.setdefault((finding.rule, finding.line, finding.message), finding)
    allowed, complaints = _allowances(page)
    order = sorted(found.values(), key=lambda f: (f.line or float("inf"), DIMENSIONS.index(dimension(f))))
    return [_allow(f, allowed.get((f.rule, f.line))) for f in order], complaints


def _dark_selectors(brand):
    """(the brand's dark selectors, ""), or (None, why they cannot be read). The
    rest of the page is still judged; brand_warnings says why."""
    try:
        return brand.dark_selectors, ""
    except BrandError as why:
        return None, str(why)


def _allow(finding, reason):
    """A finding someone allowed stays on the record, as a note with the reason."""
    return finding._replace(level="note", reason=reason, reason_in_source=True) if reason else finding


def _allowances(page):
    """The page's own petals-allow comments, as {(rule, line): reason}. One
    covers its own line, or the next when it stands on a line alone."""
    allowed, complaints = {}, []
    for at, text in page.comments:
        for m in _ALLOW.finditer(text):
            last = page.line(at + len(text) - 1)
            alone = not (page.text[:at].rsplit("\n", 1)[-1] + page.text[at + len(text):].split("\n", 1)[0]).strip(" \t{}")
            if m.group(2):
                allowed[m.group(1), last + 1 if alone else last] = " ".join(m.group(2).split())
            else:
                complaints.append("line %d: petals-allow %s has no reason, so it allows nothing" % (page.line(at), m.group(1)))
    return allowed, complaints


def brand_warnings(brand):
    """What is wrong with the brand folder itself, found while judging by it."""
    out = []
    dark, why = _dark_selectors(brand)
    if dark is None:
        out.append("the brand's dark theme is not read, so night shadows and the brand's own dark selector are not judged: %s" % why)
    return out + tokens.drift(brand)
