"""Test-only Hue v2 decoder contract slice on top of commit 331e7f67.

Scope pinned by Dot on PR #1: synthetic decoder cases for partial/missing
data, malformed fields, duplicate resource IDs, stale connectivity and
unknown/unsupported fields, plus the proof that an unknown observation never
surfaces as a false ("off") state. Production code is unchanged.
"""
import copy
import json
import os
from pathlib import Path
import tempfile
import threading
import unittest
from unittest import mock

from hue_reference import MAX_FIXTURE_BYTES, MAX_RESOURCES, decode_snapshot, load_hue_snapshot

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "examples/hue-snapshot.synthetic.json"
JSON_ENCODINGS = ("utf-8", "utf-8-sig", "utf-16", "utf-16-le",
                  "utf-16-be", "utf-32", "utf-32-le", "utf-32-be")


class DecoderCase(unittest.TestCase):
    def setUp(self):
        self.raw = json.loads(FIXTURE.read_text())
        self.entries = self.raw["response"]["data"]

    def mutate(self, fn):
        snapshot = copy.deepcopy(self.raw)
        fn(snapshot["response"]["data"])
        return snapshot

    def decoded(self, snapshot=None):
        return decode_snapshot(snapshot if snapshot is not None else self.raw)

    def entity(self, decoded, suffix):
        return next(e for e in decoded["entities"] if e["id"].endswith(suffix))

    def assert_rejected(self, fn):
        with self.subTest(mutation=getattr(fn, "__name__", repr(fn))):
            with self.assertRaises(ValueError):
                self.decoded(self.mutate(fn))

    def test_partial_light_without_dimming_is_minimal_valid_state(self):
        snapshot = self.mutate(lambda e: e[1].pop("dimming"))
        light = self.entity(self.decoded(snapshot), "000002")
        self.assertEqual(light["capabilities"], ["on"])
        self.assertEqual(light["state"], {"on": True})
        self.assertNotIn("brightness_percent", light["state"])

    def test_missing_required_fields_rejected(self):
        def missing_light_on(e):
            e[1].pop("on")

        def missing_light_owner(e):
            e[1].pop("owner")

        def missing_room_children(e):
            e[3].pop("children")

        def missing_connectivity_status(e):
            e[2].pop("status")

        def missing_connectivity_owner(e):
            e[2].pop("owner")

        def missing_resource_id(e):
            e[0].pop("id")

        def missing_resource_type(e):
            e[0].pop("type")

        for fn in (missing_light_on, missing_light_owner, missing_room_children,
                   missing_connectivity_status, missing_connectivity_owner,
                   missing_resource_id, missing_resource_type):
            self.assert_rejected(fn)

    def test_empty_collection_decodes_to_no_entities(self):
        snapshot = self.mutate(lambda e: e.clear())
        self.assertEqual(self.decoded(snapshot)["entities"], [])

    def test_malformed_field_values_rejected(self):
        def on_is_int(e):
            e[1]["on"].update(on=1)

        def on_is_string(e):
            e[1]["on"].update(on="true")

        def on_is_null(e):
            e[1]["on"].update(on=None)

        def brightness_negative(e):
            e[1]["dimming"].update(brightness=-0.1)

        def brightness_over_range(e):
            e[1]["dimming"].update(brightness=100.1)

        def brightness_bool(e):
            e[1]["dimming"].update(brightness=True)

        def brightness_infinite(e):
            e[1]["dimming"].update(brightness=float("inf"))

        def light_owner_wrong_type(e):
            e[1]["owner"].update(rtype="room")

        def group_owner_wrong_type(e):
            e[4]["owner"].update(rtype="device")

        def child_unsupported_type(e):
            e[3]["children"][0].update(rtype="grouped_light")

        def connectivity_status_unknown(e):
            e[2].update(status="pairing")

        def id_not_canonical_uuid(e):
            e[0].update(id="00000000-0000-4000-8000-00000000000A")

        def room_duplicate_child(e):
            e[3]["children"].append(dict(e[3]["children"][0]))

        def second_connectivity_same_device(e):
            e.append({**copy.deepcopy(e[2]),
                      "id": "00000000-0000-4000-8000-000000000099"})

        for fn in (on_is_int, on_is_string, on_is_null, brightness_negative,
                   brightness_over_range, brightness_bool, brightness_infinite,
                   light_owner_wrong_type, group_owner_wrong_type,
                   child_unsupported_type, connectivity_status_unknown,
                   id_not_canonical_uuid, room_duplicate_child,
                   second_connectivity_same_device):
            self.assert_rejected(fn)

    def test_duplicate_ids_rejected_across_types(self):
        def duplicate_across_types(e):
            e.append(dict(e[2], id=e[0]["id"]))

        def duplicate_light_ids(e):
            e.append(copy.deepcopy(e[1]))

        for fn in (duplicate_across_types, duplicate_light_ids):
            self.assert_rejected(fn)

    def test_bridge_alias_and_clock_validation(self):
        for bridge in ("Demo", "-demo", "", "a" * 64):
            snapshot = copy.deepcopy(self.raw)
            snapshot["bridge"] = bridge
            with self.subTest(bridge=bridge):
                with self.assertRaises(ValueError):
                    decode_snapshot(snapshot)
        for field, value in (("ttl_s", 0), ("ttl_s", -1), ("captured_s", -1),
                             ("as_of_s", -1), ("schema_version", 2)):
            snapshot = copy.deepcopy(self.raw)
            snapshot[field] = value
            with self.subTest(field=field, value=value):
                with self.assertRaises(ValueError):
                    decode_snapshot(snapshot)
        snapshot = copy.deepcopy(self.raw)
        snapshot["as_of_s"] = snapshot["captured_s"]
        self.assertTrue(self.entity(self.decoded(snapshot), "000002")["fresh"])
        snapshot["as_of_s"] = snapshot["captured_s"] - 1
        with self.assertRaises(ValueError):
            decode_snapshot(snapshot)

    def test_envelope_strictness(self):
        def unknown_top_level_key(snapshot):
            snapshot["unexpected"] = True

        def response_not_object(snapshot):
            snapshot["response"] = []

        def data_not_array(snapshot):
            snapshot["response"]["data"] = {}

        def errors_not_array(snapshot):
            snapshot["response"]["errors"] = {}

        def missing_errors(snapshot):
            snapshot["response"].pop("errors")

        for fn in (unknown_top_level_key, response_not_object, data_not_array,
                   errors_not_array, missing_errors):
            snapshot = copy.deepcopy(self.raw)
            fn(snapshot)
            with self.subTest(mutation=fn.__name__):
                with self.assertRaises(ValueError):
                    decode_snapshot(snapshot)

    def test_stale_connectivity_never_reports_state(self):
        snapshot = copy.deepcopy(self.raw)
        snapshot["as_of_s"] = snapshot["captured_s"] + snapshot["ttl_s"] - 1
        light = self.entity(self.decoded(snapshot), "000002")
        self.assertTrue(light["fresh"])
        self.assertEqual(light["availability"], "available")
        self.assertEqual(light["state"]["on"], True)
        snapshot["as_of_s"] = snapshot["captured_s"] + snapshot["ttl_s"]
        decoded = self.decoded(snapshot)
        self.assertTrue(decoded["entities"])
        for entity in decoded["entities"]:
            self.assertFalse(entity["fresh"])
            self.assertEqual(entity["availability"], "stale")
            self.assertIsNone(entity.get("state"))
        self.assertNotIn('"on": true', json.dumps(decoded))

    def test_unknown_availability_never_becomes_false(self):
        def missing_connectivity(e):
            e.pop(2)

        def disconnected(e):
            e[2].update(status="disconnected")

        def connectivity_issue(e):
            e[2].update(status="connectivity_issue")

        def unidirectional(e):
            e[2].update(status="unidirectional_incoming")

        def unresolved_room_member(e):
            e[3]["children"].append(
                {"rtype": "light", "rid": "00000000-0000-4000-8000-000000000099"})

        def bridge_home_group(e):
            e[4]["owner"].update(rtype="bridge_home")

        for fn in (missing_connectivity, disconnected, connectivity_issue,
                   unidirectional, unresolved_room_member, bridge_home_group):
            decoded = self.decoded(self.mutate(fn))
            with self.subTest(variant=fn.__name__):
                for entity in decoded["entities"]:
                    state = entity.get("state")
                    if entity["availability"] != "available":
                        self.assertIsNone(state)
                    if state is not None:
                        self.assertIs(type(state.get("on")), bool)
                unknown = self.entity(decoded, "000007")
                self.assertEqual(unknown["availability"], "unknown")
                self.assertNotIn('"on": false', json.dumps(unknown))

    def test_unsupported_types_and_fields_are_ignored(self):
        snapshot = self.mutate(lambda e: e[1].update(
            color_temperature={"mirek": 250}, dynamics={"status": None}))
        light = self.entity(self.decoded(snapshot), "000002")
        self.assertEqual(light["capabilities"], ["on", "dimming"])
        self.assertEqual(light["state"], {"on": True, "brightness_percent": 35.5})
        self.assertNotIn("mirek", json.dumps(light))

        def unknown_resource_type(e):
            e.append({"id": "00000000-0000-4000-8000-000000000099",
                      "type": "motion_sensor", "on": {"on": True},
                      "owner": {"rtype": "device", "rid": e[0]["id"]}})

        def unknown_type_with_control_fields(e):
            e.append({"id": "00000000-0000-4000-8000-000000000098",
                      "type": "future_control", "on": {"on": False}})

        for fn in (unknown_resource_type, unknown_type_with_control_fields):
            decoded = self.decoded(self.mutate(fn))
            with self.subTest(variant=fn.__name__):
                self.assertEqual(len(decoded["entities"]), 4)
                self.assertNotIn("000000000099", json.dumps(decoded))
                self.assertNotIn("000000000098", json.dumps(decoded))
                self.assertNotIn('"on": false', json.dumps(decoded))

    def test_malformed_unknown_resource_rejected(self):
        def non_string_type(e):
            e.append({"id": "00000000-0000-4000-8000-000000000099", "type": 123})

        self.assert_rejected(non_string_type)

    def test_child_reference_and_collection_bounds(self):
        within = [{"rtype": "device",
                   "rid": f"00000000-0000-4000-8000-{100 + i:012d}"}
                  for i in range(MAX_RESOURCES)]

        def at_limit(e):
            e[3]["children"] = list(within)

        def over_limit(e):
            e[3]["children"] = within + [dict(within[0],
                                              rid="00000000-0000-4000-8000-000000009999")]

        def envelope_over_limit(e):
            e.extend({"id": f"00000000-0000-4000-8000-{1000 + i:012d}",
                      "type": "device"} for i in range(MAX_RESOURCES))

        decoded = self.decoded(self.mutate(at_limit))
        room = self.entity(decoded, "000004")
        self.assertEqual(room["members"], [])
        self.assertEqual(room["availability"], "unknown")
        for fn in (over_limit, envelope_over_limit):
            self.assert_rejected(fn)

    def test_snapshot_file_size_bound_enforced(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "oversize.json"
            path.write_bytes(b" " * (512 * 1024 + 1))
            with self.assertRaises(ValueError):
                load_hue_snapshot(path)


class HueFileAdmission(unittest.TestCase):
    def test_regular_file_exact_bound_and_supported_encodings(self):
        content = FIXTURE.read_bytes()
        text = FIXTURE.read_text()
        expected = load_hue_snapshot(FIXTURE)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "snapshot.json"
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content)))
            self.assertEqual(path.stat().st_size, MAX_FIXTURE_BYTES)
            self.assertEqual(load_hue_snapshot(path), expected)
            for encoding in JSON_ENCODINGS:
                with self.subTest(encoding=encoding):
                    path.write_bytes(text.encode(encoding))
                    self.assertEqual(load_hue_snapshot(path), expected)

    def test_per_encoding_logical_depth_bound_and_parser_stream(self):
        expected = load_hue_snapshot(FIXTURE)
        valid = json.loads(FIXTURE.read_text())
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "nested.json"
            for encoding in JSON_ENCODINGS:
                for depth in (64, 65):
                    with self.subTest(encoding=encoding, depth=depth):
                        text = "[" * depth + '"DO-NOT-EXPOSE"' + "]" * depth
                        path.write_bytes(text.encode(encoding))
                        with mock.patch("reconcile.json.loads",
                                        return_value=copy.deepcopy(valid)) as parser:
                            if depth == 64:
                                self.assertEqual(load_hue_snapshot(path), expected)
                                parser.assert_called_once()
                                self.assertIs(type(parser.call_args.args[0]), str)
                            else:
                                with self.assertRaisesRegex(
                                        ValueError, "^invalid Hue snapshot$") as caught:
                                    load_hue_snapshot(path)
                                parser.assert_not_called()
                                self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))

    def test_per_encoding_escaped_quotes_backslashes_and_string_brackets(self):
        expected = load_hue_snapshot(FIXTURE)
        valid = json.loads(FIXTURE.read_text())
        payload = json.dumps('escaped " and \\ with [ ] { } DO-NOT-EXPOSE')
        text = "[" * 64 + payload + "]" * 64
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "escaped.json"
            for encoding in JSON_ENCODINGS:
                with self.subTest(encoding=encoding):
                    path.write_bytes(text.encode(encoding))
                    with mock.patch("reconcile.json.loads",
                                    return_value=copy.deepcopy(valid)) as parser:
                        self.assertEqual(load_hue_snapshot(path), expected)
                        parser.assert_called_once()
                        self.assertIs(type(parser.call_args.args[0]), str)

    def test_per_encoding_non_ascii_code_units_preserve_string_state(self):
        snapshot = json.loads(FIXTURE.read_text())
        snapshot["response"]["data"][1]["future"] = (
            "\u2200" + "\u5b00" * 65 + "［］｛｝")
        content = json.dumps(snapshot, ensure_ascii=False)
        expected = load_hue_snapshot(FIXTURE)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "unicode.json"
            for encoding in JSON_ENCODINGS:
                with self.subTest(encoding=encoding):
                    path.write_bytes(content.encode(encoding))
                    self.assertEqual(load_hue_snapshot(path), expected)

    def test_per_encoding_malformed_bytes_match_established_json_errors(self):
        text = '{"response":"DO-NOT-EXPOSE"}'
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "malformed-encoding.json"
            for encoding in JSON_ENCODINGS:
                with self.subTest(encoding=encoding):
                    content = text.encode(encoding)[:-1]
                    try:
                        json.loads(content)
                    except Exception as expected:
                        path.write_bytes(content)
                        with self.assertRaises(type(expected)) as caught:
                            load_hue_snapshot(path)
                        self.assertEqual(str(caught.exception), str(expected))
                        self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))
                    else:
                        self.fail("truncated encoded JSON unexpectedly parsed")

    def test_nonregular_input_rejected_without_blocking_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            fifo = Path(tmp) / "snapshot.fifo"
            os.mkfifo(fifo)
            outcome = []

            def call():
                try:
                    load_hue_snapshot(fifo)
                except ValueError as error:
                    outcome.append(error)

            thread = threading.Thread(target=call, daemon=True)
            thread.start()
            thread.join(5)
            self.assertFalse(thread.is_alive(), "Hue admission blocked on FIFO")
        self.assertEqual(len(outcome), 1)
        self.assertEqual(str(outcome[0]), "invalid Hue snapshot")

    def test_oversize_input_rejected_before_json_without_raw_echo(self):
        content = FIXTURE.read_bytes() + b'"DO-NOT-EXPOSE"'
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "oversize.json"
            path.write_bytes(content + b" " * (MAX_FIXTURE_BYTES - len(content) + 1))
            self.assertEqual(path.stat().st_size, MAX_FIXTURE_BYTES + 1)
            with mock.patch("reconcile.json.detect_encoding",
                            side_effect=AssertionError("byte decoding called")):
                with mock.patch("reconcile.json.loads",
                                side_effect=AssertionError("JSON parser called")):
                    with self.assertRaisesRegex(ValueError, "^invalid Hue snapshot$") \
                            as caught:
                        load_hue_snapshot(path)
            self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))

    def test_deep_input_rejected_before_json_without_raw_echo(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "deep.json"
            path.write_bytes(b"[" * 65 + b'"DO-NOT-EXPOSE"' + b"]" * 65)
            with mock.patch("reconcile.json.loads",
                            side_effect=AssertionError("JSON parser called")):
                with self.assertRaisesRegex(ValueError, "^invalid Hue snapshot$") \
                        as caught:
                    load_hue_snapshot(path)
            self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))

    def test_malformed_input_error_unchanged_without_raw_echo(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "malformed.json"
            path.write_bytes(b'{"response": "DO-NOT-EXPOSE"')
            with self.assertRaises(json.JSONDecodeError) as caught:
                load_hue_snapshot(path)
            self.assertNotIn("DO-NOT-EXPOSE", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
