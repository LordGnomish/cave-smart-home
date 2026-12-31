"""What the tests of offer and yes share: a house that is asked only by its commands, an owner with a real key, a gh.

There is no test in here. gh is played and believes what stands in a file with signatures. env, unshare, setpriv and
ssh-keygen are the real ones.
"""
import datetime
import io
import json
from pathlib import Path
import tempfile
import types

from deploy import parcel
from deploy.offered_trial import DAY
from deploy.offered_trial import HOUR
from deploy.offered_trial import PANEL
from deploy.offered_trial import sha256
from deploy.offered_trial import signature
from deploy.offered_trial import text
from deploy.offered_trial import the_trust
from deploy.offered_trial import the_version
from deploy.offered_trial import the_word
from deploy.release_trial import Line
from deploy.release_trial import Version
from security.run_program import run_program

NOBODY = 65534  # ssh-keygen wants a user that the machine knows, and every machine knows this one.
GH = '''#!/usr/bin/python3 -I
"""Says what gh says, but believes what stands in the file with the signatures."""
import hashlib
import json
import sys

path, words = sys.argv[3], dict(zip(sys.argv[4::2], sys.argv[5::2]))
with open(words["--bundle"], encoding="utf-8") as file:
    said = json.load(file)
with open(path, "rb") as file:
    checksum = hashlib.sha256(file.read()).hexdigest()
address = f"https://github.com/{said['repository']}"
workflow = f"{address}/{said['workflow']}@refs/heads/main"
if (said["sha256"], said["repository"], workflow) != (checksum, words["--repo"], words["--cert-identity"]):
    sys.exit(1)
certificate = dict.fromkeys(("subjectAlternativeName", "buildSignerURI", "buildConfigURI"), workflow)
certificate |= dict.fromkeys(("sourceRepositoryDigest", "buildSignerDigest", "buildConfigDigest"), said["commit"])
certificate |= {
    "issuer": "https://token.actions.githubusercontent.com", "runnerEnvironment": "github-hosted",
    "sourceRepositoryURI": address, "sourceRepositoryRef": words["--source-ref"],
    "sourceRepositoryIdentifier": str(said["id"]),
    "runInvocationURI": f"{address}/actions/runs/{said['run']}/attempts/1",
}
print(json.dumps([{"verificationResult": {
    "signature": {"certificate": certificate}, "verifiedTimestamps": [{"timestamp": said["time"]}],
    "statement": {"subject": [{"name": "a file", "digest": {"sha256": checksum}}]},
}}]))
'''


class House(Line):
    """A house of the form 1 and of the generation 2. `now_is` is the time at the beginning of the test."""

    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory(prefix="house-owner-")
        cls.addClassCleanup(folder.cleanup)
        cls.key = Path(folder.name, "owner")
        cls.keygen("-t", "ed25519", "-N", "", "-C", "", "-f", str(cls.key))

    @staticmethod
    def keygen(*words):
        run_program(["/usr/bin/ssh-keygen", "-q", *words], timeout=30, capture_output=True, check=True)

    def setUp(self):
        super().setUp()
        self.root.chmod(0o755)  # The ordinary user who looks at the signatures reads in it.
        self.now_is = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)
        self.start = self.root / "start"
        self.start.mkdir()
        self.set_generation(2)
        (self.root / "gh").write_text(GH)
        (self.root / "gh").chmod(0o755)
        words = self.key.with_suffix(".pub").read_text()
        (self.root / "owner.keys").write_text(f'owner namespaces="house-trust" {words}')
        self.words = 0

    def set_generation(self, number):
        (self.start / "generation").write_text(f"{number}\n")

    def command(self, *words):
        options = ["--start", self.start, "--gh", self.root / "gh", "--roots", self.root / "roots.jsonl"]
        options += ["--owner-keys", self.root / "owner.keys", "--looks", NOBODY]
        return super().command(*options, *words)

    def parcel(self, files):
        folder, stream = Path(tempfile.mkdtemp(dir=self.root)), io.BytesIO()
        for name, data in files.items():
            (folder / name).write_bytes(data)
        parcel.send(folder, next(iter(files)), stream)
        return stream.getvalue()

    def offer(self, files):
        return self.call("offer", given=self.parcel(files))

    def brings(self, files, says):
        """The messenger brings this parcel, and the house says this sentence."""
        done = self.offer(files)
        self.assertEqual((done.code, done.says), (0, f"{says}\n"))

    def trusts(self, changes=None):
        """The owner signs a trust.json with his key, and it is brought."""
        times = {("begin", "newest"): text(self.now_is - DAY), ("until",): text(self.now_is + 300 * DAY)}
        files, folder = the_trust(times | (changes or {})), Path(tempfile.mkdtemp(dir=self.root))
        (folder / "trust.json").write_bytes(files["trust.json"])
        self.keygen("-Y", "sign", "-f", str(self.key), "-n", "house-trust", str(folder / "trust.json"))
        files["trust.json.sig"] = (folder / "trust.json.sig").read_bytes()
        self.brings(files, f"trust.json number {json.loads(files['trust.json'])['number']} counts here.")

    def made(self, number, seed, changes=None):
        """A version with real archives: its `files`, its `name` as a folder, and the words for a yes."""
        archives = Version(seed)
        usual = {
            ("parts", "programs", "sha256"): sha256(archives.programs), ("machine",): {"from": 1, "to": 1},
            ("parts", "panel", "sha256"): sha256(archives.panel), ("made",): text(self.now_is - 2 * HOUR),
            ("until",): text(self.now_is + 20 * DAY),
        }
        files = the_version(number, seed, usual | (changes or {}))
        files |= {"programs.tar.gz": archives.programs, "panel.tar.gz": archives.panel}
        files["panel.jsonl"] = signature(archives.panel, PANEL, 1002, commit="b" * 40)
        checksum = sha256(files["version.json"])
        made = types.SimpleNamespace(name=checksum[:40], files=files, yes=["yes", number, checksum])
        inside = {path: f"{Path(path).parts[0]} {seed}\n" for path in ("house", "hue-reader", "panel/index.html")}
        inside["version.json"] = files["version.json"].decode()
        self.versions[made.name] = types.SimpleNamespace(files=inside)
        return made

    def word(self, made):
        """The auditor says that this version is the newest one, each time a second later than before."""
        self.words += 1
        return the_word(made.files, time=self.now_is - HOUR + self.words * datetime.timedelta(seconds=1))

    def waits(self, number, seed, changes=None):
        """The word and the version are brought, and nothing of it runs."""
        made = self.made(number, seed, changes)
        self.brings(self.word(made), f"Version {number} is not here yet.")
        self.brings(made.files, f"Version {number} waits for a yes.")
        return made

    def counter(self):
        """What stands in both places, which have to be the same."""
        last, base = (json.loads((folder / "counter.json").read_bytes()) for folder in (self.last, self.at))
        self.assertEqual(last, base)
        return last["number"], last["went_back"]
