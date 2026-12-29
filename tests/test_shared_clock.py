"""go-e and SMA share one clock check. The answers here are those from before they shared it."""
import json
from pathlib import Path
import unittest

import goe_reference
import sma_reference

EXAMPLES = Path(__file__).resolve().parents[1] / "examples"
ADAPTERS = (
    (goe_reference, "goe-status.synthetic.json", "invalid go-e snapshot"),
    (sma_reference, "sma-sunspec-701.synthetic.json", "invalid SMA SunSpec snapshot"),
)


def decode(adapter, example, as_of_s):
    """Decode an example that was captured at 100 and is valid for 10 seconds."""
    snapshot = json.loads((EXAMPLES / example).read_text(encoding="utf-8"))
    return adapter.decode_snapshot({**snapshot, "captured_s": 100, "as_of_s": as_of_s, "ttl_s": 10})


class SharedClock(unittest.TestCase):
    def assert_fresh(self, fresh, as_of_s):
        for adapter, example, _ in ADAPTERS:
            answer = decode(adapter, example, as_of_s)
            self.assertIs(answer["fresh"], fresh)
            for observation in answer["observations"].values():
                self.assertIs(observation["quality"] != "stale", fresh)
                self.assertTrue(fresh or observation["value"] is None)

    def test_clock_value_from_the_future_is_refused_as_before(self):
        for adapter, example, message in ADAPTERS:
            with self.subTest(example=example), self.assertRaisesRegex(ValueError, f"^{message}$"):
                decode(adapter, example, as_of_s=99)

    def test_old_clock_value_is_stale_as_before(self):
        self.assert_fresh(False, as_of_s=5000)

    def test_clock_value_exactly_at_the_limit_is_stale_as_before(self):
        self.assert_fresh(True, as_of_s=109)
        self.assert_fresh(False, as_of_s=110)
