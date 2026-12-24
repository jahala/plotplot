"""Putting files away. petals never deletes for good: what it removes goes to
the trash, and where there is no trash it names the file and leaves it."""
import shutil
import subprocess


def trash(paths):
    """The paths that could not be moved to the trash."""
    if not paths:
        return []
    if not shutil.which("trash"):
        return list(paths)
    return [p for p in paths if subprocess.run(["trash", p], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode]
