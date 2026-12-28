#!/usr/bin/env python3
"""CAVECFG1 -- public synthetic wire format, independent stdlib reference.

Self-contained encoder and strict decoder for the synthetic CAVECFG1
configuration blob. Standard library only; no signature, no activation,
no file/network/device I/O, no real data.

Wire layout (all integers little-endian):

Header, exactly 40 bytes:
    offset  size  field       rule
    0       8     magic       ASCII "CAVECFG1"
    8       2     schema      u16, must be 1
    10      2     count       u16, 1..16 rows
    12      4     reserved    u32, must be 0
    16      8     previous    u64, must equal the external checkpoint
    24      8     generation  u64, must equal previous + 1 exactly
    32      8     registry    u64, must equal the external registry

Row, exactly 64 bytes:
    offset  size  field            rule
    0       8     loop             u64, nonzero, strictly increasing per row
    8       8     controller       u64, nonzero
    16      8     physical         u64, nonzero, globally unique
    24      8     profile          u64, nonzero
    32      8     profile_revision u64, nonzero revision counter
    40      8     binding          u64, nonzero, globally unique
    48      2     required_mask    u16, 1..65535
    50      1     kind             u8, 1..5
    51      1     mode             u8, 0..1
    52      1     phase_mask       u8, 0..7; nonzero iff kind <= 3
    53      1     reserved         u8, must be 0
    54      2     padding          u16, must be 0
    56      8     ttl              u64, 1..86400

Total blob length must be exactly 40 + 64 * count bytes; truncated or
trailing data is rejected.

Validation rules:
  * Identities (loop, controller, physical, profile, binding) are nonzero.
    profile_revision is nonzero and rows sharing a profile must share its
    kind and revision. The required-channel mask and registry are nonzero.
  * loop values are strictly increasing in row order ("ordered loop").
  * physical values are unique across all rows; binding values are unique
    across all rows ("globally unique", enforced per namespace).
  * kind <= 3 requires phase_mask != 0; kind >= 4 requires phase_mask == 0.
  * previous must equal the external checkpoint; a previous (or external
    checkpoint) of 2**64 - 1 is denied because generation must be
    previous + 1 and cannot wrap.
  * generation must equal previous + 1 exactly.
  * registry must equal the external registry.
  * an optional external SHA-256 digest over the exact wire bytes must
    match; it is verified before any parsing.
"""

from __future__ import annotations

import hashlib
import hmac
import struct
import unittest
from dataclasses import dataclass
from typing import Optional, Tuple, Union

__all__ = [
    "CaveCfgError", "Row", "Config", "encode", "decode",
    "MAGIC", "SCHEMA", "HEADER_SIZE", "ROW_SIZE",
    "MIN_ROWS", "MAX_ROWS", "TTL_MIN", "TTL_MAX", "U64_MAX",
]

MAGIC = b"CAVECFG1"
SCHEMA = 1
HEADER_SIZE = 40
ROW_SIZE = 64
MIN_ROWS = 1
MAX_ROWS = 16
KIND_MIN = 1
KIND_MAX = 5
MODE_MAX = 1
PHASE_MASK_MAX = 7
TTL_MIN = 1
TTL_MAX = 86400
U16_MAX = (1 << 16) - 1
U64_MAX = (1 << 64) - 1

_HEADER = struct.Struct("<8sHHIQQQ")  # magic, schema, count, reserved, previous, generation, registry
_ROW = struct.Struct("<6QH4BHQ")      # 6 x u64, required_mask, kind/mode/phase/reserved, padding, ttl
if not (_HEADER.size == HEADER_SIZE):
    raise AssertionError("fixture validation failed: 88")
if not (_ROW.size == ROW_SIZE):
    raise AssertionError("fixture validation failed: 89")

IDENTITY_FIELDS = ("loop", "controller", "physical", "profile", "binding")


class CaveCfgError(ValueError):
    """Any wire-format or validation violation."""


@dataclass(frozen=True)
class Row:
    loop: int
    controller: int
    physical: int
    profile: int
    profile_revision: int
    binding: int
    required_mask: int
    kind: int
    mode: int
    phase_mask: int
    ttl: int


@dataclass(frozen=True)
class Config:
    previous: int
    generation: int
    registry: int
    rows: Tuple[Row, ...]

    def __post_init__(self) -> None:
        if not isinstance(self.rows, tuple) or len(self.rows) > MAX_ROWS:
            raise CaveCfgError("rows must be a bounded tuple")


def _require_int(value, name, lo, hi) -> None:
    if isinstance(value, bool) or not isinstance(value, int):
        raise CaveCfgError(f"{name}: expected int, got {type(value).__name__}")
    if value < lo or value > hi:
        raise CaveCfgError(f"{name}: value {value!r} outside allowed range [{lo}, {hi}]")


def _validate_rows(rows) -> None:
    if not (MIN_ROWS <= len(rows) <= MAX_ROWS):
        raise CaveCfgError(f"row count {len(rows)} outside [{MIN_ROWS}, {MAX_ROWS}]")
    seen_physical = set()
    seen_binding = set()
    profile_sig = {}
    prev_loop = None
    for index, row in enumerate(rows):
        if not isinstance(row, Row):
            raise CaveCfgError(f"row {index}: expected Row, got {type(row).__name__}")
        for field in IDENTITY_FIELDS:
            _require_int(getattr(row, field), f"row {index} {field}", 1, U64_MAX)
        _require_int(row.profile_revision, f"row {index} profile_revision", 1, U64_MAX)
        _require_int(row.required_mask, f"row {index} required_mask", 1, U16_MAX)
        _require_int(row.kind, f"row {index} kind", KIND_MIN, KIND_MAX)
        _require_int(row.mode, f"row {index} mode", 0, MODE_MAX)
        _require_int(row.phase_mask, f"row {index} phase_mask", 0, PHASE_MASK_MAX)
        _require_int(row.ttl, f"row {index} ttl", TTL_MIN, TTL_MAX)
        if row.kind <= 3 and row.phase_mask == 0:
            raise CaveCfgError(f"row {index}: kind {row.kind} <= 3 requires nonzero phase_mask")
        if row.kind >= 4 and row.phase_mask != 0:
            raise CaveCfgError(f"row {index}: kind {row.kind} >= 4 requires phase_mask 0")
        if prev_loop is not None and row.loop <= prev_loop:
            raise CaveCfgError(
                f"row {index}: loop {row.loop} not strictly greater than previous loop {prev_loop}"
            )
        prev_loop = row.loop
        if row.physical in seen_physical:
            raise CaveCfgError(f"row {index}: duplicate physical {row.physical}")
        seen_physical.add(row.physical)
        if row.binding in seen_binding:
            raise CaveCfgError(f"row {index}: duplicate binding {row.binding}")
        seen_binding.add(row.binding)
        sig = (row.kind, row.profile_revision)
        if row.profile in profile_sig:
            if profile_sig[row.profile] != sig:
                raise CaveCfgError(
                    f"row {index}: profile {row.profile} already used with different kind/revision"
                )
        else:
            profile_sig[row.profile] = sig


def _validate_header(previous, generation, registry, count, *,
                     checkpoint, expected_registry) -> None:
    _require_int(count, "count", MIN_ROWS, MAX_ROWS)
    _require_int(previous, "previous", 0, U64_MAX)
    _require_int(generation, "generation", 0, U64_MAX)
    _require_int(registry, "registry", 1, U64_MAX)
    _require_int(checkpoint, "checkpoint", 0, U64_MAX)
    _require_int(expected_registry, "expected_registry", 1, U64_MAX)
    if checkpoint == U64_MAX:
        raise CaveCfgError("external checkpoint at u64 maximum is denied")
    if previous == U64_MAX:
        raise CaveCfgError("previous at u64 maximum is denied")
    if previous != checkpoint:
        raise CaveCfgError(f"previous {previous} != external checkpoint {checkpoint}")
    if generation != previous + 1:
        raise CaveCfgError(f"generation {generation} != previous + 1 ({previous + 1})")
    if registry != expected_registry:
        raise CaveCfgError(f"registry {registry} != external registry {expected_registry}")


def _verify_sha256(data: bytes, expected) -> None:
    if isinstance(expected, str):
        text = expected.strip().lower()
        if len(text) != 64:
            raise CaveCfgError("expected_sha256 hex string must be 64 characters")
        try:
            expected_bytes = bytes.fromhex(text)
        except ValueError:
            raise CaveCfgError("expected_sha256 is not valid hex") from None
        if len(expected_bytes) != 32:
            raise CaveCfgError("expected_sha256 hex must decode to 32 bytes")
    elif isinstance(expected, (bytes, bytearray, memoryview)):
        expected_bytes = bytes(expected)
        if len(expected_bytes) != 32:
            raise CaveCfgError("expected_sha256 raw digest must be 32 bytes")
    else:
        raise CaveCfgError(f"expected_sha256: unsupported type {type(expected).__name__}")
    actual = hashlib.sha256(data).digest()
    if not hmac.compare_digest(actual, expected_bytes):
        raise CaveCfgError(
            f"sha256 mismatch: expected {expected_bytes.hex()}, got {actual.hex()}"
        )


def encode(config: Config, *, checkpoint: int, expected_registry: int) -> bytes:
    """Serialize *config* to exact CAVECFG1 wire bytes.

    Enforces every intrinsic rule plus the external checkpoint/registry
    rules, so the result is acceptable to `decode` with the same external
    values. Raises CaveCfgError on any violation.
    """
    if not isinstance(config, Config):
        raise CaveCfgError(f"encode: expected Config, got {type(config).__name__}")
    rows = config.rows
    _validate_rows(rows)
    _validate_header(config.previous, config.generation, config.registry, len(rows),
                     checkpoint=checkpoint, expected_registry=expected_registry)
    parts = [_HEADER.pack(MAGIC, SCHEMA, len(rows), 0,
                          config.previous, config.generation, config.registry)]
    for row in rows:
        parts.append(_ROW.pack(
            row.loop, row.controller, row.physical, row.profile,
            row.profile_revision, row.binding, row.required_mask,
            row.kind, row.mode, row.phase_mask, 0, 0, row.ttl,
        ))
    return b"".join(parts)


def decode(data, *, checkpoint: int, expected_registry: int,
           expected_sha256: Optional[Union[str, bytes]] = None) -> Config:
    """Strictly parse and validate CAVECFG1 wire bytes.

    `checkpoint` and `expected_registry` are the external values the blob
    must match; `expected_sha256` (hex str or raw 32-byte digest) is an
    optional external SHA-256 over the exact bytes, checked before parsing.
    Raises CaveCfgError on the first violation; returns a Config on success.
    """
    if isinstance(data, (bytearray, memoryview)):
        size = data.nbytes if isinstance(data, memoryview) else len(data)
        if size > HEADER_SIZE + ROW_SIZE * MAX_ROWS:
            raise CaveCfgError("oversized envelope")
        data = bytes(data)
    if not isinstance(data, bytes):
        raise CaveCfgError(f"decode: expected bytes-like, got {type(data).__name__}")

    if len(data) > HEADER_SIZE + ROW_SIZE * MAX_ROWS:
        raise CaveCfgError("oversized envelope")
    if expected_sha256 is not None:
        _verify_sha256(data, expected_sha256)

    if len(data) < HEADER_SIZE:
        raise CaveCfgError(f"length {len(data)} shorter than header ({HEADER_SIZE} bytes)")

    magic, schema, count, reserved, previous, generation, registry_field = \
        _HEADER.unpack_from(data, 0)
    if magic != MAGIC:
        raise CaveCfgError(f"bad magic {magic!r}")
    if schema != SCHEMA:
        raise CaveCfgError(f"unsupported schema {schema}")
    if reserved != 0:
        raise CaveCfgError(f"header reserved field must be 0, got {reserved}")
    if not (MIN_ROWS <= count <= MAX_ROWS):
        raise CaveCfgError(f"count {count} outside [{MIN_ROWS}, {MAX_ROWS}]")

    expected_length = HEADER_SIZE + ROW_SIZE * count
    if len(data) != expected_length:
        raise CaveCfgError(
            f"exact length required: count {count} implies {expected_length} bytes, "
            f"got {len(data)}"
        )

    _validate_header(previous, generation, registry_field, count,
                     checkpoint=checkpoint, expected_registry=expected_registry)

    rows = []
    for index in range(count):
        offset = HEADER_SIZE + index * ROW_SIZE
        (loop, controller, physical, profile, profile_revision, binding,
         required_mask, kind, mode, phase_mask, row_reserved, padding, ttl) = \
            _ROW.unpack_from(data, offset)
        if row_reserved != 0:
            raise CaveCfgError(f"row {index}: reserved byte must be 0, got {row_reserved}")
        if padding != 0:
            raise CaveCfgError(f"row {index}: padding must be 0, got {padding}")
        rows.append(Row(loop, controller, physical, profile, profile_revision,
                        binding, required_mask, kind, mode, phase_mask, ttl))

    _validate_rows(rows)
    return Config(previous, generation, registry_field, tuple(rows))


# ---------------------------------------------------------------------------
# Tests. Independent: every fixture below is constructed by hand (raw hex or
# local struct packs), never through `encode`, so the decoder is checked
# against externally built bytes. All values are synthetic.
# ---------------------------------------------------------------------------

TEST_HDR = struct.Struct("<8sHHIQQQ")
TEST_ROW = struct.Struct("<6QH4BHQ")
TEST_U64_MAX = (1 << 64) - 1

CHECKPOINT = 0x1000
REGISTRY = 0xABCDEF

# Hand-assembled valid blob: header (count=1, previous=0x1000,
# generation=0x1001, registry=0xABCDEF) + one row (loop=1, controller=0x11,
# physical=0x21, profile=0x31, profile_revision=7, binding=0x41,
# required_mask=3, kind=2, mode=1, phase_mask=5, reserved=0, padding=0,
# ttl=300). 104 bytes total.
VALID_HEX = (
    "43415645434647310100010000000000"  # magic | schema=1 | count=1 | reserved=0
    "0010000000000000"                  # previous = 0x1000
    "0110000000000000"                  # generation = 0x1001
    "efcdab0000000000"                  # registry = 0xABCDEF
    "0100000000000000"                  # loop = 1
    "1100000000000000"                  # controller = 0x11
    "2100000000000000"                  # physical = 0x21
    "3100000000000000"                  # profile = 0x31
    "0700000000000000"                  # profile_revision = 7
    "4100000000000000"                  # binding = 0x41
    "0300020105000000"                  # required=3 kind=2 mode=1 phase=5 rsvd=0 pad=0
    "2c01000000000000"                  # ttl = 300
)
VALID_BLOB = bytes.fromhex(VALID_HEX)

# Header offsets: magic 0, schema 8, count 10, reserved 12, previous 16,
# generation 24, registry 32. Row 0 starts at 40: loop 40, controller 48,
# physical 56, profile 64, profile_revision 72, binding 80, required_mask 88,
# kind 90, mode 91, phase_mask 92, reserved 93, padding 94, ttl 96.


def build_header(count, previous=CHECKPOINT, generation=CHECKPOINT + 1,
                 registry=REGISTRY, magic=b"CAVECFG1", schema=1, reserved=0):
    return TEST_HDR.pack(magic, schema, count, reserved, previous, generation, registry)


def build_row(loop, controller, physical, profile, profile_revision, binding,
              required_mask, kind, mode, phase_mask, ttl, reserved=0, padding=0):
    return TEST_ROW.pack(loop, controller, physical, profile, profile_revision,
                         binding, required_mask, kind, mode, phase_mask,
                         reserved, padding, ttl)


def make_blob(rows, **header_kw):
    return build_header(len(rows), **header_kw) + b"".join(build_row(**r) for r in rows)


def mutate(blob, offset, patch):
    b = bytearray(blob)
    b[offset:offset + len(patch)] = patch
    return bytes(b)


ROW_A = dict(loop=1, controller=0x11, physical=0x21, profile=0x31,
             profile_revision=7, binding=0x41, required_mask=3,
             kind=2, mode=1, phase_mask=5, ttl=300)
ROW_B = dict(loop=2, controller=0x12, physical=0x22, profile=0x31,
             profile_revision=7, binding=0x42, required_mask=1,
             kind=2, mode=0, phase_mask=3, ttl=60)


def make_row(i, **over):
    d = dict(loop=i + 1, controller=0x100 + i, physical=0x200 + i,
             profile=0x300 + i, profile_revision=1, binding=0x400 + i,
             required_mask=1, kind=1, mode=0, phase_mask=1, ttl=1)
    d.update(over)
    return Row(**d)


class BaseCase(unittest.TestCase):
    def parse(self, blob, **kw):
        kw.setdefault("checkpoint", CHECKPOINT)
        kw.setdefault("expected_registry", REGISTRY)
        return decode(blob, **kw)

    def assertInvalid(self, blob, **kw):
        kw.setdefault("checkpoint", CHECKPOINT)
        kw.setdefault("expected_registry", REGISTRY)
        with self.assertRaises(CaveCfgError):
            decode(blob, **kw)


class TestValidFixtures(BaseCase):
    def test_fixture_self_consistent(self):
        self.assertEqual(len(VALID_BLOB), 40 + 64)
        self.assertEqual(make_blob([ROW_A]), VALID_BLOB)

    def test_manual_hex_valid(self):
        cfg = self.parse(VALID_BLOB)
        self.assertEqual(cfg.previous, CHECKPOINT)
        self.assertEqual(cfg.generation, CHECKPOINT + 1)
        self.assertEqual(cfg.registry, REGISTRY)
        self.assertEqual(len(cfg.rows), 1)
        row = cfg.rows[0]
        self.assertIsInstance(row, Row)
        self.assertEqual(
            (row.loop, row.controller, row.physical, row.profile,
             row.profile_revision, row.binding),
            (1, 0x11, 0x21, 0x31, 7, 0x41),
        )
        self.assertEqual(
            (row.required_mask, row.kind, row.mode, row.phase_mask, row.ttl),
            (3, 2, 1, 5, 300),
        )

    def test_two_rows_shared_profile_valid(self):
        cfg = self.parse(make_blob([ROW_A, ROW_B]))
        self.assertEqual(len(cfg.rows), 2)
        self.assertEqual([r.profile for r in cfg.rows], [0x31, 0x31])

    def test_kind4_phase_zero_valid(self):
        cfg = self.parse(make_blob([dict(ROW_A, kind=4, phase_mask=0)]))
        self.assertEqual(cfg.rows[0].kind, 4)
        self.assertEqual(cfg.rows[0].phase_mask, 0)

    def test_kind5_phase_zero_valid(self):
        cfg = self.parse(make_blob([dict(ROW_A, kind=5, phase_mask=0)]))
        self.assertEqual(cfg.rows[0].kind, 5)

    def test_kind1_phase7_valid(self):
        cfg = self.parse(make_blob([dict(ROW_A, kind=1, phase_mask=7)]))
        self.assertEqual(cfg.rows[0].phase_mask, 7)

    def test_kind3_phase_nonzero_valid(self):
        cfg = self.parse(make_blob([dict(ROW_A, kind=3, phase_mask=7)]))
        self.assertEqual(cfg.rows[0].kind, 3)

    def test_ttl_bounds_valid(self):
        for ttl in (1, 86400):
            with self.subTest(ttl=ttl):
                cfg = self.parse(make_blob([dict(ROW_A, ttl=ttl)]))
                self.assertEqual(cfg.rows[0].ttl, ttl)

    def test_required_mask_full_range_valid(self):
        for mask in (1, 0xFFFF):
            with self.subTest(mask=mask):
                cfg = self.parse(make_blob([dict(ROW_A, required_mask=mask)]))
                self.assertEqual(cfg.rows[0].required_mask, mask)

    def test_zero_required_mask_rejected(self):
        self.assertInvalid(make_blob([dict(ROW_A, required_mask=0)]))

    def test_zero_profile_revision_rejected(self):
        self.assertInvalid(make_blob([dict(ROW_A, profile_revision=0)]))

    def test_registry_zero_rejected(self):
        self.assertInvalid(make_blob([ROW_A], registry=0), expected_registry=0)

    def test_oversized_memoryview_rejected(self):
        self.assertInvalid(memoryview(bytes(1065)))

    def test_bytearray_input_accepted(self):
        cfg = self.parse(bytearray(VALID_BLOB))
        self.assertEqual(len(cfg.rows), 1)

    def test_non_bytes_rejected(self):
        with self.assertRaises(CaveCfgError):
            decode("not bytes", checkpoint=CHECKPOINT, expected_registry=REGISTRY)


class TestLength(BaseCase):
    def test_empty(self):
        self.assertInvalid(b"")

    def test_shorter_than_header(self):
        self.assertInvalid(VALID_BLOB[:39])

    def test_header_only_count1(self):
        self.assertInvalid(VALID_BLOB[:40])

    def test_truncated_row(self):
        self.assertInvalid(VALID_BLOB[:-1])

    def test_trailing_byte(self):
        self.assertInvalid(VALID_BLOB + b"\x00")

    def test_trailing_row(self):
        self.assertInvalid(VALID_BLOB + b"\x00" * 64)

    def test_count_vs_length_mismatch(self):
        blob = mutate(VALID_BLOB, 10, struct.pack("<H", 2))  # count=2, one row present
        self.assertInvalid(blob)

    def test_count_zero(self):
        blob = mutate(VALID_BLOB, 10, struct.pack("<H", 0))
        self.assertInvalid(blob)

    def test_count_seventeen(self):
        blob = build_header(17) + b"\x00" * (64 * 17)
        self.assertInvalid(blob)


class TestHeaderFields(BaseCase):
    def test_bad_magic(self):
        self.assertInvalid(mutate(VALID_BLOB, 0, b"XAVECFG1"))

    def test_schema_zero(self):
        self.assertInvalid(mutate(VALID_BLOB, 8, struct.pack("<H", 0)))

    def test_schema_two(self):
        self.assertInvalid(mutate(VALID_BLOB, 8, struct.pack("<H", 2)))

    def test_header_reserved_nonzero(self):
        self.assertInvalid(mutate(VALID_BLOB, 12, struct.pack("<I", 1)))


class TestRowBounds(BaseCase):
    def test_kind_zero(self):
        self.assertInvalid(mutate(VALID_BLOB, 90, b"\x00"))

    def test_kind_six(self):
        self.assertInvalid(mutate(VALID_BLOB, 90, b"\x06"))

    def test_mode_two(self):
        self.assertInvalid(mutate(VALID_BLOB, 91, b"\x02"))

    def test_phase_eight(self):
        self.assertInvalid(mutate(VALID_BLOB, 92, b"\x08"))

    def test_row_reserved_nonzero(self):
        self.assertInvalid(mutate(VALID_BLOB, 93, b"\x01"))

    def test_row_padding_nonzero(self):
        self.assertInvalid(mutate(VALID_BLOB, 94, struct.pack("<H", 1)))

    def test_ttl_zero(self):
        self.assertInvalid(mutate(VALID_BLOB, 96, struct.pack("<Q", 0)))

    def test_ttl_too_large(self):
        self.assertInvalid(mutate(VALID_BLOB, 96, struct.pack("<Q", 86401)))

    def test_zero_identities(self):
        for offset, name in ((40, "loop"), (48, "controller"), (56, "physical"),
                             (64, "profile"), (80, "binding")):
            with self.subTest(field=name):
                self.assertInvalid(mutate(VALID_BLOB, offset, struct.pack("<Q", 0)))


class TestPhaseKindRule(BaseCase):
    def test_kind3_phase_zero_invalid(self):
        self.assertInvalid(make_blob([dict(ROW_A, kind=3, phase_mask=0)]))

    def test_kind4_phase_nonzero_invalid(self):
        self.assertInvalid(make_blob([dict(ROW_A, kind=4, phase_mask=1)]))

    def test_kind5_phase_nonzero_invalid(self):
        self.assertInvalid(make_blob([dict(ROW_A, kind=5, phase_mask=7)]))


class TestUniquenessAndOrdering(BaseCase):
    def test_duplicate_physical(self):
        self.assertInvalid(make_blob([ROW_A, dict(ROW_B, physical=0x21)]))

    def test_duplicate_binding(self):
        self.assertInvalid(make_blob([ROW_A, dict(ROW_B, binding=0x41)]))

    def test_loop_equal(self):
        self.assertInvalid(make_blob([ROW_A, dict(ROW_B, loop=1)]))

    def test_loop_decreasing(self):
        self.assertInvalid(make_blob([ROW_B, ROW_A]))

    def test_shared_profile_kind_mismatch(self):
        self.assertInvalid(make_blob([ROW_A, dict(ROW_B, kind=3)]))

    def test_shared_profile_revision_mismatch(self):
        self.assertInvalid(make_blob([ROW_A, dict(ROW_B, profile_revision=8)]))

    def test_distinct_profiles_may_differ(self):
        cfg = self.parse(make_blob([ROW_A, dict(ROW_B, profile=0x32, kind=4, phase_mask=0)]))
        self.assertEqual(cfg.rows[1].kind, 4)


class TestExternalHeader(BaseCase):
    def test_previous_mismatch(self):
        self.assertInvalid(VALID_BLOB, checkpoint=CHECKPOINT + 1)

    def test_generation_not_previous_plus_1(self):
        blob = mutate(VALID_BLOB, 24, struct.pack("<Q", CHECKPOINT + 2))
        self.assertInvalid(blob)

    def test_registry_mismatch(self):
        self.assertInvalid(VALID_BLOB, expected_registry=REGISTRY + 1)

    def test_blob_registry_field_mismatch(self):
        self.assertInvalid(make_blob([ROW_A], registry=REGISTRY + 1))

    def test_previous_max_denied(self):
        blob = make_blob([ROW_A], previous=TEST_U64_MAX, generation=0)
        self.assertInvalid(blob, checkpoint=TEST_U64_MAX)

    def test_checkpoint_max_denied(self):
        self.assertInvalid(VALID_BLOB, checkpoint=TEST_U64_MAX)

    def test_previous_max_minus_1_allowed(self):
        blob = make_blob([ROW_A], previous=TEST_U64_MAX - 1, generation=TEST_U64_MAX)
        cfg = self.parse(blob, checkpoint=TEST_U64_MAX - 1)
        self.assertEqual(cfg.generation, TEST_U64_MAX)


class TestSha256(BaseCase):
    def test_hash_match_hex(self):
        digest = hashlib.sha256(VALID_BLOB).hexdigest()
        cfg = self.parse(VALID_BLOB, expected_sha256=digest)
        self.assertEqual(len(cfg.rows), 1)

    def test_hash_match_uppercase_hex(self):
        digest = hashlib.sha256(VALID_BLOB).hexdigest().upper()
        self.parse(VALID_BLOB, expected_sha256=digest)

    def test_hash_match_raw_bytes(self):
        self.parse(VALID_BLOB, expected_sha256=hashlib.sha256(VALID_BLOB).digest())

    def test_hash_mismatch_wrong_digest(self):
        self.assertInvalid(VALID_BLOB, expected_sha256="0" * 64)

    def test_hash_mismatch_known_other_digest(self):
        # SHA256 of b"" -- definitely not the digest of VALID_BLOB.
        self.assertInvalid(
            VALID_BLOB,
            expected_sha256="e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        )

    def test_hash_mismatch_corrupted_bytes(self):
        corrupted = mutate(VALID_BLOB, 90, b"\x03")
        self.assertInvalid(
            corrupted, expected_sha256=hashlib.sha256(VALID_BLOB).hexdigest()
        )

    def test_hash_checked_before_parsing(self):
        garbage = b"\xff" * 104
        with self.assertRaises(CaveCfgError) as ctx:
            self.parse(garbage, expected_sha256=hashlib.sha256(garbage).hexdigest())
        self.assertNotIn("sha256", str(ctx.exception).lower())

    def test_malformed_expected_hash(self):
        with self.assertRaises(CaveCfgError):
            self.parse(VALID_BLOB, expected_sha256="abcd")
        with self.assertRaises(CaveCfgError):
            self.parse(VALID_BLOB, expected_sha256=b"\x00" * 16)
        with self.assertRaises(CaveCfgError):
            self.parse(VALID_BLOB, expected_sha256=12345)


class TestEncode(BaseCase):
    def test_encode_matches_manual_hex(self):
        cfg = Config(CHECKPOINT, CHECKPOINT + 1, REGISTRY, (Row(**ROW_A),))
        blob = encode(cfg, checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        self.assertEqual(blob, VALID_BLOB)

    def test_roundtrip_three_rows(self):
        rows = (
            Row(1, 0x11, 0x21, 0x31, 7, 0x41, 3, 2, 1, 5, 300),
            Row(2, 0x12, 0x22, 0x31, 7, 0x42, 1, 2, 0, 3, 60),
            Row(3, 0x13, 0x23, 0x33, 1, 0x43, 0xFFFF, 4, 1, 0, 86400),
        )
        cfg = Config(CHECKPOINT, CHECKPOINT + 1, REGISTRY, rows)
        blob = encode(cfg, checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        self.assertEqual(len(blob), 40 + 64 * 3)
        self.assertEqual(blob[:40], build_header(3))
        self.assertEqual(blob[40:104], build_row(**ROW_A))
        back = self.parse(blob)
        self.assertEqual(back, cfg)
        self.assertEqual(
            encode(back, checkpoint=CHECKPOINT, expected_registry=REGISTRY), blob
        )

    def test_roundtrip_sixteen_rows(self):
        rows = tuple(make_row(i) for i in range(16))
        cfg = Config(CHECKPOINT, CHECKPOINT + 1, REGISTRY, rows)
        blob = encode(cfg, checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        self.assertEqual(len(blob), 40 + 64 * 16)
        self.assertEqual(self.parse(blob), cfg)

    def test_encode_rejects_bad_rows(self):
        cases = [
            (),                                                     # count 0
            tuple(make_row(i) for i in range(17)),                  # count 17
            (make_row(0), make_row(1, physical=0x200)),             # duplicate physical
            (make_row(0), make_row(1, binding=0x400)),              # duplicate binding
            (make_row(1), make_row(0)),                             # loop decreasing
            (make_row(0, controller=0),),                           # zero identity
            (make_row(0, kind=0),),                                 # kind low
            (make_row(0, kind=6),),                                 # kind high
            (make_row(0, mode=2),),                                 # mode high
            (make_row(0, phase_mask=8),),                           # phase high
            (make_row(0, ttl=0),),                                  # ttl low
            (make_row(0, ttl=86401),),                              # ttl high
            (make_row(0, kind=3, phase_mask=0),),                   # phase rule
            (make_row(0, kind=4, phase_mask=1),),                   # phase rule
            (make_row(0, profile=0x500, kind=2),                    # shared profile
             make_row(1, profile=0x500, kind=3)),                   # kind mismatch
        ]
        for rows in cases:
            with self.subTest(rows=rows):
                with self.assertRaises(CaveCfgError):
                    encode(Config(CHECKPOINT, CHECKPOINT + 1, REGISTRY, rows),
                           checkpoint=CHECKPOINT, expected_registry=REGISTRY)

    def test_encode_rejects_bad_header(self):
        row = (make_row(0),)
        with self.assertRaises(CaveCfgError):  # previous != checkpoint
            encode(Config(CHECKPOINT + 1, CHECKPOINT + 2, REGISTRY, row),
                   checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        with self.assertRaises(CaveCfgError):  # generation != previous + 1
            encode(Config(CHECKPOINT, CHECKPOINT + 2, REGISTRY, row),
                   checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        with self.assertRaises(CaveCfgError):  # registry mismatch
            encode(Config(CHECKPOINT, CHECKPOINT + 1, REGISTRY + 1, row),
                   checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        with self.assertRaises(CaveCfgError):  # previous max denied
            encode(Config(TEST_U64_MAX, 0, REGISTRY, row),
                   checkpoint=TEST_U64_MAX, expected_registry=REGISTRY)

    def test_encode_rejects_non_config(self):
        with self.assertRaises(CaveCfgError):
            encode(None, checkpoint=CHECKPOINT, expected_registry=REGISTRY)
        with self.assertRaises(CaveCfgError):
            encode(Config(CHECKPOINT, CHECKPOINT + 1, REGISTRY, ("x",)),
                   checkpoint=CHECKPOINT, expected_registry=REGISTRY)


if __name__ == "__main__":
    unittest.main()