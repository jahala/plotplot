"""The rules, one module per dimension.

Each module has check(subject), a generator of findings. A rule reads the page,
the brand and the themes, and nothing else: no files, no other rule.
"""
from collections import namedtuple

# page: page.Page; brand: brand.Brand; themes: themes.Themes; stage: mockup or
# production; home: the file's path from the project root, as a contract names it.
Subject = namedtuple("Subject", "page brand themes stage home")
