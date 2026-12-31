"""Who has signed a file. gh and ssh-keygen look at it as an ordinary user without a network, and never as root.

by_github is for what a workflow of GitHub has signed, by_owner for what the owner has signed with a key of his own.
What is not right raises NotSigned, with one sentence that shows nothing out of the file.
"""
import datetime
import json
import re
from typing import NamedTuple

from security.run_program import ProgramError
from security.run_program import run_program


class NotSigned(Exception):
    """One sentence that says what is not right."""


class Signed(NamedTuple):
    """What a signature of GitHub says: the commit, the number of the run, and when it was signed."""

    commit: str
    run: int
    time: datetime.datetime


class Signatures:
    def __init__(self, gh, roots, keys, user=492):
        self.gh = gh
        self.roots = roots
        self.keys = keys
        self.user = user

    def _ask(self, program, arguments, data, name):
        """Starts it without anything of root: no environment, no network, no right."""
        command = [
            "/usr/bin/env", "-i", "HOME=/nonexistent", "PATH=/usr/bin", "TZ=UTC",
            "GH_TELEMETRY=0", "GH_NO_UPDATE_NOTIFIER=1", "/usr/bin/unshare", "--net", "--",
            "/usr/bin/setpriv", f"--reuid={self.user}", f"--regid={self.user}", "--clear-groups",
            "--no-new-privs", "--inh-caps=-all", "--ambient-caps=-all", "--bounding-set=-all", "--",
            str(program), *arguments,
        ]
        try:
            result = run_program(command, timeout=60, input=data, capture_output=True)
        except (OSError, ProgramError) as error:
            raise NotSigned(f"{name} cannot be asked") from error
        if result.returncode in (126, 127):  # What setpriv says when it cannot start the program.
            raise NotSigned(f"{name} cannot be asked")
        return result

    def by_github(self, path, signatures, checksum, writer):
        repository = writer["repository"]
        address = f"https://github.com/{repository}"
        identity = f"{address}/{writer['workflow']}@refs/heads/main"
        message = f"{path.name} is not signed by {repository}"
        arguments = [
            "attestation", "verify", str(path), "--bundle", str(signatures),
            "--custom-trusted-root", str(self.roots), "--repo", repository,
            "--cert-identity", identity, "--source-ref", "refs/heads/main",
            "--deny-self-hosted-runners", "--format", "json",
        ]
        result = self._ask(self.gh, arguments, b"", "gh")
        if result.returncode != 0:
            raise NotSigned(message)
        try:
            entries = json.loads(result.stdout)
        except (ValueError, RecursionError) as error:
            raise NotSigned("gh cannot be asked") from error
        if type(entries) is not list:
            raise NotSigned("gh cannot be asked")
        counted = [item for item in (_entry(entry, address, identity, checksum) for entry in entries) if item]
        if not counted:
            raise NotSigned(message)
        chosen = [signed for signed, source_id in counted if source_id == str(writer["id"])]
        if not chosen:
            raise NotSigned(f"{path.name} is signed by another repository with the name {repository}")
        return sorted(chosen, key=lambda signed: signed.time)

    def by_owner(self, data, signature):
        arguments = [
            "-Y", "verify", "-f", str(self.keys), "-I", "owner",
            "-n", "house-trust", "-s", str(signature),
        ]
        result = self._ask("/usr/bin/ssh-keygen", arguments, data, "ssh-keygen")
        if result.returncode != 0:
            raise NotSigned("trust.json is not signed by the owner")


def _entry(entry, address, identity, checksum):
    """What this signature says, and the number of its repository. None when it does not count."""
    try:
        result = entry["verificationResult"]
        certificate = result["signature"]["certificate"]
        commit = certificate["sourceRepositoryDigest"]
        words = {
            "subjectAlternativeName": identity, "buildSignerURI": identity, "buildConfigURI": identity,
            "issuer": "https://token.actions.githubusercontent.com", "runnerEnvironment": "github-hosted",
            "sourceRepositoryURI": address, "sourceRepositoryRef": "refs/heads/main",
            "buildSignerDigest": commit, "buildConfigDigest": commit,
        }
        if any(certificate[name] != word for name, word in words.items()):
            return None
        if re.fullmatch(r"[0-9a-f]{40}", commit) is None:
            return None
        pattern = re.escape(address) + r"/actions/runs/([1-9][0-9]*)/attempts/[1-9][0-9]*"
        run = int(re.fullmatch(pattern, certificate["runInvocationURI"])[1])
        if checksum not in [subject["digest"]["sha256"] for subject in result["statement"]["subject"]]:
            return None
        times = [_timestamp(item["timestamp"]) for item in result["verifiedTimestamps"]]
        return Signed(commit, run, min(times)), certificate["sourceRepositoryIdentifier"]
    except (KeyError, TypeError, ValueError):
        return None


def _timestamp(value):
    moment = datetime.datetime.fromisoformat(value)
    if moment.tzinfo is None:
        raise ValueError
    return moment
