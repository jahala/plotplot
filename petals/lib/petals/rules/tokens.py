"""tokens: the custom properties a page uses and defines, against tokens.css."""
from .. import cssvalues
from ..findings import error, warning


def check(subject):
    yield from _undefined(subject)
    yield from _inlined(subject)


def _undefined(subject):
    """A name with no value anywhere: the browser drops the declaration. When
    another file may define names, only the brand's own can be judged."""
    page, brand = subject.page, subject.brand
    light, dark = brand.tokens
    seen = set()
    for use in page.var_uses:
        if use.fallback or use.name in seen or use.name in page.defined:
            continue
        if page.loads_styles and (not light or not brand.owns(use.name) or use.name in light or use.name in dark):
            continue
        seen.add(use.name)
        yield error("tokens/undefined", page.line(use.start), "var(%s) is used but never defined, so the browser drops the value. Define it, or use a "
                    "token from tokens.css." % use.name)


def _inlined(subject):
    """A brand token written into the page keeps the brand's value."""
    page, brand = subject.page, subject.brand
    light, dark = brand.tokens
    if not light:
        return
    for d, block in page.declarations:
        if not brand.owns(d.name) or d.value.startswith("var("):
            continue
        shadow = d.name.startswith(brand.prefix + "shadow")
        if d.name not in light and d.name not in dark:
            if not shadow:  # rules/surface.py holds a new shadow to the recipes
                yield warning("tokens/unknown", page.line(d.start), "%s is not a token the brand defines (tokens.css)." % d.name)
            continue
        theme = subject.themes.of(block)
        if theme == "dark" and shadow and d.name not in dark:
            continue
        want = dark.get(d.name, light.get(d.name)) if theme == "dark" else light.get(d.name, dark.get(d.name))
        if cssvalues.canonical(d.value) != cssvalues.canonical(want):
            yield error("tokens/drifted", page.line(d.start), "%s is %s here but %s in tokens.css (%s theme). Copy the brand's value, or import tokens.css."
                        % (d.name, " ".join(d.value.split()), want, theme), want)

