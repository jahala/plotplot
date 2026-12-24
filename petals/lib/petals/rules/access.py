"""access: what the source of a page shows about who can use it.

Each rule locks a real person out when broken, so each is an error in every
stage. Quoted markup is not judged, and neither is a tag whose attributes come
from {...props}, which the source does not show.
"""
import re

from ..findings import error

_VISIBLE = re.compile(r"outline(?:-color|-style|-width)?|box-shadow|border(?:-.+)?|stroke(?:-width)?|background(?:-color)?|text-decoration(?:-.+)?|fill")
_OFF = re.compile(r"(?:none|0(?:px)?)(?:\s*!important)?$")
_NO_FIELD = ("hidden", "submit", "button", "reset", "image")


def check(subject):
    page = subject.page
    yield from _tags(page)
    yield from _focus(page)


# ---- tags -----------------------------------------------------------------------------------------

def _tags(page):
    tags = page.live_tags
    names = [t.name.lower() if page.kind != "script" else t.name for t in tags]
    labelled = {t.get("for", "htmlFor") for t in tags}
    wraps = []  # one entry per open <label>: whether it labels what it wraps
    for i, (tag, name) in enumerate(zip(tags, names)):
        line = page.line(tag.start)
        if name == "label" and tag.closing:
            wraps = wraps[:-1]
        elif name == "label":
            wraps.append(tag.get("for", "htmlFor") is None)
        if tag.closing or tag.spread:
            continue
        if name == "img" and tag.get("alt") is None:
            yield error("access/img-alt", line, "an image without alt text. Screen readers read out the file name; describe what it shows, or set "
                        "alt=\"\" for decoration.")
        elif name in ("input", "select", "textarea"):
            hidden = name == "input" and (tag.get("type") or "").lower() in _NO_FIELD
            if not (hidden or any(wraps) or _named(tag) or (tag.get("id") and tag.get("id") in labelled)):
                yield error("access/unlabelled-field", line, "a form field without a label. A placeholder vanishes as people type; add a <label for>, "
                            "or aria-label.")
        elif name == "button" and not tag.selfclosing and not _named(tag) and not _has_words(page, tags, names, i):
            yield error("access/unnamed-button", line, "a button with no name. Screen readers say only \"button\"; add text, or aria-label.")
        elif name in ("div", "span") and tag.get("onclick", "onClick", "@click", "on:click", "v-on:click") is not None:
            if tag.get("role") is None or tag.get("tabindex", "tabIndex") is None:
                yield error("access/fake-button", line, "a clickable <%s>. Keyboard users cannot reach or press it; use a <button>." % name)
        elif name == "meta" and (tag.get("name") or "").lower() == "viewport":
            why = _zoom_block((tag.get("content") or "").lower())
            if why:
                yield error("access/zoom-blocked", line, "the viewport blocks zooming (%s). People who need larger text cannot zoom in; remove it." % why)


def _named(tag):
    return bool(tag.get("aria-label")) or tag.get("aria-labelledby", "title") is not None


def _has_words(page, tags, names, at):
    """Whether anything between a button's tags gives it a name."""
    start = tags[at].end
    for tag, name in zip(tags[at + 1:], names[at + 1:]):
        if re.sub(r"&nbsp;|&#160;|\s", "", page.markup[start:tag.start]) or (name == "img" and tag.get("alt")) or _named(tag):
            return True
        if tag.closing and name == "button":
            return False
        start = tag.end
    return True  # its closing tag is not in this file


def _zoom_block(content):
    m = re.search(r"user-scalable\s*=\s*(?:no|0)\b", content)
    if m:
        return m.group(0)
    m = re.search(r"maximum-scale\s*=\s*([\d.]+)", content)
    return m.group(0) if m and float(m.group(1)) < 2 else ""


# ---- focus ----------------------------------------------------------------------------------------

def _focus(page):
    drawn = [b for b in page.blocks if ":focus-visible" in b.selector and _draws(b)]
    for block in page.blocks:
        if not _OFF.match(block.value("outline", "outline-style", "outline-width") or "") or ":focus:not(:focus-visible)" in block.selector:
            continue
        if _draws(block):
            continue
        if ":focus-visible" in block.selector:
            # Taken away exactly where a keyboard user arrives: only a style on
            # the same element, or inside it, gives the focus back.
            element = block.selector.split(":focus-visible")[0].strip()
            excused = any(b.selector.strip().startswith(element + ":focus-visible") for b in drawn)
        else:
            excused = bool(drawn)
        if not excused:
            yield error("access/focus-removed", page.line(block.start), "focus outline removed with no :focus-visible style. Keyboard users lose their "
                        "place; restore it with :focus-visible.")


def _draws(block):
    """Whether a rule sets anything a person sees."""
    return any(_VISIBLE.fullmatch(d.name) and not _OFF.match(d.value) for d in block.declarations)
