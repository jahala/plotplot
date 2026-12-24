"""Brand drift: the version this project pins, against the brand's own."""
import re

from . import fetch
from .brand import Brand, read_folder

CURRENT, DRIFT, UNREACHABLE, NO_CONFIG, AHEAD = range(5)


def _key(version):
    m = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)", version.strip())
    return tuple(map(int, m.groups())) if m else None


def central_version(source):
    """The version a source is at, or ''."""
    folder = fetch.local_path(source)
    if folder:
        return Brand(read_folder(folder + "/.brand")).version
    try:
        return fetch.latest_tag(source)
    except fetch.FetchError:
        return ""


def compare(local, source, central):
    """(exit code, the report) for a pinned version against a source's."""
    def said(code, status, message):
        return code, {"local_version": local, "central_version": central, "status": status, "message": message}

    if not source:
        return said(NO_CONFIG, "no-source", "No brand source in .petalsrc. Run /petals init --from <repo-url> first.")
    if not central:
        return said(UNREACHABLE, "unreachable", "Cannot reach brand source (%s). Local .brand/ at %s preserved unchanged." % (source, local or "no version"))
    here, there = _key(local or ""), _key(central)
    if here is None or there is None or here < there:
        return said(DRIFT, "drift", "Brand drift detected. Local: %s. Central: %s. Run /petals update to sync." % (local or "no version", central))
    if here == there:
        return said(CURRENT, "current", "Brand is current.")
    return said(AHEAD, "ahead", "Local brand (%s) is ahead of central (%s)." % (local, central))
