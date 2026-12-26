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


def filter_days(value=30, **metadata):
    result = {
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "input registers",
        "address": 0x001A,
        "name": "Filter days remaining",
        "access": "R",
        "type": "ushort",
        "unit": "days",
        "note": "warning",
        "value": value,
    }
    result.update(metadata)
    return result


def filter_dirty(value=False, **metadata):
    result = {
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "discrete inputs",
        "address": 0x0004,
        "name": "Filter dirty",
        "access": "R",
        "type": "bool",
        "unit": None,
        "note": "alarm",
        "value": value,
    }
    result.update(metadata)
    return result


def maintenance_snapshot():
    raw = snapshot()
    raw["filter_days_remaining"] = filter_days()
    raw["filter_dirty"] = filter_dirty()
    return raw


def temperature(value, address, name, **metadata):
    result = {
        "gateway": "ComfoConnect PRO",
        "device_family": "ComfoAirQ/Flex",
        "table": "input registers",
        "address": address,
        "name": name,
        "access": "R",
        "type": "short",
        "unit": "°C*10",
        "scale": "0.1°C",
        "value": value,
    }
    result.update(metadata)
    return result


def temperature_snapshot():
    raw = maintenance_snapshot()
    raw["outdoor_temperature"] = temperature(-155, 0x000B, "Outdoor temperature")
    raw["supply_temperature"] = temperature(205, 0x000C, "Supply temperature")
    return raw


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


class ZehnderFilterMaintenanceTests(unittest.TestCase):
    def test_exact_documented_fields_and_co2_are_independent(self):
        raw = maintenance_snapshot()
        original = copy.deepcopy(raw)
        decoded = decode_snapshot(raw)
        self.assertEqual(raw, original)
        self.assertEqual(decoded["observation"]["value"], 450)
        self.assertEqual(decoded["filter_days_remaining"], {
            "quality": "available",
            "value": 30,
            "gateway": "ComfoConnect PRO",
            "device_family": "ComfoAirQ/Flex",
            "table": "input registers",
            "address": 0x001A,
            "name": "Filter days remaining",
            "access": "R",
            "type": "ushort",
            "unit": "days",
            "note": "warning",
        })
        self.assertEqual(decoded["filter_dirty"], {
            "quality": "available",
            "value": False,
            "gateway": "ComfoConnect PRO",
            "device_family": "ComfoAirQ/Flex",
            "table": "discrete inputs",
            "address": 0x0004,
            "name": "Filter dirty",
            "access": "R",
            "type": "bool",
            "unit": None,
            "note": "alarm",
        })
        self.assertIs(decoded["filter_dirty"]["value"], False)

    def test_optional_absence_and_missing_values_are_explicit(self):
        for key in ("filter_days_remaining", "filter_dirty"):
            for variant in ("absent", "null", "no_value"):
                raw = maintenance_snapshot()
                if variant == "absent":
                    del raw[key]
                elif variant == "null":
                    raw[key] = None
                else:
                    del raw[key]["value"]
                observation = decode_snapshot(raw)[key]
                with self.subTest(key=key, variant=variant):
                    self.assertEqual(observation["quality"], "missing")
                    self.assertIsNone(observation["value"])
                    self.assertNotEqual(observation["value"], 0)
                    self.assertNotEqual(observation["value"], False)

    def test_strict_filter_representations_without_range_or_sentinel_guesses(self):
        for value in (0, 30, 65535):
            raw = maintenance_snapshot()
            raw["filter_days_remaining"]["value"] = value
            observation = decode_snapshot(raw)["filter_days_remaining"]
            with self.subTest(days=value):
                self.assertEqual(observation["quality"], "available")
                self.assertEqual(observation["value"], value)
        for value in (-1, 65536, 10**10000, -(10**10000)):
            raw = maintenance_snapshot()
            raw["filter_days_remaining"]["value"] = value
            observation = decode_snapshot(raw)["filter_days_remaining"]
            with self.subTest(invalid_days=value):
                self.assertEqual(observation["quality"], "invalid")
                self.assertIsNone(observation["value"])
        for value in (30.0, True, "30", None, [], {}):
            raw = maintenance_snapshot()
            raw["filter_days_remaining"]["value"] = value
            observation = decode_snapshot(raw)["filter_days_remaining"]
            with self.subTest(unsupported_days=value):
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])
        for value in (False, True):
            raw = maintenance_snapshot()
            raw["filter_dirty"]["value"] = value
            observation = decode_snapshot(raw)["filter_dirty"]
            with self.subTest(flag=value):
                self.assertEqual(observation["quality"], "available")
                self.assertIs(observation["value"], value)
        for value in (0, 1, 0.0, 1.0, "false", None, [], {}):
            raw = maintenance_snapshot()
            raw["filter_dirty"]["value"] = value
            observation = decode_snapshot(raw)["filter_dirty"]
            with self.subTest(unsupported_flag=value):
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])

    def test_no_expiry_warning_or_dirt_inference_between_fields(self):
        raw = maintenance_snapshot()
        raw["filter_days_remaining"]["value"] = 0
        raw["filter_dirty"]["value"] = False
        decoded = decode_snapshot(raw)
        self.assertEqual(decoded["filter_days_remaining"]["value"], 0)
        self.assertIs(decoded["filter_dirty"]["value"], False)
        raw["filter_days_remaining"]["value"] = 65535
        raw["filter_dirty"]["value"] = True
        decoded = decode_snapshot(raw)
        self.assertEqual(decoded["filter_days_remaining"]["value"], 65535)
        self.assertIs(decoded["filter_dirty"]["value"], True)

    def test_filter_stale_boundary_and_nonfresh_value_suppression(self):
        raw = maintenance_snapshot()
        raw["as_of_s"] = 109
        decoded = decode_snapshot(raw)
        self.assertEqual(decoded["filter_days_remaining"]["quality"], "available")
        self.assertEqual(decoded["filter_dirty"]["quality"], "available")
        raw["as_of_s"] = 110
        decoded = decode_snapshot(raw)
        for key in ("filter_days_remaining", "filter_dirty"):
            with self.subTest(key=key):
                self.assertEqual(decoded[key]["quality"], "stale")
                self.assertIsNone(decoded[key]["value"])
        raw["filter_days_remaining"]["value"] = -1
        raw["filter_dirty"]["value"] = 0
        decoded = decode_snapshot(raw)
        self.assertEqual(decoded["filter_days_remaining"]["quality"], "invalid")
        self.assertEqual(decoded["filter_dirty"]["quality"], "unsupported")

    def test_filter_metadata_mismatch_never_remaps_fields(self):
        cases = (
            ("filter_days_remaining", {"address": 0x0004}),
            ("filter_days_remaining", {"address": 26.0}),
            ("filter_days_remaining", {"table": "discrete inputs"}),
            ("filter_days_remaining", {"type": "bool"}),
            ("filter_days_remaining", {"unit": None}),
            ("filter_days_remaining", {"note": "alarm"}),
            ("filter_dirty", {"address": 0x001A}),
            ("filter_dirty", {"address": True}),
            ("filter_dirty", {"table": "input registers"}),
            ("filter_dirty", {"type": "ushort"}),
            ("filter_dirty", {"unit": "days"}),
            ("filter_dirty", {"name": "Filter days remaining"}),
            ("filter_dirty", {"note": "warning"}),
        )
        for key, metadata in cases:
            raw = maintenance_snapshot()
            raw[key].update(metadata)
            observation = decode_snapshot(raw)[key]
            with self.subTest(key=key, metadata=metadata):
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])
                self.assertEqual(observation["address"],
                                 0x001A if key == "filter_days_remaining" else 0x0004)
                self.assertEqual(observation["note"],
                                 "warning" if key == "filter_days_remaining" else "alarm")

    def test_filter_envelope_and_field_shape_fail_closed(self):
        for key in ("filter_days_remaining", "filter_dirty"):
            for variant in ("list", "missing_metadata", "extra_key"):
                raw = maintenance_snapshot()
                if variant == "list":
                    raw[key] = []
                elif variant == "missing_metadata":
                    del raw[key]["unit"]
                else:
                    raw[key]["scaling"] = 1
                with self.subTest(key=key, variant=variant):
                    with self.assertRaisesRegex(ValueError, "^invalid Zehnder snapshot$"):
                        decode_snapshot(raw)
        raw = maintenance_snapshot()
        raw["filter_warning"] = True
        with self.assertRaisesRegex(ValueError, "^invalid Zehnder snapshot$"):
            decode_snapshot(raw)


class ZehnderTemperatureTests(unittest.TestCase):
    def test_exact_signed_tenths_metadata_and_existing_observations(self):
        raw = temperature_snapshot()
        original = copy.deepcopy(raw)
        decoded = decode_snapshot(raw)
        self.assertEqual(raw, original)
        self.assertEqual(decoded["observation"]["value"], 450)
        self.assertEqual(decoded["filter_days_remaining"]["value"], 30)
        self.assertIs(decoded["filter_dirty"]["value"], False)
        self.assertEqual(decoded["outdoor_temperature"], {
            "quality": "available",
            "value": -155,
            "gateway": "ComfoConnect PRO",
            "device_family": "ComfoAirQ/Flex",
            "table": "input registers",
            "address": 0x000B,
            "name": "Outdoor temperature",
            "access": "R",
            "type": "short",
            "unit": "°C*10",
            "scale": "0.1°C",
        })
        self.assertEqual(decoded["supply_temperature"], {
            "quality": "available",
            "value": 205,
            "gateway": "ComfoConnect PRO",
            "device_family": "ComfoAirQ/Flex",
            "table": "input registers",
            "address": 0x000C,
            "name": "Supply temperature",
            "access": "R",
            "type": "short",
            "unit": "°C*10",
            "scale": "0.1°C",
        })
        self.assertIs(type(decoded["outdoor_temperature"]["value"]), int)
        self.assertIs(type(decoded["supply_temperature"]["value"]), int)

    def test_negative_zero_and_signed_short_boundaries_without_sentinel(self):
        for key in ("outdoor_temperature", "supply_temperature"):
            for value in (-32768, -155, 0, 205, 32767):
                raw = temperature_snapshot()
                raw[key]["value"] = value
                observation = decode_snapshot(raw)[key]
                with self.subTest(key=key, value=value):
                    self.assertEqual(observation["quality"], "available")
                    self.assertEqual(observation["value"], value)
                    self.assertIs(type(observation["value"]), int)
            for value in (-32769, 32768, 10**10000, -(10**10000)):
                raw = temperature_snapshot()
                raw[key]["value"] = value
                observation = decode_snapshot(raw)[key]
                with self.subTest(key=key, invalid=value):
                    self.assertEqual(observation["quality"], "invalid")
                    self.assertIsNone(observation["value"])
            for value in (-155.0, 205.0, True, "-155", None, [], {}):
                raw = temperature_snapshot()
                raw[key]["value"] = value
                observation = decode_snapshot(raw)[key]
                with self.subTest(key=key, unsupported=value):
                    self.assertEqual(observation["quality"], "unsupported")
                    self.assertIsNone(observation["value"])

    def test_optional_temperature_absence_and_stale_suppression(self):
        for key in ("outdoor_temperature", "supply_temperature"):
            for variant in ("absent", "null", "no_value"):
                raw = temperature_snapshot()
                if variant == "absent":
                    del raw[key]
                elif variant == "null":
                    raw[key] = None
                else:
                    del raw[key]["value"]
                observation = decode_snapshot(raw)[key]
                with self.subTest(key=key, variant=variant):
                    self.assertEqual(observation["quality"], "missing")
                    self.assertIsNone(observation["value"])
        raw = temperature_snapshot()
        raw["as_of_s"] = 109
        self.assertEqual(decode_snapshot(raw)["outdoor_temperature"]["quality"],
                         "available")
        raw["as_of_s"] = 110
        decoded = decode_snapshot(raw)
        for key in ("outdoor_temperature", "supply_temperature"):
            with self.subTest(key=key, stale=True):
                self.assertEqual(decoded[key]["quality"], "stale")
                self.assertIsNone(decoded[key]["value"])
        raw["outdoor_temperature"]["value"] = -32769
        self.assertEqual(decode_snapshot(raw)["outdoor_temperature"]["quality"],
                         "invalid")

    def test_temperature_metadata_never_remaps_or_changes_scale(self):
        cases = (
            ("outdoor_temperature", {"address": 0x000C}),
            ("outdoor_temperature", {"address": 11.0}),
            ("outdoor_temperature", {"name": "Supply temperature"}),
            ("outdoor_temperature", {"type": "ushort"}),
            ("outdoor_temperature", {"unit": "°C"}),
            ("outdoor_temperature", {"scale": "1°C"}),
            ("supply_temperature", {"address": 0x000B}),
            ("supply_temperature", {"address": True}),
            ("supply_temperature", {"name": "Outdoor temperature"}),
            ("supply_temperature", {"table": "holding registers"}),
            ("supply_temperature", {"access": "R/W"}),
            ("supply_temperature", {"scale": 0.1}),
        )
        for key, metadata in cases:
            raw = temperature_snapshot()
            raw[key].update(metadata)
            observation = decode_snapshot(raw)[key]
            with self.subTest(key=key, metadata=metadata):
                self.assertEqual(observation["quality"], "unsupported")
                self.assertIsNone(observation["value"])
                self.assertEqual(observation["address"],
                                 0x000B if key == "outdoor_temperature" else 0x000C)
                self.assertEqual(observation["unit"], "°C*10")
                self.assertEqual(observation["scale"], "0.1°C")

    def test_temperature_fields_are_independent_not_derived(self):
        raw = temperature_snapshot()
        raw["outdoor_temperature"]["value"] = 0
        raw["supply_temperature"]["value"] = -32768
        decoded = decode_snapshot(raw)
        self.assertEqual(decoded["outdoor_temperature"]["value"], 0)
        self.assertEqual(decoded["supply_temperature"]["value"], -32768)
        self.assertNotIn("airflow", decoded)
        self.assertNotIn("heat_recovery_efficiency", decoded)
        raw["outdoor_temperature"]["value"] = 32767
        raw["supply_temperature"]["value"] = 0
        decoded = decode_snapshot(raw)
        self.assertEqual(decoded["outdoor_temperature"]["value"], 32767)
        self.assertEqual(decoded["supply_temperature"]["value"], 0)
        for key in ("outdoor_temperature", "supply_temperature"):
            raw = temperature_snapshot()
            raw[key] = []
            with self.subTest(key=key, malformed=True):
                with self.assertRaisesRegex(ValueError, "^invalid Zehnder snapshot$"):
                    decode_snapshot(raw)
        raw = temperature_snapshot()
        raw["efficiency"] = 1
        with self.assertRaisesRegex(ValueError, "^invalid Zehnder snapshot$"):
            decode_snapshot(raw)


if __name__ == "__main__":
    unittest.main()
