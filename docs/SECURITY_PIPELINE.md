# Public security pipeline scope

Exact reviewed baseline: `3788bede5d74765203d0d1a2d49be153e6486a8a`. Existing CI is unchanged.

- GitHub-hosted Ubuntu 26.04, no home runner, secrets, production endpoints, or model weights.
- Gitleaks full history and worktree: immutable GHCR digest; redacted output; failures block.
- Local tracked regular UTF-8 source size, sensitive paths, and dependency admission guard. This narrow guard supplements, not replaces, Gitleaks.
- Python SAST: nine exact application modules, Semgrep, Bandit and Ruff. Existing reference tests remain unchanged. The tracked source guard admits only the nine root application modules, the explicit checked-in reference-test paths, and two security tooling scripts; new Python paths require reviewed scope updates. Only the exact root `pyproject.toml` is admitted; nested or alternate Python project manifests require reviewed dependency policy. Runtime Python dependencies are empty; setuptools>=61 is a build requirement, not a locked/audited toolchain. This lane does not install or package the project. Native Rattle syntax is not covered by those analyzers.
- SCA: no application dependency scan claim. New supported dependency manifests or changed declared Python/build requirements must update the lock and vulnerability audit policy. Native compiler/container/system dependencies are not assessed by the source gate.
- DAST: not applicable (no HTTP server/test target); synthetic stdio tests are not DAST. No live device tests.
- On canonical main push only after source gates pass: exact source archive + CycloneDX Syft source inventory + checksums + GitHub provenance attestation. This is not a runtime SBOM, release signing or production deployment.
- Native static analysis, dependency audit and artifact provenance must be added to actual pinned compiler/build lanes before production eligibility.
- First hosted run must verify scanner execution, rule compatibility, source inventory and signed attestations. No claim of execution until observed.
