# go-e local API v2 adapter contract (research fixture, v1)

## Primary-source evidence and exact pin

This contract uses the official
[`goecharger/go-eCharger-API-v2`](https://github.com/goecharger/go-eCharger-API-v2/tree/1dc23f3039458d1e782b8a5460853c29828a7cf3)
repository at commit `1dc23f3039458d1e782b8a5460853c29828a7cf3`,
committed 2026-12-15T12:08:26+01:00 and retrieved 2026-12-26. The relevant
files at that revision are:

- [`introduction-en.md`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/introduction-en.md):
  describes the API for go-eCharger Home+ with WiFi.
- [`http-en.md`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/http-en.md):
  documents local `GET /api/status` and selective response filters. This
  prototype implements neither HTTP transport nor the documented write API.
- Firmware key tables:
  [`59.4`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/API_KEYS_FIRMWARE/apikeys_Firmware_59.4_sorted.md),
  [`60.2`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/API_KEYS_FIRMWARE/apikeys_Firmware_60.2_sortet.md),
  [`60.3`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/API_KEYS_FIRMWARE/apikeys_Firmware_60.3_sortet.md),
  [`60.4`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/API_KEYS_FIRMWARE/apikeys_Firmware_60.4_sorted.md).
- [`API_KEYS_FIRMWARE/apikeys-en.md`](https://github.com/goecharger/go-eCharger-API-v2/blob/1dc23f3039458d1e782b8a5460853c29828a7cf3/API_KEYS_FIRMWARE/apikeys-en.md)
  is used only to identify documentation conflicts, not to broaden the
  firmware-specific contract.

These sources establish a limited synthetic schema, not payload conformance
with a physical charger. No real device, firmware response or household
configuration was accessed.

## Supported model and firmware boundary

The fixture envelope must declare exactly `model: "go-eCharger Home+"` and
`response.fwv` must be exactly one of `59.4`, `60.2`, `60.3` or `60.4`.
These are discrete documented table versions, not an asserted range or a
claim that every intermediate/later firmware is compatible. The decoder
rejects other firmware strings rather than selecting the nearest table.

The pinned local-HTTP material does not provide a model-generation matrix
for V3, V4/Gemini or V5/Gemini 2.0. The repository's OCPP model table is not
evidence that those generations expose the same local API v2 payload.
Consequently this contract makes no V3/V4/V5 or Gemini compatibility claim.
The free-form `typ` key is not mapped to a model.

`var` is required and supports only the documented variants: `11` normalizes
to 11 kW / 16 A and `22` to 22 kW / 32 A. This is variant metadata, not a
measurement of current power.

## Input, field and unit contract

The versioned envelope contains exactly `schema_version` (1), `synthetic`
(true), a generic lowercase `charger` alias (1–63 characters), `model`,
`captured_s`, `as_of_s`, `ttl_s`, and a raw selective `response` object. It
contains no IP address, serial number, friendly name, account, token or
credentials. Synthetic timestamps use one caller-supplied clock, are
nonnegative and at most 2^63−1; capture must not be later than as-of and TTL
must be positive.

The decoder supports only the following fields for the stated firmwares.
Missing observations are represented explicitly rather than failing a valid
selective response; `fwv` and `var` remain required identity fields.

| Raw key | Normalized observation | Firmware | Value and explicit unit |
|---|---|---|---|
| `eto` | `total_energy` | all four | non-null uint64, Wh |
| `wh` | `since_connection_energy` | all four | non-null finite nonnegative double, Wh |
| `pgrid` | `grid_power` | all four | nullable finite signed float, W |
| `ppv` | `pv_power` | all four | nullable finite signed float, W |
| `pakku` | `battery_power` | all four | nullable finite signed float, W |
| `acu` | `allowed_charge_current` | all four | nullable nonnegative int32, A |
| `cbl` | `cable_current_limit` | 59.4, 60.2 only | nullable nonnegative int32, A |
| `alw` | `charge_permission` | all four | non-null boolean; reported permission, not charging state |
| `adi` | `adapter_16a_used` | all four | non-null boolean |
| `fhz` | `grid_frequency` | all four | nullable finite nonnegative float, Hz; documented zero means unknown |
| `car` | `charger_reported_car_state` | all four | nullable uint8 charger-reported code, unitless |

For `car`, codes 0–5 retain the documented labels `unknown_or_error`, `idle`,
`charging`, `wait_car`, `complete` and `error`. Firmware 60.4 additionally
documents code 6 as `initializing`. A code outside the selected table is
`quality: "unknown"`, not a guessed label. The raw code is retained for known
and unknown enum values. `car: null` is unavailable. No state is inferred
from power, current, energy, permission or adapter values, and no vehicle
state is synthesized when `car` is missing.

Every observation has `quality` and `value`; numeric observations also have
`unit`. Quality is:

- `available`: a fresh, present, recognized value;
- `missing`: the selected response omitted a supported observation;
- `unavailable`: a documented optional value is null;
- `unknown`: an enum code is outside its firmware table or `fhz` is zero;
- `stale`: the snapshot is outside its freshness window; value and enum code
  are suppressed even if the raw field was present.

Malformed supported values reject the entire snapshot, including when stale.
Unknown response keys are ignored and never copied to output. A `cbl` key on
60.3/60.4 is unsupported and ignored because those firmware tables omit it.

Freshness uses the strict boundary `as_of_s - captured_s < ttl_s`. A static
fixture is not live or continuously fresh. Device `utc`/`rbt` values are not
used as trusted freshness evidence.

## Official documentation gaps and deliberate omissions

- `nrg` is documented as an array ordered as U, I, P and pf groups, but the
  pinned local API v2 key rows do not explicitly state the array element
  units. Charger voltage, phase current, phase/total power and power factor
  are therefore **not decoded**. Modbus units are not assumed to apply to
  this local JSON array.
- The generic `err` enum conflicts with all four firmware-specific tables;
  for example, generic `FiUnknown=11` and `StatusLockStuckOpen=15` differ
  from firmware-table values 14 and 12. Error codes are therefore **not
  normalized** rather than risking a false charger diagnosis.
- Free-form `typ`, device time fields and all configuration/control keys are
  outside this observation contract.

These omissions are source limitations, not claims that a charger lacks the
corresponding measurements.

## Bounded admission and integration

`load_goe_snapshot` performs one binary read of at most 512 KiB + 1 before
UTF-8 or JSON decoding. It rejects oversize input, non-UTF-8 input, duplicate
JSON keys and nonfinite JSON constants. The response has at most 128 keys;
all supported numeric values are finite and type/range checked. Output order
is deterministic and errors contain no raw response values.

With `--goe-snapshot`, the stdio reference adds only the no-argument,
read-only `goe_observations` tool. Without the flag that tool is unavailable.
There is no socket, HTTP/MQTT client, discovery, authentication, retry,
polling, `/api/set`, command tool, planner edge or device writer. The public
fixture is independent of the external planner config; private deployment
configuration remains external and unchanged.

Python tests establish only this synthetic reference behavior. They are not
native Rattle proof, official schema certification, hardware validation or
authorization for a live read-only connection. Any future transport requires
separate approval, exact target model/firmware verification, bounded network
timeouts, least-privilege access and isolated contract replay.
