# Build and test — Rattle track

## Scope and reproducibility

This guide distinguishes the merged Python reference from unmerged native
research. Do not execute research on a production host or connected home
network. Inputs are fictional, explicit and local; no real configuration,
credential, discovery or device access is needed.

| Snapshot | Exact identity | Result |
| --- | --- | --- |
| Merged reference | `fecc7caeddf7df4f141720f12b373977d430d9a6` | All 50 tracked fixture/source/document blobs retrieved and matched to Git blob identities; 232/232 unit tests ran with Python 3.12.16; source quickstart and offline package entry points exercised. |
| Native research | [#21 at `61cd63a615ca7a497bd5f7e2fdd451c1d90b2d5e`](https://github.com/LordGnomish/cave-smart-home/tree/61cd63a615ca7a497bd5f7e2fdd451c1d90b2d5e) | [Reference CI](https://github.com/LordGnomish/cave-smart-home/actions/runs/52110732412), [C Hue transport CI](https://github.com/LordGnomish/cave-smart-home/actions/runs/52110732425), [SQLite C ABI CI](https://github.com/LordGnomish/cave-smart-home/actions/runs/52110732546) successful. These GitHub jobs are not native Rattle proof. |
| Isolated Rattle native reader research, same draft head | Compiler checkout `3237c1496bb7566637d2bacf51c67d8c984d4e56`; compiler executable SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`; Bazel executable SHA-256 `7f775b54bbec487efaf0f49ccda1d2ed02cd34f582edfdd6aeeec76e39ef585c` | 14/14 actual native pinned-binding synthetic chains; a no-config production candidate returned unknown. Native fixture SHA-256 `80d27fd3fb9a77e4d59d44e172e7371b74066d72a003206e1741f90a90330b47`. These are isolated artifact/test observations, not a clean public bootstrap or published release. |
| Local API integration | Separate experiment, not part of #21 | 5/5 isolated Rattle-native reader to TLS client API tests using only the synthetic bridge. This is not a public service release or hardware result. |

Refresh evidence after changing source/toolchain. The count from one reference
or native fixture run is not proof of full parity, arbitrary-input safety,
a physical device, performance advantage or a deployed system.

## 1. Reference quickstart (merged main)

Prerequisites: Python 3.10+ and the source tree. No package install is needed.
Getting source initially requires access to the public repository; after the
checkout the following commands need no network or other services.

```sh
git clone https://github.com/LordGnomish/cave-smart-home.git
cd cave-smart-home
# Pin the audit snapshot to reproduce the listed 232 tests:
git checkout --detach fecc7caeddf7df4f141720f12b373977d430d9a6
python3 reconcile.py --config examples/synthetic.json
python3 -m unittest discover -s tests -v
```

The example emits an inert `proposal-only` preview, not a device action.

The stdio API requires initialization before tools/list:

```sh
python3 mcp_reference.py --config examples/synthetic.json <<'JSON'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
JSON
```

Expected tools: `reconcile_preview` and `desired_state`. Additional fixture
flags add only read-only observations, never commands. See README for the
fixture paths. What builds the package comes with its checksum, by
`python3 -m pip install --require-hashes --no-deps -r requirements.txt`. After
that the package is built without anything from outside, by
`python3 -m pip install --no-index --no-build-isolation .`. The reference
workflow does both in each run: it tries a wrong checksum first, builds the
package twice, compares both files byte for byte, and keeps one. The two console
entry points are `cave-smart-home` and `cave-smart-home-mcp`; both require
`--config`.

The [reference workflow](../.github/workflows/reference-tests.yml) uses
GitHub-hosted Ubuntu 24.04 and Python 3.10/3.12/3.14. Public fixture work must
never register or invoke a home-network runner.

## 2. Native research (unmerged draft, not the reference)

The reviewed source is in #21. Its
[MODULE.bazel](https://github.com/LordGnomish/cave-smart-home/blob/61cd63a615ca7a497bd5f7e2fdd451c1d90b2d5e/MODULE.bazel)
uses a local override `../rattle/rattle`; the public project tree does not
include that compiler or a complete portable bootstrap. The evidence above
identifies the isolated compiler build, but no independently reproducible
upstream installer or toolchain distribution is yet specified in this repo.
Do not start a build on a production host or claim an arbitrary installed
compiler matches the evidence.

Once a separately verified, compatible research compiler and Bazel are
available at the module's required location, the draft's
[BUILD.bazel](https://github.com/LordGnomish/cave-smart-home/blob/61cd63a615ca7a497bd5f7e2fdd451c1d90b2d5e/BUILD.bazel)
defines these exact targets. The commands below identify the test entry points,
not a verified fresh-install recipe:

```sh
git checkout --detach 61cd63a615ca7a497bd5f7e2fdd451c1d90b2d5e
bazel test //:reconciliation_policy_test //:hue_observation_test
bazel build //:room_client_fixture
python3 scripts/check_room_client.py bazel-bin/room_client_fixture rattle
```

Conditional C-linked targets additionally need verified matching system headers
and libraries for libcurl, OpenSSL, Jansson and glibc. The explicit manual
targets are not silently included in a wildcard build:

```sh
bazel build //:hue_runtime_reader //:hue_runtime_reader_fixture
python3 research/hue_direct/test_hue_chain.py bazel-bin/hue_runtime_reader_fixture --native-runtime
```

Only `hue_runtime_reader_fixture` belongs in the loopback test. It has a
fixture-only ABI link to the synthetic bridge. Do not run that test with
the production-candidate reader or copy real keys/bindings into fixtures.
The native fixture script generates synthetic trust material, starts a local
TLS responder, checks expected GET requests and validates observed power and
unknown cases. Source and ABI evidence are conditional on the pinned build;
actual hardware authentication and control are not accepted here.

## 3. Contribution and release gates

See [CONTRIBUTING](../CONTRIBUTING.md) for neutral fixture, schema, version and
privacy rules. Distinguish reference, native, conditional foreign ABI and
physical test evidence. Record exact input/output artifact hashes,
toolchain version, test counts, skipped/refused/error counts and scope.
Do not call Python reference checks native verification.

Before a release, a clean independent native build, signed provenance and
dependency/license/vulnerability checks are needed. A field pilot additionally
requires a separately authorized installed device profile, identity and
credential handling, independent read-only shadow observation, outage/failure
testing, sole-writer arbitration and tested manual fallback/rollback. This
research has no production installer or permission to replace existing
controllers.
