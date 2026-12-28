# Contributing device adapters

Status: research only. This guide describes the existing repository entry points and the proposed community adapter process; it does not establish hardware support, native parity or production readiness. Companion implementation: [cave-smart-home-blood](https://github.com/LordGnomish/cave-smart-home-blood). Track this work in [#22](https://github.com/LordGnomish/cave-smart-home/issues/22).

## Start with the existing reference or native research draft

Existing Python reference quickstart (from the public README):

```sh
python3 reconcile.py --config examples/synthetic.json
python3 -m unittest discover -s tests -v
```

This exercises a reference preview with synthetic inputs; it is not native Rattle. See `examples/config.schema.json` for the existing snapshot schema; the documented limits are 1 MiB and 1024 resources. Native work is separately reviewed in [#21](https://github.com/LordGnomish/cave-smart-home/pull/21). See the [build and test guide](docs/build-and-test.md) for verified reference commands, the exact native draft/toolchain evidence and the remaining compiler-bootstrap limitation. Read the [architecture](docs/architecture.md) before proposing a new controller path; a decoder or client is never an authorized second writer.

## A repeatable contribution

1. Open a narrow issue or comment on the existing adapter issue with model, supported firmware versions, capability semantics and official local-interface documentation. Mark unsupported capabilities explicitly. A synthetic contribution does not require access to physical hardware. Redacted hardware evidence must be separately reviewed before marking a model supported.
2. Propose a versioned external configuration and one read-only synthetic decoder. Credentials, actual home configuration, serials, addresses and raw personal data are never committed. Config and sample fixtures are different things: use fictional inputs only.
3. Describe stable logical IDs, value type, unit, source and original capture time/TTL. Keep unknown, missing, expired, unsupported and contradictory distinct. Source attribution is not proof of authenticity; physical validation is separate. Reject malformed or duplicate IDs and unsupported versions, do not silently substitute defaults.
4. Add neutral fixtures and equivalent native conformance tests for both languages. Independently validate the exact tests, not just the runner exit status. Reproduce in a clean checkout using a verified compiler version; public CI must be GitHub-hosted, never on a home-network runner. Keep references and native results separate.
5. Open a reviewable draft with tested commands, scope, limitations, and the fixture manifest. Maintain licensing/attribution for reused files. No live deployment, device mutation or credential disclosure in a contribution. A reviewer must be able to run the example without your hardware.

## Domain-specific semantics

Use semantic capability IDs such as `sensor.temperature` and separate logical room/device IDs. Record actual observed fields separately from setpoints or desired state; a display-only observation is not a backend command receipt. Represent units explicitly (e.g. Cel), verify compatibility and never silently invent a conversion. A missing sensor reading is not zero or proof of a safe room.

## Proposed shared fixture boundary (not an existing schema)

Example observation, entirely synthetic, not a deployable config:

```json
{
  "contract_version": "proposed-0.1",
  "resource_id": "synthetic-device-01",
  "capability_id": "sensor.temperature",
  "capability_version": 1,
  "source": "synthetic.fixture",
  "captured_at": "2026-01-01T00:00:00Z",
  "as_of": "2026-01-01T00:00:10Z",
  "ttl_seconds": 60,
  "quality": "measured",
  "unit": "Cel",
  "value": 21.5,
  "access": "read"
}
```

This intentionally distinguishes a valid measured zero from a missing/unknown value, and the fixture clock is supplied by the harness. Exact envelope and client contracts are still being coordinated; do not treat this example as the current SDK. For stale display, keep historical observation and age visible; never use it as fresh decision evidence. Unknown, contradictory, malformed or unsupported evidence fails closed for dependent policy. Negative tariff is not invalid simply because it is negative.

## Minimum test checklist

- [ ] Known supported schema and capability, measured zero, missing, contradictory and unknown values; valid unit/type and explicit unsupported unit/type.
- [ ] Original capture/TTL boundaries, future clock, stale/replay/duplicate data, source mismatch, bounded input size and resource count, malformed/sentinel/overflow handling. No silent clamp of invalid data.
- [ ] Offline deterministic fixtures; no real endpoints, live commands, credentials or network discovery.
- [ ] Read-only adapter never issues writes; one authorized writer per capability if separate future write support is approved. Device firmware and physical safety remain authoritative.
- [ ] Same semantic fixtures with independently implemented native Rattle/Blood tests. Joint acceptance is a fictional adapter feeding equivalent versioned observations to the [web portal](https://github.com/LordGnomish/cave-portal) and [iOS client](https://github.com/LordGnomish/cave-ios), with fresh/expired/missing/zero preserved. A fixture-only UI demo is not backend or hardware certification.

## Review evidence

A docs-only contribution should distinguish source on main from a reviewed but
unmerged draft. Use a separate branch, exact links to source/CI evidence, and
state what was actually executed. Never add native build steps or device
commands to main documentation without labeling the prerequisites and evidence.
The current project license is [Apache-2.0](LICENSE); preserve notices and
verify licenses of any borrowed fixtures or dependencies.


State whether the result is documentation only, reference test, native test, protocol conformance or authorized physical test. Do not imply later evidence from earlier stages. A new vendor can follow this process without any household-specific source and without depending on the other language implementation.
