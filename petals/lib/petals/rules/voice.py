"""voice: forbidden terms, terminology, product names and em dashes, in the
words people read and in comments, which get copied into pages."""
import re

from ..findings import error, warning

# A line that quotes the rule ("never say …") or marks a bad example breaks nothing.
_QUOTES_THE_RULE = re.compile(r"\bnever\b|use instead|forbidden|class=\"no\"|class=\"ba bad\"", re.I)
_MARKER = re.compile(r"petals-allow.*")  # an allowance names a rule and a reason; it quotes nothing
_DASH = re.compile(r"—|&mdash;|&#8212;|&#x2014;", re.I)
_GAP = r"[ \t\r\n]+"  # a phrase may wrap onto the next line


def check(subject):
    page, brand = subject.page, subject.brand
    texts = [(0, page.words, False)] + [(at, text, False) for at, text in page.spoken_attributes] + [(at, text, True) for at, text in page.comments if "petals-allow" not in text]
    for at, text, comment in texts:
        for finding in _terms(page, brand, at, text):
            if not _QUOTES_THE_RULE.search(_MARKER.sub("", page.line_text(finding.line))):
                yield finding
        if brand.bans_em_dashes:
            yield from _em_dashes(page, at, text, comment)


def _terms(page, brand, at, text):
    for term, instead in brand.forbidden_terms:
        for m in _find(r"(?<![a-z])%s", term, text):
            yield error("voice/forbidden-term", page.line(at + m.start()), "\"%s\" is a forbidden term. Use \"%s\" instead." % (term, instead), instead)
    for word, canonical in brand.terminology:
        # a whole word, and not the tail of a domain (plotplot.ai)
        for m in _find(r"(?<![a-z.])%s(?![a-z])", word, text):
            yield warning("voice/terminology", page.line(at + m.start()), "\"%s\": use the canonical term \"%s\" (voice.md Terminology)."
                          % (word.lower(), canonical), canonical)
    for name in brand.lowercase_products:
        for m in _find(r"(?<![a-z])%s(?![a-z])", name, text):
            if m.group(0) != name:
                yield warning("voice/casing", page.line(at + m.start()), "\"%s\": product names are lowercase, always (voice.md)." % m.group(0), name)


def _find(pattern, phrase, text):
    return re.finditer(pattern % _GAP.join(re.escape(w) for w in phrase.split()), text, re.I)


def _em_dashes(page, at, text, comment):
    for m in _DASH.finditer(text):
        line = page.line(at + m.start())
        if comment:
            yield warning("voice/em-dash", line, "em dash in a comment. voice.md bans em dashes in copy, and copied comments are how they spread.")
        else:
            yield error("voice/em-dash", line, "em dash in copy. voice.md bans em dashes: use a comma, a full stop, or a colon.")
