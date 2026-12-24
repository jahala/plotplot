"""Stopping the browser faking bold and italic: html{font-synthesis:none}.

When a rule asks a face for a weight or style it does not have, the browser
smears one. This one rule stops that for the whole page.
"""
import re

RULE = "html{font-synthesis:none}"


def fixed(name, text):
    """The page with the rule added; the same text when it is there already;
    None when a page has no <style> block to write into."""
    if re.search(r"font-synthesis\s*:\s*none", text):
        return text
    if not name.endswith((".html", ".htm")):
        return RULE + "\n" + text
    m = re.search(r"<style\b[^>]*>", text)
    return text[:m.end()] + "\n  " + RULE + text[m.end():] if m else None
