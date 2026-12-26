# Hue adapter contract (research fixture, v1)

## Primary-source evidence and limits

The [Philips Hue Developer Program announcement for Hue API v2](https://developers.meethue.com/new-hue-api/)
describes local state-change events and HTTPS-only v2 REST transport.
[Philips Hue developer support](https://developers.meethue.com/explore/support/)
confirms the bridge API resides on the local network.
The [detailed v2 API reference](https://developers.meethue.com/develop/hue-api-v2/api-reference/)
could not be retrieved during this milestone; exact payload compatibility
with any real firmware is **not verified**. These sources establish the
interface direction, not complete schema or device-specific support.

The research decoder intentionally covers a small proposed CLIP v2 subset
(`light`, `grouped_light`, `room`, `zone`, `device`,
`zigbee_connectivity`). It consumes a collection shaped as
`{"errors": [], "data": [...]}` in a versioned operator-provided fixture.
The intended future native adapter would read a local HTTPS resource
collection, but no HTTP path, client, credentials, bridge discovery or
network connection is implemented. No vendor schema text is copied, no
firmware or capabilities of a particular home are assumed. Additional
resource types are ignored; malformed supported fields fail the whole
snapshot instead of silently appearing as off. Actual payloads and
firmware/version support require independent official contract validation.

## Input and output contract

- `schema_version`: integer 1; `synthetic`: literal true.
- File size at most 512 KiB, at most 1024 resources or child references per room/zone.
- `bridge`: generic caller-defined lowercase alias, 1–63 characters
  (not a bridge IP, credentials, personal room label, or hardware serial)
- `captured_s`, `as_of_s`: nonnegative integer synthetic seconds,
  same clock, captured <= as-of; `ttl_s` is a strictly positive integer
- `response.errors`: empty array required
- `response.data`: resource objects with unique canonical UUID IDs and
  string `type`. A light's owner references a device; a grouped light's
  owner references a room, zone or bridge_home; a room/zone contains device
  or light child references. A connectivity resource is uniquely associated
  with a device and has one recognized connectivity status.
- A supported light or grouped light has a boolean `on.on` and optional
  finite `dimming.brightness` in [0,100]. No implied color, temperature,
  effect, transition, scene, sensor or command support.
- Duplicate JSON keys, duplicate resource IDs, malformed references,
  invalid values and API-reported errors reject the fixture at startup.

The normalized observation ID is scoped to the configured bridge alias
and resource UUID. Output includes kind, capabilities, captured time,
fixture freshness, availability and normalized observation state, plus
room/zone membership. No arbitrary metadata/name is copied. The connectivity
state is independent of the reported lamp state; absent connectivity
does not mean off. Only fresh lights with positive connected status and
an observed owner-device record expose state. Stale, unavailable or
unknown observations expose null state. Room/group availability is
conservative: any unavailable member blocks state; empty or unresolved
membership and missing connectivity stay unknown. A bridge_home group is
unknown in this limited decoder. The aggregate group's reported on/brightness
is never inferred from its members; mixed individual state is not
interpreted as all lights being on.

The fixture uses an explicit as-of time and a strict TTL boundary
(age < TTL). A static fixture is **not** a fresh live observation just
because the server is running. No event stream, observation sequence,
reconnection, live clock, polling, certificate trust, retries, identity
mapping, device writer or actuator is implemented.

## Integration and acceptance

`load_hue_snapshot` reuses the shared bounded regular-file JSON admission with
an independent 512 KiB parameter. Non-blocking open rejects FIFO/nonregular
input before any read, and one binary read enforces actual bytes before
decoding. Hue identifies the encoding with the same `json.detect_encoding`
and `surrogatepass` behavior as the established `json.loads` byte path, then
a linear scan of the decoded logical characters rejects more than 64 container
levels before full JSON parsing. Escapes and structural-looking characters
inside strings do not affect depth. Shared regular-file/size/depth failures
retain `invalid Hue snapshot`; duplicate, nonfinite, malformed, encoding and
decoder errors are unchanged.

The helper's raw-byte scan, default UTF-8 decoding and every other caller
remain unchanged. Hue alone uses the established standard-library encoding
detection with no guessed fallback, preserving its pre-existing input contract:
UTF-8 with or without BOM and UTF-16 or UTF-32 in either endianness, with or
without BOM, are accepted exactly as before. Oversize, deeply nested,
malformed, duplicate-key, nonfinite and invalid-encoding inputs never echo raw
fixture content.

The optional MCP tool `hue_observations` returns the configured
normalized snapshot, accepts no arguments and is annotated read-only.
No real state or secret is loaded by the shipped example, no write tool
or model-to-physical-control path exists. Hue data is not connected to
the reconciliation planner. Keep physical switches/bridge and existing
HA loops independent; future native use must respect one writer and
the offline/owner-hold architecture gates.

Before a live integration is proposed: review applicable developer terms,
pin official API reference revision/model/firmware, confirm resource
types and fields, verify local TLS server identity, least-privilege
authentication, bounded parsing, timeouts, full-resource/event replay,
lost events, sequence/reconnect/expiry semantics, and fixture
conformance without credentials. A live read-only connectivity test
requires separate authorization. Candidate Rattle policy source is not
compiled or proven; Python decoder tests are not hardware validation.
