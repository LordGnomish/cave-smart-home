# Zehnder ComfoAirQ/Flex CO2 decoded-value contract (synthetic, v1)

## Scope and authoritative current evidence

This is a **read-only, structured-value reference** for one synthetic Zehnder
ComfoAirQ/Flex observation through ComfoConnect PRO. It is not a Modbus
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

   | Device family | Table | Address | Field | Unit | Access | Data type |
   |---|---|---|---|---|---|---|
   | ComfoAirQ/Flex | input registers | 0x0012 | CO2 sensor zone 1 | ppm | R | ushort |

   The following page states that input registers are **16 bits, read-only**
   and that function code 4 is `ReadInputRegister`. The selected value is
   therefore decoded as an unsigned 16-bit integer without scaling.

An older official Zehnder Latvia
[`ComfoConnect-PRO-Installer-manual.pdf`](https://zehnder.lv/wp-content/uploads/2024/12/ComfoConnect-PRO-Installer-manual.pdf),
footer `Zehnder Installer Manual_REV00-09-2024`, SHA-256
`3a5dcb487ec11a3f7ded66cc58db042a1f615ec9d2440e4def3e365cde000b6f`,
contains the same embedded interface revision 137 and field row. It is only
corroboration; the newer Zehnder America document is the pinned source.
Third-party register maps and reverse-engineered integrations are not used.

## Deliberate transport and firmware HOLD

The source is sufficient for this one already-decoded field, not for a live
integration claim. This contract does not implement TCP/RTU connections,
MBAP/PDU framing, raw register reads, discovery, polling, retries or exception
handling. It does not infer a firmware compatibility matrix, sensor presence,
trustworthy freshness or support for individual ComfoAir Q model numbers from
the family-level table. Those capabilities remain on HOLD pending separate
authoritative evidence, review and explicit authorization.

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

Required field metadata is `gateway="ComfoConnect PRO"`,
`device_family="ComfoAirQ/Flex"`, `table="input registers"`, integer
`address=0x0012`, `name="CO2 sensor zone 1"`, `access="R"`, `type="ushort"`
and `unit="ppm"`. Types are exact, so a float, string or boolean address is
not accepted through equality coercion. Other metadata is `unsupported`,
never silently remapped. Unknown envelope keys, missing metadata, extra field
keys, wrong timestamp types and invalid time ordering reject the snapshot.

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

## Integration boundary

The implementation is standard-library Python only, deterministic and does
not mutate its input. It has no network, discovery, retry, polling,
credentials, MCP tool, planner edge, actuation or writes. Package registration
only makes the independent module importable; it does not add a runtime
integration.

Tests use fictional structured values and establish only this synthetic
contract. They are not native Rattle proof, official Zehnder certification,
hardware validation, firmware verification or permission for live device
access. Public hosted CI remains unchanged.
