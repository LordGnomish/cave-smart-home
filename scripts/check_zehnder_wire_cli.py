#!/usr/bin/env python3
"""Compare actual native processes against common vectors and separate byte oracle."""
import json
import pathlib
import random
import struct
import subprocess
import sys

binary = str(pathlib.Path(sys.argv[1]).resolve())
prefix = [binary] + sys.argv[2:]
fixture = pathlib.Path(__file__).resolve().parents[1] / "fixtures" / "zehnder-wire-v1.json"
cases = json.loads(fixture.read_text())["cases"]
def result(code, kind=0, negative=False, magnitude=0):
    return {"code":code,"kind":kind,"negative":negative,"magnitude":magnitude,"mode":"shadow_only"}
def oracle(v):
    fc, address, length, hi, lo, profile, fresh = v
    if not profile:
        return result(3)
    if (fc,address)==(2,4):
        if length!=1 or hi not in (0,1) or lo!=0:
            return result(2)
        return result(0,2,False,hi) if fresh else result(4)
    if fc!=4 or address not in range(7,27):
        return result(3)
    if length!=2:
        return result(2)
    raw=bytes((hi,lo))
    value=struct.unpack(">h" if address in range(8,13) else ">H",raw)[0]
    if address in range(13,18) and value>100:
        return result(2)
    if not fresh:
        return result(4)
    return result(0,int(address in range(8,13)),value<0,abs(value))
def as_args(v):
    return [str(int(x)) for x in v]
def verify(name,v,want):
    p=subprocess.run(prefix+as_args(v),capture_output=True,text=True,timeout=5)
    assert p.returncode==0 and p.stderr=="" and len(p.stdout.splitlines())==1,(name,p.returncode,p.stdout,p.stderr)
    got=json.loads(p.stdout)
    assert type(got) is dict and got==want and all(type(got[k]) is type(want[k]) for k in want),(name,got,want)
for c in cases:
    want=result(*c["expected"])
    assert oracle(c["input"])==want,c["name"]
    verify(c["name"],c["input"],want)
rng=random.Random(137)
for i in range(128):
    fc,address=rng.choice([(4,a) for a in range(7,27)]+[(2,4),(3,7),(4,65535),(2,5)])
    length=rng.choice([1,2,2,2,0,3]) if fc==4 else rng.choice([1,1,1,2,0])
    hi,lo=rng.randrange(256),rng.randrange(256)
    if fc==2 and i%3==0:
        hi,lo=rng.randrange(2),0
    if address in range(13,18) and i%3==0:
        hi,lo=0,rng.randrange(101)
    v=[fc,address,length,hi,lo,rng.choice([True,True,False]),rng.choice([True,True,False])]
    verify("oracle_"+str(i),v,oracle(v))
base=["4","18","2","1","0","1","1"]
bad=[[],base[:-1],base+["0"],base+["not_numeric"]]
for idx,wrong in [(0,"256"),(1,"65536"),(2,"256"),(3,"256"),(4,"256"),(5,"2"),(6,"2"),(0,"-1"),(1,"4294967296"),(3,"+1"),(4,"-0"),(5,"01"),(6,"1 "),(0," 4"),(1,"018"),(2,"1e0"),(3,"0x1"),(4,""),(0,"x"),(6,"true"),(0,"999999999999999999999999")]:
    row=base.copy()
    row[idx]=wrong
    bad.append(row)
for v in bad:
    p=subprocess.run(prefix+v,capture_output=True,text=True,timeout=5)
    assert p.returncode==2 and p.stdout=="",(v,p.returncode,p.stdout,p.stderr)
print(f"Zehnder typed wire CLI: {len(cases)} shared + 128 byte-oracle + {len(bad)} malformed = {len(cases)+128+len(bad)} PASS")
