"""Native research public-source and dependency boundary; no package installation.

A small complementary local check, NOT a replacement for a full secret scanner.
Only tracked regular files are inspected; do not print secret values.
"""
from __future__ import annotations

import ast
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import sys
import tomllib

from run_program import ProgramError, run_program

GIT = shutil.which("git")
MAX_FILE = 1_048_576
MAX_TOTAL = 20 * MAX_FILE
BANNED_PARTS = frozenset({
    "models", "weights", "checkpoints", "runs", "outputs",
    "generated", "data", "wandb", ".cache", "__pycache__", ".venv", "venv",
})
BANNED_SUFFIXES = frozenset({
    ".key", ".pem", ".p12", ".pfx", ".safetensors", ".gguf", ".bin",
    ".pt", ".pth", ".ckpt", ".npz", ".jsonl", ".log", ".onnx",
    ".h5", ".mlmodel", ".sqlite", ".sqlite3", ".pyc",
})
DEPENDENCY_FILES = re.compile(
    r"(?i)(?:requirements[^/]*\.(?:txt|in|lock)|poetry\.lock|uv\.lock|Pipfile(?:\.lock)?|setup\.py|setup\.cfg|environment\.ya?ml|pdm\.lock|conda-lock\.ya?ml|Cargo\.(?:toml|lock)|package(?:-lock)?\.json|pnpm-lock\.yaml|yarn\.lock|go\.(?:mod|sum)|Package\.(?:swift|resolved)|Gemfile(?:\.lock)?|composer\.(?:json|lock)|blood\.toml|rattle\.toml|Dockerfile(?:\..*)?)\Z"
)
# Rust lives only in these folders. Each has a Cargo.toml and its Cargo.lock.
RUST_FOLDERS = frozenset({'decisions', 'house', 'hue-reader'})
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
# The one library that builds the Python reference. pyproject.toml names it, and requirements.txt has its checksum.
BUILDS = "setuptools==84.2.1"
# The tables that a Cargo.toml may have here. The others can bring packages: build-dependencies, target, patch, replace and
# workspace. And what may be said about a package: no git, no other registry, no other name, no workspace.
CARGO_TABLES = frozenset({'package', 'lints', 'profile', 'dependencies', 'dev-dependencies'})
CARGO_PACKAGE = frozenset({'name', 'edition', 'license'})
CARGO_WORDS = frozenset({'version', 'features', 'default-features'})
APPLICATION_MODULES = frozenset({'idm_reference', 'hue_reference', 'goe_reference', 'mcp_reference', 'homeassistant_reference', 'zehnder_reference', 'adapter_envelope', 'sma_reference', 'reconcile'})
HAS_PYTHON_REFERENCE = True
# Tests and tools are not part of the nine application modules.
REFERENCE_TESTS = frozenset({
    'tests/admission_support.py', 'tests/test_config_bounds.py',
    'tests/test_goe_decoder_contract.py', 'tests/test_homeassistant_observation_contract.py',
    'tests/test_hue_decoder_contract.py', 'tests/test_hue_reference.py',
    'tests/test_idm_decoder_contract.py', 'tests/test_idm_mcp_projection.py',
    'tests/test_json_like_python.py',
    'tests/test_malformed_startup_rejection.py', 'tests/test_mcp_readonly_smoke.py',
    'tests/test_mcp_stdio_framing.py', 'tests/test_native_tests.py', 'tests/test_plain_rust.py',
    'tests/test_planner_safety_guards.py',
    'tests/test_reference.py', 'tests/test_shared_clock.py', 'tests/test_sma_decoder_contract.py',
    'tests/test_zehnder_decoder_contract.py', 'tests/test_zehnder_mcp_projection.py',
    'tests/test_zehnder_room_humidity_projection.py',
})
GUARD_TOOLS = frozenset({'security/check_repository.py', 'security/test_repository_guard.py',
                         'security/check_scan_paths.py', 'security/test_check_scan_paths.py',
                         'security/run_program.py', 'security/test_run_program.py',
                         'security/test_two_lists.py', 'scripts/native_tests.py', 'scripts/plain_rust.py'})
# The check of the whole running house from outside, and the contract that it holds the house to.
CHECK_OF_THE_HOUSE = frozenset({'contracts/home_2.py', 'house/check/watch.py', 'house/check/test_watch.py',
                                'house/check/whole_house.py', 'house/check/test_whole_house.py'})
# What brings a new version onto the machine at home. The owner starts it as root.
DEPLOYMENT = frozenset({'deploy/house_release.py', 'deploy/release_trial.py', 'deploy/check/on_a_machine.py',
                        'deploy/check/then_answers.py', 'deploy/check/then_closed.py', 'deploy/check/then_lamps.py',
                        'deploy/check/then_settled.py', 'deploy/test_end_seen.py',
                        'deploy/test_house_release.py', 'deploy/test_house_release_not_well.py', 'deploy/test_put_refuses.py',
                        'deploy/test_settle.py', 'deploy/test_stopped.py', 'deploy/test_take_forward.py', 'deploy/test_take_list.py',
                        'deploy/test_take_refuses.py', 'deploy/test_what_is_needed.py'})
# The scanners get two lists with rules of their own. Those for the references are stricter.
REFERENCES = frozenset(f'{m}.py' for m in APPLICATION_MODULES)
HELPERS = REFERENCE_TESTS | GUARD_TOOLS | CHECK_OF_THE_HOUSE | DEPLOYMENT
APPROVED_PYTHON_PATHS = REFERENCES | HELPERS

RULES = (
    ("private-key", re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |DSA |PGP )?PRIVATE KEY-----")),
    ("github-token", re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,})\b")),
    ("aws-key", re.compile(r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b")),
    ("slack-token", re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{20,}\b")),
    ("literal-credential", re.compile(
        r"""(?ix)\b(?:api[_-]?key|client[_-]?secret|access[_-]?token|password)\s*[:=]\s*['"][A-Za-z0-9_./+\-=]{12,}['"]"""
    )),
)


class GuardError(ValueError):
    pass


def is_rust_manifest(p: PurePosixPath) -> bool:
    return p.parent.as_posix() in RUST_FOLDERS and p.name in {"Cargo.toml", "Cargo.lock"}


def source_path(path: str) -> PurePosixPath:
    p = PurePosixPath(path)
    if p.is_absolute() or path != p.as_posix() or any(x in (".", "..") for x in p.parts):
        raise GuardError("noncanonical tracked path")
    if len(path) > 512 or any(ord(c) < 32 or ord(c) == 127 for c in path):
        raise GuardError("invalid tracked path")
    low = p.name.lower()
    if any(part.lower() in BANNED_PARTS for part in p.parts):
        raise GuardError("private/generated path")
    if p.suffix.lower() in BANNED_SUFFIXES or low.startswith((".env", "credentials", "secrets")):
        raise GuardError("private/secret/model artifact path")
    if low == "pyproject.toml" and path != "pyproject.toml":
        raise GuardError("additional Python manifest requires approved lock/audit update")
    if p.suffix.lower() in {".py", ".pyw", ".pyi"} and path not in APPROVED_PYTHON_PATHS:
        raise GuardError("new Python source/tool requires explicit scanner scope")
    if low == "build.rs":
        raise GuardError("a program that Cargo runs while it builds")
    if any(part.lower() == ".cargo" for part in p.parts):
        raise GuardError("a setting of Cargo could fetch packages from somewhere else")
    if DEPENDENCY_FILES.fullmatch(p.name) and not is_rust_manifest(p) and path != "requirements.txt":
        raise GuardError("dependency manifest requires approved lock/audit update")
    return p


def check_text(path: str, data: bytes) -> list[str]:
    if len(data) > MAX_FILE or b"\x00" in data:
        raise GuardError("oversized or non-text tracked file")
    text = data.decode("utf-8", errors="strict")
    # A Python file without the ending .py starts with a line that names Python.
    if re.match("#!.*python", text) and path not in APPROVED_PYTHON_PATHS:
        raise GuardError("new Python source/tool requires explicit scanner scope")
    findings = [name for name, regex in RULES if regex.search(text)]
    if path.endswith(".py") and "/" not in path:
        tree = ast.parse(text, filename=path)
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                modules = [name.name.split(".")[0] for name in node.names]
            elif isinstance(node, ast.ImportFrom) and node.level == 0:
                modules = [str(node.module).split(".")[0]]
            else:
                continue
            if any(m not in sys.stdlib_module_names and m not in APPLICATION_MODULES for m in modules):
                findings.append("non-stdlib application import")
    return findings


def check_dependency_policy(raw: bytes) -> None:
    config = tomllib.loads(raw.decode("utf-8"))
    project = config.get("project")
    if type(project) is not dict or project.get("dependencies") != []:
        raise GuardError("nonzero/missing/dynamic application dependency declaration")
    if project.get("optional-dependencies") or project.get("dynamic"):
        raise GuardError("optional/dynamic dependencies require a lock and SCA gate")
    if config.get("build-system") != {"requires": [BUILDS], "build-backend": "setuptools.build_meta"} or "dependency-groups" in config:
        raise GuardError("build/dependency changes require a lock and SCA gate")
    if set(config.get("tool", {}).get("setuptools", {}).get("py-modules", [])) != APPLICATION_MODULES:
        raise GuardError("module declaration changed; update scanner scope")


def check_what_builds(raw: bytes) -> None:
    lines = [line for line in raw.decode("utf-8").splitlines() if not line.startswith("#")]
    if not re.fullmatch(re.escape(BUILDS) + r" \\\n    --hash=sha256:[0-9a-f]{64}", "\n".join(lines)):
        raise GuardError("requirements.txt has the one library that builds the reference, with its checksum, and nothing else")


def packages_of_ours(manifest: dict, folders: set[str]) -> set[str]:
    """This package, and each Rust folder of this repository that its Cargo.toml names with a path."""
    if not manifest.keys() <= CARGO_TABLES or not manifest["package"].keys() <= CARGO_PACKAGE:
        raise GuardError("something in a Cargo.toml can bring packages or run a program, and nobody has looked at it yet")
    ours = {manifest["package"]["name"]}
    for name, how in [*manifest.get("dependencies", {}).items(), *manifest.get("dev-dependencies", {}).items()]:
        if isinstance(how, str) or how.keys() <= CARGO_WORDS:
            continue
        if how != {"path": f"../{name}"} or name not in folders:
            raise GuardError("a package in a Cargo.toml comes from crates.io, or from a Rust folder here by its own name")
        ours.add(name)
    return ours


def check_rust_packages(manifests: dict[str, bytes]) -> None:
    """Every package in a Cargo.lock comes from crates.io and has a checksum, or it is one of ours and stands there once."""
    folders = {name.rpartition("/")[0] for name in manifests}
    for folder in folders:
        if not {f"{folder}/Cargo.toml", f"{folder}/Cargo.lock"} <= manifests.keys():
            raise GuardError("Cargo.toml and Cargo.lock belong together")
        manifest, lock = (tomllib.loads(manifests[f"{folder}/Cargo.{end}"].decode("utf-8")) for end in ("toml", "lock"))
        without_source = []
        for package in lock["package"]:
            if "source" not in package:
                without_source.append(package["name"])
            elif package["source"] != CRATES_IO or not re.fullmatch("[0-9a-f]{64}", package.get("checksum", "")):
                raise GuardError("a Rust package is not from crates.io or has no checksum")
        if sorted(without_source) != sorted(packages_of_ours(manifest, folders)):
            raise GuardError("a Rust package is not from crates.io, and not ours either, or it is ours and not there once")
        if manifest["package"]["name"] != folder:
            raise GuardError("a Rust package has the name of its folder")


def tracked_files(root: Path) -> list[tuple[str, str]]:
    # Fixed local git metadata command only. This is repository guard tooling,
    # separate from the application and never driven by model prompts.
    result = run_program(
        [GIT, "-C", str(root), "ls-files", "--stage", "-z"],
        check=True, capture_output=True, timeout=15,
    )
    files = []
    for item in result.stdout.split(b"\x00"):
        if not item:
            continue
        meta, rawpath = item.split(b"\t", 1)
        mode, _, stage = meta.decode("ascii").split(" ")
        if mode not in {"100644", "100755"} or stage != "0":
            raise GuardError("tracked symlink, submodule or conflict")
        files.append((mode, rawpath.decode("utf-8", errors="strict")))
    if not files:
        raise GuardError("no tracked files")
    return files


def run(root: Path) -> None:
    total = 0
    findings = []
    raw_project = None
    has_what_builds = False
    rust = {}
    for _, name in tracked_files(root):
        try:
            src = source_path(name)
            if not HAS_PYTHON_REFERENCE and not (src.suffix == ".md" or name in {"LICENSE", ".gitignore"} or name.startswith(("security/", ".github/workflows/"))):
                raise GuardError("new runtime source requires explicit security coverage")
            path = root.joinpath(*src.parts)
            # Do not follow tracked symlinks or symlinked parents.
            if path.resolve(strict=True) != path or not stat.S_ISREG(path.lstat().st_mode):
                raise GuardError("non-regular tracked path")
            if path.stat().st_size > MAX_FILE:
                raise GuardError("oversized tracked file")
            with path.open("rb") as f:
                data = f.read(MAX_FILE + 1)
            total += len(data)
            if total > MAX_TOTAL:
                raise GuardError("tracked scan size limit")
            for finding in check_text(name, data):
                findings.append((name, finding))
            if name == "pyproject.toml":
                raw_project = data
            if name == "requirements.txt":
                check_what_builds(data)
                has_what_builds = True
            if is_rust_manifest(src):
                rust[name] = data
        except (OSError, UnicodeError, GuardError, SyntaxError) as exc:
            # Print path/rule only, never matched secret or file contents.
            reason = str(exc) if isinstance(exc, GuardError) else type(exc).__name__
            findings.append((name, reason))
    try:
        check_rust_packages(rust)
    except (LookupError, TypeError, ValueError) as exc:
        findings.append(("Cargo.lock", str(exc) if isinstance(exc, GuardError) else type(exc).__name__))
    if HAS_PYTHON_REFERENCE and raw_project is None:
        findings.append(("pyproject.toml", "missing dependency declaration"))
    elif HAS_PYTHON_REFERENCE and not has_what_builds:
        findings.append(("requirements.txt", "missing or not right"))
    elif HAS_PYTHON_REFERENCE:
        try:
            check_dependency_policy(raw_project)
        except (GuardError, ValueError, UnicodeError):
            findings.append(("pyproject.toml", "dependency policy needs approved lock + SCA"))
    if findings:
        for path, rule in findings:
            print(f"DENY {path!r}: {rule}", file=sys.stderr)
        raise SystemExit(1)
    print("Tracked source/public-data boundary passed.")
    if HAS_PYTHON_REFERENCE:
        print("SCA: zero Python application dependencies; build tooling and native compiler are not covered. No package build/install in this lane.")
    else:
        print("SCA: N/A on documentation-only main; runtime source introduction requires updated coverage.")


if __name__ == "__main__":
    try:
        # Derive repository root from this checked-in script, not input arguments.
        run(Path(__file__).resolve().parents[1])
    except (OSError, ProgramError, UnicodeError, GuardError, ValueError) as exc:
        # Avoid dumping underlying subprocess stderr or raw data.
        print(f"Repository guard failed: {type(exc).__name__}", file=sys.stderr)
        raise SystemExit(1)
