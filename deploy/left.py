"""How the last command has left the versions of the house, and what is not like that any more. It repairs nothing.

write puts a list onto the second disk at the end of a command, and look compares it with what lies there now. A version
is read only when it is new. So a later command never makes a change right that somebody has made by hand.
"""
import hashlib
import json
import os
import re
import stat

from deploy import kept
from deploy import version

LIMIT = 16 * 1024 * 1024
VERSION = re.compile(r"[0-9a-f]{40}")
# What the commands themselves put beside the versions.
OWN = (
    ".undo", ".waiting", ".release.", ".offer.", ".staging-", ".switch-", ".incoming-", ".counter.json.", ".first-take",
)
FIELDS = (("mode", "has other rights"), ("uid", "belongs to another user"), ("gid", "belongs to another group"),
          ("xattrs", "has another access list"), ("content", "has other content"))

def _show(name):
    """A name for a sentence. One with a line break in it could write a sentence of its own."""
    return name if name.isascii() and name.isprintable() else ascii(name)

def _link(base, name):
    """Where it leads, None when nothing is there, and False when something else is there."""
    try:
        return os.readlink(base / name)
    except FileNotFoundError:
        return None
    except OSError:
        return False

def _link_text(value):
    if isinstance(value, str):
        return _show(value)
    return "nothing" if value is None else "something that is no link"

def _load(last):
    """The list of the last command, or None when there is none that can be believed."""
    try:
        saved = json.loads(kept.read_file(last / "left.json", LIMIT) or b"null")
    except (version.Wrong, ValueError, RecursionError):
        return None
    if not isinstance(saved, dict) or not {"now", "before"} <= saved.keys():
        return None
    return saved if isinstance(saved.get("versions"), dict) else None

def _kind(mode):
    kinds = ((stat.S_ISREG, "file"), (stat.S_ISDIR, "folder"), (stat.S_ISLNK, "link"))
    return next((kind for fits, kind in kinds if fits(mode)), "other")

def _item(path):
    info = os.lstat(path)
    kind = _kind(info.st_mode)
    attributes = {name: os.getxattr(path, name, follow_symlinks=False).hex()
                  for name in os.listxattr(path, follow_symlinks=False)}
    content = None
    if kind == "file":
        flags = os.O_RDONLY | os.O_NOATIME | os.O_NOFOLLOW | os.O_NONBLOCK
        with os.fdopen(os.open(path, flags), "rb") as source:
            content = hashlib.file_digest(source, "sha256").hexdigest()
    if kind == "link":
        content = os.readlink(path)
    return {"kind": kind, "mode": stat.S_IMODE(info.st_mode), "uid": info.st_uid, "gid": info.st_gid,
            "xattrs": attributes, "content": content}

def read_tree(top):
    """Everything in this folder by its path, and the folder itself as `.`. What goes away meanwhile is not there."""
    tree = {}
    pending = ["."]
    while pending:
        path = pending.pop()
        try:
            item = _item(top / path)
            names = os.listdir(top / path) if item["kind"] == "folder" else []
        except (FileNotFoundError, NotADirectoryError):
            continue
        tree[path] = item
        pending += [name if path == "." else f"{path}/{name}" for name in names]
    return tree

def differences(was, now):
    """One sentence for each. Of a folder that is new, gone or something else, what was in it is not named."""
    closed = []
    for path in sorted(was.keys() | now.keys(), key=lambda path: (path != ".", path)):
        if any(path.startswith(folder) for folder in closed):
            continue
        old, new = was.get(path), now.get(path)
        if old and new and old["kind"] == new["kind"]:
            yield from (f"{_show(path)} {text}" for key, text in FIELDS if old[key] != new[key])
            continue
        closed.append("" if path == "." else f"{path}/")
        yield f"{_show(path)} is {'something else now' if old and new else 'gone' if old else 'new'}"

def _versions(base):
    return {name for name in os.listdir(base) if VERSION.fullmatch(name)}

def write(last, base, made=None):
    """At the end of a command. `made` is the version that it has brought, and that one is always read anew."""
    old = (_load(last) or {"versions": {}})["versions"]
    versions = {name: old[name] if name in old and name != made else read_tree(base / name) for name in _versions(base)}
    state = {"now": _link(base, "now"), "before": _link(base, "before"), "versions": versions}
    kept.write_file(last / "left.json", json.dumps(state, sort_keys=True, separators=(",", ":")).encode())

def look(last, base, moves=None):
    """What is not as it was left. `moves` is the version of a command that has not seen its end. Then nothing is said
    about this version and about the two links."""
    saved = _load(last)
    if saved is None:
        yield "there is no list of what the last command has left"
        return
    for name in ("now", "before") if moves is None else ():
        found, left = _link(base, name), saved[name]
        if found != left:
            yield f"{name} leads to {_link_text(found)}, and the last command has left it at {_link_text(left)}"
    there, old = _versions(base), saved["versions"]
    for name in sorted(os.listdir(base)):
        if name not in there and name not in ("now", "before", "counter.json") and not name.startswith(OWN):
            yield f"{_show(name)} does not belong into the folder of the versions"
    for name in sorted((there | old.keys()) - {moves}):
        if name not in old:
            yield f"{name} is a version that no command has brought"
            continue
        tree = read_tree(base / name)
        if not tree:
            yield f"{name} is gone"
            continue
        yield from (f"{name}: {sentence}" for sentence in differences(old[name], tree))
