"""Synthetic wire parser -> native gate -> exact room envelope. No live access."""
import subprocess,sys
from pathlib import Path
from check_room_client import parse,exact
root=Path(__file__).resolve().parents[1]
cases=parse((root/"fixtures/room-client-envelope-v1.json").read_text())["cases"]
if not (len(cases) == 10):
    raise AssertionError("fixture validation failed: 7")
if len(sys.argv)==3 and sys.argv[1]=="rattle":
    program=[sys.argv[2]]
    def args(i,identity):return [str(i),str(identity)]
    invalid=[[],["8","1"],["0","2"],["0"],["0","1","0"],["x","1"],["-1","1"]]
elif len(sys.argv)==4 and sys.argv[1]=="blood":
    probe=subprocess.run([sys.argv[2]],capture_output=True,timeout=10,check=True)
    if probe.stderr:raise SystemExit("FFI probe stderr")
    packed=[int(x) for x in probe.stdout.splitlines()]
    if packed!=[1876791,63,15,2560051,23,0,0,0]:raise SystemExit("FFI packed mismatch")
    program=[sys.argv[3],"hue-wire-room-client"]
    def args(i,identity):
        v=packed[i]
        return list(map(str,[v&1,(v>>1)&1,(v>>2)&1,(v>>3)&1,identity]))
    invalid=[[],["2","1","1","1","1"],["1","1","1","1","2"],["1","1","1","1"],["1","1","1","1","1","1"],["x","1","1","1","1"],["-1","1","1","1","1"]]
else:raise SystemExit("usage: rattle EXEC | blood PROBE EXEC")
mapping=[8,7,7,9,8,9,9,9]
for i in range(8):
    for identity in (0,1):
        p=subprocess.run(program+args(i,identity),capture_output=True,timeout=5,check=True)
        if p.stderr or len(p.stdout)>16384 or not exact(parse(p.stdout),cases[mapping[i] if identity else 9]):
            raise SystemExit(f"wire room envelope mismatch {i}/{identity}")
for argv in invalid:
    p=subprocess.run(program+argv,capture_output=True,timeout=5)
    if p.returncode!=2 or p.stdout:raise SystemExit(f"invalid argv emitted output {argv}")
print("16 actual native wire-to-room fixtures, 7 invalid CLI requests denied")
