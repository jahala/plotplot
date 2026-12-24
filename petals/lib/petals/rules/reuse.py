"""reuse: a control rebuilt by hand where a component contract covers it."""
import re

from ..findings import error


def check(subject):
    page = subject.page
    covering = {}  # selector: the contracts that name it, at any of their homes
    for contract in subject.brand.contracts:
        for selector in dict.fromkeys(s for h in contract.homes for s in h.covers if "." not in s):
            covering.setdefault(selector, []).append(contract)
    # The most specific selector answers for a tag, whatever its file is called:
    # one with an attribute first, then the longer one.
    selectors = sorted(covering, key=lambda s: ("[" not in s, -len(s)))
    for tag in page.live_tags:
        if tag.closing:
            continue
        selector = next((s for s in selectors if _match(s, tag)), None)
        if selector is None:
            continue
        homes = [h for contract in covering[selector] for h in contract.homes]
        if subject.home not in {h.file for h in homes} and not set(tag.classes) & {n.lstrip(".") for h in homes for n in h.names}:
            yield error("reuse/rebuilt-component", page.line(tag.start), "a raw <%s> rebuilds a component. Use %s."
                        % (_match(selector, tag), ", or ".join(map(_where, covering[selector]))))


def _where(contract):
    """A component's classes and where each comes from."""
    return "%s (%s)" % (" or ".join("%s from %s" % (", ".join(h.names) or "it", h.file) for h in contract.homes), contract.path)


def _match(selector, tag):
    """The tag as the selector names it, or None. A selector is a tag, with an
    optional [attribute] or [attribute=value]."""
    m = re.fullmatch(r"([a-z][\w-]*)(?:\[\s*([\w-]+)\s*(?:=\s*[\"']?([^\"'\]]*)[\"']?\s*)?\])?", selector)
    if not m or m.group(1) != tag.name:
        return None
    _, name, value = m.groups()
    if name is None:
        return tag.name
    have = tag.get(name)
    if have is None or (value is not None and have != value):
        return None
    return "%s %s%s" % (tag.name, name, "=" + value if value is not None else "")
