"""The gate: judge the UI files a change touches, by the brand it started from.

.petalsrc and the brand are read from the base (--base <ref>, else HEAD), never
from the change, so a change cannot loosen its own rules.
"""
import os
import re
from collections import namedtuple

from . import check, git, project, report
from .brand import Brand, is_brand_file, read_folder
from .page import Page

ENDINGS = (".html", ".htm", ".svg", ".css", ".scss", ".less", ".jsx", ".tsx", ".vue", ".svelte", ".astro")
# Program files are UI files only when they keep a stylesheet in a template string.
SCRIPTS = (".ts", ".js", ".mjs")

# judged: [(path, findings, stage)]; warnings go to stderr.
Verdict = namedtuple("Verdict", "judged by brand warnings")


def judge_change(cwd, base="", staged=False, message="", strict=False):
    """The Verdict on a change. staged judges the index, as a commit hook does."""
    root = git.ask(["rev-parse", "--show-toplevel"], cwd)
    if root is None:
        raise project.UsageError("not inside a git repository")
    if base and git.ask(["rev-parse", "--verify", "--quiet", base + "^{commit}"], root) is None:
        raise project.UsageError("unknown base ref: %s" % base)
    has_head = git.ask(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], root) is not None
    ref = base or ("HEAD" if has_head else "")

    rc = _config(root, ref, base)
    files, where = _brand_files(root, ref)
    allowed, warnings = _allowances(_messages(root, base, message))
    try:
        product, source = project.choose_product(Brand(project.need_umbrella(files, where)), "", rc)
    except project.UsageError as why:
        # the config is the base's, so no change could answer: judge by the
        # umbrella, and say so
        product, source = "", "none chosen"
        warnings.append(str(why))
    brand = Brand(files, product)
    warnings += check.brand_warnings(brand)

    judged = []
    for path in _changed(root, base, ref, staged):
        if not path.endswith(ENDINGS + SCRIPTS) or re.search(r"(?:^|/)(?:\.brand|node_modules)/", path) or project.matches(path, project.patterns(rc, "gate", "exclude")):
            continue
        text = git.show("", path, root) if staged else _read(os.path.join(root, path))
        if text is None or (path.endswith(SCRIPTS) and not Page(path, text).sheets):
            continue
        stage = project.stage_of(path, rc)
        findings, complaints = check.judge(path, text, brand, stage, path)
        warnings += ["%s %s" % (path, c) for c in complaints]
        judged.append((path, [_allowed(f, allowed, strict) for f in findings], stage))
    return Verdict(judged, project.describe(brand, where, source), brand, warnings)


def _read(path):
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def _config(root, ref, base):
    """The base's .petalsrc. When the base has none and no --base was given, the
    working tree's: no base exists to trust instead."""
    text = git.show(ref, project.RC, root) if ref else None
    if text is None and not base:
        text = _read(os.path.join(root, project.RC))
    return project.parse_rc(text or "")


def _brand_files(root, ref):
    """({path: text}, where it came from). The base's .brand when it tracks one.
    A product repository tracks only its own layer and ignores the umbrella's
    fetched files: those come from the working tree, under the base's own."""
    here = os.path.join(root, project.FOLDER)
    tracked = git.folder_at(ref, project.FOLDER, root, is_brand_file) if ref else {}
    if "colors.md" in tracked:
        return tracked, "%s at %s" % (project.FOLDER, ref)
    if os.path.isdir(here):
        own = {p[len(project.FOLDER) + 1:] for p in git.paths(["ls-files", "-z", "--", project.FOLDER], root)} if tracked else set()
        cache = {p: t for p, t in read_folder(here).items() if p not in own}
        return dict(cache, **tracked), project.FOLDER + (" with the layer tracked at %s" % ref if tracked else "")
    if tracked:
        return tracked, "%s at %s" % (project.FOLDER, ref)
    raise project.CannotJudge("no brand found: .brand is not tracked at %s and not present in the working tree" % (ref or "HEAD"))


def _changed(root, base, ref, staged):
    only = ["-z", "--name-only", "--diff-filter=ACMR"]
    if staged:
        return sorted(git.paths(["diff", "--cached"] + only, root))
    if base:
        return sorted(git.paths(["diff"] + only + ["%s...HEAD" % base], root))
    here = git.paths(["diff"] + only + ["HEAD"], root) if ref else git.paths(["ls-files", "-z"], root)
    return sorted(set(here + git.paths(["ls-files", "-z", "--others", "--exclude-standard"], root)))


# ---- Petals-allow trailers ------------------------------------------------------------------------

def _messages(root, base, message):
    log = git.run(["log", "--format=%B", "%s..HEAD" % base], root).decode("utf-8", "replace") if base else ""
    return message + "\n" + log


def _allowances(messages):
    """({rule: reason}, complaints) from every Petals-allow trailer."""
    allowed, complaints = {}, []
    for rule, reason in re.findall(r"^Petals-allow:[ \t]*(\S+)[ \t]*(.*)$", messages, re.M):
        if reason.strip():
            allowed.setdefault(rule, reason.strip())
        else:
            complaints.append("Petals-allow: %s has no reason, so it allows nothing" % rule)
    return allowed, complaints


def _allowed(finding, allowed, strict):
    """An allowed finding stays on the record with its reason, as a note unless
    --strict asks for its own level."""
    reason = allowed.get(finding.rule)
    if not reason or finding.reason:
        return finding
    return finding._replace(reason=reason, reason_in_source=False, level=finding.level if strict else "note")


# ---- the report -----------------------------------------------------------------------------------

def write(verdict, form, version):
    """(the report, whether any error stands)."""
    failed = [path for path, findings, _ in verdict.judged if any(f.level == "error" for f in findings)]
    if form == "sarif":
        return report.sarif([(path, findings) for path, findings, _ in verdict.judged], verdict.by, version), bool(failed)
    out = "petals gate: %s\n" % report.judged_by(verdict.by)
    for path, findings, stage in verdict.judged:
        out += "== %s (%s) ==\n%s\n" % (path, stage, report.text(findings, stage, bool(verdict.brand.contracts)))
    out += "petals gate: %d file(s) judged, %d with errors.\n" % (len(verdict.judged), len(failed)) if verdict.judged else "petals gate: no UI files to judge.\n"
    return out, bool(failed)


def refusals(verdict):
    """One line per error, for a commit hook's stderr."""
    return ["petals: %s%s: [%s] %s" % (path, " line %d" % f.line if f.line else "", f.rule, f.message)
            for path, findings, _ in verdict.judged for f in findings if f.level == "error"]
