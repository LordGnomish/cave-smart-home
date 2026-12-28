"""Generic synthetic SMA/SunSpec 701 decoder contract tests."""
import copy
import json
from pathlib import Path
import tempfile
import unittest

from reconcile import MAX_NESTING
from sma_reference import (
    MAX_FIXTURE_BYTES,
    MAX_POINTS,
    decode_snapshot,
    load_sma_snapshot,
)

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples/sma-sunspec-701.synthetic.json"


class SmaDecoder(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads(FIXTURE.read_text())

    def point(self, name, snapshot=None):
        source = snapshot if snapshot is not None else self.raw
        return next(p for p in source["points"] if p["name"] == name)

    def set_value(self, name, value):
        self.point(name)["value"] = value

    def observation(self, name, snapshot=None):
        return decode_snapshot(snapshot if snapshot is not None else self.raw)["observations"][name]

    def reject(self, snapshot):
        with self.assertRaises(ValueError):
            decode_snapshot(snapshot)

    def test_clock_boundary_matrix(self):
        maximum = 2**63 - 1
        values = (False, True, None, "1", 1.0, -1, 0, 1, 2, maximum - 1, maximum, maximum + 1)
        for captured in values:
            for as_of in values:
                for ttl in values:
                    with self.subTest(captured=captured, as_of=as_of, ttl=ttl):
                        raw = copy.deepcopy(self.raw)
                        raw.update(captured_s=captured, as_of_s=as_of, ttl_s=ttl)
                        valid = (all(type(v) is int and 0 <= v <= maximum
                                     for v in (captured, as_of, ttl))
                                 and ttl > 0 and captured <= as_of)
                        if not valid:
                            with self.assertRaisesRegex(ValueError, "^invalid SMA SunSpec snapshot$"):
                                decode_snapshot(raw)
                            continue
                        decoded = decode_snapshot(raw)
                        fresh = as_of - captured < ttl
                        self.assertIs(decoded["fresh"], fresh)
                        if not fresh:
                            self.assertTrue(all(o["quality"] == "stale" and o["value"] is None
                                                for o in decoded["observations"].values()))

    def test_exact_offsets_scales_signed_units_and_normalization(self):
        decoded = decode_snapshot(self.raw)
        self.assertEqual(decoded["source"], "sma-sunspec-701-generic-simulation")
        self.assertEqual(decoded["unit_id"], 126)
        self.assertEqual(decoded["model_id"], 701)
        self.assertEqual(decoded["model_length"], 153)
        self.assertNotIn("firmware", decoded)
        self.assertEqual(decoded["observations"]["operating_state"],
                         {"quality": "available", "value": "on", "code": 1, "offset": 3})
        expected = {
            "active_power": ("-125", "W", "-1250", -1, 10, 116),
            "ac_current": ("5.5", "A", "550", -2, 14, 113),
            "frequency": ("50", "Hz", "50000", -3, 17, 115),
            "energy_injected": ("123456", "Wh", "123456", 0, 19, 120),
            "energy_absorbed": ("4567", "Wh", "4567", 0, 23, 120),
        }
        for name, (value, unit, raw, sf, offset, sf_offset) in expected.items():
            with self.subTest(name=name):
                self.assertEqual(self.observation(name), {
                    "quality": "available", "value": value, "unit": unit,
                    "raw": raw, "scale_factor": sf, "offset": offset,
                    "scale_offset": sf_offset,
                })
        self.set_value("W", 2500)
        self.assertEqual(self.observation("active_power")["value"], "250")

    def test_uint64_decimal_text_is_exact_above_2_53_and_near_max(self):
        self.set_value("TotWh_SF", -1)
        cases = (
            (2**53, "900719925474099.2"),
            (2**53 + 1, "900719925474099.3"),
            (2**64 - 2, "1844674407370955161.4"),
            (2**64 - 3, "1844674407370955161.3"),
        )
        seen = []
        for raw, expected in cases:
            self.set_value("TotWhInj", raw)
            observation = self.observation("energy_injected")
            with self.subTest(raw=raw):
                self.assertEqual(observation["value"], expected)
                self.assertEqual(observation["raw"], str(raw))
                self.assertIs(type(observation["value"]), str)
                self.assertIs(type(observation["raw"]), str)
                round_tripped = json.loads(json.dumps(observation))
                self.assertEqual(round_tripped, observation)
                seen.append(observation["value"])
        self.assertEqual(len(set(seen)), len(cases))

        self.set_value("TotWhInj", 2**64 - 2)
        self.set_value("TotWh_SF", -10)
        self.assertEqual(self.observation("energy_injected")["value"],
                         "1844674407.3709551614")
        self.set_value("TotWh_SF", 10)
        self.assertEqual(self.observation("energy_injected")["value"],
                         "184467440737095516140000000000")
        self.set_value("TotWh_SF", -1)
        self.set_value("TotWhInj", 2**64 - 1)
        self.assertEqual(self.observation("energy_injected")["quality"], "unavailable")

        def assert_no_float(value):
            self.assertIsNot(type(value), float)
            if type(value) is dict:
                for child in value.values():
                    assert_no_float(child)
            elif type(value) is list:
                for child in value:
                    assert_no_float(child)

        assert_no_float(decode_snapshot(self.raw)["observations"])

    def test_missing_value_or_scale_is_explicit_and_never_zero(self):
        for name in ("St", "W", "A", "Hz", "TotWhInj", "TotWhAbs",
                     "W_SF", "A_SF", "Hz_SF", "TotWh_SF"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["points"] = [p for p in snapshot["points"] if p["name"] != name]
            decoded = decode_snapshot(snapshot)
            with self.subTest(name=name):
                if name == "St":
                    self.assertEqual(decoded["observations"]["operating_state"]["quality"], "missing")
                elif name in ("W", "W_SF"):
                    self.assertEqual(decoded["observations"]["active_power"]["quality"], "missing")
                elif name in ("A", "A_SF"):
                    self.assertEqual(decoded["observations"]["ac_current"]["quality"], "missing")
                elif name in ("Hz", "Hz_SF"):
                    self.assertEqual(decoded["observations"]["frequency"]["quality"], "missing")
                elif name == "TotWhInj":
                    self.assertEqual(decoded["observations"]["energy_injected"]["quality"], "missing")
                elif name == "TotWhAbs":
                    self.assertEqual(decoded["observations"]["energy_absorbed"]["quality"], "missing")
                else:
                    self.assertEqual(decoded["observations"]["energy_injected"]["quality"], "missing")
                    self.assertEqual(decoded["observations"]["energy_absorbed"]["quality"], "missing")
                self.assertNotIn(0, [o["value"] for o in decoded["observations"].values()
                                     if o["quality"] == "missing"])

    def test_not_implemented_sentinels_and_unknown_state(self):
        for name, output, sentinel in (("W", "active_power", -32768),
                                       ("A", "ac_current", -32768),
                                       ("Hz", "frequency", 2**32 - 1),
                                       ("TotWhInj", "energy_injected", 2**64 - 1),
                                       ("TotWhAbs", "energy_absorbed", 2**64 - 1)):
            snapshot = copy.deepcopy(self.raw)
            self.point(name, snapshot)["value"] = sentinel
            with self.subTest(name=name):
                observation = self.observation(output, snapshot)
                self.assertEqual(observation["quality"], "unavailable")
                self.assertIsNone(observation["value"])
                self.assertNotIn("raw", observation)
        for scale, output in (("W_SF", "active_power"), ("A_SF", "ac_current"),
                              ("Hz_SF", "frequency"), ("TotWh_SF", "energy_injected")):
            snapshot = copy.deepcopy(self.raw)
            self.point(scale, snapshot)["value"] = -32768
            with self.subTest(scale=scale):
                self.assertEqual(self.observation(output, snapshot)["quality"], "unavailable")
        self.set_value("St", 65535)
        self.assertEqual(self.observation("operating_state")["quality"], "unavailable")
        self.set_value("St", 2)
        self.assertEqual(self.observation("operating_state"),
                         {"quality": "unknown", "value": None, "code": 2, "offset": 3})

    def test_strict_stale_boundary_suppresses_raw_and_scaled_values(self):
        self.raw["as_of_s"] = self.raw["captured_s"] + self.raw["ttl_s"] - 1
        self.assertTrue(decode_snapshot(self.raw)["fresh"])
        self.assertEqual(self.observation("active_power")["value"], "-125")
        self.raw["as_of_s"] += 1
        decoded = decode_snapshot(self.raw)
        self.assertFalse(decoded["fresh"])
        for name, observation in decoded["observations"].items():
            with self.subTest(name=name):
                self.assertEqual(observation["quality"], "stale")
                self.assertIsNone(observation["value"])
                self.assertNotIn("raw", observation)
                self.assertNotIn("code", observation)
        self.assertNotIn("-1250", json.dumps(decoded["observations"]))
        self.point("W")["value"] = "malformed"
        self.reject(self.raw)

    def test_raw_ranges_and_scale_factor_bounds(self):
        for name, values in (("W", (-32769, 32768, True, 1.5, "1")),
                             ("A", (-32769, 32768, True, 1.5, "1")),
                             ("Hz", (-1, 2**32, True, 1.5, "1")),
                             ("TotWhInj", (-1, 2**64, True, 1.5, "1")),
                             ("TotWhAbs", (-1, 2**64, True, 1.5, "1"))):
            for value in values:
                snapshot = copy.deepcopy(self.raw)
                self.point(name, snapshot)["value"] = value
                with self.subTest(name=name, value=value):
                    self.reject(snapshot)
        for scale in ("A_SF", "Hz_SF", "W_SF", "TotWh_SF"):
            for value in (-32769, -11, 11, 32767, True, 1.5, "1"):
                snapshot = copy.deepcopy(self.raw)
                self.point(scale, snapshot)["value"] = value
                with self.subTest(scale=scale, value=value):
                    self.reject(snapshot)

    def test_header_offsets_duplicates_and_control_points_rejected(self):
        for name, value in (("ID", 700), ("L", 152)):
            snapshot = copy.deepcopy(self.raw)
            self.point(name, snapshot)["value"] = value
            with self.subTest(header=name):
                self.reject(snapshot)
        for name in ("ID", "L"):
            snapshot = copy.deepcopy(self.raw)
            snapshot["points"] = [p for p in snapshot["points"] if p["name"] != name]
            self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        self.point("W", snapshot)["offset"] = 11
        self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["points"].append(copy.deepcopy(self.point("W", snapshot)))
        self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["points"].append({"name": "WSet", "offset": 40, "value": 100})
        self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["points"].append({"name": "BatteryCommand", "offset": 41, "value": 1})
        self.reject(snapshot)

    def test_envelope_validation(self):
        invalid = [("synthetic", False), ("schema_version", 2), ("unit_id", 1),
                   ("unit_id", 127), ("device", "Demo"), ("device", "-demo"),
                   ("device", "a" * 64), ("captured_s", -1), ("as_of_s", -1),
                   ("ttl_s", 0), ("ttl_s", -1), ("as_of_s", 2**63)]
        for key, value in invalid:
            snapshot = copy.deepcopy(self.raw)
            snapshot[key] = value
            with self.subTest(key=key, value=value):
                self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["as_of_s"] = snapshot["captured_s"] - 1
        self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["extra"] = True
        self.reject(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["firmware"] = "unknown"
        self.reject(snapshot)

    def test_point_bound_and_deterministic_order(self):
        self.assertEqual(len(self.raw["points"]), MAX_POINTS)
        expected = decode_snapshot(self.raw)
        self.raw["points"].append({"name": "extra", "offset": 124, "value": 0})
        self.reject(self.raw)
        self.raw["points"].pop()
        self.raw["points"].reverse()
        self.assertEqual(decode_snapshot(self.raw), expected)
        encoded = json.dumps(expected)
        for forbidden in ("WSet", "BatteryCommand", "battery", "command", "firmware"):
            self.assertNotIn(forbidden, encoded)


class SmaFileAdmission(unittest.TestCase):
    def test_exact_size_bound_and_oversize(self):
        content = FIXTURE.read_bytes()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "snapshot.json"
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content)))
            self.assertEqual(load_sma_snapshot(path), load_sma_snapshot(FIXTURE))
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES + 1 - len(content)))
            with self.assertRaises(ValueError):
                load_sma_snapshot(path)

    def test_structural_depth_bound_and_braces_inside_strings(self):
        def nested_arrays(count):
            return b"[" * count + b"]" * count

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "nested.json"
            path.write_bytes(nested_arrays(MAX_NESTING))
            with self.assertRaises(ValueError) as at_limit:
                load_sma_snapshot(path)
            self.assertEqual(str(at_limit.exception), "invalid SMA SunSpec snapshot")

            path.write_bytes(nested_arrays(MAX_NESTING + 1))
            with self.assertRaises(ValueError) as over_limit:
                load_sma_snapshot(path)
            self.assertEqual(str(over_limit.exception), "configuration exceeds nesting bound")

            braces = json.loads(FIXTURE.read_text())
            braces["unexpected"] = "[{\\\"}]" * (MAX_NESTING * 2)
            path.write_text(json.dumps(braces))
            with self.assertRaises(ValueError) as in_string:
                load_sma_snapshot(path)
            self.assertEqual(str(in_string.exception), "invalid SMA SunSpec snapshot")

    def test_strict_json_utf8_and_actual_bounded_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "bad.json"
            path.write_text(FIXTURE.read_text().replace(
                '"name": "ID"', '"name": "ID", "name": "ID"', 1))
            with self.assertRaises(ValueError):
                load_sma_snapshot(path)
            path.write_text(FIXTURE.read_text().replace('"value": -1250', '"value": NaN'))
            with self.assertRaises(ValueError):
                load_sma_snapshot(path)
            path.write_bytes(FIXTURE.read_text().encode("utf-16"))
            with self.assertRaises(UnicodeError):
                load_sma_snapshot(path)

        class Stream:
            def __init__(self):
                self.limits = []
            def __enter__(self):
                return self
            def __exit__(self, *args):
                return False
            def read(self, limit):
                self.limits.append(limit)
                return b"not-json"

        class Input:
            def __init__(self):
                self.stream = Stream()
            def open(self, mode):
                if mode != "rb":
                    raise AssertionError(mode)
                return self.stream

        source = Input()
        with self.assertRaises(ValueError):
            load_sma_snapshot(source)
        self.assertEqual(source.stream.limits, [MAX_FIXTURE_BYTES + 1])


if __name__ == "__main__":
    unittest.main()
