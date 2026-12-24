"""Finding the skills a harness would drop without a word: no description, a
name that differs from its folder, or no always-on instruction that names it."""
import os
import re

_ALWAYS_ON = ("AGENTS.md", "CLAUDE.md", ".claude/CLAUDE.md")
_SKIPPED = re.compile(r"(?:^|/)(?:node_modules|\.git|docs|test/fixtures)(?:/|$)")
_DEPTH = 5


def _read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def skills(folder):
    """Every SKILL.md a few levels under a folder. Copies kept under docs/ or
    test fixtures are documentation, not installed skills."""
    out = []
    for at, below, names in os.walk(folder):
        rel = os.path.relpath(at, folder).replace(os.sep, "/")
        below[:] = [d for d in below if not _SKIPPED.search(d if rel == "." else rel + "/" + d) and rel.count("/") < _DEPTH - 2]
        if "SKILL.md" in names:
            out.append("SKILL.md" if rel == "." else rel + "/SKILL.md")
    return sorted(out)


def frontmatter(text):
    """The name and description a harness reads."""
    m = re.match(r"---\n(.*?)\n---", text, re.S)
    front = m.group(1) if m else ""
    name = re.search(r"^name:[ \t]*\"?([^\"\n]*?)\"?[ \t]*$", front, re.M)
    said = re.search(r"^description:[ \t]*(.*(?:\n[ \t]+.*)*)", front, re.M)
    description = re.sub(r"^[>|][-+]?", "", said.group(1)).strip() if said else ""
    return name.group(1) if name else "", description


def problems(folder):
    """(how many skills were checked, one line per problem)."""
    always_on = [_read(os.path.join(folder, f)) for f in _ALWAYS_ON if os.path.isfile(os.path.join(folder, f))]
    out, found = [], skills(folder)
    for rel in found:
        name, description = frontmatter(_read(os.path.join(folder, rel)))
        home = os.path.basename(os.path.dirname(os.path.abspath(os.path.join(folder, rel))))
        if not description:
            out.append("%s: no description; the harness cannot tell when to load it." % rel)
        if not name:
            out.append("%s: no name" % rel)
        elif name != home:
            out.append("%s: name \"%s\" differs from its directory \"%s\"; the harness finds it by the directory." % (rel, name, home))
        if not any(re.search(r"(?<!\w)%s(?!\w)" % re.escape(name or home), text, re.I) for text in always_on):
            out.append("%s: no always-on instruction (AGENTS.md, CLAUDE.md) names \"%s\"." % (rel, name or home))
    return len(found), out
