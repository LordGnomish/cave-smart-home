# Candidate configuration boundary (research v1)

The independent products take configuration, never household-specific hardcoding. The private IaC/config compiler must resolve real resources to authoritative, globally canonical opaque IDs. A row is one controller loop bound to one independently registered physical endpoint. Native admission checks a bounded, canonical typed table. It does **not** authenticate signatures, decode wire bytes, read device state, activate a controller, or persist a generation. The two verified flags are preconditions supplied by a trusted future boundary, not values allowed in an uploaded artifact.

## Proposed bounded wire envelope (not implemented)

All integers little endian. Header exactly 40 bytes: magic ASCII `CAVECFG1` (8), schema u16 (=1), count u16 (1..16), reserved u32 (=0), predecessor u64, generation u64, registry u64. Exactly count * 64 bytes follow, in strictly ascending loop ID order. Row:
- loop, controller, physical endpoint, profile, profile revision, binding: six u64 in that order (48 bytes);
- required-channel mask u16, kind u8 (1 EV, 2 battery, 3 heat, 4 lighting, 5 ventilation), mode u8 (0 observe, 1 candidate proposal only), phase mask u8, reserved u8, zero padding u16;
- TTL u64 seconds (1..86400). Exact length; no extra bytes or alternate encodings.

A separately signed fixed-format manifest should bind exact artifact SHA-256, registry digest, source config digest and compiler identity. The trust adapter must verify the exact immutable bytes and authenticated registry mapping before materializing rows; never deserialize trust flags. No new cryptographic implementation is implied. Physical ID uniqueness is global to the authenticated registry, not merely a controller address; one physical endpoint and one binding per table in v1. A profile identity reused across loops must use the same kind/revision. Channel semantic mapping, physical alias resolution and installed capabilities remain external verified dependencies.

The typed gate separately checks the independently verified active predecessor and registry. Bootstrap generation 1 requires authenticated pristine checkpoint, not a missing DB. Failed or stale candidates produce zero usable output and do not replace the incumbent. Rollback re-encodes retained config at a **new** generation and goes through the same independent verification and durable CAS. Runtime leases, telemetry, trust anchors, and actual writer fencing are deliberately absent from static config. Native tests exercise only typed admission; wire decoder, independent signing/verification, config compiler, durable promotion and real runtime binding are outstanding. Never auto-activate an uploaded config.
