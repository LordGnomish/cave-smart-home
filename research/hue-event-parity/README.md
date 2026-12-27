# Synthetic Hue event / reconnect oracle

Source-only research on top of existing normalized Hue observation result.
Reviewed public drafts: Rattle #21 head 106678fa9947319d7a0d1e10aa7e89568cc249fc;
Blood #1 head 1a3e42b9b8cf2728bcbe681d6752f731484a45bd.
Existing hue_bound_read covers exact device/bridge binding, monotonic
observation sequence, independent connectivity freshness, and retained brightness.
It does not cover ordered stream sessions, snapshot barriers or gaps. This
discriminator does not reimplement that decoder or verify real wire payloads.
Rattle consumes the actual HueBoundResult type from the existing crate.
The standalone Blood copy uses the same typed result shape. The fixture
exercises transcribed normalized results, not a joined native decoder/stream.

One resource only, fictional identity (bridge 42, light 7, binding 3,
profile 1, scope 8, clock 10). External verified source envelope is a
condition, not a cryptographic proof. Session epoch and contiguous stream
sequence are **synthetic adapter-local evidence** and not Hue SSE event IDs.
A real adapter cannot invent continuity: if an event stream does not expose
independently demonstrable ordering/gaps, it must invalidate its view and
resnapshot instead. An authenticated full snapshot must establish the
barrier through which all prior events have been incorporated; the model
does not provide this transport-level proof.

- Current epoch begins awaiting snapshot. Early events cannot populate state;
  update stream high-water only. A complete snapshot must have a verified
  barrier at or beyond this high-water, newer global observation sequence,
  and valid unexpired normalized output.
- After snapshot, only exactly next stream sequence and strictly newer global
  observation sequence update the reported state. Exact duplicate of the
  last accepted normalized result is ignored; it does not refresh TTL.
  Conflicting duplicate, older current-epoch event, gap, missing sequence,
  invalid result, wrong bound resource, or clock rollback masks all reported
  data and requires resnapshot. UINT64_MAX anchor cannot wrap.
- Disconnect or new epoch immediately masks output. Old epoch messages cannot
  change current data. An unannounced future epoch is invalid. The new
  session may start at a lower stream sequence but global observation cursor
  must remain monotonically newer; a real restart needs durable or otherwise
  trusted continuity evidence, not supplied by this pure model.
- Half-open TTL uses existing result expiry; expired reports are unknown
  power, unknown brightness, zero expiry. No event or duplicate revives a
  stale view without a verified new snapshot. On/off/retained zero brightness
  remain distinct. Output is observation-only, never an action or proposal.

The exact same 40 named fixture scenarios are in fixtures.json, independent
Python oracle and two native source candidates. Expected outputs are test
assertions, not decision inputs. Python 40 vectors PASS, Blood v0.0.23 native
40 discovered and 40 picked/executed/passed with no cache, lint 0.
Rattle source and additive Bazel target are staged, native execution and
proof check pending with the authorized pinned compiler. This does not
prove entire Hue payload, multi-resource ordering, real stream reconnect,
physical state, HA event parity, or production readiness. No network,
credentials, actual bridge/HA, device commands or persistence.

Run Python in research/hue-event-parity: python -m unittest -v test_oracle.
The optional build_vectors.py regenerates the same fictional fixture.
Run Blood from research/hue-event-parity in an isolated checkout or copy:
blood check --all-errors; blood lint;
blood test main.blood --list;
BLOOD_NO_VERDICT_CACHE=1 BLOOD_CC=clang blood test main.blood --engine native

Rattle: the reviewed repository additive src/hue_event_parity.rt and root
BUILD.bazel declare hue_event_parity_test. Run bazel test //:hue_event_parity_test
with the existing verified compiler, proof checks enabled and no fallback.
Existing source and tests remain unchanged. The other repository does not
require this test target or share the compiler.
