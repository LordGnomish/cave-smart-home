"""Look at the signatures of a version as the machine at home does it, before it becomes public. Run as root.

as_at_home.py FOLDER finds version.json and both archives there, and GitHub has signed them a moment ago. It fetches the
signatures and the roots of GitHub as files, and then signed.py looks at them without a network, as it does at home. So
nothing becomes public that the machine at home would refuse. The environment has GH_TOKEN and GITHUB_REPOSITORY_ID.
"""
import hashlib
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))  # python3 -I leaves this folder out.
from deploy import signed
from deploy import version
from security.run_program import ProgramError
from security.run_program import run_program

GH = Path("/usr/bin/gh")
NOBODY = 65534

class Wrong(Exception):
    """One sentence that says why it may not become public."""

# What ends as a sentence: something is not right, a program has no answer, or a file or an answer has another form.
REFUSED = (Wrong, signed.NotSigned, version.Wrong, ProgramError, OSError, KeyError, TypeError, ValueError)

def gh(*words):
    return run_program([str(GH), *words], timeout=120, input=b"", capture_output=True, check=True).stdout

def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()

def signed_by(work, name, writer):
    """What signed.py finds. The signatures lie beside the file, where an ordinary user can read both."""
    checksum = digest(work / name)
    answer = json.loads(gh("api", f"repos/{writer['repository']}/attestations/sha256:{checksum}"))
    signatures = work / f"{name}.jsonl"
    signatures.write_text("".join(json.dumps(item["bundle"]) + "\n" for item in answer["attestations"]))
    checker = signed.Signatures(GH, work / "roots.jsonl", work / "no-keys", NOBODY)
    return checker.by_github(work / name, signatures, checksum, writer)

def check(folder, work):
    data = version.read_version((folder / "version.json").read_bytes())
    parts, workflow = data["parts"], {"workflow": data["workflow"]["path"]}
    for name in ("programs", "panel"):
        if digest(folder / f"{name}.tar.gz") != parts[name]["sha256"]:
            raise Wrong(f"{name}.tar.gz does not have the checksum in version.json")
        print(f"ok {name}.tar.gz has the checksum in version.json")
    for name in ("version.json", "panel.tar.gz"):
        shutil.copyfile(folder / name, work / name)
    (work / "roots.jsonl").write_bytes(gh("attestation", "trusted-root"))
    ours = {"repository": parts["programs"]["repository"], "id": int(os.environ["GITHUB_REPOSITORY_ID"])}
    found = signed_by(work, "version.json", ours | workflow)
    if not any((item.commit, item.run) == (parts["programs"]["commit"], data["together"]) for item in found):
        raise Wrong("version.json is not signed for the commit of the programs and by this run")
    print("ok version.json is signed for the commit of the programs and by this run")
    panel = json.loads((ROOT / "deploy" / "parts.json").read_bytes())["panel"]
    found = signed_by(work, "panel.tar.gz", panel | workflow)
    if not any(item.commit == parts["panel"]["commit"] for item in found):
        raise Wrong("panel.tar.gz is not signed for the commit in version.json")
    print("ok panel.tar.gz is signed for the commit in version.json")

def main():
    if len(sys.argv) != 2:
        print("no folder: it needs exactly one word")
        return 1
    os.umask(0o022)
    with tempfile.TemporaryDirectory(prefix="as-at-home-") as name:
        work = Path(name)
        work.chmod(0o755)  # The ordinary user who looks at the signatures reads in it.
        try:
            check(Path(sys.argv[1]).resolve(), work)
        except REFUSED as error:
            print(f"no {error}")
            return 1
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
