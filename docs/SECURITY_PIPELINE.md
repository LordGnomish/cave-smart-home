# Public security pipeline scope

Exact reviewed baseline: `3788bede5d74765203d0d1a2d49be153e6486a8a`. Existing CI is unchanged.

- GitHub-hosted Ubuntu 26.04, no home runner, secrets, production endpoints, or model weights.
- Gitleaks full history and worktree: immutable GHCR digest; redacted output; failures block.
- Local tracked regular UTF-8 source size, sensitive paths, and dependency admission guard. This narrow guard supplements, not replaces, Gitleaks.
- Python SAST: Semgrep and Bandit scan two exact lists of files, see below. Ruff scans the nine application modules. The tracked source guard admits only the files of the two lists; new Python paths require reviewed scope updates. Only the exact root `pyproject.toml` is admitted; nested or alternate Python project manifests require reviewed dependency policy. Runtime Python dependencies are empty; setuptools>=61 is a build requirement, not a locked/audited toolchain. This lane does not install or package the project. Native Rattle syntax is not covered by those analyzers.
- Rust with Cargo: only in the folders that `RUST_FOLDERS` in `security/check_repository.py` names. Each has a `Cargo.toml` and its `Cargo.lock`, every package in the lock comes from crates.io and has a checksum, and there are no settings for Cargo. The tests of a Rattle library, such as `answer/src/tests.rs`, end with `.rs` too. The compiler of Rattle builds them, and no package can come in there.
- SCA: no application dependency scan claim. New supported dependency manifests or changed declared Python/build requirements must update the lock and vulnerability audit policy. Native compiler/container/system dependencies are not assessed by the source gate.
- The program in `house/` is an HTTP server that listens only on 127.0.0.1. The job `house` starts it, and `house/check/whole_house.py` asks it over real connections for 50 seconds, with right questions and with wrong ones, and holds every answer to the contract. That is no scanner that looks for weak points nobody knows (DAST), and there is none here yet. The server with TLS that will stand in front of it is not here either. No live device tests.
- On canonical main push only after source gates pass: exact source archive + CycloneDX Syft source inventory + checksums + GitHub provenance attestation. This is not a runtime SBOM, release signing or production deployment.
- Native static analysis, dependency audit and artifact provenance must be added to actual pinned compiler/build lanes before production eligibility.
- First hosted run must verify scanner execution, rule compatibility, source inventory and signed attestations. No claim of execution until observed.

## The two lists of the scanners

The job `python-scan-coverage` scans two lists. They are in `security/check_repository.py`. A Python file that stands in no list is red. To add one, enter it there and raise the number of files in `.github/workflows/security.yml`.

| List | Files | Semgrep rules | What Bandit may find |
| --- | --- | --- | --- |
| `references` | the nine modules in the root folder | `security/semgrep.yml` | nothing |
| `helpers` | tests and helper scripts | `security/semgrep-helpers.yml` | the three findings of the shared functions |

The rules for tests and helper scripts:

- Start a program only with `run_program` or `running_program` from `security/run_program.py`. Both want a list that begins with the full path of the program. The first one waits for its end and wants a time limit. The second one is for a program that goes on by itself, and kills it at the end of a block. They use no shell. They are no sandbox, so they never get anything that comes from outside.
- Connect and listen only at `127.0.0.1`, and write this address out. Use `socket` or `http.client`.
- Do not silence a scanner with a comment. Repair the finding.

Bandit reports every use of `subprocess`. In `security/run_program.py` it must find exactly B404 once and B603 twice. Another finding is red, and a missing one is red too.

The job shows how often a rule was broken, but not where. To see the place, scan the file on your machine. The last line tries the rules on the examples in `security/semgrep.txt` and `security/semgrep-helpers.txt`. The job does that too. Without Semgrep the unit tests of `security/` skip it.

```sh
bandit tests/test_reference.py
semgrep scan --config security/semgrep-helpers.yml --metrics=off tests/test_reference.py
semgrep scan --test --strict --metrics=off security
```

The rules read the text of a file. They find mistakes. They do not prove what a program does.
