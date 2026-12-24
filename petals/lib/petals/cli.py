"""The command line: read arguments and files, call one module, print, exit.

Exit codes every command shares:
  0 fine    1 something to fix    2 the command cannot run as typed
  3 no brand, or no file, to judge by
  4 could not finish: the brand folder contradicts itself, or git or petals failed
fetch and drift have their own codes, listed in their --help.
"""
import argparse
import json
import os
import re
import sys
import webbrowser

from . import __version__, project
from .brand import Brand, BrandError, read_folder
from .git import GitError

_ROOT = os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "..")  # the petals/ folder: data, templates


def _parser(name, summary, **more):
    return argparse.ArgumentParser(prog="petals " + name, description=summary, allow_abbrev=False,
                                   formatter_class=argparse.RawDescriptionHelpFormatter, **more)


def _say(text):
    sys.stderr.write(text + "\n")


def _write(path, text):
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def _read(path):
    if not os.path.isfile(path):
        raise project.CannotJudge("no such file: %s" % path)
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def _json(value):
    print(json.dumps(value, separators=(",", ":"), ensure_ascii=False))


def _brand_folder(given):
    """The folder asked for, or the .brand of the project around the caller."""
    folder = given or os.path.join(project.find_root(".") or ".", project.FOLDER)
    if not os.path.isdir(folder):
        raise project.CannotJudge("no brand at %s. Run /petals init first." % folder)
    return folder


def _shown(path):
    """A path as a person here would type it."""
    rel = os.path.relpath(path)
    return path if rel.startswith("..") else rel


# ---- judging --------------------------------------------------------------------------------------

def check(argv, about):
    p = _parser("check", about)
    p.add_argument("file")
    p.add_argument("--brand", metavar="<dir>", help="the brand folder (default: the .brand of the project the file is in)")
    p.add_argument("--product", metavar="<name>", help="the product layer to judge by; - for the umbrella alone")
    p.add_argument("--stage", choices=("mockup", "production"), help="default: what .petalsrc says of this path")
    p.add_argument("--format", choices=("text", "sarif"), default="text")
    a = p.parse_args(argv)
    from . import check as engine, report

    text = _read(a.file)
    root = project.find_root(os.path.dirname(os.path.abspath(a.file))) or project.find_root(".")
    folder = a.brand or os.path.join(root or ".", project.FOLDER)
    rc = project.read_rc(root)
    brand, source = project.load_brand(folder, a.product or "", root)
    path = _inside(a.file, root)
    stage = a.stage or project.stage_of(path, rc)
    findings, complaints = engine.judge(a.file, text, brand, stage, _inside(a.file, os.path.dirname(os.path.abspath(folder))))
    for line in engine.brand_warnings(brand):
        _say("WARNING [tokens] " + line)
    for line in complaints:
        _say("WARNING %s %s" % (path, line))
    by = project.describe(brand, _shown(folder), source)
    if a.format == "sarif":
        sys.stdout.write(report.sarif([(path, findings)], by, __version__))
    else:
        sys.stdout.write("petals check: %s\n%s" % (report.judged_by(by), report.text(findings, stage, bool(brand.contracts))))
    return 1 if any(f.level == "error" for f in findings) else 0


def _inside(path, root):
    """A file's path from a folder it is in; the path as given when it is not."""
    rel = os.path.relpath(os.path.realpath(path), os.path.realpath(root)) if root else ".."
    return path if rel.startswith("..") else rel.replace(os.sep, "/")


def gate(argv, about):
    p = _parser("gate", about)
    p.add_argument("--base", metavar="<ref>", default="", help="judge what changed since this ref, by its .petalsrc and brand (default: the uncommitted change)")
    p.add_argument("--strict", action="store_true", help="a Petals-allow trailer records its reason and the finding still counts")
    p.add_argument("--message-file", metavar="<path>", help="a commit message whose Petals-allow trailers count")
    p.add_argument("--format", choices=("text", "sarif"), default="text" if sys.stdout.isatty() else "sarif")
    a = p.parse_args(argv)
    from . import gate as engine

    message = _message(a.message_file) if a.message_file else ""
    verdict = engine.judge_change(".", a.base, message=message, strict=a.strict)
    for line in verdict.warnings:
        _say("petals gate: " + line)
    text, failed = engine.write(verdict, a.format, __version__)
    sys.stdout.write(text)
    return 1 if failed else 0


def _message(path):
    if not os.path.isfile(path):
        raise project.UsageError("no message file at %s" % path)
    return _read(path)


def guard(argv, about):
    p = _parser("guard", about)
    p.add_argument("hook", help="pre-commit, or commit-msg <message-file>; petals lets every other hook through")
    p.add_argument("rest", nargs=argparse.REMAINDER)
    a = p.parse_args(argv)
    if a.hook not in ("pre-commit", "commit-msg"):
        return 0
    if a.hook == "commit-msg" and not a.rest:
        raise project.UsageError("commit-msg needs the message file")
    from . import gate as engine

    message = _message(a.rest[0]) if a.hook == "commit-msg" else ""
    verdict = engine.judge_change(".", staged=True, message=message)
    for line in verdict.warnings:
        _say("petals guard: " + line)
    refused = engine.refusals(verdict)
    for line in refused:
        _say(line)
    if refused:
        _say("petals: %d finding(s) block this commit. Fix them, or allow one on the record with a Petals-allow: <rule> <reason> trailer." % len(refused))
    return 1 if refused else 0


def rules(argv, about):
    _parser("rules", about).parse_args(argv)
    from . import report

    sys.stdout.write(report.rules(__version__))
    return 0


# ---- the brand folder -----------------------------------------------------------------------------

def tokens(argv, about):
    p = _parser("tokens", about)
    p.add_argument("brand", nargs="?", metavar="<brand-dir>", help="default: the project's .brand")
    p.add_argument("--check", action="store_true", help="write nothing; exit 1 and list every token the files and the markdown disagree on, and every contrast pair whose row is not true")
    a = p.parse_args(argv)
    from . import tokens as engine

    folder = _brand_folder(a.brand)
    brand = Brand(read_folder(folder))
    derived = engine.derive(brand)
    for line in derived.skipped:
        _say("SKIP " + line)
    if a.check:
        found = engine.differences(brand, derived)
        for line in found:
            print(line)
        if not found:
            print("tokens match the markdown")
        return 1 if found else 0
    for name, text in (("tokens.css", engine.css_text(brand, derived)), ("tokens.json", engine.json_text(brand, derived))):
        _write(os.path.join(folder, name), text)
        print("wrote " + _shown(os.path.join(folder, name)))
    from . import accents as family

    alike = family.alike(brand)
    if alike:
        _say("LOOK %d pair(s) of product accents may look like one colour; petals accents names them" % len(alike))
    return 0


def accents(argv, about):
    p = _parser("accents", about)
    p.add_argument("brand", nargs="?", metavar="<brand-dir>", help="default: the project's .brand")
    p.add_argument("--hue", metavar="<from-to>", default="0-359", help="the part of the colour wheel to search, in degrees: 0 red, 120 green, 240 blue; 330-30 passes through red")
    a = p.parse_args(argv)
    hues = re.fullmatch(r"(\d{1,3})-(\d{1,3})", a.hue)
    if not hues or max(int(h) for h in hues.groups()) > 360:
        raise project.UsageError("--hue takes two whole degrees from 0 to 360, such as 200-260")
    first, last = (int(h) for h in hues.groups())
    from . import accents as engine

    print(engine.text(Brand(read_folder(_brand_folder(a.brand))), range(first, last + 1 if last >= first else last + 361, 5)))
    return 0


def marks(argv, about):
    p = _parser("marks", about)
    p.add_argument("--brand", metavar="<dir>", help="default: the project's .brand")
    p.add_argument("--check", action="store_true", help="write nothing; exit 1 when a night file is not derived from its paper file")
    p.add_argument("--tile", metavar="<name>", help="print one mark on its tile, for a favicon")
    p.add_argument("--night", action="store_true", help="with --tile: the night tile")
    a = p.parse_args(argv)
    if a.night and not a.tile:
        raise project.UsageError("--night goes with --tile <name>")
    from . import marks as engine

    folder = _brand_folder(a.brand)
    brand = Brand(read_folder(folder))
    if a.tile:
        mark = next((m for m in engine.read_marks(folder, brand) if m.name == a.tile), None)
        if mark is None:
            raise BrandError("no mark for %s in %s" % (a.tile, folder))
        sys.stdout.write(engine.Marks(brand).tile(mark, a.night))
        return 0
    found, writes, count = engine.run(folder, brand, a.check)
    for path, svg in sorted(writes.items()):
        _write(os.path.join(folder, path), svg)
        print("wrote " + path)
    for line in found:
        print(line)
    if not found:
        print("marks: %d beds, rules hold%s" % (count, ", night files derived" if brand.dark_selectors else "; the brand has no dark theme, so no night files"))
    return 1 if found else 0


def system(argv, about):
    p = _parser("system", about)
    p.add_argument("request", metavar="<request.json>", help="the direction; its fields are listed in lib/petals/new_brand.py")
    p.add_argument("--write", metavar="<brand-dir>", help="write a whole brand folder instead of printing JSON; the folder must not exist yet")
    p.add_argument("--brief", metavar="<brief.json>", help="with --write: the owner's answers (job, audience, tone, ...)")
    a = p.parse_args(argv)
    from . import brand_writer, new_brand

    if a.write and os.path.lexists(a.write):
        raise project.UsageError("%s already exists, and petals never writes over a brand" % a.write)
    if a.brief and not a.write:
        raise project.UsageError("--brief goes with --write")
    try:
        request = new_brand.parse_request(_read(a.request), new_brand.families(_read(os.path.join(_ROOT, "data", "fonts.tsv"))))
        brief = brand_writer.parse_brief(_read(a.brief)) if a.brief else {}
        made = new_brand.build(request)
    except new_brand.RequestError as why:
        raise project.UsageError(str(why)) from why
    except new_brand.RuleError as why:
        _say("petals system: %s" % why)
        return 1
    if not a.write:
        print(json.dumps(made, indent=2, ensure_ascii=False))
        return 0
    from . import tokens as engine

    written = brand_writer.write(made, brief, {name: _read(os.path.join(_ROOT, "templates", name)) for name in brand_writer.FORMS})
    brand = Brand(written)
    derived = engine.derive(brand)
    written.update({"tokens.css": engine.css_text(brand, derived), "tokens.json": engine.json_text(brand, derived)})
    os.makedirs(a.write)
    for name, text in written.items():
        _write(os.path.join(a.write, name), text)
    print("wrote %s: %d files" % (_shown(a.write), len(written)))
    for x in made["look"]:
        print("LOOK %s and %s (%s) may be taken for one colour: %.1f" % (*x["roles"], x["theme"], x["apart"]))
    return 0


_FETCH_EXITS = "exit: 0 fetched, 1 the source has no brand, 2 unreachable or wrong usage, 3 no access"


def fetch(argv, about):
    p = _parser("fetch", about, epilog=_FETCH_EXITS)
    p.add_argument("source", help="a folder, or a git address")
    p.add_argument("--ref", metavar="<tag-or-branch>", default="", help="default: the latest version tag, else the default branch")
    p.add_argument("--target", metavar="<dir>", help="default: the project's .brand")
    a = p.parse_args(argv)
    from . import fetch as engine

    target = a.target or os.path.join(project.find_root(".") or ".", project.FOLDER)
    try:
        done = engine.fetch(a.source, a.ref, target)
    except engine.FetchError as why:
        _say("petals fetch: %s" % why)
        return why.code
    for name in done.pop("links"):
        _say("petals fetch: %s is a link in the brand's repository, so it is not copied" % name)
    for name in done["left"]:
        _say("petals fetch: %s is not in the brand and stays: it is new work here, or could not be moved to the trash" % name)
    for name in done["kept"]:
        _say("petals fetch: kept this project's own %s" % name)
    _json(done)
    return 0


_DRIFT_EXITS = "exit: 0 current, 1 the brand moved on, 2 unreachable, 3 no source in .petalsrc, 4 ahead of the brand"


def drift(argv, about):
    _parser("drift", about, epilog=_DRIFT_EXITS).parse_args(argv)
    from . import drift as engine

    root = project.find_root(".")
    rc = project.read_rc(root)
    source = project.setting(rc, "brand", "source") or ""
    if source.startswith("."):
        source = os.path.join(root, source)
    code, said = engine.compare(project.setting(rc, "brand", "version") or "", source, engine.central_version(source) if source else "")
    _json(said)
    return code


def overrides(argv, about):
    p = _parser("overrides", about)
    p.add_argument("--brand", metavar="<dir>", help="default: the project's .brand")
    a = p.parse_args(argv)
    from . import overrides as engine

    folder = _brand_folder(a.brand)
    files = read_folder(folder)
    done = engine.apply(files, project.setting(project.read_rc(project.find_root(".")), "brand", "overrides"))
    changed = sorted(name for name in done.files if done.files[name] != files[name])
    for name in changed:
        _write(os.path.join(folder, name), done.files[name])
    _json({"applied": done.applied, "skipped": done.skipped, "changed": changed})
    return 0


# ---- the project around it ------------------------------------------------------------------------

def review(argv, about):
    usage = "petals review <page> [--note <text>] [<page> [--note <text>]]... [--no-open] | petals review --stop"
    from . import review as engine

    pages, opens, stopping, rest = [], True, False, list(argv)
    while rest:
        word = rest.pop(0)
        if word in ("-h", "--help"):
            print("usage: %s\n\n%s" % (usage, about))
            return 0
        if word == "--stop":
            stopping = True
        elif word == "--no-open":
            opens = False
        elif word == "--note":
            if not pages or not rest:
                raise project.UsageError("--note <text> follows the page it describes")
            pages[-1] = (pages[-1][0], rest.pop(0))
        elif word.startswith("-"):
            raise project.UsageError("unknown option %s\nusage: %s" % (word, usage))
        else:
            pages.append((os.path.abspath(word), ""))
    root = project.find_root(".")
    if root is None:
        raise project.CannotJudge("no project here: no .petalsrc or .brand above %s" % os.getcwd())
    if stopping:
        left = engine.stop(root)
        print("review: stopped")
        if left:
            _say("review: %s could not be moved to the trash; remove it when convenient" % left)
        return 0
    if not pages:
        raise project.UsageError("usage: " + usage)
    url = engine.start(root, Brand(read_folder(_brand_folder(""))), pages)
    print("review: %s\nstop:   petals review --stop" % url)
    if opens:
        webbrowser.open(url)
    return 0


def vendor(argv, about):
    p = _parser("vendor", about)
    p.add_argument("dest", metavar="<repository>", help="the repository that gets the copy, at petals/ in it")
    p.add_argument("--from", dest="source", metavar="<petals-checkout>", help="default: the checkout this petals runs from")
    p.add_argument("--check", action="store_true", help="copy nothing; exit 1 when the copy differs from its stamp")
    a = p.parse_args(argv)
    from . import vendor as engine

    copy = os.path.join(a.dest, "petals")
    if a.check:
        stamp, found = engine.compare(a.dest)
        if not found:
            print("vendor: %s matches %s" % (copy, stamp))
            return 0
        print("vendor: %s differs from %s:" % (copy, stamp))
        for line in found:
            print("  " + line)
        print("  Run petals vendor from that petals checkout to restore it, or from a newer one to update it.")
        return 1
    here = os.path.realpath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
    print("vendor: %s is %s" % (copy, engine.copy(a.source or here, a.dest)))
    return 0


def lint_skills(argv, about):
    p = _parser("lint-skills", about)
    p.add_argument("folder", nargs="?", default=".")
    a = p.parse_args(argv)
    if not os.path.isdir(a.folder):
        raise project.UsageError("no such directory: %s" % a.folder)
    from . import skill_lint

    count, found = skill_lint.problems(a.folder)
    for line in found:
        print("ERROR " + line)
    print("FAIL: %d problem(s) in %d skill(s)." % (len(found), count) if found else "ok: %d skill(s) checked, none would be dropped." % count)
    return 1 if found else 0


def fix_typography(argv, about):
    p = _parser("fix-typography", about)
    p.add_argument("file")
    a = p.parse_args(argv)
    from . import fix_typography as engine

    text = _read(a.file)
    new = engine.fixed(a.file, text)
    if new is None:
        _say("fix-typography: %s has no <style> block; add %s to its stylesheet." % (a.file, engine.RULE))
        return 1
    if new == text:
        print("fix-typography: %s already sets font-synthesis: none; nothing to do." % a.file)
        return 0
    _write(a.file, new)
    print("fix-typography: wrote %s into %s." % (engine.RULE, a.file))
    return 0


COMMANDS = (
    ("check", check, "Judge one file by the brand."),
    ("gate", gate, "Judge the UI files a change touches, by the brand the change started from."),
    ("guard", guard, "Refuse a commit that breaks the brand; what a git hook calls."),
    ("review", review, "Show pages to the owner in their browser, behind an index."),
    ("tokens", tokens, "Write tokens.css and tokens.json from the brand's markdown."),
    ("accents", accents, "Name the product accents that may look alike, and the colours still free."),
    ("marks", marks, "Hold the marks to the drawing rules and derive their night files."),
    ("system", system, "Turn one direction request into a full design system, as JSON."),
    ("fetch", fetch, "Copy the brand from its own repository into this project."),
    ("drift", drift, "Compare the brand version this project pins with the brand's own."),
    ("overrides", overrides, "Apply .petalsrc's overrides to the fetched brand."),
    ("vendor", vendor, "Put a stamped copy of petals into another repository."),
    ("lint-skills", lint_skills, "Find skills a harness would drop without a word."),
    ("fix-typography", fix_typography, "Stop the browser faking bold and italic on a page."),
    ("rules", rules, "Print every rule id, for a consumer to pin."),
)


def _help():
    return "usage: petals <command> [...]\n\n%s\n\npetals <command> --help says more. petals --version prints the version.\n" % "\n".join(
        "  %-15s %s" % (name, about) for name, _, about in COMMANDS)


def main(argv):
    if argv[:1] == ["--version"]:
        print("petals " + __version__)
        return 0
    if argv[:1] in (["--help"], ["-h"], ["help"]):
        sys.stdout.write(_help())
        return 0
    found = next(((run, about) for name, run, about in COMMANDS if argv[:1] == [name]), None)
    if found is None:
        sys.stderr.write(_help())
        return 2
    run, about = found
    try:
        return run(argv[1:], about)
    except project.UsageError as why:
        _say("petals %s: %s" % (argv[0], why))
        return 2
    except project.CannotJudge as why:
        _say("petals %s: %s" % (argv[0], why))
        return 3
    except (BrandError, GitError) as why:
        _say("petals %s: %s" % (argv[0], why))
        return 4
