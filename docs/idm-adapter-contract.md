# IDM Navigator 4122 decoded-value contract (synthetic, v1)

## Scope and authoritative evidence

This is a **read-only, structured-value reference** for one synthetic IDM
Navigator heat-pump observation. It is not a Modbus transport, binary packet
decoder, device profile, firmware claim, control interface or live telemetry
connection. No household configuration or device was accessed.

Primary sources retrieved 2026-12-26:

1. IDM Energiesysteme [`tu_en_812584_myiDMenergy-Navigator-2.0-1.pdf`](https://www.idm-energie.at/wp-content/uploads/2021/04/tu_en_812584_myiDMenergy-Navigator-2.0-1.pdf),
   footer **`812584_Rev.11`**, PDF metadata creation/modification date
   2024-07-16, SHA-256
   `5d953fb2a41d4dff0df875c8a541e9bc984d9c80dc2d702c843dab7bb40cb757`.
   Its Modbus TCP table identifies exactly:

   | Address | Vendor type | Access | Vendor description | Unit |
   |---|---|---|---|---|
   | 4122 | FLOAT | RO | Current power consumption heat pump | kW |

2. IDM Energiesysteme [`iDM-Schnittstelle-GLT.pdf`](https://www.idm-energie.at/wp-content/uploads/2021/04/iDM-Schnittstelle-GLT.pdf),
   retrieved under that exact filename with no revision marker asserted,
   SHA-256 `86e04c8c93439bdd30ede67b22246416717061086388387cb303b4a00c4424f1`.
   Section 2.2.5 identifies address 4122 as **Input Register**, read-only,
   for the same heat-pump power-consumption value.

These two sources establish the selected address, type, access, register
class and exact unit. They do not establish a general Navigator register map.

## Deliberate binary and firmware HOLD

The accessible authoritative text does not specify the 32-bit binary/word
encoding, byte order, a scaling operation, a freshness protocol or a
firmware compatibility matrix for this adapter. Third-party integrations and
inaccessible mirrors are not used as substitutes. Consequently this contract
accepts only an **already decoded** integer or decimal-text value. It does
not accept Modbus packets, raw words, hexadecimal input, IP addresses, unit
IDs or firmware labels, and it never guesses them.

A future binary decoder remains on HOLD until authoritative exact encoding
and support documents are available and independently reviewed. No negative,
zero or oversized number is interpreted as a vendor sentinel because the
selected sources define none. No physical minimum, maximum, sign convention,
accuracy, precision or measurement uncertainty is invented.

## Synthetic envelope

The accepted object has exactly these keys:

- `schema_version`: integer 1;
- `synthetic`: boolean `true`;
- `captured_s`, `as_of_s`: nonnegative integer timestamps no greater than
  2^63−1, with `captured_s <= as_of_s`;
- `ttl_s`: positive integer TTL no greater than 2^63−1;
- `field`: either `None` for a missing field or an object containing
  `address`, `type`, `access`, `unit` and optionally `value`.

The field metadata must be exactly integer `address=4122`, `type="FLOAT"`,
`access="RO"`, and `unit="kW"`. In particular, a float, string or boolean
address is not accepted through equality coercion. Other metadata is
`unsupported`, never silently remapped. Unknown envelope keys, missing
metadata, wrong timestamp types and invalid time ordering reject the entire
snapshot.

Freshness is the synthetic rule `as_of_s - captured_s < ttl_s`; it is not an
IDM contract and does not prove that a real observation is current.

## Exact value representation and qualities

`value` may be an exact Python integer (booleans excluded) or a decimal
string of at most 64 characters including any minus sign. Integer input has
the same representation bound: positive integers have at most 64 digits and
negative integers at most 63. Oversized integers are invalid and are rejected
by integer comparison before decimal conversion, independently of Python's
integer-string conversion limit. Binary floats are unsupported. The accepted
text grammar is `-?(0|[1-9][0-9]*)(\.[0-9]+)?`, without exponent notation,
leading zeroes, whitespace, comma separators or a decimal point without
fractional digits. Exponent and NaN/infinity forms are unsupported; other
malformed numeric strings are invalid. This is a representation bound, not a
physical measurement bound.

Output uses canonical decimal text: fractional trailing zeroes are removed,
integral fractions are removed, and negative zero becomes `"0"`. No binary
floating point is used. Large integers and long decimal fractions therefore
remain distinct without a 2^53 boundary.

The single observation always identifies address 4122, `FLOAT`, `RO` and kW.
Its `quality` is:

- `available`: fresh valid input, with canonical decimal text in `value`;
- `missing`: the field or its value is absent, with `value: null`;
- `invalid`: malformed numeric text or an overlength representation;
- `unsupported`: metadata or numeric representation outside this contract;
- `stale`: otherwise valid input outside the TTL, with `value: null`.

Missing, invalid, unsupported and stale observations never become zero.
Malformed numeric values retain `invalid` even when stale rather than being
hidden by freshness. No other heat-pump state is inferred from power.

## Bounded admission and read-only MCP projection

`load_idm_snapshot` and the config loader reuse the same bounded JSON file
admission helper, parameterized to retain this adapter's 512 KiB limit. Only
regular files are accepted, using non-blocking open so a FIFO or other
non-regular input fails before any read. A regular file receives one binary
read of at most 512 KiB + 1; actual bytes, not metadata, enforce the limit.
A linear pre-decode scan rejects more than 64 JSON container levels before
UTF-8 or JSON parsing. Oversize, deeply nested, malformed, non-UTF-8,
duplicate-key and nonfinite inputs are rejected with data-free startup errors;
raw fixture/config content is not echoed. Config-loader and other adapter
behavior is unchanged.

The optional `--idm-snapshot` stdio flag adds only the no-argument, read-only
`idm_observations` tool. Without the flag that tool is unavailable. Its small
uniform projection contains only schema/source/revision, synthetic timestamps,
and one observation with fixed address/type/access/unit, `quality` and `value`.
Projection quality is:

- `fresh`: the decoder's fresh `available` value, preserving canonical decimal
  text and exact kW;
- `stale`: expired input, with `value: null`;
- `unavailable`: decoder `missing` or `invalid`, with `value: null`;
- `unsupported`: unsupported source metadata or representation, with
  `value: null`.

Malformed envelopes reject startup. Non-fresh input never exposes a value or
inferred heat-pump state. There is no raw field/config projection, planner
edge, action tool, network, discovery, retry, polling, credentials, actuation
or writes. The public fixture is independent of the external planner config;
private deployment configuration remains external and unchanged.

Tests use fictional structured values and establish only this synthetic
contract and read-only MCP projection. They are not native Rattle proof,
official IDM certification, hardware validation, or permission for live device
access. Public hosted CI remains unchanged.
