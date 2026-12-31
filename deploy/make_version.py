#!/usr/bin/env python3
"""Make version.json, the list that says which programs and which panel belong together. release.yml starts it on main.

make_version.py FOLDER finds programs.tar.gz in this folder and puts panel.tar.gz and version.json beside it. The panel
is the newest one that main of its repository has built and signed. For both repositories GitHub is asked which checks
main wants, and what they have said about exactly this commit when it was on main. It waits for those that still run, an
hour at most. When one is missing or not green, there is no version, and the next run tries it again.
What is public stays there for ever. So a night makes no version when the last one has both commits already and is not
older than 20 days. Then it ends with a 0, and there is no version.json.
The number of a version is the number of this run of the workflow. It begins again at 1 when the file of the workflow
gets another name. So a new name needs a greater epoch in parts.json, where the panel and the machine stand too.
"""
import argparse
import datetime
import hashlib
import json
import os
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from deploy import version
from security.run_program import ProgramError
from security.run_program import run_program


class Problem(Exception):
    """One sentence that says why there is no version."""


def options():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--gh", default="/usr/bin/gh", help="the full path of gh")
    parser.add_argument("--parts", type=Path, default=ROOT / "deploy" / "parts.json",
                        help="the file with the epoch, the panel and the machine")
    parser.add_argument("folder", type=Path, help="the folder with programs.tar.gz")
    return parser.parse_args()


def call(command, failure):
    """What gh writes. It is asked three times, because the next run is only tomorrow."""
    for pause in (0, 10, 60):
        time.sleep(pause)
        try:
            result = run_program(command, timeout=300, input=b"", capture_output=True)
        except ProgramError:
            continue
        if result.returncode == 0:
            return result.stdout
    raise Problem(failure)


def ask(gh, address):
    return json.loads(call([gh, "api", address], f"GitHub does not answer to {address}"))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def download(gh, repo, asset):
    address = f"repos/{repo}/releases/assets/{asset['id']}"
    command = [gh, "api", "-H", "Accept: application/octet-stream", address]
    data = call(command, f"GitHub does not answer to {address}")
    if asset["digest"] != "sha256:" + digest(data):
        raise Problem(f"{asset['name']} has arrived with other bytes")
    return data


def pages(gh, prefix, key=None):
    items = []
    page = 1
    while True:
        answer = ask(gh, f"{prefix}{page}")
        current = answer if key is None else answer[key]
        items.extend(current)
        if len(current) < 100:
            return items
        page += 1


def public_releases(gh, repo):
    """The files of each release that is no draft, by the name of its tag."""
    releases = ask(gh, f"repos/{repo}/releases?per_page=100")
    return {one["tag_name"]: {asset["name"]: asset for asset in one["assets"]} for one in releases if not one["draft"]}


def public_version(gh, repo):
    """version.json of the public version with the greatest number, or None. It is not judged by the rules of today."""
    versions = {}
    for tag, assets in public_releases(gh, repo).items():
        match = re.fullmatch(r"version-([1-9][0-9]*)", tag)
        if match:
            versions[int(match[1])] = assets
    return json.loads(download(gh, repo, versions[max(versions)]["version.json"])) if versions else None


def newest_panel(gh, repo):
    """The newest commit of main with a panel in a release, and that file. A newer panel can still be on its way."""
    commits = ask(gh, f"repos/{repo}/commits?sha=main&per_page=100")
    releases = public_releases(gh, repo)
    for item in commits:
        assets = releases.get(f"build-{item['sha']}", {})
        if "panel.tar.gz" in assets:
            return item["sha"], assets["panel.tar.gz"]
    raise Problem(f"main of {repo} has no panel in a release")


def required_checks(gh, repo):
    names = set()
    prefix = f"repos/{repo}/rules/branches/main?per_page=100&page="
    for rule in pages(gh, prefix):
        if rule["type"] != "required_status_checks":
            continue
        for entry in rule["parameters"]["required_status_checks"]:
            name = entry["context"]
            if entry.get("integration_id") != 15368:
                raise Problem(f"the check {name} of {repo} can come from anywhere")
            names.add(name)
    if not names:
        raise Problem(f"main of {repo} asks for no check")
    return sorted(names)


def jobs_of_main(gh, repo, commit):
    """The jobs of the newest run of each workflow that has looked at this commit on main. For a pull request the checks
    look at another tree."""
    newest = {}
    for run in pages(gh, f"repos/{repo}/actions/runs?head_sha={commit}&per_page=100&page=", "workflow_runs"):
        on_main = run["head_branch"] == "main" and run["head_sha"] == commit
        if on_main and run["event"] in ("push", "schedule", "workflow_dispatch"):
            newest[run["path"]] = max(run["id"], newest.get(run["path"], 0))
    jobs = []
    for number in newest.values():
        jobs.extend(pages(gh, f"repos/{repo}/actions/runs/{number}/jobs?per_page=100&page=", "jobs"))
    return jobs


def checks_for(gh, repo, commit, started):
    """The number of the job behind each check. It waits for what is missing or still runs."""
    names = required_checks(gh, repo)
    while True:
        jobs = jobs_of_main(gh, repo, commit)
        found = {}
        waiting = []
        for name in names:
            mine = [job for job in jobs if job["name"] == name]
            for job in mine:
                if job["status"] == "completed" and job["conclusion"] != "success":
                    raise Problem(f"the check {name} of {repo} is not green")
            if not mine or any(job["status"] != "completed" for job in mine):
                waiting.append(name)
            else:
                found[name] = max(job["id"] for job in mine)
        if not waiting:
            return found
        if time.monotonic() - started >= 3600:
            raise Problem(f"the check {waiting[0]} has not looked at {repo}")
        print(f"Waiting for {', '.join(waiting)} of {repo}", flush=True)
        time.sleep(120)


def this_run():
    """The repository, the commit and the path of the workflow, when this is a run of main."""
    names = "GITHUB_REPOSITORY", "GITHUB_SHA", "GITHUB_REF", "GITHUB_WORKFLOW_SHA", "GITHUB_WORKFLOW_REF"
    repository, commit, ref, workflow_commit, workflow = (os.environ[name] for name in names)
    path = workflow.removeprefix(f"{repository}/").removesuffix("@refs/heads/main")
    if (ref, workflow_commit, workflow) != ("refs/heads/main", commit, f"{repository}/{path}@refs/heads/main"):
        raise Problem("only a run of main makes a version")
    return repository, commit, path


def nothing_is_new(old, commit, panel_commit):
    """Whether the last version has both commits already, and can still be taken for some days."""
    if old is None or [old["parts"][name]["commit"] for name in ("programs", "panel")] != [commit, panel_commit]:
        return False
    age = datetime.datetime.now(datetime.timezone.utc) - datetime.datetime.fromisoformat(old["made"])
    return age < datetime.timedelta(days=20)


def fetch_panel(gh, repo, commit, asset, path, workflow_path):
    """Puts the panel at this path, when main has signed it for this commit."""
    if asset["size"] > 200 * 1024 * 1024:
        raise Problem("panel.tar.gz is too large")
    data = download(gh, repo, asset)
    with path.open("xb") as output:
        output.write(data)
    certificate = f"https://github.com/{repo}/{workflow_path}@refs/heads/main"
    command = [gh, "attestation", "verify", str(path), "--repo", repo, "--cert-identity", certificate,
               "--source-ref", "refs/heads/main", "--source-digest", commit, "--deny-self-hosted-runners"]
    call(command, f"panel.tar.gz is not signed by main of {repo}")


def make(args):
    started = time.monotonic()
    repository, commit, workflow_path = this_run()
    number = int(os.environ["GITHUB_RUN_NUMBER"])
    config = json.loads(args.parts.read_bytes())
    old = public_version(args.gh, repository)
    if old is not None and old["epoch"] == config["epoch"] and old["number"] >= number:
        raise Problem(f"version {old['number']} is public already, and this run has only the number {number}")
    panel = config["panel"]["repository"]
    if ask(args.gh, f"repos/{panel}")["id"] != config["panel"]["id"]:
        raise Problem(f"{panel} is another repository now")
    panel_commit, asset = newest_panel(args.gh, panel)
    if os.environ["GITHUB_EVENT_NAME"] == "schedule" and nothing_is_new(old, commit, panel_commit):
        print(f"Nothing is new since version {old['number']}")
        return
    fetch_panel(args.gh, panel, panel_commit, asset, args.folder / "panel.tar.gz", workflow_path)
    parts, tested = {}, {}
    # The panel is ready since long. When it is not good, nobody has to wait for the programs.
    for name, repo, built in (("panel", panel, panel_commit), ("programs", repository, commit)):
        tree = ask(args.gh, f"repos/{repo}/commits/{built}")["commit"]["tree"]["sha"]
        parts[name] = {"repository": repo, "commit": built, "tree": tree,
                       "sha256": digest((args.folder / f"{name}.tar.gz").read_bytes())}
        tested[repo] = {"tree": tree, "checks": checks_for(args.gh, repo, built, started)}
    now = datetime.datetime.now(datetime.timezone.utc)
    data = {
        "form": 1, "epoch": config["epoch"], "number": number, "made": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "until": (now + datetime.timedelta(days=30)).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "workflow": {"path": workflow_path, "commit": commit, "sha256": digest((ROOT / workflow_path).read_bytes())},
        "parts": parts, "machine": config["machine"], "tested": tested, "together": int(os.environ["GITHUB_RUN_ID"]),
    }
    raw = json.dumps(data, indent=1).encode() + b"\n"
    version.read_version(raw)
    (args.folder / "version.json").write_bytes(raw)
    print(f"Version {number}, and the checksum of version.json is {digest(raw)}")


def main():
    try:
        make(options())
    except (Problem, version.Wrong) as error:
        print(f"No version: {error}", file=sys.stderr)
        return 1
    except (OSError, KeyError, TypeError, ValueError) as error:
        print(f"No version: a file or an answer is not right: {error!r}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
