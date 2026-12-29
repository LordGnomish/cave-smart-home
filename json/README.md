# A strict and bounded reader for JSON

`read` takes bytes and limits. It gives a document, or the reason why there is none: no JSON, too much, or a key twice. `first` gives the whole document as a value, `key` and `place` look something up in it, and `hundredths` makes 4250 out of 42.5.

**Proved, for all bytes and all limits**
- Each function ends, never stops the program, and has no way to a clock, a network or a file. No proof sees how much stack or memory is left, so `deep` ends at 255.
- Nothing comes out for more bytes than the limit, with more values than the limit, or for bytes that are no UTF-8. No text or key is read that is longer than the limit.
- `hundredths` is never further away from the number than one half of a hundredth. A number below zero has none. -0 is not below zero and gives 0.
- `key` finds only what has this key, and only in an object. `place` finds only something in a list. What is no text gives no text, and the same goes for a number and a truth.

**Only tested:** that all of JSON is taken and nothing else, that texts and numbers come out as they were meant, that a key twice is refused, the limits for `deep`, a list and the keys, and that a look-up finds what is there. `json_test` has the examples. `tests/test_json_like_python.py` compares 5000 documents with Python.

**Limits for a bridge (`BRIDGE`):** 1048576 bytes, 12 lists and objects inside of each other, 200000 values, 1024 in a list, 64 keys in an object, 4096 bytes in a text or a key. A number has no limit of its own.
