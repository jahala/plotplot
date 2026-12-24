"""What a rule reports, and the one table of rule ids.

A finding carries its rule id as data. The message is free text for a person,
so rewording it never changes an id a consumer relies on.
"""
from collections import namedtuple

Rule = namedtuple("Rule", "id description since")
# level is error, warning or note. line is 0 for a finding about the whole file.
# reason is why an allowed finding was allowed: by a comment in the page when
# reason_in_source is True, else by a commit trailer.
Finding = namedtuple("Finding", "rule level line message suggestion reason reason_in_source")

# The dimensions in the order a report lists them.
DIMENSIONS = ("color", "layout", "surface", "voice", "typography", "content", "access", "reuse", "tokens")

RULES = {rule.id: rule for rule in (
    Rule("access/fake-button", "A clickable div or span keyboard users cannot reach", "0.3.0"),
    Rule("access/focus-removed", "A focus outline removed with no visible replacement", "0.3.0"),
    Rule("access/img-alt", "An image without alt text", "0.3.0"),
    Rule("access/unlabelled-field", "A form field without a label", "0.3.0"),
    Rule("access/unnamed-button", "A button with no accessible name", "0.3.0"),
    Rule("access/zoom-blocked", "A viewport that blocks zooming", "0.3.0"),
    Rule("color/contrast", "A text and background pair below its contrast minimum", "0.2.0"),
    Rule("color/off-palette", "A colour that is not in the palette", "0.2.0"),
    Rule("color/product-accent", "Another product's accent in this product's UI", "0.2.0"),
    Rule("content/dead-link", "A link to # in a production page", "0.2.0"),
    Rule("content/dummy-contact", "A dummy phone number, address or name in a production page", "0.2.0"),
    Rule("content/placeholder", "Placeholder copy in a production page", "0.2.0"),
    Rule("layout/breakpoint", "A breakpoint the brand does not document", "0.2.0"),
    Rule("layout/spacing", "Spacing off the scale", "0.2.0"),
    Rule("reuse/rebuilt-component", "A control rebuilt by hand where a component contract covers it", "0.3.0"),
    Rule("surface/garden-row", "A footer garden row that differs from the brand's", "0.2.0"),
    Rule("surface/motion", "An easing that bounces or overshoots", "0.2.0"),
    Rule("surface/radius", "A radius off the radius scale", "0.2.0"),
    Rule("surface/shadow", "A shadow that is not a documented recipe", "0.2.0"),
    Rule("surface/stroke", "A border, outline or ring width off the stroke tokens", "0.2.0"),
    Rule("tokens/drifted", "A brand token written into the page with another value", "0.3.0"),
    Rule("tokens/undefined", "A custom property used but never defined", "0.3.0"),
    Rule("tokens/unknown", "A custom property under the brand's prefix that the brand does not define", "0.3.0"),
    Rule("typography/family", "A font family outside typography.md", "0.2.0"),
    Rule("typography/faux-style", "A weight or italic the face does not have", "0.2.0"),
    Rule("typography/role-weight", "A heading in a weight the brand does not give headings", "0.3.0"),
    Rule("typography/type-scale", "An arbitrary type size off the type scale", "0.3.0"),
    Rule("typography/unloaded-family", "A brand family the page never loads", "0.2.0"),
    Rule("voice/casing", "A product name not in lowercase", "0.2.0"),
    Rule("voice/em-dash", "An em dash where the brand bans them", "0.2.0"),
    Rule("voice/forbidden-term", "A term the brand forbids", "0.2.0"),
    Rule("voice/terminology", "A synonym where the brand has a canonical term", "0.2.0"),
)}


def finding(rule, level, line, message, suggestion=""):
    """A finding under a rule of the table; an unknown id is a bug and raises."""
    return Finding(RULES[rule].id, level, line, message, suggestion, "", False)


def error(rule, line, message, suggestion=""):
    return finding(rule, "error", line, message, suggestion)


def warning(rule, line, message, suggestion=""):
    return finding(rule, "warning", line, message, suggestion)


def dimension(found):
    return found.rule.split("/")[0]


def scale_neighbours(value, steps):
    """The nearest step below and above a value that is off a scale."""
    return max((s for s in steps if s < value), default=None), min((s for s in steps if s > value), default=None)


def did_you_mean(suggestion):
    return " Did you mean %s?" % suggestion if suggestion else ""
