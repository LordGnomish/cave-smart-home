import unittest
import tempfile
from pathlib import Path
from run_program import run_program
from check_repository import GIT, GuardError, source_path, check_text, check_dependency_policy, APPLICATION_MODULES, HAS_PYTHON_REFERENCE, APPROVED_PYTHON_PATHS, run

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

    def test_scanner_scope_matches_repository_admission(self):
        from check_scan_paths import EXPECTED
        self.assertEqual(len(EXPECTED),len(set(EXPECTED)))
        self.assertEqual(APPROVED_PYTHON_PATHS, frozenset(EXPECTED))
        with self.assertRaises(GuardError):
            source_path('research/hue_direct/unreviewed.py')

    def test_exact_python_scope(self):
        for path in APPROVED_PYTHON_PATHS:
            with self.subTest(path=path):self.assertEqual(source_path(path).as_posix(),path)
        self.assertEqual(source_path('pyproject.toml').as_posix(),'pyproject.toml')
        for path in ('extra/pyproject.toml','PyProject.toml','extra/runtime.py','src/plug.py','tests/new_test.py','tests/nested/test_fixture.py','security/new_tool.py','unknown.py','extra/foo.PY','extra/foo.pyw','extra/foo.pyi'):
            with self.subTest(path=path),self.assertRaises(GuardError):source_path(path)
    def test_actual_tracked_scope_admission(self):
        root_manifest=Path(__file__).resolve().parents[1].joinpath('pyproject.toml').read_bytes()
        for forbidden in ('extra/pyproject.toml','extra/runtime.py','requirements.txt'):
            with self.subTest(forbidden=forbidden),tempfile.TemporaryDirectory() as td:
                root=Path(td).resolve();run_program([GIT,'init','-q',td],check=True,timeout=15)
                (root/'pyproject.toml').write_bytes(root_manifest)
                (root/'tests').mkdir();(root/'tests/test_reference.py').write_text('import unittest\n')
                run_program([GIT,'-C',td,'add','.'],check=True,timeout=15);run(root)
                target=root/forbidden;target.parent.mkdir(parents=True,exist_ok=True)
                target.write_text('[project]\ndependencies=["fixture"]\n' if forbidden.endswith('.toml') else 'import imaginary_dependency\n')
                run_program([GIT,'-C',td,'add','.'],check=True,timeout=15)
                with self.assertRaises(SystemExit) as exc:run(root)
                self.assertEqual(exc.exception.code,1)
