"""What house_release.py take refuses: files that do not belong together, and files of another form."""
import hashlib
import json

from deploy.release_trial import Trial
from deploy.release_trial import Version
from deploy.release_trial import git_object
from deploy.release_trial import pack

MESSAGE = "a message that nobody repeats"


def flipped(data, place):
    return data[:place] + bytes([data[place] ^ 1]) + data[place + 1:]


class TakeRefuses(Trial):
    def setUp(self):
        super().setUp()
        self.version = Version()

    def parts(self):
        """The seven files of one commit without a parent. Right as they are, until a test changes one."""
        content, _ = self.version.commit([], MESSAGE)
        return self.version.parts(content)

    def comes(self, parts):
        """What nobody has changed is taken. So the change is the reason when something is refused."""
        done = self.take(parts)
        self.assertEqual(done.code, 0, done.says)

    def refused(self, given, *secrets):
        before = self.state()
        done = self.call("take", given=given) if isinstance(given, bytes) else self.take(given)
        self.assertEqual(done.code, 1, done.says)
        self.assertEqual(len(done.says.strip().splitlines()), 1, done.says)
        for secret in (MESSAGE, self.version.release.decode(), *secrets):
            self.assertNotIn(secret, done.says)
        self.assertEqual(self.state(), before)

    def test_the_right_one_is_taken(self):
        self.comes(self.parts())

    def test_one_byte_changed_in_each_file(self):
        for name, data in self.parts().items():
            with self.subTest(file=name):
                # In `commits` it is a digit of the number of the tree. In the message it would not matter.
                place = data.index(b"\0") + 6 if name == "commits" else len(data) // 2
                self.refused(self.parts() | {name: flipped(data, place)})

    def test_one_byte_changed_in_the_second_commit(self):
        first, h1 = self.version.commit([], MESSAGE)
        second, _ = self.version.commit([h1], "the one after it")
        self.comes(self.version.parts(first))
        right = self.version.parts(second, first)
        self.refused(right | {"commits": flipped(right["commits"], len(right["commits"]) - 4)}, "the one after it")
        self.comes(right)

    def test_archives_with_changed_places(self):
        parts = self.parts()
        swapped = {"programs.tar.gz": parts["panel.tar.gz"], "panel.tar.gz": parts["programs.tar.gz"]}
        self.refused(parts | swapped)

    def test_release_json_of_another_commit(self):
        self.refused(self.parts() | {"release.json": Version("another").release})

    def test_tree_with_the_wrong_shape(self):
        cases = {
            "services is a file": {"services": "100644"},
            "house is not there": {"house": False},
            "release.json is a link": {"mode": "120000"},
        }
        for name, shape in cases.items():
            with self.subTest(case=name):
                self.version.set_release(self.version.release, **shape)
                self.refused(self.parts())

    def test_release_json_with_the_wrong_fields(self):
        right = self.version.release
        both = json.loads(right)
        digest = hashlib.sha256(self.version.panel).hexdigest().encode()
        cases = {
            "a field too much": {**both, "extra": 1},
            "a field too few": {"programs": both["programs"]},
            "a field in the place of another": right.replace(b'"panel"', b'"programs"'),
            "a field twice": right[:-1] + b", " + right[right.index(b'"panel"'):],
            "a checksum in big letters": right.replace(digest, digest.upper()),
        }
        for name, release in cases.items():
            with self.subTest(case=name):
                self.version.set_release(release)
                self.assertNotEqual(self.version.release, right)
                self.refused(self.parts())

    def test_release_json_one_byte_too_large(self):
        right = self.version.release
        self.version.set_release(right.ljust(4097))
        self.refused(self.parts())
        self.version.set_release(right.ljust(4096))
        self.comes(self.parts())

    def test_tar_with_the_wrong_shape(self):
        right = list(self.parts().items())
        cases = {
            "a file too much": [*right, ("extra", b"one file too much")],
            "a file too few": right[:6],
            "another order": [right[1], right[0], *right[2:]],
            "two names changed": [("tree-1", right[0][1]), ("commits", right[1][1]), *right[2:]],
            "a name twice": [*right[:5], ("release.json", b"the name twice"), right[6]],
        }
        for name, parts in cases.items():
            with self.subTest(case=name):
                self.refused(parts)

    def test_a_link_in_the_place_of_a_file(self):
        self.refused(pack(self.parts().items(), link="tree-2"))

    def test_tar_that_ends_in_the_middle(self):
        whole = pack(self.parts().items())
        self.refused(whole[: len(whole) // 2])

    def test_no_input_at_all(self):
        self.refused(b"")

    def test_commit_length_wrong(self):
        content, _ = self.version.commit([], MESSAGE)
        right = git_object("commit", content)
        self.assertEqual(self.parts()["commits"], right)
        for name, length in {"too large": len(content) + 1, "too small": len(content) - 1, "no number": ""}.items():
            with self.subTest(case=name):
                self.refused(self.parts() | {"commits": f"commit {length}\0".encode() + content})
