"""content: what is not true yet. An error in production; a note in a mockup,
where believable filler is how a design gets judged."""
import re

from ..findings import finding

_KEEP = " or keep this page under a mockup path."
_DUMMIES = (  # what gives a dummy away, its rule, and what to say of it
    (re.compile(r"lorem ipsum|your (?:text|name|company|title|email|copy|headline) here"
                r"|\[(?:company|product|customer|client|first|last|your)[^\]\n]*\]", re.I),
     "content/placeholder", "placeholder copy. Write the real words,"),
    (re.compile(r"(?<!\d)(?:\(555\) ?|555[-. ])\d{3,4}(?:[-. ]\d{4})?(?!\d)"),
     "content/dummy-contact", "{} is a dummy phone number (555). Use a real one,"),
    (re.compile(r"[a-z0-9._%+-]+@example\.(?:com|org|net)", re.I),
     "content/dummy-contact", "{} is a dummy address (example.com). Use a real one,"),
    (re.compile(r"(?<![a-z])(?:john|jane) doe(?![a-z])", re.I),
     "content/dummy-contact", "John or Jane Doe is a dummy name. Use a real one,"),
)


def check(subject):
    page = subject.page
    level = "note" if subject.stage == "mockup" else "error"
    if page.kind == "css":
        return
    for at, text, name in [(0, page.words, "")] + page.shown_attributes:
        for pattern, rule, message in _DUMMIES:
            if name == "placeholder" and rule == "content/dummy-contact":
                continue  # an empty field shows an example, and example.com is reserved for them
            for m in pattern.finditer(text):
                yield finding(rule, level, page.line(at + m.start()), message.replace("{}", m.group(0)) + _KEEP)
    for tag in page.live_tags:
        if tag.get("href") == "#":
            yield finding("content/dead-link", level, page.line(tag.start), "href=\"#\" goes nowhere. Link the real page," + _KEEP)
