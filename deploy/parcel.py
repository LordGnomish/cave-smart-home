"""How a new version travels to the machine at home: one line that says which files come, and then these files.

send writes such a parcel, and receive reads it into a folder. The machine does not trust who sends it, so exactly the
files of the table come in. Whether they can be believed is not looked at here.
"""
import contextlib
import json
import os
import signal

from deploy import version

_BLOCK = 1024 * 1024
_KINDS = {
    "trust.json": {"trust.json": 65536, "trust.json.sig": 65536},
    "newest.json": {"newest.json": 65536, "newest.jsonl": 1048576},
    "version.json": {"version.json": 65536, "version.jsonl": 1048576, "programs.tar.gz": 209715200,
                     "panel.tar.gz": 209715200, "panel.jsonl": 1048576},
}


def _no_parcel():
    return version.Wrong("what arrives is no parcel")


def _alarm(signum, frame):
    raise version.Wrong("what arrives has taken too long")


def _unique_object(pairs):
    if len(pairs) != len(dict(pairs)):
        raise ValueError
    return dict(pairs)


def _read_sizes(stream):
    """The line of a parcel: each file of one kind in its order, and its size."""
    line = stream.readline(4096)
    if not line.endswith(b"\n"):
        raise _no_parcel()
    try:
        sizes = json.loads(line, object_pairs_hook=_unique_object)
    except ValueError as error:
        raise _no_parcel() from error
    if type(sizes) is not dict or list(sizes) not in [list(files) for files in _KINDS.values()]:
        raise _no_parcel()
    limits = _KINDS[next(iter(sizes))]
    if not all(type(size) is int and 1 <= size <= limits[name] for name, size in sizes.items()):
        raise _no_parcel()
    return sizes


def _copy(source, target, size):
    """False when the source ends too early. A large file never lies in the memory as a whole."""
    while size:
        block = source.read(min(size, _BLOCK))
        if not block:
            return False
        target.write(block)
        size -= len(block)
    return True


def _write_file(stream, path, size):
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o644)
    with os.fdopen(descriptor, "wb") as target:
        if not _copy(stream, target, size):
            raise _no_parcel()
        target.flush()
        os.fsync(descriptor)


def send(folder, first, stream):
    wrong = version.Wrong(f"the files for a parcel with {first} are not here, or not of the right size")
    limits = _KINDS.get(first)
    if limits is None:
        raise wrong
    with contextlib.ExitStack() as opened:
        try:
            sources = {name: opened.enter_context((folder / name).open("rb")) for name in limits}
        except OSError as error:
            raise wrong from error
        sizes = {name: os.fstat(source.fileno()).st_size for name, source in sources.items()}
        if not all(1 <= sizes[name] <= limit for name, limit in limits.items()):
            raise wrong
        stream.write((json.dumps(sizes) + "\n").encode())
        for name, source in sources.items():
            if not _copy(source, stream, sizes[name]):
                raise version.Wrong(f"a file has changed while the parcel with {first} was sent")
        stream.flush()


def receive(stream, folder, seconds=600):
    previous = signal.getsignal(signal.SIGALRM)
    signal.signal(signal.SIGALRM, _alarm)
    try:
        signal.alarm(seconds)
        sizes = _read_sizes(stream)
        for name, size in sizes.items():
            _write_file(stream, folder / name, size)
        if stream.read(1):
            raise _no_parcel()
        return next(iter(sizes))
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)
