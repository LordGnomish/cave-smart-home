"""An archive that is not right changes nothing: `put` ends with 1, says so, and leaves every byte as it was."""
import hashlib
import io
import tarfile

from deploy.release_trial import Trial
from deploy.release_trial import Version

MIB = 1024 * 1024


def gz(members):
    """A .tar.gz out of finished (TarInfo, body) pairs; a short body ends the archive in the middle."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w:gz") as tar:
        for info, body in members:
            tar.fileobj.write(info.tobuf(tarfile.GNU_FORMAT))
            if info.isreg():
                tar.fileobj.write(body[: info.size])
                if len(body) < info.size:
                    break
                tar.fileobj.write(b"\0" * (-info.size % 512))
    return packed.getvalue()


def file(name, body=b"body\n"):
    """A finished TarInfo of an ordinary file, with its body."""
    info = tarfile.TarInfo(name)
    info.size, info.mode = len(body), 0o644
    return info, body


def thing(name, kind, link=""):
    """A finished TarInfo of another kind: folder, symlink, hard link, pipe."""
    info = tarfile.TarInfo(name)
    info.type, info.linkname = kind, link
    return info, b""


class Refuses(Trial):
    """`put` refuses every input that is not right, and then nothing has changed."""

    def send(self, name, programs, panel, prog_sum=None, panel_sum=None):
        """`put` with these two archives on the disk and these checksums, the right ones by default."""
        if prog_sum is None:
            prog_sum = hashlib.sha256(programs).hexdigest()
        if panel_sum is None:
            panel_sum = hashlib.sha256(panel).hexdigest()
        words = ["put", name]
        for part, data, total in (("programs", programs, prog_sum), ("panel", panel, panel_sum)):
            path = self.root / f"{part}.tar.gz"
            path.write_bytes(data)
            words += [path, total]
        return self.call(*words)

    def refused(self, done, before):
        """It ended with 1, said so, and `state()` is still what it was."""
        self.assertEqual(done.code, 1, done.says)
        self.assertTrue(done.says.strip())
        self.assertEqual(self.state(), before)

    def fresh(self):
        """A fresh, right NAME for the next attempt."""
        self.count += 1
        return f"{self.count:040x}"

    def test_put_refuses(self):
        """One good version in, every bad one refused, then a second good one that `now` leads to."""
        self.count = 0
        first, second = "1" * 40, "2" * 40
        good = Version("one")
        done = self.put(first, good)
        self.assertEqual(done.code, 0, done.says)
        progs, panel = good.programs, good.panel
        before = self.state()
        right = hashlib.sha256(progs).hexdigest()
        wrong = hashlib.sha256(b"something else").hexdigest()

        sums = [("wrong checksum of programs", wrong, hashlib.sha256(panel).hexdigest()),
                ("wrong checksum of panel", right, wrong),
                ("checksum one sign short", right[:-1], hashlib.sha256(panel).hexdigest())]
        for label, prog_sum, panel_sum in sums:
            with self.subTest(label):
                self.refused(self.send(self.fresh(), progs, panel, prog_sum, panel_sum), before)

        bad_names = [("39 signs", "a" * 39), ("a big letter", "A" * 40), ("the word now", "now")]
        for label, bad_name in bad_names:
            with self.subTest(label):
                self.refused(self.send(bad_name, progs, panel), before)

        bad_programs = [("no hue-reader", gz([file("house")])),
                        ("a third file", gz([file("house"), file("hue-reader"), file("extra")])),
                        ("house twice", gz([file("house"), file("house")])),
                        ("house is a folder", gz([thing("house", tarfile.DIRTYPE), file("hue-reader")])),
                        ("ends in the middle", progs[: len(progs) // 2]),
                        ("empty file", b"")]
        for label, bad in bad_programs:
            with self.subTest(label):
                self.refused(self.send(self.fresh(), bad, panel), before)

        huge = tarfile.TarInfo("big")
        huge.size = 200 * MIB + 1
        bad_panel = [("a symbolic link", gz([thing("link", tarfile.SYMTYPE, "house")])),
                     ("a hard link", gz([thing("hard", tarfile.LNKTYPE, "house")])),
                     ("a named pipe", gz([thing("pipe", tarfile.FIFOTYPE)])),
                     ("a name beginning with /", gz([file("/abs")])),
                     ("a name with ..", gz([file("../out")])),
                     ("the same file twice", gz([file("index.html"), file("index.html")])),
                     ("200 MiB and one byte", gz([(huge, bytes(huge.size))]))]
        for label, bad in bad_panel:
            with self.subTest(label):
                self.refused(self.send(self.fresh(), progs, bad), before)

        real = self.root / "real.tar.gz"
        real.write_bytes(progs)
        link = self.root / "linked.tar.gz"
        link.symlink_to(real)
        folder = self.root / "folder.tar.gz"
        folder.mkdir()
        panel_file = self.root / "panel.tar.gz"
        panel_file.write_bytes(panel)
        for label, prog_path in [("a link to a right archive", link), ("a folder", folder)]:
            with self.subTest(label):
                done = self.call("put", self.fresh(), prog_path, right, panel_file,
                                 hashlib.sha256(panel).hexdigest())
                self.refused(done, before)

        done = self.put(second, Version("two"))
        self.assertEqual(done.code, 0, done.says)
        now = [where for where in (self.at, self.last) if (where / "now").is_symlink()]
        self.assertEqual(len(now), 1, "no single link now")
        self.assertEqual((now[0] / "now").resolve().name, second)
