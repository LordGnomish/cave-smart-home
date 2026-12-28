# Native Hue event read-plan scheduler

Source-only additive scheduler for Cave Smart Home #21 exact reviewed base
`e9fb43c6fc16e5229b0feb75a5db7069b37bda88`. Existing native ingress and
normalized observation gate are unchanged. The scheduler consumes bounded,
typed ingress hints; no HTTP transport, application key, device GET, writer,
provider or public receipt completion interface is included. This is not a
production reader or an authorization decision.

One session binds the exact canonical target UUID, bridge/resource/binding
revision/profile, external never-reused instance identity, source scope and
clock domain. One read-plan ticket per in-flight generation; repeated hints
coalesce, dominant resnapshot wins, stale exact ticket completion cannot
repopulate the view, foreign instance/target/scope/clock/epoch tickets cannot
complete it. New sessions and tickets are plans, not proof of transport
authentication or read permission. All refresh plans require full protected
three-resource acquisition until an independent snapshot barrier is proven.
The service must actually cancel/join previous work before retiring a ticket
and opening another session.

Incomplete SSE data or control frames mask the view and block issue/admission.
The absolute half-open 5 second partial-frame deadline is not extended by
new bytes; malformed/disconnect/future epoch/clock rollback produce HOLD.
Heartbeat or irrelevant complete event clears only partial framing, not
observation freshness. A fully validated but stale/partial observation consumes
the monotonic watermark while remaining unknown; invalid identity never
consumes the watermark. Global observation sequence survives a new epoch.

The private receipt discriminator checks exact ticket and independently
verified identity, bound normalized observation shape, monotonic observation
sequence and acquisition interval/age/expiry. No public receipt constructor or
completion API exists; no synthetic flag can authenticate a real provider.
The production-facing view remains unknown until an internal trusted provider
is implemented. Current scalar C reader loses provenance and must not be used
as a receipt. A separate protected service must enforce nonzero issue time,
strict queue/acquisition limit below 5 seconds, independently allocated unique
32-byte per-request nonce (not the scheduler's u64 session identity), immutable
mapping, source/clock trust, actual process ownership/lifecycle, durable
consumption, revocation/fencing and cancellation/join. SSE IDs and hints never
prove a continuous stream barrier or state/ACK. No live GET or publication.

## Evidence and limits

Exact scheduler source SHA256
`e7178ff8f2dfa155739f1aab324454872294985172baad5e1aadeb89f65e5b61`.
Actual isolated pinned Rattle toolchain, proof default and
`--nocache_test_results`: scheduler 40/40 native assertions passed.
Evidence includes new foreign identity, partial-frame masking/absolute timeout,
independently verified stale-watermark and unchanged previous regressions.
This is isolated native library evidence only; not full repository CI, a
continuous stream, actual provider receipt, production readiness or real device
operation.

Re-run with the existing verified compiler in an isolated checkout:

```sh
bazel test --nofetch --nocache_test_results //:hue_event_scheduler_test
```

The accompanying native proof workflow preserves all 528 existing expected
assertions and flags, pins the new BUILD and scheduler source, and adds 40
expected scheduler assertions (568 total, nine targets). The prior isolated
40/40 result is not hosted CI evidence; no hosted result is claimed until an
actual run of the exact approved source passes. Previous synthetic coalescer or
protected C fixture results cannot be transferred to this corrected source
without a new integrated run. No fixture executable, foreign test authority,
actual device credentials or protected provider implementation is included.
