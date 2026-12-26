"""Shared test-only admission helpers. No production adapter behavior."""
import os
from pathlib import Path
import tempfile
import threading


def assert_fifo_rejected(test, loader, expected_message, adapter):
    """Assert a loader rejects a FIFO promptly with its established error."""
    with tempfile.TemporaryDirectory() as tmp:
        fifo = Path(tmp) / "snapshot.fifo"
        os.mkfifo(fifo)
        outcome = []

        def call():
            try:
                loader(fifo)
            except ValueError as error:
                outcome.append(error)

        thread = threading.Thread(target=call, daemon=True)
        thread.start()
        thread.join(5)
        test.assertFalse(thread.is_alive(), f"{adapter} admission blocked on FIFO")
    test.assertEqual(len(outcome), 1)
    test.assertEqual(str(outcome[0]), expected_message)
