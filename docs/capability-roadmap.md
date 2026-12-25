# Capability roadmap (proposed, research only)

Cave is a model-independent, declarative smart-home supervisor. It should not become a second automation platform or an appliance fleet with a single privileged controller. Device identifiers, addresses, credentials and actual household inventory belong to deployment configuration, never the public product.

| Capability domain | Preferred initial interface | Offline policy | First acceptance |
|---|---|---|---|
| Lighting, scenes, switches, occupancy | Existing HA integration; optionally a direct local Hue v2 adapter where a documented gap warrants it | Native switches and bridge scenes remain independent of Cave, WAN and AI | Synthetic capabilities and event replay; group state, partial failure, manual/safety holds, unsupported scene, lost acknowledgement and stale observation; then an explicitly authorized bounded lighting pilot |
| Household appliances | Existing Home Assistant Home Connect integration or provider's official simulator/API | Treat official Home Connect as a cloud dependency. Appliance native/manual operation is authoritative; unknown state is unavailable, not off | Read-only status, cycle progress, readiness, error/maintenance, freshness, rate limits and authorization-expiry fixtures; never auto-start without explicit capability and policy |
| Refrigeration | Existing Home Assistant Liebherr integration / SmartDevice HomeAPI | Cloud-dependent telemetry, independent native temperature and alarm control | Read-only compartment temperature, door alarm, health and stale-data fixtures; do not control food-safety setpoints, isolation or power via AI |
| Heating, ventilation, EV/PV/storage | Existing native controller and separate energy coordinator through versioned contracts | Native local safety and manual operation must survive AI/HA/Cave/WAN loss | Energy budget/requests, freshness, one-writer ownership and outage simulation; no competing energy optimizer |
| Security, locks, water protection, high-temperature equipment | Native certified controls, read-only status if supported | Native physical operation and protection never depend on AI | Fail closed; no research actuation or remote-start paths |

## A single interface, not a single actuator

Adapters publish versioned capabilities, quality, availability, timestamp and revision. Local and cloud modes are explicit, not disguised as each other. The policy gateway may accept an intent later, but no raw device command should be callable by the model. Initial public APIs are inspect/preview only. Preserve local manufacturer interlocks, remote-start readiness, durable owner holds, exact authorization, one writer and verified readback; prevent blind retries. A cloud-only device's API failure must not stop unrelated local control.

Home Connect local community implementations may be investigated in a separate read-only research spike, without assuming compatibility, bypassing safeguards, or adding vendor cloud login provisioning to the product. Official Home Connect developer simulator is preferred for synthetic validation.

For deferrable appliance workloads the energy coordinator may propose a valid time window; Cave and the appliance remain responsible for explicit consent/readiness and local safety. The coordinator never becomes a second device writer.

## Local AI acceptance, before any real connection

Compare a model-neutral baseline, a compact local tool-calling model, and a higher-capacity local model (e.g. Gemma 4 or Qwen4) using identical synthetic MCP fixtures. Measure correct resource resolution and argument schema, ambiguity/clarification, refusal of unsupported/risky operations, no hallucinated results, stale-state handling, final state and policy invariants. Test multiple languages, indirect instructions from untrusted tool output, long context, restart, duplicate calls and offline degradation. Record exact model/quantization/runtime, prompt format, time-to-first-token, p50/p95 decode speed and measured whole-system J/token or mark energy unmeasured. Use hold-out fixtures to decide whether domain fine-tuning is worthwhile. No model result overrides deterministic safety or config ownership.

## Evidence sources (interface capability, not model-specific confirmation)

- [Home Assistant Philips Hue](https://www.home-assistant.io/integrations/hue/) and [Philips Hue API v2](https://developers.meethue.com/new-hue-api/)
- [Home Assistant Home Connect](https://www.home-assistant.io/integrations/home_connect/) and [Home Connect developer architecture and simulator](https://developer.home-connect.com/how_it_works)
- [Home Assistant Liebherr](https://www.home-assistant.io/integrations/liebherr/)
- [Home Assistant LLM benchmark suite](https://github.com/allenporter/home-assistant-datasets/tree/main/reports)

All adapters, model comparisons and field behavior above remain proposed; the current test suite verifies only synthetic reference behavior. No device I/O, account linking or production change is included.

## First lighting milestone

The [Hue research adapter contract](hue-adapter-contract.md) now has a
synthetic collection decoder and optional read-only MCP observation tool.
This is progress on fixture capabilities/availability, not a native
transport, official payload-conformance claim or production pilot.
The existing lighting roadmap and all higher gates remain open.
