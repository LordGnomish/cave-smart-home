# Home Assistant observation adapter contract (synthetic)

## Gap and product boundary

Cave's existing planner consumes an `observed` resource value and an
`observed_s` collection timestamp with a TTL. Its architecture assigns Home
Assistant ownership of comfort/window/lighting loops but leaves HA adapter
interfaces versioned and independently tested. Exact #17 contains no decoder
for a canonical HA entity state object. This module fills only that observation
normalization gap.

Cave remains an independent, standalone, config-driven research product. The
HA snapshot and MCP tool are optional; omitting them changes neither startup
nor the existing planner. The bridge is not required for native control,
safety, or runtime operation. Home Assistant remains the controller and the
upstream integration remains responsible for physical device behavior.

No HA connection, authentication, REST/WebSocket client, subscription,
action/service call, state write, or device command is implemented. Input is a
synthetic regular-file fixture only. No upstream sensor is assumed to be
physically accurate.

## Official read-only source semantics

Primary sources, inspected 2026-12-26:

- [HA REST API](https://developers.home-assistant.io/docs/api/rest/):
  `GET /api/states/<entity_id>` returns one state object; `GET /api/states`
  returns readable states. The example contains `entity_id`, `state`,
  `attributes`, `last_changed`, `last_reported`, `last_updated`, and `context`.
  POST/DELETE/action endpoints are outside this adapter.
- [HA WebSocket API](https://developers.home-assistant.io/docs/api/websocket/):
  `get_states` returns states readable by the user. `call_service` and other
  commands are outside this adapter. Compressed `subscribe_entities` updates
  are not accepted: their representation differs and does not supply Cave's
  collection envelope.
- [HA core `State`, revision
  `645fd911675c42207394b90971677c23d46378ea`](https://github.com/home-assistant/core/blob/645fd911675c42207394b90971677c23d46378ea/homeassistant/core.py#L1934-L1961):
  `last_changed` is the last state change, `last_updated` the last state or
  attribute change, and `last_reported` the last report.
- [HA core validation, same revision](https://github.com/home-assistant/core/blob/645fd911675c42207394b90971677c23d46378ea/homeassistant/core.py#L187-L215):
  entity IDs use lowercase domain/object-ID slugs and entity state text is
  bounded to 255 characters.
- [HA state report timestamp](https://developers.home-assistant.io/blog/2024/03/20/state_reported_timestamp/):
  a report is fired when an integration sets state even if neither state nor
  attributes changed. Thus even `last_reported` is not proof of a new Cave
  collection or of a new physical measurement.
- [HA entity availability rule](https://developers.home-assistant.io/docs/core/integration-quality-scale/rules/entity-unavailable/):
  unavailable means current data cannot be trusted; a missing value can instead
  be unknown while the entity remains available.

These are public API semantics, not confirmation of any private HA version,
entity inventory, integration, or physical sensor.

## Input v1

The outer object has exactly:

- `schema_version`: integer `1`;
- `synthetic`: exact `true`;
- `captured_s`, `as_of_s`, `ttl_s`: the shared bounded integer collection
  envelope, with `captured_s <= as_of_s` and freshness exactly
  `as_of_s - captured_s < ttl_s`;
- `resource_id`: an existing config-style resource identifier, explicitly
  bound by the fixture rather than inferred from the HA entity domain;
- `expected_entity_id`: the explicitly configured HA entity identity expected
  for this resource, using the same official syntax bound as a returned entity;
- `state`: `null` for an absent observation, or one canonical state object
  with exactly the seven official fields listed above. A nonnull returned
  `entity_id` must exactly equal `expected_entity_id`; any mismatch is rejected
  rather than remapped by domain or name similarity.

For a non-null state object:

- `entity_id` follows the official lowercase domain/object-ID representation
  and is at most 255 characters;
- `state` is opaque text of at most 255 characters. No unit, device class,
  boolean, numeric, open/closed, on/off, safety, or accuracy interpretation is
  applied;
- `attributes` and `context` must be objects, are bounded by the file-admission
  contract, and are never inspected for meaning or projected;
- all three timestamps must be valid timezone-bearing RFC 3339 strings in the
  documented ISO subset. They are source metadata only and are not projected.

The fixture is capped at 262144 bytes before UTF-8 decoding and JSON parsing.
Shared admission also rejects duplicate keys, nonfinite numbers, excess
nesting, malformed JSON, and nonregular files. Errors do not echo raw values.

## Output and clock rules

The read-only projection contains one `resource_status`:

- `id`: the explicitly configured `resource_id`;
- `expected_entity_id`: the configured entity expectation, always retained;
- `source_entity_id`: the exactly matched returned entity identity, or JSON
  `null` when the state object is absent and no returned provenance exists;
- `observed`: the unchanged opaque HA state text only when quality is `fresh`;
  otherwise JSON `null`, meaning unknown;
- `observed_s`: exactly outer `captured_s`;
- `quality`: `fresh`, `stale`, or `unavailable`.

The projection does not bypass the planner's existing resource-kind and state
validation; it never derives planner intent or a device-domain mapping.

A normal state is fresh only inside the strict synthetic TTL boundary. A stale
normal state has quality `stale` and unknown value. An absent state object or
exact HA state `unknown`/`unavailable` has quality `unavailable` and unknown
value, including when the collection envelope itself is fresh. Unknown,
unavailable, and stale nonnull states retain `source_entity_id`; an absent
state retains only `expected_entity_id` and has no returned-source claim.
Invalid shapes and entity-identity mismatches are rejected rather than
converted into a plausible value.

`last_changed`, `last_updated`, and `last_reported` never become `observed_s`,
never extend the TTL, and never make an old collection fresh. In particular,
an unchanged state's new `last_reported` is still not Cave's collection time.
The integer `captured_s` must be supplied by a future separately authorized
collector on the same clock basis as `as_of_s`; this repository supplies no such
collector and makes no live-freshness claim.

## Read-only MCP exposure

When `--homeassistant-snapshot` is explicitly supplied, the existing synthetic
MCP server adds only `homeassistant_observation`, with read-only,
non-destructive, idempotent, closed-world annotations and no arguments. During
this optional startup path, `resource_id` must exactly match a resource in the
already loaded synthetic planner config; nonexistent/foreign identifiers stop
startup. This checks existence only and infers no owner or domain mapping.
Without the option the tool is absent and no binding check occurs. No action
or mutation method is added.

## Explicit non-goals

No entity discovery, registry import, private configuration, credentials,
actual HA requests, WebSocket connection, event subscription, commands,
service/action calls, state writes, device-domain mapping, unit conversion,
sensor calibration, physical-accuracy claim, automation replacement, or
production deployment.
