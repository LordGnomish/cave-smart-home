# The checks, and what they do not see

Every check runs for every pull request into `main` and again on `main`, only on machines of GitHub. None of them gets a secret, and none runs at home.

| Check | Red when |
| --- | --- |
| `security-gates` | something is in the source that does not belong here: a secret, a model, a new library, or a Python file that stands in no list. Also when Gitleaks finds a secret in any commit, or when Semgrep, Bandit or Ruff find something in the nine modules of the Python reference |
| `python-scan-coverage` | Semgrep and Bandit have not scanned exactly the files of the two lists below, or find something in them |
| `reference (3.10)`, `(3.12)`, `(3.14)` | a test of the Python reference fails, or its package is not the same when it is built twice |
| `native-proof` | a proof of the Rattle code does not hold, or one of its tests fails or is missing |
| `decisions` | the Rust code there is not what `scripts/plain_rust.py` makes out of the Rattle code, or a test fails |
| `house`, `hue-reader` | the format, Clippy or a test finds something. For `house` the whole program is asked from outside too, for 50 seconds, with right questions and with wrong ones, and every answer is held to the contract |
| `machine` | the two programs do not run on a machine with systemd, Caddy and nftables as they will at home, or a test of the program that brings a new version fails. What it starts stands in `deploy/check/trials.txt` |
| `build` | a program that would go out cannot be built, needs a library that nobody has allowed, does not start, or has no list of its parts |
| `size`, `secrets`, `workflows`, `known-holes`, `gates` | [LordGnomish/.github](https://github.com/LordGnomish/.github) says it. All repositories share these five, and `known-holes` looks every day |

`gates` also says which of these checks `main` waits for. The files in `.github/protected.toml` decide whether a check is green, so they change only in two steps.

After a merge `source-provenance` packs the source of `main` with a list of its parts, and GitHub signs where it comes from.

**What comes in from outside:** the Python reference needs no library. What builds its package stands in `requirements.txt` with its checksum. Rust with Cargo is only in the folders that `RUST_FOLDERS` in `security/check_repository.py` names. Each one has a `Cargo.toml` and its `Cargo.lock`, every package in the lock comes from crates.io and has a checksum, and there are no settings for Cargo. The tests of a Rattle library, such as `answer/src/tests.rs`, end with `.rs` too. The compiler of Rattle builds them, and no package can come in there.

**What no check sees:**

- No scanner reads the Rattle code or the Rust code. There the compiler, the proofs, Clippy and the tests have to find a mistake.
- No scanner looks at the running program for weak points that nobody knows (DAST).
- No real device answers. All examples are invented or taken from the description of the maker.
- Nobody but the reader of a change notices yet that a test goes away together with its name in a list. A shared check for that is being built.

## The two lists of the scanners

The job `python-scan-coverage` scans two lists: the application modules in `security/check_repository.py`, and every tool and test in `security/helpers.txt`. A Python file that stands in no list is red. To add a tool or a test, enter it in `security/helpers.txt`; one for the machine also stands in `deploy/check/trials.txt`. Both lists are looked at against the files that are really there, so they do not stand in `.github/protected.toml`.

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
