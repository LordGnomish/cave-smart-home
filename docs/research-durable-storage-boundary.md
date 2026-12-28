# Research ADR: durable snapshot storage boundary

Status: proposed, not production admission.

## Decision

Keep the Rattle control and policy core independent, deterministic and without device I/O. Use a narrow persistence adapter backed by a mature embedded transactional database instead of inventing a filesystem journal. The native toolchain exposes a C ABI with explicit foreign assumptions; none of the C implementation, SQLite engine, OS or storage durability becomes verified merely because a Rattle verdict exists. The corresponding Blood implementation is also independently evaluated. Do not equate SQLite-compatible implementations with the reference C SQLite engine.

The isolated native compiler currently has a SQLite runtime library but no verified development headers/link package. Do not install system packages or weaken proof gates. The C boundary tests should use a verified pinned build dependency on hosted CI, and only then stage a reviewed dependency in the isolated native toolchain. Exact installed version, source/license, SBOM, artifact identity and foreign assumptions must be recorded before acceptance.

## Contract

- The entire canonical checkpoint includes loop/store, revision, fence, registry/config and clock epoch, plus complete required observation and cursor set. A state digest is recomputed, not caller-authoritative.
- A transaction atomically compares the complete prior tuple and stores a new immutable snapshot, all ordered cursor rows, an immutable exact attempt receipt, and the head. No singleton update without receipt history.
- No raw SQL or arbitrary database path exposed across the ABI. Use fixed statements and bounded typed parameters; bind values. Fixture opening is only inside a dedicated temporary directory, reject symlinks and untrusted pre-existing paths. Live storage configuration and secure identity are distinct, separately reviewed surfaces.
- Distinguish stale expected state, lock contention, invalid input, storage corruption, and **unknown commit outcome**. If COMMIT or acknowledgement is uncertain, close/reopen as appropriate and look up the exact attempt and digest; never infer absence or success from a later revision, nor blindly retry. An identical historical receipt is read-only and does not authorize publication.
- Handle ownership is linear. Closing frees or consumes it; a freed allocation cannot be safely magic-checked. No use-after-free, raw pointer retention, callback, foreign unwind, or implicit host capabilities.
- Do not use post-commit head readback as proof of the attempt: another writer might have advanced it. Exact immutable receipt recovery is independent of the current head; eligibility to publish still requires the authoritative current checkpoint and an atomic local projection/fence.
- Choose WAL with synchronous FULL for durable local receipt behavior, verify actual pragma settings on every writer connection. FULL cannot establish physical power-loss safety by itself.
- External independent authenticated anchor and local transaction are separate failure domains. No publication until exact durable receipt/anchor/current-head binding and local publication fence have been established. Restored-old backup must fail closed if the independent anchor is newer.
- Preserve existing independent device controllers during research. No live command, no control loop writer, no production deployment.

## Evidence required

1. Official frozen dependency bytes/checksum, license, compiler and C ABI identity; no automatic system install.
2. Actual native FFI compile and execute against isolated fixture with explicit assumptions, not an unproved link. Check ABI argument widths and ownership, fail closed for bad handles before dereference, bounded allocation and copy.
3. Native adapter CAS: one winner for concurrent identical-base writers; exact historical receipt for same attempt; collision and stale basis refused; all cursor changes in same transaction.
4. Actual process death before/at/after commit, exact recovery, database/WAL corruption and missing-state rejection, wrong digest, restored backup, no unknown outcome replay. Separate from physical power-loss test.
5. Native process permissions and scoped directory tests; no arbitrary SQL/host, no secret, no production database.
6. Independent anchor protocol/receipt verification and local publication fence; evidence remains synthetic until actual commissioned environment and owner-approved controlled cutover.

Current reference evidence: shared TEMP-only SQLite standard-library test fixture `scripts/check_snapshot_sqlite_reference.py` measures 19 named cases. This is a reference test, not the native adapter. See native snapshot and receipt predicate tests for pure policy; these do not implement transactional persistence or authentication.
