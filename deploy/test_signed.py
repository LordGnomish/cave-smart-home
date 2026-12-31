"""deploy/signed.py: which signatures are believed, and how the two programs that look at them are started."""
import datetime
import json
import os
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

from deploy import signed
from security.run_program import ProgramError
from security.run_program import run_program

NOBODY = 65534  # ssh-keygen wants a user that the machine knows, and every machine knows this one.
CHECKSUM = "c" * 64
COMMIT = "a" * 40
WRITER = {"repository": "owner/programs", "id": 1001, "workflow": ".github/workflows/release.yml"}
ADDRESS = "https://github.com/owner/programs"
WORKFLOW = f"{ADDRESS}/.github/workflows/release.yml@refs/heads/main"
NOT_SIGNED = "version.json is not signed by owner/programs"
CERTIFICATE = {
    "subjectAlternativeName": WORKFLOW, "issuer": "https://token.actions.githubusercontent.com",
    "buildSignerURI": WORKFLOW, "buildSignerDigest": COMMIT, "runnerEnvironment": "github-hosted",
    "sourceRepositoryURI": ADDRESS, "sourceRepositoryDigest": COMMIT, "sourceRepositoryRef": "refs/heads/main",
    "sourceRepositoryIdentifier": "1001", "buildConfigURI": WORKFLOW, "buildConfigDigest": COMMIT,
    "runInvocationURI": f"{ADDRESS}/actions/runs/53003353651/attempts/1",
}
# A played gh. It writes down how it was asked, says what stands in `answer`, and ends with the number in `code`.
GH = """#!/bin/sh
here=${0%/*}
printf '%s\\n' "$@" > "$here/said/words"
env > "$here/said/environment"
cat /proc/self/status > "$here/said/status"
cat /proc/net/dev > "$here/said/network"
cat > "$here/said/given"
cat "$here/answer"
exit "$(cat "$here/code")"
"""


def entry(times=("2027-01-04T03:20:00Z",), subjects=(CHECKSUM,), **changes):
    """One signature as gh shows it. None takes a word of the certificate away."""
    certificate = {name: word for name, word in (CERTIFICATE | changes).items() if word is not None}
    return {"attestation": {"bundle": {}}, "verificationResult": {
        "signature": {"certificate": certificate},
        "verifiedTimestamps": [{"type": "Tlog", "uri": "https://log.example.com", "timestamp": time} for time in times],
        "statement": {"subject": [{"name": "version.json", "digest": {"sha256": subject}} for subject in subjects]},
    }}


@unittest.skipUnless(os.geteuid() == 0, "these tests need root")
class Trial(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="signed-test-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.root.chmod(0o755)  # So that the ordinary user can look into it.
        self.signatures = signed.Signatures(self.root / "gh", self.root / "roots", self.root / "keys", NOBODY)

    def refused(self, sentence, does, *words):
        with self.assertRaises(signed.NotSigned) as caught:
            does(*words)
        self.assertEqual(str(caught.exception), sentence)


    def write(self, name, text, mode=0o644):
        path = self.root / name
        path.write_text(text)
        path.chmod(mode)
        return path

    def command(self, user, *words):
        """What stands before each of the two programs, and the words for it."""
        return [
            "/usr/bin/env", "-i", "HOME=/nonexistent", "PATH=/usr/bin", "TZ=UTC", "GH_TELEMETRY=0",
            "GH_NO_UPDATE_NOTIFIER=1", "/usr/bin/unshare", "--net", "--", "/usr/bin/setpriv", f"--reuid={user}",
            f"--regid={user}", "--clear-groups", "--no-new-privs", "--inh-caps=-all", "--ambient-caps=-all",
            "--bounding-set=-all", "--", *map(str, words),
        ]

    def cannot_be_asked(self, name, does, *words):
        """An error of run_program, and the two numbers with which setpriv ends when it cannot start the program."""
        cases = {
            "the time is over": {"side_effect": ProgramError("time")},
            "it cannot start": {"side_effect": OSError("gone")},
            "126": {"return_value": types.SimpleNamespace(returncode=126, stdout=b"[]")},
            "127": {"return_value": types.SimpleNamespace(returncode=127, stdout=b"[]")},
        }
        for case, played in cases.items():
            with self.subTest(case), mock.patch.object(signed, "run_program", **played):
                self.refused(f"{name} cannot be asked", does, *words)


class Github(Trial):
    def setUp(self):
        super().setUp()
        self.write("gh", GH, 0o755)
        (self.root / "said").mkdir()
        (self.root / "said").chmod(0o777)
        self.path = self.write("version.json", "x")
        self.bundle = self.write("signatures", "")

    def play(self, answer, code=0):
        self.write("answer", answer if isinstance(answer, str) else json.dumps(answer))
        self.write("code", str(code))

    def said(self, name):
        return (self.root / "said" / name).read_text()

    def call(self):
        return self.signatures.by_github(self.path, self.bundle, CHECKSUM, WRITER)

    def refuses(self, answer, code=0, sentence=NOT_SIGNED):
        self.play(answer, code)
        self.refused(sentence, self.call)

    def test_one_right_entry(self):
        self.play([entry()])
        moment = datetime.datetime(2027, 1, 4, 3, 20, tzinfo=datetime.timezone.utc)
        self.assertEqual(self.call(), [signed.Signed(COMMIT, 53003353651, moment)])

    def test_how_gh_is_asked(self):
        words = [
            "attestation", "verify", self.path, "--bundle", self.bundle, "--custom-trusted-root", self.root / "roots",
            "--repo", "owner/programs", "--cert-identity", WORKFLOW, "--source-ref", "refs/heads/main",
            "--deny-self-hosted-runners", "--format", "json",
        ]
        self.play([entry()])
        with mock.patch.object(signed, "run_program", wraps=run_program) as asked:
            self.call()
        asked.assert_called_once_with(
            self.command(NOBODY, self.root / "gh", *words), timeout=60, input=b"", capture_output=True)
        self.assertEqual(self.said("words").splitlines(), [str(word) for word in words])

    def test_an_ordinary_user_without_a_network(self):
        self.addCleanup(os.setgroups, os.getgroups())
        os.setgroups([480])
        self.play([entry()])
        with mock.patch.dict(os.environ, [("GH_TOKEN", "invented"), ("TZ", "Europe/Berlin")]):
            self.call()
        status = dict(line.split(":", 1) for line in self.said("status").splitlines())
        for name in ("Uid", "Gid"):
            self.assertEqual(status[name].split(), [str(NOBODY)] * 4)
        self.assertEqual(status["Groups"].split(), [])
        for name in ("CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"):
            self.assertEqual(int(status[name], 16), 0, name)
        self.assertEqual(status["NoNewPrivs"].strip(), "1")
        network = [line.split(":")[0].strip() for line in self.said("network").splitlines() if ":" in line]
        self.assertEqual(network, ["lo"])
        environment = dict(line.split("=", 1) for line in self.said("environment").splitlines())
        self.assertEqual((environment["HOME"], environment["TZ"]), ("/nonexistent", "UTC"))
        self.assertNotIn("GH_TOKEN", environment)
        self.assertEqual(self.said("given"), "")

    def test_the_user_is_492_when_nobody_names_one(self):
        self.play([entry()])
        signatures = signed.Signatures(self.root / "gh", self.root / "roots", self.root / "keys")
        signatures.by_github(self.path, self.bundle, CHECKSUM, WRITER)
        self.assertIn("Uid:\t492\t492\t492\t492\nGid:\t492\t492\t492\t492\n", self.said("status"))

    def test_each_word_of_the_certificate(self):
        elsewhere = [
            WORKFLOW.replace("release", "other"), WORKFLOW + "x", WORKFLOW.replace("owner", "Owner"),
            WORKFLOW.replace("programs", "other"), WORKFLOW.replace("heads/main", "heads/dev"),
        ]
        wrong = {
            "subjectAlternativeName": elsewhere, "buildSignerURI": elsewhere, "buildConfigURI": elsewhere,
            "issuer": ["https://token.actions.example.com"], "runnerEnvironment": ["self-hosted"],
            "sourceRepositoryURI": ["https://github.com/owner/other", ADDRESS.replace("owner", "Owner"), ADDRESS + "x"],
            "sourceRepositoryRef": ["refs/heads/dev", "refs/pull/7/merge", "refs/tags/main", "main"],
            "sourceRepositoryDigest": ["b" * 40], "buildSignerDigest": ["b" * 40], "buildConfigDigest": ["b" * 40],
            "sourceRepositoryIdentifier": [],
            "runInvocationURI": [
                "https://github.com/owner/other/actions/runs/1/attempts/1", f"{ADDRESS}/actions/runs/1",
                f"{ADDRESS}/actions/runs/0/attempts/1", f"{ADDRESS}/actions/runs/1/attempts/0",
                f"{ADDRESS}/actions/runs/1/attempts/1x",
            ],
        }
        self.assertEqual(set(wrong), set(CERTIFICATE))
        for name, values in wrong.items():
            for value in [None, *values]:
                with self.subTest(name, value=value):
                    self.refuses([entry(**{name: value})])
        for commit in ("a" * 39, "A" * 40):
            with self.subTest(commit=commit):
                self.refuses([entry(sourceRepositoryDigest=commit, buildSignerDigest=commit, buildConfigDigest=commit)])

    def test_the_number_of_the_repository(self):
        for number in ("1002", "", "01001"):
            with self.subTest(number):
                self.refuses([entry(sourceRepositoryIdentifier=number)],
                             sentence="version.json is signed by another repository with the name owner/programs")

    def test_the_checksum(self):
        self.play([entry(subjects=("d" * 64, CHECKSUM, "e" * 64))])
        self.assertEqual(len(self.call()), 1)
        for subjects in (("d" * 64,), ()):
            with self.subTest(subjects=subjects):
                self.refuses([entry(subjects=subjects)])

    def test_the_time(self):
        first, last = "2027-01-04T03:20:00Z", "2027-01-05T03:20:00Z"
        for times in (("2027-01-04T04:20:00+01:00",), ("2027-01-04T03:20:00.000Z",), (first, last), (last, first)):
            with self.subTest(times=times):
                self.play([entry(times=times)])
                self.assertEqual(self.call()[0].time, datetime.datetime.fromisoformat(first))
        for times in ((), ("2027-01-04T03:20:00",), ("no time",), (None,), (first, None)):
            with self.subTest(times=times):
                self.refuses([entry(times=times)])

    def test_what_does_not_fit_is_passed_over(self):
        broken = [
            None, 1, [], {}, {"verificationResult": None}, entry(issuer="https://token.actions.example.com"),
            entry(sourceRepositoryIdentifier="1002"),
        ]
        self.play([*broken, entry(times=("2028-01-01T00:00:00Z",)), entry(times=("2026-01-01T00:00:00Z",))])
        self.assertEqual([one.time.year for one in self.call()], [2026, 2028])

    def test_how_gh_ends(self):
        self.refuses([entry()], code=1)
        self.refuses([])
        for answer in ("", "no JSON", "{}", "null", '"text"', "[" * 60000):
            with self.subTest(answer[:9]):
                self.refuses(answer, sentence="gh cannot be asked")

    def test_gh_cannot_be_asked(self):
        self.cannot_be_asked("gh", self.call)
        self.play([entry()])
        self.write("gh", GH, 0o644)
        self.refused("gh cannot be asked", self.call)
        (self.root / "gh").unlink()
        self.refused("gh cannot be asked", self.call)


class Owner(Trial):
    DATA = b'{"trust": true}\n'

    def setUp(self):
        super().setUp()
        self.key = self.new_key("key")
        self.believe("owner", self.key)
        self.signature = self.sign(self.key, "right")

    def new_key(self, name):
        run_program(["/usr/bin/ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "", "-f", str(self.root / name)],
                    timeout=60, check=True)
        return self.root / name

    def believe(self, name, key):
        self.write("keys", f'{name} namespaces="house-trust" {key.with_suffix(".pub").read_text()}')

    def sign(self, key, name, purpose="house-trust"):
        (self.root / name).write_bytes(self.DATA)
        run_program(["/usr/bin/ssh-keygen", "-Y", "sign", "-f", str(key), "-n", purpose, str(self.root / name)],
                    timeout=60, check=True, capture_output=True)
        signature = self.root / f"{name}.sig"
        signature.chmod(0o644)
        return signature

    def refuses(self, data, signature):
        self.refused("trust.json is not signed by the owner", self.signatures.by_owner, data, signature)

    def test_a_right_signature(self):
        with mock.patch.object(signed, "run_program", wraps=run_program) as asked:
            self.assertIsNone(self.signatures.by_owner(self.DATA, self.signature))
        words = ["-Y", "verify", "-f", self.root / "keys", "-I", "owner", "-n", "house-trust", "-s", self.signature]
        asked.assert_called_once_with(
            self.command(NOBODY, "/usr/bin/ssh-keygen", *words), timeout=60, input=self.DATA, capture_output=True)

    def test_what_the_owner_has_not_signed(self):
        for data in (b"", self.DATA[:-1], self.DATA + b"x"):
            with self.subTest(data=data):
                self.refuses(data, self.signature)
        half = self.signature.read_text()[:100]
        cases = {
            "another key": self.sign(self.new_key("other"), "other-file"),
            "another purpose": self.sign(self.key, "file", purpose="file"),
            "empty": self.write("empty", ""), "no signature": self.write("text", "no signature\n"),
            "cut off": self.write("half", half), "not there": self.root / "nowhere",
        }
        for case, signature in cases.items():
            with self.subTest(case):
                self.refuses(self.DATA, signature)
        self.believe("somebody", self.key)
        self.refuses(self.DATA, self.signature)

    def test_ssh_keygen_cannot_be_asked(self):
        self.cannot_be_asked("ssh-keygen", self.signatures.by_owner, self.DATA, self.signature)
