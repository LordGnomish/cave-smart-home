# Language policy

## Decision and scope

The owner decided this policy on **01.01.2027** (2027-01-01). Direction: Dot, acting architect, homelab-iac #23 comment 8294647389. Pre-review: Matmazel.

This policy and `docs/language-roster.json` describe `LordGnomish/cave-smart-home` at base `f7ebd569d6cf2f84c523fe6691a337d4179f4962`.

- **Rattle is the primary language.**
- **Rust is only a documented temporary gap.** Each product or runtime gap records the missing Rattle feature or boundary, an owner and an exit date in the roster.
- **Python is only for tests and CI.** Existing Python product or research runtime code is migration debt. It stays for now, receives no new runtime work and is planned for migration; it is not reclassified as a test.
- Generated Rust remains generated output, not handwritten source at its destination. The seven generated destinations match `decisions/made.list`. Four are made from Rattle `.rt` source. The other three are generated copies: `decisions/src/answer/tests.rs` from `answer/src/tests.rs`, `decisions/src/hue/tests.rs` from `hue/src/tests.rs`, and `decisions/src/json/tests.rs` from `json/src/tests.rs`. `scripts/plain_rust.py` copies a `.rs` input verbatim, so each of these three destinations is one generated header line followed by its handwritten Rust test origin, copied byte for byte, and is not generated from Rattle. These three keep class `generated`, use role `rust-test`, and retain their actual Rust test path in `made_from`. Run `python3 -I scripts/plain_rust.py make` from the repository root to regenerate the outputs listed in `decisions/made.list`.

## Research-preview notice and risk

**Upstream Rattle is a research preview and is not security audited.** The owner accepted this risk on **01.01.2027 21:15 CET** for the team's own use: **the team itself may use Rattle**, and **anyone else who uses it does so at their own risk**.

This policy gives **no guarantee to outside adopters**. Rattle's research-preview status does not categorically block research or development. Any actual pilot, artifact or release still needs separate authorization after QA, and language enforcement stays separately gated. It does not lower any QA requirement, main protection or release gate; those controls continue to apply in full.

## Inventory, not permission

The roster records what exists at the stated base. It is inventory only: it grants no exception, and no gate enforces it yet. This change adds no language enforcement or CI gate.

An approved exception can only come **first on the protected base**, from both the owner and an independent reviewer. A pull request cannot excuse itself. This change grants no exception and is intended for a draft pull request only; nobody merges it as part of this task.

## Classes and roles

| Class | Meaning |
|---|---|
| `native` | Rattle `.rt` source, or material that is not program source in another language: documentation, data, fixtures, configuration, workflows, build files, proofs and licences. |
| `generated` | Output produced by the recorded generation recipe, either from Rattle source or as a verbatim copy of a handwritten Rust test. It is not handwritten at the generated destination. Entries also carry `made_from` and `recipe`. |
| `temporary-gap` | Program source written in Rust, Python or another language, including product code, migration debt and test/CI code. |

| Role | Meaning |
|---|---|
| `rattle-source` | Handwritten Rattle source. |
| `generated-from-rattle` | Generated output made from Rattle source, with a recorded Rattle source and recipe. This role is not used for verbatim Rust test copies. |
| `rust-test` | Rust tests, test support or a test runner. On a `generated` entry, this is a generated copy of the handwritten Rust test named by `made_from`, equal to it byte for byte after the one generated header line; it is not generated from Rattle. |
| `python-test-ci` | Python tests or test/CI helpers. |
| `migration-debt` | Existing Python product or runtime code planned for Rattle migration. It is not reclassified as a test, and this role is not used for Rust entries. |
| `temporary-rust-migration` | Handwritten Rust product or domain code retained only as a documented temporary gap pending Rattle migration. |
| `temporary-rust-boundary` | Handwritten Rust retained at a documented runtime or platform boundary. |
| `not-program-source` | Documentation, data, fixtures, proofs, configuration, build material or licences. |

Every `migration-debt`, `temporary-rust-migration` and `temporary-rust-boundary` entry has `gap`, `owner` and `exit_date`. Gap ownership and exit dates are proposals until confirmed. The acting architect is a role, not a permanent personal owner; the proposed owner is written as `acting architect role (proposed)`.

## Gap groups

All gap owners and exit dates below are **proposed**, not confirmed, and remain proposed until confirmed. `acting architect role (proposed)` denotes the role, not a permanent personal owner. No proposed exit date is later than 2027-06-30. The roster repeats the relevant gap metadata on every affected path.

| Scope | Missing Rattle feature or boundary (`gap`) | Owner | Proposed exit |
|---|---|---|---|
| `decisions/src/lib.rs` | Rattle module wiring for generated decision crates | acting architect role (proposed) | 2027-03-31 |
| 19 house domain modules marked `temporary-rust-migration` | Rattle house domain and policy runtime | acting architect role (proposed) | 2027-05-31 |
| 14 house runtime modules marked `temporary-rust-boundary` | Rattle filesystem, socket, OS peer-credential, clock, concurrency, HTTP/WebAuthn/crypto and runtime boundaries for house | acting architect role (proposed) | 2027-06-30 |
| `hue-reader/src/rounds.rs` (`temporary-rust-migration`) | Rattle hue round reconciliation | acting architect role (proposed) | 2027-03-31 |
| `hue-reader/src/answer.rs`, `hue-reader/src/things.rs` (`temporary-rust-migration`) | Rattle hue parser and policy separation from I/O | acting architect role (proposed) | 2027-04-30 |
| Eight hue-reader modules marked `temporary-rust-boundary` | Rattle TLS, certificate, secure file and socket, timer and transport boundaries for hue-reader | acting architect role (proposed) | 2027-06-30 |
| `adapter_envelope.py`, `reconcile.py` | Rattle adapter envelope and reconciliation runtime | acting architect role (proposed) | 2027-05-31 |
| `mcp_reference.py` | Rattle MCP runtime and protocol boundary | acting architect role (proposed) | 2027-05-31 |
| `goe_reference.py`, `homeassistant_reference.py`, `hue_reference.py`, `idm_reference.py`, `sma_reference.py`, `zehnder_reference.py` | Rattle device adapter runtimes for goe, Home Assistant, Hue, IDM, SMA and Zehnder | acting architect role (proposed) | 2027-06-30 |
| `deploy/house_release.py` | Rattle release orchestration and operating-system boundary | acting architect role (proposed) | 2027-06-30 |
| `security/run_program.py` | Rattle migration of the shared program starter used by tests, CI helpers and the release helper; it is no sandbox | acting architect role (proposed) | 2027-06-30 |

`security/run_program.py` says of itself: "This is no sandbox." It is the one place where tests and helper scripts start a program. The production installation helper `deploy/house_release.py` imports it, and `deploy/README.md` installs both. It remains migration debt, not a sandbox; its use by tests does not reclassify it as a test.
