# Generic SMA/SunSpec 701 telemetry contract (synthetic research fixture, v1)

## Scope and primary-source pins

This is a **generic synthetic SMA/SunSpec model 701 contract**, not a Sunny
Tripower Hybrid X device-profile claim. It consumes a bounded list of already
decoded integer point values with model-relative offsets. It does not scan,
transport, or decode Modbus wire packets.

Primary sources, retrieved 2026-12-26:

1. Official [`sunspec/models`](https://github.com/sunspec/models/tree/90b4a331dcca1d6eac69c1bead952fddcc5852e0)
   repository at exact commit `90b4a331dcca1d6eac69c1bead952fddcc5852e0`
   (commit date 2026-08-20T15:26:04-07:00), specifically
   [`json/model_701.json`](https://github.com/sunspec/models/blob/90b4a331dcca1d6eac69c1bead952fddcc5852e0/json/model_701.json).
   This is the authoritative pin for model ID/length, ordered points, sizes,
   types, units, scale-factor associations, state symbols and active-power sign.
2. SMA [`ennexOS-SunSpec-Modbus-TI-en-10.pdf`](https://files.sma.de/downloads/ennexOS-SunSpec-Modbus-TI-en-10.pdf),
   Version 1.0, status 2023-07-19, SHA-256
   `9effe93fd8f977c784673758c2a72ca49efba8cdb31783f212810722877a8489`.
   It applies to SMA ennexOS products with SunSpec Modbus, lists model 701 as
   supported, identifies SunSpec Unit ID 126, and explains dynamic model
   discovery through each model's ID and length registers.
3. SMA [`SMAModbus-ennexOS-TI-en-14.pdf`](https://files.sma.de/downloads/SMAModbus-ennexOS-TI-en-14.pdf),
   Version 1.4, status 2026-10-16, SHA-256
   `ad53784a9459c2ba5f11fa6c7cda702c514824f162c8fd6bf8e700544372c8c7`.
   Its validity list includes STPH5/6/8/10/12/15-60 and STPH20/25/30-70, but
   section 1.3 explicitly says it contains **no device registers and no
   firmware version**. It also confirms Unit ID 126 for supported SMA SunSpec
   devices.
4. The official [Sunny Tripower Hybrid X manual's additional-information page](https://manuals.sma.de/STPHxx-60/en-US/16169653003.html)
   links the SMA SunSpec document and refers readers to device-specific
   parameter/register material. No exact STPH firmware-specific register HTML
   was established for this milestone.
5. SunSpec [`Information Model Specification`, document 12041](https://sunspec.org/wp-content/uploads/2019/08/SunSpec-Information-Models-12041.pdf)
   defines decimal scale factors: a signed scale factor shifts the decimal
   point left or right; `sunssf` has range -10…10 and not-implemented sentinel
   `0x8000`. The decoder uses `raw × 10^scale_factor`.

These sources establish a generic fixture schema only. No physical SMA device,
firmware response, absolute register map or household configuration was used.

## Exact model, firmware and address boundary

- Information model ID is exactly **701**; the pinned JSON requires `ID=701`
  and `L=153` (153 registers following the two-register model header).
- SMA SunSpec Unit ID is exactly **126** in this fixture. This is addressing
  metadata, not a network connection or a claim about another Unit ID.
- Offsets below are **zero-based, model-relative offsets**, mechanically
  derived from the pinned JSON's ordered `points` and their `size` fields.
  They are not absolute Modbus addresses and are not presented as an STPH map.
- No absolute model base address is included. SMA describes locating supported
  models dynamically by ID/length; this pure fixture slice implements no scan.
- No firmware field or firmware range is accepted. The available generic SMA
  documents do not establish an STPH firmware-to-register-map relationship.
- No STPH product model is asserted. In particular, this fixture does not claim
  that every STPH variant exposes every optional model 701 point.

## Supported points, signed values, scales and units

Only the following allowlisted points are accepted. Unknown points—including
control or battery-command names—reject the fixture rather than being copied.

| Point | Relative offset | Pinned type | Normalized output | Scale point / offset | Unit and semantics |
|---|---:|---|---|---|---|
| `ID` | 0 | uint16 | `model_id` | none | required constant 701 |
| `L` | 1 | uint16 | `model_length` | none | required constant 153 |
| `St` | 3 | enum16 | `operating_state` | none | pinned symbols 0=`off`, 1=`on`; other codes unknown |
| `W` | 10 | int16 | `active_power` | `W_SF` / 116 | W; positive generation, negative absorption |
| `A` | 14 | int16 | `ac_current` | `A_SF` / 113 | A; no additional direction inference |
| `Hz` | 17 | uint32 | `frequency` | `Hz_SF` / 115 | Hz |
| `TotWhInj` | 19 | uint64 | `energy_injected` | `TotWh_SF` / 120 | Wh, injected energy |
| `TotWhAbs` | 23 | uint64 | `energy_absorbed` | `TotWh_SF` / 120 | Wh, absorbed energy |

`W`, `A`, `Hz`, `TotWhInj` and `TotWhAbs` are optional selective points. If a
measurement or its required scale factor is absent, its observation is
`missing`. Available numeric observations expose the normalized value, unit,
raw integer, scale factor, value offset and scale offset. **Both `value` and
`raw` are canonical decimal text**, not JSON binary floating-point numbers;
`scale_factor`, offsets and other small metadata remain integers. Canonical
text uses no exponent, leading plus, redundant leading zeroes or fractional
trailing zeroes, and normalizes negative zero to `"0"`.

Decimal scaling is exact for every admitted raw integer and scale, including
negative scales and all cumulative uint64 values below the sentinel. For
example, consecutive raw counters `9007199254740992` and `9007199254740993`
at scale -1 become distinct strings `"900719925474099.2"` and
`"900719925474099.3"`; raw `18446744073709551614` at scale -1 becomes
`"1844674407370955161.4"`. No binary float or approximate display-only value
is constructed, so JSON serialization cannot alias counters above 2^53.
No battery state, charge, discharge or control value is derived from signed
active power.

The fixture carries decoded integer point values, not 16-bit wire words. This
slice therefore makes no byte-order, word-order, function-code or block-read
claim. Multi-register values remain within their pinned integer ranges.

## Quality, freshness and malformed data

Every observation has `quality`, `value` and its static relative `offset`.
Numeric observations also carry `unit` and `scale_offset`.

- `available`: fresh value and scale, with a recognized state symbol where applicable.
- `missing`: the selective fixture omitted the point or required scale factor.
- `unavailable`: a documented not-implemented sentinel was supplied.
- `unknown`: `St` contains a non-sentinel code outside the pinned 0/1 symbols.
- `stale`: the snapshot is outside its strict TTL; raw values, scale factors,
  state codes and normalized values are suppressed, while offsets/units remain.

Not-implemented sentinels are `int16=-32768`, `enum16=65535`,
`uint32=2^32-1`, `uint64=2^64-1`, and `sunssf=-32768`. They never become zero.
Malformed supported values reject the entire fixture even when stale.

Freshness is `as_of_s - captured_s < ttl_s`, using one synthetic clock.
Capture after as-of, nonpositive TTL, future values and values above 2^63−1
are rejected. A static fixture is not live telemetry or continuously fresh.

## Bounded admission and deliberate omissions

`load_sma_snapshot` performs one binary read of at most 64 KiB + 1 before
strict UTF-8/JSON decoding. It then reuses Cave's `_check_nesting` admission
scanner, rejecting more than 64 JSON container levels before decoding while
ignoring braces/brackets inside strings (including escapes). It rejects
oversize input, duplicate JSON keys, nonfinite constants and non-UTF-8 input.
The envelope has exact keys, a generic 1–63 character device alias, Unit ID
126, and at most twelve points. Each point has exactly `name`, `offset`,
`value`; names/offsets are unique and must match the allowlist. Raw integer
ranges and scale-factor bounds are enforced. Output order is deterministic
and errors contain no raw fixture values.

All other model 701 points are unsupported here, including VA, Var, PF,
voltage, alarms, per-phase values, temperatures and manufacturer alarm text.
Models 702–714, DC/storage telemetry, absolute model discovery, firmware
identity and all SMA-native Modbus registers are omitted. No battery command,
Modbus write, read/write function, network transport, MCP tool, planner edge,
actual household config or production access is included.

Tests demonstrate only synthetic Python reference behavior. They are not
hardware conformance, firmware verification, native Rattle proof or approval
for a live SMA connection.
