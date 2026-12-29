"""Synthetic IDM Navigator decoded-value contract tests."""
import copy
from pathlib import Path
import sys
import unittest

from security.run_program import run_program
from idm_reference import (
    FIELD_ACCESS, FIELD_ADDRESS, FIELD_TYPE, FIELD_UNIT, SOURCE_REVISION,
    decode_snapshot,
)


def field(value="3.25", **metadata):
    result = {
        "address": FIELD_ADDRESS,
        "type": FIELD_TYPE,
        "access": FIELD_ACCESS,
        "unit": FIELD_UNIT,
        "value": value,
    }
    result.update(metadata)
    return result


def snapshot(value="3.25", **metadata):
    return {
        "schema_version": 1,
        "synthetic": True,
        "captured_s": 100,
        "as_of_s": 105,
        "ttl_s": 10,
        "field": field(value, **metadata),
    }


class IdmDecoderContractTests(unittest.TestCase):
    def test_available_exact_field_type_unit_and_revision(self):
        decoded = decode_snapshot(snapshot())
        self.assertTrue(decoded["fresh"])
        self.assertEqual(decoded["source_revision"], SOURCE_REVISION)
        self.assertEqual(decoded["observation"], {
            "quality": "available",
            "value": "3.25",
            "unit": "kW",
            "address": 4122,
            "type": "FLOAT",
            "access": "RO",
        })
        self.assertEqual(decode_snapshot(snapshot()), decoded)

    def test_canonical_decimal_text_is_exact_without_float(self):
        cases = (
            (3, "3"),
            ("3.000", "3"),
            ("-0.000", "0"),
            ("-12.3400", "-12.34"),
            (2**53 + 1, "9007199254740993"),
            ("9007199254740993.0001", "9007199254740993.0001"),
            ("-0.0100", "-0.01"),
        )
        for raw, expected in cases:
            with self.subTest(raw=raw):
                observation = decode_snapshot(snapshot(raw))["observation"]
                self.assertEqual(observation["value"], expected)
                self.assertIs(type(observation["value"]), str)
                self.assertNotIsInstance(observation["value"], float)

    def test_missing_field_or_value_is_explicit_not_zero(self):
        for missing in (None, field()):
            raw = snapshot()
            raw["field"] = missing
            if missing is not None:
                del raw["field"]["value"]
            observation = decode_snapshot(raw)["observation"]
            with self.subTest(missing=missing):
                self.assertEqual(observation["quality"], "missing")
                self.assertIsNone(observation["value"])
                self.assertEqual(observation["unit"], "kW")
                self.assertNotEqual(observation["value"], 0)

    def test_strict_stale_boundary_suppresses_value_but_not_invalidity(self):
        raw = snapshot()
        raw["as_of_s"] = raw["captured_s"] + raw["ttl_s"] - 1
        self.assertEqual(decode_snapshot(raw)["observation"]["quality"], "available")
        raw["as_of_s"] += 1
        decoded = decode_snapshot(raw)
        self.assertFalse(decoded["fresh"])
        self.assertEqual(decoded["observation"]["quality"], "stale")
        self.assertIsNone(decoded["observation"]["value"])
        self.assertNotIn("3.25", str(decoded["observation"]))
        raw["field"]["value"] = "malformed"
        self.assertEqual(decode_snapshot(raw)["observation"]["quality"], "invalid")

    def test_unsupported_metadata_never_remaps_field_or_unit(self):
        cases = (
            {"address": 4123},
            {"type": "WORD"},
            {"access": "RW"},
            {"unit": "W"},
        )
        for metadata in cases:
            with self.subTest(metadata=metadata):
                observation = decode_snapshot(snapshot(**metadata))["observation"]
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])
                self.assertEqual(observation["unit"], "kW")

    def test_address_requires_an_exact_integer(self):
        for address in (4122.0, "4122", True, None):
            with self.subTest(address=address):
                observation = decode_snapshot(snapshot(address=address))["observation"]
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])

    def test_invalid_numeric_forms_and_length_boundary(self):
        invalid = ("", " ", "01", "1.", ".5", "--1", "1,2", "1.2.3")
        for value in invalid:
            with self.subTest(value=value):
                observation = decode_snapshot(snapshot(value))["observation"]
                self.assertEqual(observation["quality"], "invalid")
                self.assertIsNone(observation["value"])
        self.assertEqual(decode_snapshot(snapshot("9" * 64))["observation"]["quality"],
                         "available")
        self.assertEqual(decode_snapshot(snapshot("9" * 65))["observation"]["quality"],
                         "invalid")

    def test_signed_integer_length_boundaries(self):
        cases = (
            (10**64 - 1, "available", "9" * 64),
            (10**64, "invalid", None),
            (-(10**63 - 1), "available", "-" + "9" * 63),
            (-(10**63), "invalid", None),
        )
        for raw, quality, value in cases:
            with self.subTest(raw=raw):
                observation = decode_snapshot(snapshot(raw))["observation"]
                self.assertEqual(observation["quality"], quality)
                self.assertEqual(observation["value"], value)

    def test_optimized_python_rejects_huge_integers_before_conversion(self):
        program = '''
import sys
from idm_reference import decode_snapshot

if hasattr(sys, "set_int_max_str_digits"):
    sys.set_int_max_str_digits(640)

def snapshot(value):
    return {
        "schema_version": 1,
        "synthetic": True,
        "captured_s": 100,
        "as_of_s": 105,
        "ttl_s": 10,
        "field": {
            "address": 4122,
            "type": "FLOAT",
            "access": "RO",
            "unit": "kW",
            "value": value,
        },
    }

cases = (
    (10**64 - 1, "available", "9" * 64),
    (10**64, "invalid", None),
    (-(10**63 - 1), "available", "-" + "9" * 63),
    (-(10**63), "invalid", None),
    (10**10000, "invalid", None),
    (-(10**10000), "invalid", None),
)
for raw, quality, value in cases:
    observation = decode_snapshot(snapshot(raw))["observation"]
    if observation["quality"] != quality or observation["value"] != value:
        raise SystemExit(1)
'''
        completed = run_program(
            [sys.executable, "-O", "-c", program],
            cwd=Path(__file__).resolve().parents[1],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(completed.returncode, 0,
                         msg=completed.stdout + completed.stderr)

    def test_unsupported_numeric_representations(self):
        for value in (1.5, True, None, "NaN", "Infinity", "-Infinity", "1e3"):
            with self.subTest(value=value):
                observation = decode_snapshot(snapshot(value))["observation"]
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])

    def test_no_invented_physical_range_or_sign_rule(self):
        for value in ("-999999999999999999999.0001",
                      "999999999999999999999.0001"):
            with self.subTest(value=value):
                observation = decode_snapshot(snapshot(value))["observation"]
                self.assertEqual(observation["quality"], "available")
                self.assertEqual(observation["value"], value)

    def test_strict_envelope_validation(self):
        cases = []
        wrong_schema = snapshot()
        wrong_schema["schema_version"] = 2
        cases.append(wrong_schema)
        bool_schema = snapshot()
        bool_schema["schema_version"] = True
        cases.append(bool_schema)
        not_synthetic = snapshot()
        not_synthetic["synthetic"] = 1
        cases.append(not_synthetic)
        extra = snapshot()
        extra["raw_packet"] = "00"
        cases.append(extra)
        future = snapshot()
        future["as_of_s"] = future["captured_s"] - 1
        cases.append(future)
        zero_ttl = snapshot()
        zero_ttl["ttl_s"] = 0
        cases.append(zero_ttl)
        bool_time = snapshot()
        bool_time["captured_s"] = True
        cases.append(bool_time)
        bad_field = snapshot()
        bad_field["field"] = []
        cases.append(bad_field)
        missing_key = snapshot()
        del missing_key["ttl_s"]
        cases.append(missing_key)
        for index, raw in enumerate(cases):
            with self.subTest(index=index):
                with self.assertRaises(ValueError):
                    decode_snapshot(copy.deepcopy(raw))
        with self.assertRaises(ValueError):
            decode_snapshot([])


if __name__ == "__main__":
    unittest.main()
