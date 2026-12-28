"""Strict synthetic CLI fixture acceptance; no network or device I/O."""
import json,sys,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[1]
def dup(pairs):
    out={}
    for k,v in pairs:
        if k in out: raise ValueError("duplicate key")
        out[k]=v
    return out
def invalid(_):raise ValueError("nonfinite")
def parse(s):
    return json.loads(s,object_pairs_hook=dup,parse_constant=invalid)
def exact(a,b):
    if type(a) is bool or type(b) is bool:return type(a) is type(b) and a==b
    if type(a) in (int,float) and type(b) in (int,float):return a==b
    if type(a) is not type(b):return False
    if type(a) is dict:return set(a)==set(b) and all(exact(a[k],b[k]) for k in a)
    if type(a) is list:return len(a)==len(b) and all(exact(x,y) for x,y in zip(a,b, strict=True))
    return a==b
def main():
    if len(sys.argv)!=3 or sys.argv[2] not in ("rattle","blood"):raise SystemExit("usage: check_room_client.py EXEC rattle|blood")
    program=[sys.argv[1]]+(["room-client"] if sys.argv[2]=="blood" else [])
    fixtures=parse((root/"fixtures/room-client-envelope-v1.json").read_text())
    for i,expected in enumerate(fixtures["cases"]):
        p=subprocess.run(program+[str(i)],capture_output=True,timeout=3,check=False)
        if p.returncode!=0 or len(p.stdout)>16384 or p.stderr:raise SystemExit(f"valid case {i} execution failed")
        if not exact(parse(p.stdout),expected):raise SystemExit(f"case {i} exact fixture mismatch")
    rejects=0
    for args in [[str(i)] for i in fixtures["invalid_cases"]]+[[],["-1"],["x"],["0","1"]]:
        p=subprocess.run(program+args,capture_output=True,timeout=3,check=False)
        if p.returncode==0 or p.stdout:raise SystemExit("invalid request emitted output")
        rejects+=1
    print(f"Native room-client envelope: {len(fixtures['cases'])} exact JSON fixtures, {rejects} invalid rejected")
if __name__=="__main__":main()
