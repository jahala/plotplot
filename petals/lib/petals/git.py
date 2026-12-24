"""The git questions petals asks, each one command."""
import io
import os
import subprocess
import tarfile


class GitError(Exception):
    pass


def run(args, cwd, env=None):
    """The output of one git command as bytes. GitError carries what git said."""
    done = subprocess.run(["git"] + list(args), cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env=dict(os.environ, **env) if env else None)
    if done.returncode:
        raise GitError(done.stderr.decode("utf-8", "replace").strip() or "git %s failed" % args[0])
    return done.stdout


def ask(args, cwd):
    """The output as text without its last line break, or None when git says no."""
    try:
        return run(args, cwd).decode("utf-8", "replace").rstrip("\n")
    except (GitError, OSError):
        return None


def paths(args, cwd):
    """A command's NUL-separated paths."""
    return [p.decode("utf-8", "surrogateescape") for p in run(args, cwd).split(b"\0") if p]


def show(ref, path, cwd):
    """A file's text at a ref ("" is the index), or None when it is not there."""
    try:
        return run(["show", "%s:%s" % (ref, path)], cwd).decode("utf-8", "replace")
    except GitError:
        return None


def folder_at(ref, folder, cwd, wanted):
    """The files of a folder at a ref, as {path inside it: text}."""
    if not ask(["ls-tree", "-d", "--name-only", ref, folder], cwd):
        return {}
    out = {}
    with tarfile.open(fileobj=io.BytesIO(run(["archive", ref, folder], cwd))) as tar:
        for member in tar:
            path = member.name[len(folder) + 1:]
            if member.isfile() and wanted(path):
                out[path] = tar.extractfile(member).read().decode("utf-8", "replace")
    return out
