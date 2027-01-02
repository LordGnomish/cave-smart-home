# Language policy

## Decision and scope

The owner decided this policy on **01.01.2027** (2027-01-01). Direction: Dot, acting architect, homelab-iac #23 comment 8293796633. Pre-review: Matmazel.

This policy and `docs/language-roster.json` describe `LordGnomish/cave-smart-home` at base `f7ebd569d6cf2f84c523fe6691a337d4179f4962`.

- **Rattle is the primary language.**
- **Rust is only a documented temporary gap.** Each product or runtime gap records the missing Rattle feature or boundary, an owner and an exit date in the roster.
- **Python is only for tests and CI.** Existing Python product or research runtime code is migration debt. It stays for now, receives no new runtime work and is planned for migration; it is not reclassified as a test.
- Generated Rust remains generated output, not handwritten source. Its roster entry names its Rattle source and generation recipe. Run `python3 -I scripts/plain_rust.py make` from the repository root to regenerate the outputs listed in `decisions/made.list`.

## Research-preview notice and risk

**Upstream Rattle is a research preview and is not security audited.** The owner accepts that risk for our own use. **Anyone else uses it at their own risk.**

Accepting this risk does **not** lower any QA requirement, main protection or release gate. Those controls continue to apply in full.

## Inventory, not permission

The roster records what exists at the stated base. It is inventory only: it grants no exception, and no gate enforces it yet. This change adds no language enforcement or CI gate.

An approved exception can only come **first on the protected base**, from both the owner and an independent reviewer. A pull request cannot excuse itself. This change grants no exception and is intended for a draft pull request only; nobody merges it as part of this task.

## Classes and roles

| Class | Meaning |
|---|---|
| `native` | Rattle `.rt` source, or material that is not program source in another language: documentation, data, fixtures, configuration, workflows, build files, proofs and licences. |
| `generated` | Output made from Rattle source by a generator, not written by hand. Entries also carry `made_from` and `recipe`. |
| `temporary-gap` | Program source written in Rust, Python or another language, including product code, migration debt and test/CI code. |

| Role | Meaning |
|---|---|
| `rattle-source` | Handwritten Rattle source. |
| `generated-from-rattle` | Generated output with a recorded Rattle source and recipe. |
| `rust-test` | Rust tests, test support or a test runner. |
| `python-test-ci` | Python tests or test/CI helpers. |
| `migration-debt` | Existing product, domain or research runtime code planned for Rattle migration. |
| `temporary-rust-boundary` | Handwritten Rust retained at a documented runtime or platform boundary. |
| `not-program-source` | Documentation, data, fixtures, proofs, configuration, build material or licences. |

Every `migration-debt` and `temporary-rust-boundary` entry has `gap`, `owner` and `exit_date`.

## Gap groups

All exit dates below are **proposed**, not confirmed, and remain proposed until the acting architect confirms them. None is later than 2027-06-30. The roster repeats the relevant gap metadata on every affected path.

| Scope | Missing Rattle feature or boundary (`gap`) | Owner | Proposed exit |
|---|---|---|---|
| `decisions/src/lib.rs` | Rattle module wiring for generated decision crates | acting architect (Dot) | 2027-03-31 |
| 19 house domain modules marked `migration-debt` | Rattle house domain and policy runtime | acting architect (Dot) | 2027-05-31 |
| 14 house runtime modules marked `temporary-rust-boundary` | Rattle filesystem, socket, OS peer-credential, clock, concurrency, HTTP/WebAuthn/crypto and runtime boundaries for house | acting architect (Dot) | 2027-06-30 |
| `hue-reader/src/rounds.rs` | Rattle hue round reconciliation | acting architect (Dot) | 2027-03-31 |
| `hue-reader/src/answer.rs`, `hue-reader/src/things.rs` | Rattle hue parser and policy separation from I/O | acting architect (Dot) | 2027-04-30 |
| Eight hue-reader modules marked `temporary-rust-boundary` | Rattle TLS, certificate, secure file and socket, timer and transport boundaries for hue-reader | acting architect (Dot) | 2027-06-30 |
| `adapter_envelope.py`, `reconcile.py` | Rattle adapter envelope and reconciliation runtime | acting architect (Dot) | 2027-05-31 |
| `mcp_reference.py` | Rattle MCP runtime and protocol boundary | acting architect (Dot) | 2027-05-31 |
| `goe_reference.py`, `homeassistant_reference.py`, `hue_reference.py`, `idm_reference.py`, `sma_reference.py`, `zehnder_reference.py` | Rattle device adapter runtimes for goe, Home Assistant, Hue, IDM, SMA and Zehnder | acting architect (Dot) | 2027-06-30 |
| `deploy/house_release.py` | Rattle release orchestration and operating-system boundary | acting architect (Dot) | 2027-06-30 |
| `security/run_program.py` | Rattle sandboxed program execution boundary | acting architect (Dot) | 2027-06-30 |
