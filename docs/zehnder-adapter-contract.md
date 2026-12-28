# Zehnder ComfoAirQ/Flex CO2 decoded-value contract (synthetic, v1)

## Scope and authoritative current evidence

This is a **read-only, structured-value reference** for synthetic Zehnder
ComfoAirQ/Flex CO2, optional filter-maintenance, optional temperature and
opt-in room-humidity observations through ComfoConnect PRO. It is not a Modbus
transport, raw-frame decoder, device profile, firmware compatibility claim,
control interface or live telemetry connection. No household configuration,
credentials or device was accessed.

Primary current source retrieved 2026-12-26:

1. Zehnder America's official
   [`ComfoConnect PRO Installer Manual` resource](https://zehnderamerica.com/resources/comfoconnect-pro-installer-manual/)
   links the exact PDF
   [`ComfoConnectPro-Installer-Manual.pdf`](https://zehnderamerica.com/wp-content/uploads/2026/02/ComfoConnectPro-Installer-Manual.pdf).
   The resource metadata was modified 2026-02-25; the 29-page PDF has creation
   metadata 2025-10-02, footer **`Zehnder Installer Manual_REV00-08-2025`**,
   and SHA-256
   `35f013494c545e124006069752caa877a9717d6026748b050db020a086955bf9`.
   Section 7 identifies **ComfoConnect PRO**, product number **30006323**.
   Section 9 documents local **Modbus TCP** and **Modbus RTU** protocol
   options. Embedded document `ComfoConnectPro_Modbus_Installation`,
   **Document Revision: 137**, section 9.3 / printed page 22, identifies:

   | Device family | Table | Address | Field | Unit | Access | Data type | Note |
   |---|---|---|---|---|---|---|---|
   | ComfoAirQ/Flex | input registers | 0x0012 | CO2 sensor zone 1 | ppm | R | ushort | — |
   | ComfoAirQ/Flex | input registers | 0x000B | Outdoor temperature | °C*10 | R | short | — |
   | ComfoAirQ/Flex | input registers | 0x000C | Supply temperature | °C*10 | R | short | — |
   | ComfoAirQ/Flex | input registers | 0x000D | Room humidity | % | R | byte | — |
   | ComfoAirQ/Flex | input registers | 0x001A | Filter days remaining | days | R | ushort | warning |
   | ComfoAirQ/Flex | discrete inputs | 0x0004 | Filter dirty | — | R | bool | alarm |

   The following page states that input registers are **16 bits, read-only**,
   discrete inputs are **1 bit, read-only**, function code 4 is
   `ReadInputRegister`, and function code 2 is `ReadDiscreteInputs`. Register
   values are decoded according to their documented `ushort`, `short` or
   `byte` types, and
   the discrete value is decoded as a boolean. Temperature `°C*10` is retained
   as signed integer tenths with explicit scale `0.1°C`, never a float. No wire
   decoding is implemented by this reference.

An older official Zehnder Latvia
[`ComfoConnect-PRO-Installer-manual.pdf`](https://zehnder.lv/wp-content/uploads/2024/12/ComfoConnect-PRO-Installer-manual.pdf),
footer `Zehnder Installer Manual_REV00-09-2024`, SHA-256
`3a5dcb487ec11a3f7ded66cc58db042a1f615ec9d2440e4def3e365cde000b6f`,
contains the same embedded interface revision 137 and CO2 field row. It is only
corroboration; the newer Zehnder America document is the pinned source.
Third-party register maps and reverse-engineered integrations are not used.

## Deliberate transport and firmware HOLD

The source is sufficient for these already-decoded fields, not for a live
integration claim. This contract does not implement TCP/RTU connections,
MBAP/PDU framing, raw register reads, discovery, polling, retries or exception
handling. It does not infer a firmware compatibility matrix, sensor presence,
trustworthy freshness or support for individual ComfoAir Q model numbers from
the family-level table. Filter values do not establish sensor presence,
measured dirt, a replacement interval or a reset/expiry policy. Temperature
values do not establish sensor presence, airflow or heat-recovery efficiency.
Room humidity does not establish sensor presence, room identity, condensation,
dewpoint, comfort or ventilation demand.
Those capabilities remain on HOLD pending separate authoritative evidence, review
and explicit authorization.

All coils, holding registers, write function codes and control behavior are
outside this adapter. No ventilation preset, boost, away, reset, temperature
profile or other actuation is represented. No credentials or configuration
workflow is included.

## Synthetic envelope

The accepted object has exactly these keys:

- `schema_version`: integer 1;
- `synthetic`: boolean `true`;
- `captured_s`, `as_of_s`: nonnegative integer timestamps no greater than
  2^63−1, with `captured_s <= as_of_s`;
- `ttl_s`: positive integer TTL no greater than 2^63−1;
- `field`: either `None` for a missing field or an object containing the exact
  metadata below and optionally `value`.
- Optional `filter_days_remaining`, `filter_dirty`, `outdoor_temperature` and
  `supply_temperature`: each may be absent or `None`, or an object containing
  its exact metadata below and optionally `value`. Absence and `None` produce
  an explicit missing observation.
- Optional opt-in `room_humidity`: if absent, it is omitted from both
  decoded and projected output (legacy v1 shape is unchanged). If explicitly
  `None` or given exact metadata without `value`, it is a missing
  observation; otherwise it is decoded as specified below.

Required CO2 field metadata is `gateway="ComfoConnect PRO"`,
`device_family="ComfoAirQ/Flex"`, `table="input registers"`, integer
`address=0x0012`, `name="CO2 sensor zone 1"`, `access="R"`, `type="ushort"`
and `unit="ppm"`. Types are exact, so a float, string or boolean address is
not accepted through equality coercion. Other metadata is `unsupported`,
never silently remapped. Unknown envelope keys, missing metadata, extra field
keys, wrong timestamp types and invalid time ordering reject the snapshot.

`filter_days_remaining` requires the same gateway/family/access plus
`table="input registers"`, integer `address=0x001A`,
`name="Filter days remaining"`, `type="ushort"`, `unit="days"` and
`note="warning"`. `filter_dirty` requires `table="discrete inputs"`, integer
`address=0x0004`, `name="Filter dirty"`, `type="bool"`, `unit=null` and
`note="alarm"`. These are distinct rows: the remaining-days value is not a
flag, and the discrete flag is not a day count or measured dirt.

`outdoor_temperature` requires `table="input registers"`, integer
`address=0x000B`, `name="Outdoor temperature"`, `type="short"`, `unit="°C*10"`
and `scale="0.1°C"`. `supply_temperature` requires the same except integer
`address=0x000C` and `name="Supply temperature"`. Both retain
`access="R"` and the common gateway/family. Address, type, unit or scale
mismatches are `unsupported`, never silently remapped.

`room_humidity` requires the common gateway/family/access plus
`table="input registers"`, integer `address=0x000D`,
`name="Room humidity"`, `type="byte"` and `unit="%"`. No scale field
or alternate register is accepted.

Freshness is the synthetic rule `as_of_s - captured_s < ttl_s`; it is not a
Zehnder protocol and does not prove that a real observation is current.

## Exact value representation and qualities

`value` must be an exact Python integer from **0 through 65535**, inclusive;
booleans are excluded. This is the representation bound of the documented
16-bit `ushort`, not an asserted physical CO2 range. Negative and larger
integers are `invalid`; floats, strings, null and containers are
`unsupported`. Arbitrarily large integers are rejected by integer comparison
without decimal conversion.

Zero and 65535 are preserved as ordinary representable values. The manual
defines no unavailable/invalid sentinel for this field, so none is invented.
The output value remains an integer in exact **ppm**, with no scaling, float
conversion, averaging or interpolation.

The observation always identifies the selected gateway, family, table,
address, field, access, type and unit. Its `quality` is:

- `available`: fresh in-bound integer, with its exact value;
- `missing`: the field or its value is absent, with `value: null`;
- `invalid`: an integer outside the unsigned 16-bit representation;
- `unsupported`: metadata or value representation outside this contract;
- `stale`: otherwise valid input outside the TTL, with `value: null`.

Missing, invalid, unsupported and stale observations never become zero.
Invalid values retain `invalid` even when stale. No air-quality, occupancy,
health, ventilation-demand or control decision is inferred from the value.

Filter remaining days use the same exact integer and unsigned 16-bit
representation bounds as the documented `ushort`, but in exact **days**. Zero
and 65535 remain ordinary representable values; neither an expiry nor a
sentinel is inferred. The filter flag accepts only exact booleans `true` and
`false`; integers 0/1, floats, strings, null and containers are `unsupported`.
Both fields use the same `available`/`missing`/`invalid`/`unsupported`/`stale`
decoder qualities as applicable, with null values for every non-available or
stale result. A zero day count never forces the flag, and either flag value
may coexist with any representable day count. No threshold, warning policy,
remaining-lifetime calculation, sensor presence, measured dirt, reset or
maintenance action is inferred.

Temperature values are exact Python integers from **−32768 through 32767**,
the representation bounds of the documented signed 16-bit `short`, not an
asserted physical temperature range. The projected integer is the register
value in signed tenths, with `unit="°C*10"` and `scale="0.1°C"`; for example,
`-155` represents −15.5°C and `0` represents 0.0°C. No float conversion,
rounding or canonicalization through binary floating point occurs. Negative,
zero and boundary values are preserved. Out-of-range integers are `invalid`;
floats, booleans, strings, null and containers are `unsupported`. No sentinel,
sensor presence, airflow, heat-recovery efficiency or control decision is
inferred. Both temperature observations use the same optional absence, quality
and stale/null rules as the other fields.

Room humidity accepts exact integers from **0 through 100**, inclusive, in
percent, matching the existing native synthetic representation guard. This
is not a manufacturer-defined physical sensor range or sentinel policy.
Zero and 100 remain valid representable fixture values; integers outside
this interval are `invalid`; floats, booleans, strings, null values and
containers are `unsupported`. A valid expired value is `stale`, with
`value: null`; no unavailable value becomes zero. It is not a room identity
claim, a measured dewpoint or a ventilation decision.

## Bounded admission and read-only MCP projection

`load_zehnder_snapshot` reuses the config loader's bounded JSON admission with
an independent 512 KiB parameter. Only regular files are accepted, using
non-blocking open so FIFO/nonregular input fails before any read. One binary
read enforces actual bytes, and the existing linear scan rejects more than 64
JSON container levels before UTF-8 or JSON parsing. Oversize, deeply nested,
malformed, non-UTF-8, duplicate-key and nonfinite inputs fail with data-free
startup errors; raw fixture/config content is not echoed.

The optional `--zehnder-snapshot` stdio flag adds only the no-argument,
read-only `zehnder_observations` tool. Without the flag it is unavailable. The
projection contains schema/source/revisions, synthetic timestamps, the CO2
observation, filter observations, and the `outdoor_temperature` and
`supply_temperature` observations. When the input explicitly contains
`room_humidity`, the projection also contains that observation; otherwise
it preserves the exact legacy v1 shape. Each has fixed
gateway/family/table/address/name/access/type/unit plus `quality` and `value`;
filter observations retain their documented `note`, and temperature
observations retain explicit `scale`. Quality
is `fresh` for a fresh available value, `stale` for expired input,
`unavailable` for missing/invalid input, and `unsupported` for unsupported
metadata or representations. Every non-fresh quality has `value: null` and
fixed supported metadata rather than raw input. Legacy optional field absence is
therefore explicit and never becomes zero or false. The opt-in humidity field
alone is omitted when absent; explicit null remains unavailable.

Malformed envelopes reject startup. No air-quality, occupancy, health,
ventilation-demand, filter expiry, dirt measurement, airflow, heat-recovery
efficiency or control state is inferred. There is no raw field/config
projection, filter reset, planner edge,
action tool, network, discovery, retry, polling,
credentials, actuation or writes. Snapshot as-of/TTL semantics are simulation
only, not real-time freshness. The public fixture is independent of the
external planner config; private deployment configuration remains external
and unchanged.

Tests use fictional structured values and establish only this synthetic
contract and read-only MCP projection. They are not native Rattle proof,
official Zehnder certification, hardware validation, firmware verification or
permission for live device access. Public hosted CI remains unchanged.
