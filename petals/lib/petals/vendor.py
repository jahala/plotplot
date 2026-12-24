"""Vendoring: a stamped copy of petals inside another repository.

The copy is exactly the files git tracks under petals/ at the source's HEAD.
petals/VERSION records the commit, its tag, and a sha256 per file, so --check
needs no network to say whether the copy was edited.
"""
import hashlib
import os
import shutil

from . import files, git, project

SOURCE = "https://github.com/jahala/petals"
STAMP = "VERSION"


def _sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def _contents(folder):
    return {os.path.relpath(os.path.join(at, n), folder) for at, _, names in os.walk(folder) for n in names} - {STAMP}


def compare(dest):
    """(the stamp's first line, what differs from it)."""
    copy = os.path.join(dest, "petals")
    stamp = os.path.join(copy, STAMP)
    if not os.path.isfile(stamp):
        raise project.UsageError("%s is missing; this copy carries no stamp" % stamp)
    with open(stamp, encoding="utf-8") as f:
        lines = f.read().split("\n")
    want = {name: sha for sha, _, name in (l.partition("  ") for l in lines[3:] if l)}
    have = _contents(copy)
    problems = ["extra: " + n for n in have - set(want)] + ["missing: " + n for n in set(want) - have]
    problems += ["changed: " + n for n in have & set(want) if _sha(os.path.join(copy, n)) != want[n]]
    return lines[0], sorted(problems, key=lambda p: p.split(": ", 1)[1])


def copy(source, dest):
    """Copy petals into dest and stamp it; the stamp's first line."""
    if git.ask(["rev-parse", "--git-dir"], source) is None:
        raise project.UsageError("%s is not a git checkout; pass --from <petals-checkout>" % source)
    if not os.path.isdir(dest):
        raise project.UsageError("no such directory: %s" % dest)
    if git.ask(["status", "--porcelain", "--", "petals/"], source):
        raise project.UsageError("%s has uncommitted changes under petals/, so the copy would match no commit. Commit them first." % source)
    names = [p[len("petals/"):] for p in git.paths(["ls-files", "-z", "--", "petals/"], source)]
    if not names:
        raise project.UsageError("%s tracks no petals/ folder" % source)
    into = os.path.join(dest, "petals")
    _clear_stale(dest, into, set(names))
    for name in names:
        os.makedirs(os.path.dirname(os.path.join(into, name)), exist_ok=True)
        shutil.copy2(os.path.join(source, "petals", name), os.path.join(into, name))
    commit = git.ask(["rev-parse", "HEAD"], source)
    first = "petals %s %s" % (git.ask(["describe", "--tags", "--exact-match", "HEAD"], source) or "untagged", commit)
    with open(os.path.join(into, STAMP), "w", encoding="utf-8") as f:
        f.write("\n".join([first, "source " + SOURCE, "files %d" % len(names)]
                          + ["%s  %s" % (_sha(os.path.join(into, n)), n) for n in sorted(names)]) + "\n")
    return first


def _clear_stale(dest, into, names):
    """Files petals no longer ships leave the copy: a tracked one through git rm,
    which git keeps, another through the trash. When one cannot go, nothing is
    copied, so the copy is never left half new."""
    stale = _contents(into) - names if os.path.isdir(into) else set()
    if not stale:
        return
    tracked = {p[len("petals/"):] for p in git.paths(["ls-files", "-z", "--", "petals/"], dest)} if git.ask(["rev-parse", "--git-dir"], dest) else set()
    left = files.trash([os.path.join(into, n) for n in sorted(stale - tracked)])
    if left:
        raise project.UsageError("these files are not part of petals, and could not be moved to the trash; remove them, then run this again:\n  "
                                 + "\n  ".join(left))
    for name in sorted(stale & tracked):
        git.run(["rm", "-q", "--", "petals/" + name], dest)
