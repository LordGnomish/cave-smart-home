import unittest
import tempfile
from pathlib import Path
from run_program import run_program
from check_repository import GIT, GuardError, source_path, check_text, check_dependency_policy, check_what_builds, APPLICATION_MODULES, HAS_PYTHON_REFERENCE, APPROVED_PYTHON_PATHS, check_rust_packages, run

class GuardTests(unittest.TestCase):
    def test_denies_artifacts(self):
        for path in ("models/demo", "demo.gguf", ".env", "generated/eval.jsonl", "weights/model.bin", "secrets.txt", "foo.pyc", "requirements-dev.txt", "extra/requirements.txt", "Requirements.txt", "uv.lock", "x.sqlite3", "../bad.py", "Cargo.toml", "package-lock.json", "Dockerfile"):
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
            check_dependency_policy(raw.replace(b"setuptools==84.2.1",b"setuptools"))
    def test_what_builds_the_reference_has_one_version_and_a_checksum(self):
        raw=Path(__file__).resolve().parents[1].joinpath("requirements.txt").read_bytes()
        check_what_builds(raw)
        lock=raw[raw.index(b"setuptools"):]
        for other in (b"",b"# nothing\n",b"setuptools==84.2.1\n",lock.replace(b"84.2.1",b"84.2.0"),lock.replace(b"==",b">="),lock[:-2],raw+b"wheel==0.45.1\n",
                      raw+lock,b"-r other.txt\n"+raw,b"--index-url https://example.com/simple\n"+raw):
            with self.subTest(other=other),self.assertRaises(GuardError):
                check_what_builds(other)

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
        root_manifest,builds=(Path(__file__).resolve().parents[1].joinpath(name).read_bytes() for name in ('pyproject.toml','requirements.txt'))
        for forbidden in ('extra/pyproject.toml','extra/runtime.py','extra/requirements.txt','requirements.txt'):
            with self.subTest(forbidden=forbidden),tempfile.TemporaryDirectory() as td:
                root=Path(td).resolve();run_program([GIT,'init','-q',td],check=True,timeout=15)
                (root/'pyproject.toml').write_bytes(root_manifest);(root/'requirements.txt').write_bytes(builds)
                (root/'tests').mkdir();(root/'tests/test_reference.py').write_text('import unittest\n')
                run_program([GIT,'-C',td,'add','.'],check=True,timeout=15);run(root)
                target=root/forbidden;target.parent.mkdir(parents=True,exist_ok=True)
                target.write_text('[project]\ndependencies=["fixture"]\n' if forbidden.endswith('.toml') else 'import imaginary_dependency\n')
                run_program([GIT,'-C',td,'add','.'],check=True,timeout=15)
                with self.assertRaises(SystemExit) as exc:run(root)
                self.assertEqual(exc.exception.code,1)


MANIFEST = b'[package]\nname = "hue-reader"\n'
OTHER = """
[[package]]
name = "other"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "%s"
""" % ("0a" * 32)
LOCK = '[[package]]\nname = "hue-reader"\nversion = "0.1.0"\n' + OTHER
HOUSE_ONLY = '[[package]]\nname = "house"\nversion = "0.0.0"\n' + OTHER
HOUSE_LOCK = HOUSE_ONLY + '[[package]]\nname = "decisions"\nversion = "0.0.0"\n'


class RustTests(unittest.TestCase):
    def test_cargo_files_only_in_a_folder_for_rust(self):
        for path in ('hue-reader/Cargo.toml', 'hue-reader/Cargo.lock', 'hue-reader/src/lib.rs'):
            self.assertEqual(source_path(path).as_posix(), path)
        for path in ('Cargo.lock', 'other/Cargo.toml', 'hue-reader/inner/Cargo.toml', 'hue-reader/cargo.toml',
                     '.cargo/config.toml', 'hue-reader/.cargo/config.toml', 'hue-reader/.Cargo/config'):
            with self.subTest(path=path), self.assertRaises(GuardError):
                source_path(path)

    def check(self, lock, manifest=MANIFEST):
        check_rust_packages({'hue-reader/Cargo.toml': manifest, 'hue-reader/Cargo.lock': lock.encode()})

    def test_package_from_crates_io_with_its_checksum(self):
        self.check(LOCK)
        check_rust_packages({})

    def test_package_from_elsewhere_or_without_a_right_checksum_is_red(self):
        for old, new in (('registry+https://github.com/rust-lang/crates.io-index', 'git+https://example.com/other#0a'),
                         ('registry+https://github.com/rust-lang/crates.io-index', 'registry+https://example.com/index'),
                         ('source = "registry+https://github.com/rust-lang/crates.io-index"\n', ''),
                         ('checksum = "%s"\n' % ('0a' * 32), ''), ('0a' * 32, '0a' * 31), ('0a' * 32, '0G' * 32)):
            with self.subTest(new=new), self.assertRaisesRegex(GuardError, 'crates.io'):
                self.check(LOCK.replace(old, new))
        # Our own name does not help a package from elsewhere, and a package without a source is only our own.
        with self.assertRaisesRegex(GuardError, 'crates.io'):
            self.check(LOCK + OTHER.replace('other', 'hue-reader').replace('registry+', 'git+'))
        with self.assertRaisesRegex(GuardError, 'crates.io'):
            self.check(LOCK, b'[package]\nname = "another"\n')

    def check_house(self, manifest, lock=HOUSE_LOCK, name='decisions'):
        """A house that uses the package of another folder here."""
        files = {'decisions/Cargo.toml': f'[package]\nname = "{name}"\n', 'decisions/Cargo.lock': f'[[package]]\nname = "{name}"\nversion = "0.0.0"\n',
                 'house/Cargo.toml': manifest if '[package]' in manifest else '[package]\nname = "house"\n' + manifest, 'house/Cargo.lock': lock}
        check_rust_packages({file: text.encode() for file, text in files.items()})

    def test_package_of_another_folder_only_by_a_path_that_leads_to_it(self):
        self.check_house('[dependencies]\ndecisions = { path = "../decisions" }\n')
        self.check_house('[dev-dependencies.decisions]\npath = "../decisions"\n')
        self.check_house('[dependencies.decisions]\npath = "../decisions"\n[dev-dependencies.decisions]\npath = "../decisions"\n')
        for wanted in ('{ path = "../../decisions" }', '{ path = "/tmp/decisions" }', '{ path = "../house" }',
                       '{ path = "../decisions", version = "1.0" }', '{ path = "../decisions", package = "other" }'):
            for table in ('dependencies', 'dev-dependencies'):
                with self.subTest(wanted=wanted, table=table), self.assertRaisesRegex(GuardError, 'by its own name'):
                    self.check_house(f'[{table}]\ndecisions = {wanted}\n')
        with self.assertRaisesRegex(GuardError, 'by its own name'):
            self.check_house('[dependencies]\nhue = { path = "../hue" }\n')
        # Without the path nobody has said that this package is ours.
        with self.assertRaisesRegex(GuardError, 'crates.io'):
            self.check_house('[dependencies]\ndecisions = "1.0"\n')

    def test_a_package_has_the_name_of_its_folder(self):
        with self.assertRaisesRegex(GuardError, 'the name of its folder'):
            self.check_house('[dependencies]\ndecisions = { path = "../decisions" }\n', name='another')

    def test_what_can_bring_packages_or_run_a_program_is_red_until_somebody_has_looked_at_it(self):
        self.check_house('[dependencies]\nother = { version = "1.0", features = ["std"], default-features = false }\n', HOUSE_ONLY)
        for table in ('[build-dependencies]\nother = "1.0"', '[target."cfg(unix)".dependencies]\nother = "1.0"',
                      '[patch.crates-io]\nother = "1.0"', '[replace]\n"other:1.0.0" = "1.0"', '[workspace]',
                      '[dev_dependencies]\nother = "1.0"', '[package]\nname = "house"\nbuild = "make.rs"',
                      '[package]\nname = "house"\nworkspace = "../other"', '[package]\nname = "house"\nlinks = "other"'):
            with self.subTest(table=table), self.assertRaisesRegex(GuardError, 'nobody has looked at it'):
                self.check_house(table + '\n', HOUSE_ONLY)
        for path in ('house/build.rs', 'house/src/Build.rs'):
            with self.subTest(path=path), self.assertRaisesRegex(GuardError, 'while it builds'):
                source_path(path)

    def test_a_package_from_somewhere_else_is_red_whatever_the_lock_file_says(self):
        for how in ('git = "https://example.com/other"', 'version = "1.0", registry = "elsewhere"', 'workspace = true',
                    'version = "1.0", package = "another"', 'version = "1.0", registry-index = "https://example.com"'):
            for table in ('dependencies', 'dev-dependencies'):
                with self.subTest(how=how, table=table), self.assertRaisesRegex(GuardError, 'by its own name'):
                    self.check_house(f'[{table}]\nother = {{ {how} }}\n', HOUSE_ONLY)

    def test_each_package_of_ours_stands_in_the_lock_file_once(self):
        ours = '[dependencies]\ndecisions = { path = "../decisions" }\n'
        twice = HOUSE_LOCK + '[[package]]\nname = "decisions"\nversion = "2.0.0"\n'
        for lock in (twice, HOUSE_ONLY, OTHER):
            with self.subTest(lock=lock), self.assertRaisesRegex(GuardError, 'not there once'):
                self.check_house(ours, lock)

    def test_whole_repository_with_rust(self):
        project, builds = (Path(__file__).resolve().parents[1].joinpath(name).read_text() for name in ('pyproject.toml', 'requirements.txt'))
        good = {'pyproject.toml': project, 'requirements.txt': builds, 'hue-reader/Cargo.toml': MANIFEST.decode(), 'hue-reader/Cargo.lock': LOCK}
        for name, text in ((None, None), ('hue-reader/Cargo.lock', None), ('hue-reader/Cargo.toml', None),
                           ('hue-reader/Cargo.lock', LOCK.replace('0a', '')), ('hue-reader/Cargo.lock', 'package = 1\n'),
                           ('hue-reader/Cargo.lock', '[['), ('requirements.txt', None), ('requirements.txt', builds.replace('==', '>='))):
            with self.subTest(name=name, text=text), tempfile.TemporaryDirectory() as folder:
                root = Path(folder).resolve()
                (root / 'hue-reader').mkdir()
                for file, content in {**good, name: text}.items():
                    if content is not None:
                        (root / file).write_text(content)
                run_program([GIT, 'init', '-q', folder], check=True, timeout=15)
                run_program([GIT, '-C', folder, 'add', '.'], check=True, timeout=15)
                if name is None:
                    run(root)
                    continue
                with self.assertRaises(SystemExit):
                    run(root)
