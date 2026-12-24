"""Fetching a brand: the .brand folder of another repository into this project.

A source is a folder on this machine or a git address. Both end as the same
files. What the project itself commits under .brand is canonical there, so a
fetch never touches it.

Neither side is trusted: .petalsrc comes with a repository somebody else may
have written. A source starts no program, and links lead nowhere, in or out.
"""
import base64
import os
import re
import shutil
import tempfile

from . import files, git, project
from .brand import Brand, read_folder

_TAG = re.compile(r"refs/tags/(v?(\d+)\.(\d+)\.(\d+))$", re.M)


class FetchError(Exception):
    def __init__(self, code, why):
        super().__init__(why)
        self.code = code


NOT_A_BRAND, UNREACHABLE, NO_ACCESS = 1, 2, 3


def local_path(source):
    """The folder a source names, or None when it is an address."""
    path = source[len("file://"):] if source.startswith("file://") else source
    return os.path.abspath(path) if os.path.isdir(path) or source.startswith(("file://", "/", ".")) else None


def address(source):
    """What git gets: github.com/company/brand, as people write it, is https."""
    return "https://" + source if re.match(r"[\w-]+(\.[\w-]+)+/", source) else source


def _environment(source):
    """Never ask for a password at a prompt, and use no transport that runs a
    command (ext::). A GITHUB_TOKEN goes to git through its environment, so it
    is on no command line."""
    env = {"GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": "file:git:http:https:ssh"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token and source.startswith("https://github.com/"):
        basic = base64.b64encode(("x-access-token:" + token).encode()).decode()
        env.update(GIT_CONFIG_COUNT="1", GIT_CONFIG_KEY_0="http.https://github.com/.extraheader", GIT_CONFIG_VALUE_0="Authorization: Basic " + basic)
    return env


def latest_tag(source, cwd="."):
    """The highest version tag of a git source, or ''. FetchError when it cannot be reached."""
    source = address(source)
    try:
        listing = git.run(["ls-remote", "--tags", "--", source], cwd, _environment(source)).decode("utf-8", "replace")
    except git.GitError as why:
        raise _unreachable(source, str(why)) from why
    tags = sorted(((int(a), int(b), int(c)), tag) for tag, a, b, c in _TAG.findall(listing))
    return tags[-1][1] if tags else ""


def _unreachable(source, why):
    if re.search(r"authentication failed|could not read username|permission denied|repository not found|terminal prompts disabled", why, re.I):
        return FetchError(NO_ACCESS, "no access to %s. Set GITHUB_TOKEN, or use an address your git can sign in to." % source)
    first = next((line for line in why.split("\n") if line.startswith("fatal: ")), why.strip().split("\n")[-1])
    return FetchError(UNREACHABLE, "cannot reach %s: %s" % (source, first.replace("fatal: ", "", 1)))


def fetch(source, ref, target):
    """Copy the source's .brand into target; what was done, as a dict."""
    _refuse_other_folders(target)
    folder = local_path(source)
    if folder and not os.path.isdir(folder):
        raise FetchError(UNREACHABLE, "no such folder: %s" % folder)
    if folder and not ref:
        placed = _place(_brand_in(folder, source), target)
        return dict(strategy="local", **placed)
    source = address(source)
    with tempfile.TemporaryDirectory(prefix="petals-fetch-") as scratch:
        ref = ref or latest_tag(source)
        checkout = os.path.join(scratch, "source")
        try:
            git.run(["clone", "--quiet", "--depth", "1"] + (["--branch", ref] if ref else []) + ["--", "file://" + folder if folder else source, checkout],
                    scratch, _environment(source))
        except git.GitError as why:
            raise _unreachable(source, str(why)) from why
        placed = _place(_brand_in(checkout, source), target)
    return dict(strategy="git", ref=ref or "HEAD", **placed)


def _brand_in(folder, source):
    found = os.path.join(folder, project.FOLDER)
    within = os.path.realpath(found).startswith(os.path.join(os.path.realpath(folder), ""))  # .brand can itself be a link
    if not within or not os.path.isdir(found) or not _listing(found):
        raise FetchError(NOT_A_BRAND, "no .brand folder with files in %s" % source)
    return found


def _listing(folder):
    return sorted(os.path.relpath(os.path.join(at, name), folder) for at, _, names in os.walk(folder) for name in names if name != ".DS_Store")


def _links(folder):
    """Links to files and to folders; a walk lists the second kind as folders."""
    return sorted(os.path.relpath(os.path.join(at, name), folder) for at, folders, names in os.walk(folder)
                  for name in folders + names if os.path.islink(os.path.join(at, name)))


def _refuse_other_folders(target):
    """A fetch clears out what the brand no longer has, so its target has to be
    a brand folder, or empty."""
    if os.path.isdir(target) and _listing(target) and not any(os.path.exists(os.path.join(target, n)) for n in ("colors.md", "identity.md", "products")):
        raise project.UsageError("%s holds files and is not a brand folder, so nothing is fetched into it" % target)


def _place(source, target):
    """Copy every file; keep what the project commits; put away what the brand
    no longer has."""
    os.makedirs(target, exist_ok=True)
    links = _links(source)
    tracked, theirs, ours = set(), set(), set(_listing(source)) - set(links)
    in_git = git.ask(["rev-parse", "--is-inside-work-tree"], target) == "true"
    if in_git:
        tracked = set(git.paths(["ls-files", "-z"], target))
        theirs = set(git.paths(["ls-files", "-z", "--others", "--exclude-standard"], target))
    home = os.path.realpath(target)
    for name in sorted(ours - tracked):
        if os.path.commonpath([os.path.realpath(os.path.dirname(os.path.join(target, name))), home]) != home:
            raise project.UsageError("%s leads out of the brand folder through a link, so nothing is fetched" % os.path.join(target, name))
    for name in sorted(ours - tracked):
        goal = os.path.join(target, name)
        os.makedirs(os.path.dirname(goal), exist_ok=True)
        if os.path.islink(goal):
            os.unlink(goal)  # the link itself; what it points to stays
        shutil.copy2(os.path.join(source, name), goal)
    # A leftover git ignores is fetched cache. One git would list as new is
    # somebody's work: it stays and is named.
    left = [n for n in _listing(target) if n not in ours and n not in tracked]
    stale = [n for n in left if n not in theirs]
    failed = {os.path.relpath(p, target) for p in files.trash([os.path.join(target, n) for n in stale])}
    return {"version": Brand(read_folder(target)).version or "unknown", "files": len(_listing(target)),
            "kept": sorted(ours & tracked), "links": links, "removed": sorted(set(stale) - failed), "left": sorted((set(left) - set(stale)) | failed)}
