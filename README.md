# cave-smart-home

Cave Smart Home is the local-first declarative home-coordinator research
project in Rattle. Its purpose is deterministic observation, inspection and
proposals, independent of AI or the Internet. The independently implemented
Blood track is [cave-smart-home-blood](https://github.com/LordGnomish/cave-smart-home-blood).
Web and iOS clients consume versioned fixture contracts; they are not device
writers.

**Maturity: research; no hardware support or production control claim.**
The default branch is an executable Python reference, with four small libraries
in Rattle that are proved. The rest of the Rattle native implementation is on
[draft #21](https://github.com/LordGnomish/cave-smart-home/pull/21). Existing local/manual device controllers remain
authoritative. No account, external service, home network or private
configuration is required to exercise the reference.

- [Build and test](docs/build-and-test.md) — reproducible reference quickstart,
  conditional Rattle build prerequisites, evidence and known limitations.
- [Architecture](docs/architecture.md) and [capability roadmap](docs/capability-roadmap.md).
- [Release of a version](docs/release.md) and [from a merge to the running house](docs/from-merge-to-house.md).
- [Contributing adapters](CONTRIBUTING.md) and [external input schema](examples/config.schema.json).

## Evidence at a glance

| Layer | Status |
| --- | --- |
| Python planner, configuration and read-only MCP | On main; 232/232 reference tests independently replayed on Python 3.12.16; no devices. |
| Hue, go-e, IDM, Zehnder, Home Assistant | Synthetic decoded-value adapters and read-only MCP observation fixtures on main; no live connectivity. |
| SMA/SunSpec 701 | Synthetic standalone decoder; not a current MCP capability or physical inverter driver. |
| Rattle native reconciliation, typed observations, inert proposals, room projection | Candidate source and bounded tests on draft #21; no full reference parity or field certification. |
| Hue native direct read and loopback TLS | Separate production-candidate and loopback fixture binaries on #21; isolated native fixture acceptance 14/14; no real bridge or production pilot. |
| Native reader → local API/client | Separate isolated synthetic Rattle experiment 5/5; service fixture is not published as a runtime or part of main; not a phone/device integration. |
| Actual target writes, one-writer enforcement, commissioning and fallback | Future gates; existing controls remain unchanged. |

For exact reviewed revisions and what was actually executed, see
[build and test](docs/build-and-test.md). There is no hardware compatibility list
yet: a synthetic decoder is not certified device support.

## Try it (Python 3.10+)
```sh
python3 reconcile.py --config examples/synthetic.json
python3 -m unittest discover -s tests -v
```

The Python reference uses only synthetic JSON fixtures, no dependencies,
network access, credentials, or device commands. The sample preview proposes
reconciling a manually closed synthetic window back to its desired open
state, only when freshness, weather, daylight, owner and pending-operation
gates all allow it. It does not execute proposals.

Optional: install the independent Python research product (not a Rattle binary)
in an isolated Python environment. The first line fetches what builds it, and only with the checksum that stands in
`requirements.txt`. After that nothing comes from outside:
```sh
python3 -m pip install --require-hashes --no-deps -r requirements.txt
python3 -m pip install --no-index --no-build-isolation .
cave-smart-home --config examples/synthetic.json
cave-smart-home-mcp --config examples/synthetic.json
```

The example is not a default deployment config. Both entry points require
an explicit, external JSON path. The [v1 JSON Schema](examples/config.schema.json)
documents structural fields; the loader also checks unique IDs and
controller ownership, and fails without echoing raw config values.
As a proposed external-input contract, the loader accepts only regular files,
reads at most 1048576 bytes + 1 in a single bounded binary read, and rejects
config files over 1 MiB from the bytes actually read — before UTF-8 decode or
JSON parse, without relying on file-size metadata (a file that grows past its
reported size is still rejected). Plans with more than 1024 top-level
resources are rejected by the same check for files and in-memory plans; all
bounds fail deterministically with data-free errors.
Deployment-specific configuration stays external and private; this public
product never imports a deployment repository or requires evcc-rattle to be installed. The current schema is a simulation snapshot
(desired state plus synthetic observations), not an authorized live-device profile.

Run `python3 mcp_reference.py --config examples/synthetic.json` for line-delimited JSON-RPC stdio. The
minimal MCP reference exposes two read-only fixture tools,
`desired_state` and `reconcile_preview`. Local AI can inspect the policy,
but cannot set desired state, bypass a hold, or command an actuator. It is
not an authenticated production MCP service or certified protocol implementation.

The architecture starts with ChatGPT/Dot as the external AI host where an
authorized MCP integration exists; later a local model can consume the same
contract. No model or cloud service is required for reconciliation.
Connectivity to a private home endpoint is not provided by this prototype.

## Rattle status

Four libraries on main are proved for every pull request: what a lamp says, who
gets an answer, a reader for JSON, and which lamps a bridge knows.
[What a green native proof means](docs/native-proof.md) says what that is worth,
and what it is not.
The separately reviewed draft #21 adds Bazel targets, bounded native fixtures,
read-only CLI and conditional foreign-function targets. Native synthetic
results now exist on the draft. Python reference tests are not a substitute
for Rattle tests, and compiler/fixture results do not prove physical safety,
full equivalence, or a fresh public compiler bootstrap. See the pinned
research evidence and build prerequisites in [build and test](docs/build-and-test.md).

## Boundaries and rollout

See [architecture](docs/architecture.md). Main has no live integration,
deployment, actuation, credentials or public endpoint. Draft direct-read
code is a research candidate, not an authorized installed profile or device driver. No reliance on
Internet, AI or cloud services for existing device safety loops.

## Hue local-interface research

The optional Hue v2 decoder reads a synthetic resource-collection snapshot;
it does not connect to a bridge, authenticate, discover devices, or send
commands. Start the read-only MCP fixture service with:

```sh
cave-smart-home-mcp --config examples/synthetic.json --hue-snapshot examples/hue-snapshot.synthetic.json
```

With this flag the server also exposes `hue_observations`. It normalizes
lights, rooms, zones and grouped lights, reports availability and snapshot
freshness, suppresses unavailable/unknown/stale light state, and exposes
no mutation tools. The snapshot time is a synthetic as-of time, not live
wall-clock telemetry. See [Hue adapter contract](docs/hue-adapter-contract.md)
for supported fields, evidence limits, and next gates. The fixture is
independent of planner inputs and cannot issue or trigger a reconciliation
proposal. Existing HA/native controls remain authoritative.

## go-e local-interface research

The optional go-e local API v2 decoder reads synthetic selective status
snapshots for the documented Home+ WiFi interface at firmware tables 59.4,
60.2, 60.3 and 60.4, plus a narrowly documented Gemini/V4 fixture at 59.4
only. It does not connect to a charger, authenticate, discover devices, infer
vehicle state, or send commands. Start the read-only MCP fixture service with:

```sh
cave-smart-home-mcp --config examples/synthetic.json --goe-snapshot examples/goe-status.synthetic.json
cave-smart-home-mcp --config examples/synthetic.json --goe-snapshot examples/goe-status-gemini-v4.synthetic.json
```

With this flag the server also exposes `goe_observations`. It normalizes only
documented energy, power, current and charger observations with explicit
units and per-observation quality, suppresses stale values, and exposes no
mutation tools. The snapshot time is synthetic, not live telemetry. See
[go-e adapter contract](docs/goe-adapter-contract.md) for the exact official
source pin, firmware matrix, omitted ambiguous fields, and evidence limits.
The fixtures are independent of planner inputs and cannot issue or trigger a
reconciliation proposal. Native charger and energy controls remain authoritative.

## IDM local-interface research

The optional IDM Navigator decoder projects one already-supported synthetic
4122 heat-pump power observation through the existing stdio MCP reference. It
does not connect to a heat pump, decode raw Modbus, infer operating state, or
send commands. Start the read-only fixture service with:

```sh
cave-smart-home-mcp --config examples/synthetic.json --idm-snapshot examples/idm-snapshot.synthetic.json
```

With this flag the server also exposes `idm_observations`. Its bounded
projection reports exact kW and `fresh`, `stale`, `unavailable`, or
`unsupported` quality; every non-fresh observation suppresses the value.
Non-regular, oversized, deeply nested or malformed fixtures stop startup
without echoing raw content. The fixture is independent of planner inputs and
cannot issue or trigger a reconciliation proposal. See
[IDM adapter contract](docs/idm-adapter-contract.md) for source
pins and evidence limits. Native heat-pump controls remain authoritative.

## Zehnder local-interface research

The optional Zehnder decoder projects the already-supported synthetic
ComfoConnect PRO zone 1 CO2 observation through the existing stdio MCP
reference. It does not connect to a ventilation unit, decode raw Modbus, infer
air quality or occupancy, or send commands. Start the fixture service with:

```sh
cave-smart-home-mcp --config examples/synthetic.json --zehnder-snapshot examples/zehnder-snapshot.synthetic.json
```

With this flag the server also exposes `zehnder_observations`. Its bounded
projection reports exact integer ppm and `fresh`, `stale`, `unavailable`, or
`unsupported` quality; every non-fresh observation suppresses the value.
Non-regular, oversized, deeply nested or malformed fixtures stop startup
without echoing raw content. Snapshot time is synthetic, not real-time
freshness. The fixture is independent of planner inputs and cannot issue or
trigger a reconciliation proposal. See
[Zehnder adapter contract](docs/zehnder-adapter-contract.md) for source pins
and evidence limits. Native ventilation controls remain authoritative.

## Home Assistant observation research

The optional Home Assistant decoder projects one explicitly bound synthetic
entity state into an opaque existing-resource observation. The configured
`expected_entity_id` must exactly match any returned entity, provenance is
preserved, and optional MCP startup requires the resource in its loaded
synthetic config. It does not connect to Home Assistant, authenticate, discover
entities, subscribe to events, infer device-domain semantics, or call actions.
Start the fixture service with:

```sh
cave-smart-home-mcp --config examples/synthetic.json --homeassistant-snapshot examples/homeassistant-state.synthetic.json
```

With this flag the server also exposes `homeassistant_observation`. Freshness
uses only the synthetic collection envelope; HA `last_changed`, `last_updated`,
and `last_reported` never become collection time. Missing, unknown,
unavailable, and stale observations suppress the value. The fixture is
independent of planner inputs and cannot issue or trigger a reconciliation
proposal. See [Home Assistant adapter contract](docs/homeassistant-adapter-contract.md)
for official source semantics, bounds, and evidence limits. Cave remains
standalone and HA/native controls remain authoritative.

## SMA / SunSpec 701 observation research

The standalone generic decoder processes only the synthetic model 701 fixture.
It does not connect to an inverter or expose a current MCP observation tool.
See the [SMA adapter contract](docs/sma-adapter-contract.md) for precise
model, field and evidence limits. Try the fixture from the repo root:

```sh
python3 - <<'PY'
from pathlib import Path
from sma_reference import load_sma_snapshot
print(load_sma_snapshot(Path("examples/sma-sunspec-701.synthetic.json"))["observations"])
PY
```

All observations are synthetic. Vendor controllers and the independent energy
coordinator retain their own authority.
