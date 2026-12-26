"""Synthetic Zehnder ComfoAirQ/Flex decoded-value contract tests."""
import copy
import unittest

from zehnder_reference import (
    DEVICE_FAMILY, FIELD_ACCESS, FIELD_ADDRESS, FIELD_NAME, FIELD_TABLE,
    FIELD_TYPE, FIELD_UNIT, GATEWAY, INTERFACE_REVISION, SOURCE_REVISION,
    decode_snapshot,
)


def field(value=450, **metadata):
    result = {
        "gateway": GATEWAY,
        "device_family": DEVICE_FAMILY,
        "table": FIELD_TABLE,
        "address": FIELD_ADDRESS,
        "name": FIELD_NAME,
        "access": FIELD_ACCESS,
        "type": FIELD_TYPE,
        "unit": FIELD_UNIT,
        "value": value,
    }
    result.update(metadata)
    return result


def snapshot(value=450, **metadata):
    return {
        "schema_version": 1,
        "synthetic": True,
        "captured_s": 100,
        "as_of_s": 105,
        "ttl_s": 10,
        "field": field(value, **metadata),
    }


class ZehnderDecoderContractTests(unittest.TestCase):
    def test_available_exact_model_field_type_unit_access_and_revision(self):
        raw = snapshot()
        original = copy.deepcopy(raw)
        decoded = decode_snapshot(raw)
        self.assertEqual(raw, original)
        self.assertTrue(decoded["fresh"])
        self.assertEqual(decoded["source_revision"], SOURCE_REVISION)
        self.assertEqual(decoded["interface_revision"], INTERFACE_REVISION)
        self.assertEqual(decoded["observation"], {
            "quality": "available",
            "value": 450,
            "gateway": "ComfoConnect PRO",
            "device_family": "ComfoAirQ/Flex",
            "table": "input registers",
            "address": 0x0012,
            "name": "CO2 sensor zone 1",
            "access": "R",
            "type": "ushort",
            "unit": "ppm",
        })
        self.assertEqual(decode_snapshot(raw), decoded)

    def test_ushort_bounds_without_sentinel_or_physical_range_claim(self):
        for value in (0, 450, 65535):
            with self.subTest(value=value):
                observation = decode_snapshot(snapshot(value))["observation"]
                self.assertEqual(observation["quality"], "available")
                self.assertEqual(observation["value"], value)
        for value in (-1, 65536, 10**10000, -(10**10000)):
            with self.subTest(value=value):
                observation = decode_snapshot(snapshot(value))["observation"]
                self.assertEqual(observation["quality"], "invalid")
                self.assertIsNone(observation["value"])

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
                self.assertEqual(observation["unit"], "ppm")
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
        raw["field"]["value"] = -1
        self.assertEqual(decode_snapshot(raw)["observation"]["quality"], "invalid")

    def test_unsupported_metadata_never_remaps_model_field_or_unit(self):
        cases = (
            {"gateway": "ComfoConnect LAN C"},
            {"device_family": "ComfoAir Classic"},
            {"table": "holding registers"},
            {"address": 0x0013},
            {"address": 18.0},
            {"name": "CO2 sensor zone 2"},
            {"access": "R/W"},
            {"type": "short"},
            {"unit": "%"},
        )
        for metadata in cases:
            with self.subTest(metadata=metadata):
                observation = decode_snapshot(snapshot(**metadata))["observation"]
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])
                self.assertEqual(observation["address"], 0x0012)
                self.assertEqual(observation["unit"], "ppm")

    def test_unsupported_value_representations(self):
        for value in (450.0, True, "450", None, [], {}):
            with self.subTest(value=value):
                observation = decode_snapshot(snapshot(value))["observation"]
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])

    def test_strict_envelope_and_field_validation(self):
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
        missing_metadata = snapshot()
        del missing_metadata["field"]["unit"]
        cases.append(missing_metadata)
        extra_field_key = snapshot()
        extra_field_key["field"]["scaling"] = 1
        cases.append(extra_field_key)
        for index, raw in enumerate(cases):
            with self.subTest(index=index):
                with self.assertRaises(ValueError):
                    decode_snapshot(copy.deepcopy(raw))
        with self.assertRaises(ValueError):
            decode_snapshot([])


if __name__ == "__main__":
    unittest.main()
