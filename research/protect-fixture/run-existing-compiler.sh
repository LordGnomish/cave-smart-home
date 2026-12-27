#!/usr/bin/env bash
# Synthetic research only. Never bootstraps or fetches a compiler, never runs Bazel,
# never touches devices or production. Requires pre-existing verified compiler/artifacts.
set -euo pipefail
umask 077
if [ "$#" -ne 4 ]; then
  echo "usage: $0 /isolated/app-checkout EXPECTED_UPSTREAM_GIT_SHA EXPECTED_COMPILER_SHA256 /isolated/output-directory" >&2
  exit 2
fi
app=$(realpath "$1")
expected_upstream=$2
expected_compiler=$3
out=$(realpath "$4")
upstream=$(realpath "$app/../rattle")
module="$upstream/rattle"
src="$app/research/protect-fixture"
test "$app" != "$out" && test -d "$out" && test -z "$(ls -A "$out")"
test "$(git -C "$app" rev-parse HEAD)" = 61cd63a615ca7a497bd5f7e2fdd451c1d90b2d5e
test "$(git -C "$upstream" rev-parse HEAD)" = "$expected_upstream"
test "$expected_upstream" = 3237c1496bb7566637d2bacf51c67d8c984d4e56
test "$(git -C "$app" hash-object MODULE.bazel)" = 97ddbf4800084303f4f0eaed6309235d6b2f7683 || {
  echo "Module hash differs from reviewer-approved base; inspect before running." >&2
  exit 2
}
test "$(uname -m)" = x86_64
compiler="$module/build/rattle"
test -x "$compiler"
printf '%s  %s\n' "$expected_compiler" "$compiler" | sha256sum --check
test -f "$src/src/main.rs" && test -f "$src/conformance.py" && test -f "$src/contract.json" && test -f "$src/fixtures.json"
(cd "$src"; printf '%s\n' \
  'b44ea4ce52127368c4c0d4bf8574eb85c049794e895576a8bae8212a54ac542b  src/main.rs' \
  '63cc7e97029396333df1f374c755c252fd01650a82345855817c1d693e8d5263  conformance.py' \
  '1823293e798bf13d113e8a40b6f3ca170afd3ce97c2e461d6873593b085f7039  contract.json' \
  '0d822444cba9640db5164b7915ef918ce2f399a1eea40d20bc7d56760b1bb9f6  fixtures.json' | sha256sum --check)
libs=(core os access heap global alloc std)
args=()
evidence="$out/identity.sha256"
sha256sum "$compiler" "$src/src/main.rs" "$src/conformance.py" "$src/contract.json" "$src/fixtures.json" > "$evidence"
for c in "${libs[@]}"; do
  iface="$module/bazel-bin/library/$c/$c.rti"
  # Decline to build anything missing; these are the prebuilt library artifacts
  # required by the pinned documented direct unproved build path.
  test -s "$iface" && test -s "${iface%.rti}.rts" && test -s "${iface%.rti}.rtc"
  sha256sum "$iface" "${iface%.rti}.rts" "${iface%.rti}.rtc" >> "$evidence"
  args+=("$c=$iface")
done
mkdir "$out/home"
printf 'research-only; source=%s; upstream=%s; proof=disabled\n' "$(git -C "$app" rev-parse HEAD)" "$expected_upstream" | tee "$out/scope.txt"
timeout --signal=TERM --kill-after=10s 180s env -i PATH=/usr/bin:/bin LANG=C HOME="$out/home" \
  "$compiler" build --unproved --crate-name protect_fixture --output "$out/protect-fixture" \
  --library-crates core,os,access,heap,global,alloc,std "${args[@]}" \
  "protect_fixture=$src/src/main.rs,core,std" 2>&1 | tee "$out/native-build.txt"
test -x "$out/protect-fixture"
file "$out/protect-fixture" | tee "$out/native-file.txt"
sha256sum "$out/protect-fixture" | tee "$out/native-executable.sha256"
grep -Eq 'ELF 64-bit LSB (pie )?executable, x86-64' "$out/native-file.txt"
timeout 30s python3 -I "$src/conformance.py" "$out/protect-fixture" | tee "$out/protect-conformance.json"
python3 - "$out/protect-conformance.json" <<'PY'
import json,pathlib,sys
report=json.loads(pathlib.Path(sys.argv[1]).read_text())
if report != {'total':87,'pass':87,'failures':[]}:
    raise SystemExit(f'Protect gate mismatch: {report!r}')
PY
