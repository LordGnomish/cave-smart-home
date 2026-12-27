import unittest
from check_repository import GuardError, source_path, check_text, check_dependency_policy, APPLICATION_MODULES, HAS_PYTHON_REFERENCE

class GuardTests(unittest.TestCase):
    def test_denies_artifacts(self):
        for path in ("models/demo", "demo.gguf", ".env", "generated/eval.jsonl", "weights/model.bin", "secrets.txt", "foo.pyc", "requirements.txt", "uv.lock", "x.sqlite3", "../bad.py", "Cargo.toml", "package-lock.json", "Dockerfile"):
            with self.subTest(path=path), self.assertRaises(GuardError):
                source_path(path)
    def test_normal_source_paths(self):
        for path in ("src/reconciler.rt", ".github/workflows/security.yml", "docs/architecture.md", "examples/synthetic.json"):
            self.assertEqual(source_path(path).as_posix(), path)
    def test_synthetic_secret_pattern(self):
        self.assertIn("github-token", check_text("example.md", b"gh" + b"p_" + b"A" * 36))
    def test_nonstdlib_import(self):
        self.assertIn("non-stdlib application import", check_text("example.py", b"import imaginary_dependency\n"))
        self.assertEqual(check_text("example.py", b"import json\n"), [])
    def test_dependency_changes_fail_closed(self):
        for raw in (b'[project]\ndependencies=["example"]\n', b'[project]\ndependencies=[]\n', b'[project]\nname="fixture"\n'):
            with self.subTest(raw=raw), self.assertRaises(GuardError):
                check_dependency_policy(raw)
    def test_exact_runtime_and_build_scope(self):
        from pathlib import Path
        raw=Path(__file__).resolve().parents[1].joinpath("pyproject.toml").read_bytes()
        check_dependency_policy(raw)
        with self.assertRaises(GuardError):
            check_dependency_policy(raw.replace(b"setuptools>=61",b"setuptools"))
