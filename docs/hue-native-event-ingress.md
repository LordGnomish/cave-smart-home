# Native Hue event ingress (read-only research)

Additive source slice against cave-smart-home research commit
`1b9cdf8c40b587c64500fb2073c869e57957128a`. The existing normalized
`hue_event_parity` fixture is unchanged. SSE IDs are opaque and are not
proof of contiguous delivery; unlike that normalized fixture, this path
only emits typed invalidation hints.

The pure dependency graph is bounded SSE frame/assembler/pipeline,
strict bounded JSON decoder, typed refresh classifier, and
`EventIngress`. One instance per independently authenticated stream.
No HTTP transport, TLS fixture, application key, endpoint, credential,
provider, native executable, GET request, writer, or read entitlement
is included. No observation completion or known-state publication API.
An untrusted event cannot establish state, freshness, sequence/barrier,
or a command acknowledgment. Control/ignore mean only no refresh hint.
Matching update requires targeted refresh; unknown shape requires full
resnapshot; malformed frame/JSON or EOF produces sticky Hold. A verified
transport and externally fenced resource binding must establish the next
session and observation freshness, independently. Never promote event
payload to a `HueBoundResult` or call the synthetic parity model as if
the bridge had provided normalized state.

Test using the existing pinned Rattle toolchain, proof default and
`--nofetch`, not a production host:

```sh
bazel test --nofetch --nocache_test_results \
  //:hue_event_ingress_test //:hue_event_decode_test //:sse_pipeline_test \
  //:hue_event_parity_test //:hue_observation_test
```

Isolated partial exact-source candidate: 5/5 targets newly executed,
31 new native assertions (11 ingress, 12 decoder, 8 SSE), 102 unchanged
product assertions (40 parity, 62 observation). Total 133/133.
No claims about full checkout CI, continuous HTTP, real bridge,
authorization, state delivery or production. Full product CI is
required before publication/promotion; scanner applicability and
trusted runtime integration remain separate.
