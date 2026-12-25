# Architecture and staged gates

## Design

1. **Config-as-Code:** versioned declarations record ownership, intent,
   desired state and safety policy. A future validation/merge pipeline is
   authoritative; AI cannot silently edit the source. Runtime safety holds are
   durable, scoped, audited exceptions (not ordinary drift).
2. **Snapshots:** adapters report observed values, monotonic revisions and
   source timestamps with quality/availability. Missing, stale, future or
   ambiguous data fails closed. JSON examples are synthetic.
3. **Pure planner:** deterministic proposals carry desired generation,
   expected observed revision/value, expiry and stable content-derived ID.
   Manual closure is drift, so safe windows may be proposed for reopening.
   Weather/daylight and explicit safety/maintenance holds override intent.
4. **One writer:** Home Assistant owns comfort/window/lighting loops;
   the independently supplied energy coordinator owns energy as a separate domain (evcc-rattle is an optional implementation). Vendor
   controls retain hard safety and manual fallback. No AI or MCP write tools.
   The energy fixture is observe-only. Future HA and energy adapter interfaces
   must be versioned and tested independently. No duplicate controllers.
5. **Future application gateway:** not implemented. Require atomic re-read
   and compare-and-set on source revision, generation and hold/safety epoch;
   revalidate all gates at dispatch; reject expired proposals and concurrent
   manual closure events. Persist intent/audit and idempotency before any
   side effect. On uncertain outcome observe rather than replay blindly.
   Manual operation must remain possible without the coordinator.

## Phases (all production gates open)

- **0 — current research:** reference planner, synthetic fixtures, stdio
  read-only inspection. Negative tests for stale data, holds, invalid policy,
  weather/darkness, contention, ownership and unknown mutation tools.
- **1 — Rattle:** pin an official research toolchain; compile candidate source,
  prove contracts, compare exhaustive bounded truth tables with the reference.
  Reject any mismatch. No devices.
- **2 — shadow integration:** obtain official documented HA and energy
  adapter contracts and tested release versions. Synthetic and offline
  contract replay before read-only use on an approved isolated environment.
  Never inject actual household identifiers into public fixtures.
- **3 — fault simulation:** test monotonic clocks, restart/durable hold
  recovery, stale/out-of-order and concurrent observations, lost response,
  duplicate proposals, one-writer enforcement, WAN and controller failure.
  Verify no unexpected action in all unsafe cases.
- **4 — separate owner-approved pilot:** risk-review one bounded device
  domain, explicit safety interlocks and authorized maintenance window. Test
  manual fallback and stop/rollback. This prototype does not authorize or
  implement this phase. No locks, heating, water protection, or safety-critical
  actuators controlled by the research planner.

SMA, vehicle charging, heating and ventilation remain separately governed
energy/vendor domains. Do not reproduce an existing platform or driver unless
there is a documented gap and a tested protocol contract.

## ADR-001: Model-independent AI host

**Decision:** start with a human-facing ChatGPT/Dot host where an authorized
integration is available; later replace or supplement it with a local model
host. Both consume the same versioned, read-only MCP tool contracts and
produce explanations/advice, not controller decisions. The policy core is
independent of model vendor, inference runtime, Internet or model presence.
No private endpoint access is implied: a host must have a separately approved
transport, network access, and authentication integration. The current stdio
simulator is fixture-only and does not provide that connectivity.

**Rejected:** embedding a cloud model API in the reconciliation loop,
granting a model actuator credentials, or forcing future local inference to
share a proprietary provider transport. These would make safe local operation
depend on an AI service or broaden its privileges.

**Evidence gate:** run identical synthetic tool fixtures against both host
adapters and demonstrate that policy previews are unchanged when either AI
host is absent, disconnected, or returns malformed advice. No actual
ChatGPT/Dot, local model, or live home integration is tested in this release.

## Architectural acceptance gates

| Gate | Required evidence before field control |
|---|---|
| Toolchain trust and equivalence | Pin the official Rattle compiler and proof checker; record checksums and proof output; compare executable Rattle results against the Python oracle on identical bounded truth tables and malformed inputs. Passing unit tests alone proves neither Rattle nor physical safety. |
| Single writer per loop | Inventory controllers and command paths; demonstrate authority/ownership conflict rejection and prevent concurrent writers at dispatch, including on restart or cutover. |
| Safety and owner holds | Test explicit maintenance/safety holds, rain/darkness, missing/out-of-order observations and a concurrent manual closure occurring between proposal and dispatch. Unknown predicates or hold state block the plan. |
| Offline native survivability | Separately simulate WAN/AI/MCP failure, remote VPS loss and local coordinator loss. Native lighting, heating, water protection, ventilation, locks and EV/PV controls must retain their documented safe local/manual functions. |
| Model versus physical world | Pin and verify supported device model/firmware and official interface contracts. Use bounded command timeouts, observation expiry, freshness and trusted per-resource revisions. Read back effect; uncertain completion is not success and must be reconciled by observation, never blind retry. Test disconnects, stale telemetry and failed readback with synthetic adapters. |

These are acceptance criteria for future prototypes and isolated testing,
not assertions of implemented or independently verified field behavior.


## ADR-002: Independent product and external configuration

**Decision:** Cave Smart Home and evcc-rattle are independently installable
products. No import, shared database, build-time link, or implicit fallback
to the other repository is permitted. The optional energy ownership role is
a boundary contract, not an installed dependency. Versioned configuration
is passed explicitly by the private deployment repository (homelab-iac);
public examples contain synthetic placeholders only. The Python reference
exposes standalone planner and MCP entry points via package metadata;
both validate the same startup config. No production transport is provided.

**Acceptance:** install on a clean environment with no energy project;
run both entry points against two independent snapshots, verify deterministic
results and malformed/missing config rejection. The deployment repo owns
environment-specific versions, addresses/credentials and any future adapters;
the public product owns schema, validation, migration contracts and safe
default behavior. No public fixtures may contain a private deployment config.
