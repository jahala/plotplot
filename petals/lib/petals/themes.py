"""Light and dark: which theme a block sets, and what a value is in each."""
import re
from functools import cached_property

from . import colour, css

THEMES = ("light", "dark")
_DARK = re.compile(r"data-theme\s*=\s*[\"']?(?:dark|night)|\.dark(?![\w-])|prefers-color-scheme\s*:\s*dark")
_ROOT = re.compile(r"(?:^|,)\s*(?::root|html|body|:host)")
_VAR = re.compile(r"var\(\s*(--[\w-]+)\s*(?:,\s*(.*))?\)$", re.S)


def _marks(selectors):
    """What the brand's own dark selectors add to the markers above: each level
    of each selector on its own, :root left out, since light is :root too."""
    parts = [p for s in selectors for level in s.rstrip(" }").split(" { ") for p in ([level] if level.startswith("@") else css.split_list(level))]
    return [re.compile(("" if re.match(r"\W", p) else r"(?<![\w-])") + re.escape(p) + r"(?![\w-])") for p in parts if p != ":root"]


class Themes:
    """dark_selectors: the brand's own, [] when it has no dark theme, None when
    its dark theme cannot be read."""

    def __init__(self, page, brand, dark_selectors):
        self._page, self._brand = page, brand
        self.brand_dark = None if dark_selectors is None else bool(dark_selectors)
        self._marks = _marks(dark_selectors or [])

    def of(self, block):
        """light or dark: the theme a CSS block sets."""
        for level in block.levels if block else ():
            level = re.sub(r":not\([^()]*\)", "", level)
            if _DARK.search(level) or any(m.search(level) for m in self._marks):
                return "dark"
        return "light"

    @cached_property
    def has_dark(self):
        return any(self.of(b) == "dark" for b in self._page.blocks)

    @cached_property
    def _values(self):
        """{theme: {custom property: value}}. The page's own root values stand
        over the brand's tokens. A name set to different values on different
        elements has no one value, so it is left out."""
        light, dark = self._brand.tokens
        base = {"light": dict(light), "dark": dict(light, **dark)}
        rooted, local = {t: {} for t in THEMES}, {t: {} for t in THEMES}
        for block in self._page.blocks:
            theme = self.of(block)
            for d in block.declarations:
                if d.name.startswith("--"):
                    if _ROOT.search(block.selector) or theme == "dark":
                        rooted[theme][d.name] = d.value
                    else:
                        local[theme].setdefault(d.name, set()).add(d.value)
        for theme in THEMES:
            for name, values in local[theme].items():
                if name not in rooted[theme]:
                    base[theme].pop(name, None)
                    if len(values) == 1:
                        rooted[theme][name] = next(iter(values))
        base["light"].update(rooted["light"])
        base["dark"].update(rooted["light"])
        base["dark"].update(self._brand_dark(rooted["light"]))
        base["dark"].update(rooted["dark"])
        return base

    def _brand_dark(self, page_light):
        """The brand's dark tokens the page does not set itself in either theme."""
        return {n: v for n, v in self._brand.tokens[1].items() if n not in page_light}

    def resolve(self, value, theme, block=None):
        """The value with its var() followed, in one theme, or None."""
        own = {d.name: d.value for d in block.declarations if d.name.startswith("--")} if block else {}
        value = value.replace("!important", "").strip()
        for _ in range(10):  # a chain of names; a loop of them ends here
            m = _VAR.match(value)
            if not m:
                return value
            found = own.get(m.group(1), self._values[theme].get(m.group(1), m.group(2)))
            if found is None:
                return None
            value = found.strip()
        return None

    def colour(self, value, theme, block=None):
        """The colour a value gives in one theme, or None when the source does
        not settle it (a gradient, a picture, an unknown name)."""
        value = self.resolve(value, theme, block)
        if not value or "gradient(" in value or "url(" in value:
            return None
        whole = colour.parse(value)
        if whole:
            return whole
        words = [self.resolve(w, theme, block) for w in css.split_list(value, r"\s+")]
        found = [c for c in (colour.parse(w) for w in words if w) if c]
        return found[0] if len(found) == 1 else None
