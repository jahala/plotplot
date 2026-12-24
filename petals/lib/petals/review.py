"""Showing pages to the owner in their own browser.

start() writes an index page in the brand into <project>/.petals-review/, kept
out of commits through git's info/exclude, and serves the project on a free
port of this machine from a detached server, so a harness time limit cannot end
it mid-review. stop() ends the server and puts the folder in the trash.
"""
import html
import json
import os
import re
import signal
import socket
import subprocess
import sys
import time

from . import files, git, markdown, project

FOLDER = ".petals-review"

_INDEX = """<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Review: {project}</title>
{fonts}  <link rel="stylesheet" href="../.brand/tokens.css">
  <style>
    html {{ font-synthesis: none; }}
    body {{ margin: 0; background: var({bg}); color: var({text}); font-family: var({prefix}font-body); line-height: 1.6; }}
    main {{ max-width: 960px; margin: 0 auto; padding: 48px 24px; }}
    h1 {{ font-family: var({prefix}font-heading); font-weight: 400; font-size: 2.4rem; line-height: 1.12; margin: 0 0 8px; }}
    .lede {{ color: var({soft}); margin: 0 0 32px; }}
    ol {{ list-style: none; padding: 0; margin: 0; }}
    li {{ border-top: 1px solid var({border}); padding: 16px 0; }}
    a {{ color: var({primary}); font-weight: 600; }}
    .note {{ color: var({soft}); margin: 4px 0 0; }}
    footer {{ margin-top: 32px; color: var({soft}); }}
    code {{ font-family: var({prefix}font-code); }}
  </style>
</head>
<body>
  <main>
    <h1>Pages to look at</h1>
    <p class="lede">{project}. Open each page here; what to look for is under it.</p>
    <ol>
{items}
    </ol>
    <footer>When you are done, run <code>petals review --stop</code>.</footer>
  </main>
</body>
</html>
"""


def index(name, brand, entries):
    """The index page, styled with the brand's own tokens and fonts."""
    items = []
    for path, note in entries:
        items.append('      <li><a href="../%s">%s</a>%s</li>' % (
            html.escape(path, quote=True), html.escape(path), '\n        <p class="note">%s</p>' % html.escape(note) if note else ""))
    links = [m.group(0) for body in markdown.fences(brand.text("typography.md")) for m in re.finditer(r"<link\s[^>]*>", body)]
    return _INDEX.format(project=html.escape(name), items="\n".join(items), fonts="".join("  %s\n" % l for l in links), prefix=brand.prefix,
                         soft=brand.token("text-soft"), **{role: brand.token(role) for role in ("bg", "text", "border", "primary")})


def _load(folder):
    path = os.path.join(folder, "state.json")
    if not os.path.isfile(path):
        return {"entries": []}
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def _alive(state):
    """Whether the recorded process is still our server."""
    if not state.get("pid"):
        return False
    said = subprocess.run(["ps", "-p", str(state["pid"]), "-o", "command="], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    return b"http.server" in said.stdout


def _serve(root, folder):
    """Start the server; (its pid, its port). The port is free because the
    system chose it."""
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    with open(os.path.join(folder, "server.log"), "ab") as log:
        server = subprocess.Popen([sys.executable, "-I", "-m", "http.server", str(port), "--bind", "127.0.0.1", "--directory", root],
                                  stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    for _ in range(300):  # a limit that only catches a hang
        with socket.socket() as s:
            s.settimeout(0.2)
            if s.connect_ex(("127.0.0.1", port)) == 0:
                return server.pid, port
        if server.poll() is not None:
            break
        time.sleep(0.1)
    raise project.CannotJudge("the review server did not start; see %s" % os.path.join(folder, "server.log"))


def start(root, brand, pages):
    """Add pages, as (absolute path, note), to the review; the index's URL."""
    entries = []
    for path, note in pages:
        if not os.path.isfile(path):
            raise project.UsageError("no such page: %s" % path)
        rel = os.path.relpath(os.path.realpath(path), os.path.realpath(root))
        if rel.startswith(".."):
            raise project.UsageError("%s is outside the project %s" % (path, root))
        entries.append([rel, note])
    folder = os.path.join(root, FOLDER)
    os.makedirs(folder, exist_ok=True)
    _keep_out_of_commits(root)
    state = _load(folder)
    listed = [e[0] for e in state["entries"]]
    state["entries"] += [e for e in entries if e[0] not in listed]
    with open(os.path.join(folder, "index.html"), "w", encoding="utf-8") as f:
        f.write(index(os.path.basename(root), brand, state["entries"]))
    if not _alive(state):
        state["pid"], state["port"] = _serve(root, folder)
    with open(os.path.join(folder, "state.json"), "w", encoding="utf-8") as f:
        json.dump(state, f)
    return "http://127.0.0.1:%d/%s/index.html" % (state["port"], FOLDER)


def _keep_out_of_commits(root):
    # git says where the exclude file is: in a worktree .git is a file, not a folder
    where = git.ask(["rev-parse", "--git-path", "info/exclude"], root)
    if where is None:
        return
    path = os.path.join(root, where)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    have = ""
    if os.path.isfile(path):
        with open(path, encoding="utf-8") as f:
            have = f.read()
    if FOLDER + "/" not in have.split("\n"):
        with open(path, "a", encoding="utf-8") as f:
            f.write(("" if not have or have.endswith("\n") else "\n") + FOLDER + "/\n")


def stop(root):
    """End the server and put the folder away; the folder when it is left."""
    folder = os.path.join(root, FOLDER)
    state = _load(folder)
    if _alive(state):
        os.kill(state["pid"], signal.SIGTERM)
    return folder if os.path.isdir(folder) and files.trash([folder]) else ""
