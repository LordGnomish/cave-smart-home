# decisions

What Rattle proves, as plain Rust: the decisions of the house, its reader for JSON, and what the answers of a bridge say about its lamps. The programs of the house are built by stable Rust, because the authors of Rattle say that it is not for production.

- **Nobody writes these files by hand.** `python3 -I scripts/plain_rust.py make` makes them out of the proved ones that `made.list` names. It takes away what is only for the proof, and writes `crate::` in front of a path into another proved library. It changes nothing else. Only `src/lib.rs` and `tests/too_large.rs` are written by hand.
- **After a change** in a proved file: run `make`, and commit what it writes. `python3 -I scripts/plain_rust.py check` says whether anything is missing or different, and every pull request runs it.
- **The tests that ran with the proof run here too,** with the same names. A missing one is red.
- **A program that uses this crate has to set `overflow-checks = true` itself.** The setting of a library does not count there.

The proof is about the files that Rattle reads. That stable Rust means the same by them is tested here, and not proved.
