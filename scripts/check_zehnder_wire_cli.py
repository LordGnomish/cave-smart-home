#!/usr/bin/env python3
"""Compare actual native processes against common vectors and separate byte oracle."""
import json
import pathlib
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
    if not (p.returncode == 0 and p.stderr == '' and (len(p.stdout.splitlines()) == 1)):
        raise AssertionError("fixture validation failed: 39")
    got=json.loads(p.stdout)
    if not (type(got) is dict and got == want and all((type(got[k]) is type(want[k]) for k in want))):
        raise AssertionError("fixture validation failed: 41")
for c in cases:
    want=result(*c["expected"])
    if not (oracle(c['input']) == want):
        raise AssertionError("fixture validation failed: 44")
    verify(c["name"],c["input"],want)
# Frozen synthetic seed-137 vectors; no runtime pseudo-random dependency.
frozen = (
    (4, 9, 2, 209, 166, True, True),
    (4, 22, 2, 5, 207, False, True),
    (4, 19, 0, 242, 69, True, False),
    (4, 23, 2, 1, 13, False, False),
    (4, 11, 2, 184, 90, True, True),
    (4, 22, 2, 166, 163, False, True),
    (4, 65535, 2, 174, 34, False, True),
    (4, 65535, 0, 60, 101, True, False),
    (4, 17, 0, 173, 19, True, False),
    (4, 10, 2, 1, 111, True, True),
    (4, 14, 0, 229, 68, False, False),
    (4, 20, 2, 247, 140, True, False),
    (4, 24, 2, 76, 204, False, False),
    (4, 24, 2, 42, 76, True, True),
    (3, 7, 1, 69, 48, True, False),
    (4, 12, 0, 60, 153, False, True),
    (4, 21, 2, 80, 51, True, False),
    (4, 25, 2, 80, 201, True, True),
    (4, 19, 0, 142, 194, False, False),
    (2, 5, 1, 21, 22, True, True),
    (4, 22, 2, 168, 169, True, True),
    (4, 22, 3, 163, 5, True, True),
    (4, 25, 2, 193, 239, True, False),
    (3, 7, 0, 69, 14, True, True),
    (4, 17, 2, 0, 82, False, True),
    (4, 24, 2, 152, 191, True, False),
    (4, 14, 2, 171, 186, True, True),
    (4, 16, 0, 0, 49, True, True),
    (3, 7, 1, 171, 15, True, True),
    (4, 15, 3, 175, 203, True, True),
    (4, 25, 3, 122, 52, True, True),
    (4, 16, 2, 18, 50, True, True),
    (4, 21, 0, 246, 34, False, False),
    (4, 15, 1, 0, 94, True, True),
    (4, 8, 0, 129, 100, True, False),
    (4, 26, 2, 198, 123, True, True),
    (4, 12, 0, 147, 228, True, True),
    (4, 26, 3, 128, 116, False, True),
    (4, 7, 2, 225, 7, True, True),
    (4, 10, 2, 200, 152, True, True),
    (4, 9, 2, 236, 13, True, False),
    (4, 19, 2, 251, 213, True, True),
    (4, 23, 2, 194, 217, True, True),
    (4, 9, 0, 152, 157, True, True),
    (4, 65535, 2, 200, 252, True, True),
    (4, 17, 1, 0, 10, True, False),
    (4, 18, 1, 59, 220, True, False),
    (4, 7, 3, 37, 71, True, True),
    (2, 4, 2, 0, 0, True, False),
    (4, 13, 3, 16, 193, False, False),
    (4, 23, 0, 209, 144, True, True),
    (4, 8, 2, 2, 212, True, True),
    (4, 24, 3, 165, 231, True, False),
    (4, 24, 1, 94, 116, True, True),
    (4, 20, 2, 147, 24, True, False),
    (4, 7, 0, 150, 219, True, True),
    (2, 5, 0, 194, 109, True, False),
    (4, 7, 2, 120, 88, False, True),
    (2, 5, 1, 89, 82, True, True),
    (4, 23, 3, 89, 226, True, False),
    (4, 12, 3, 245, 196, True, True),
    (4, 25, 0, 173, 171, True, False),
    (4, 15, 2, 157, 195, True, True),
    (4, 13, 2, 0, 46, False, True),
    (4, 11, 1, 58, 142, True, False),
    (4, 21, 1, 21, 147, True, True),
    (4, 19, 2, 29, 27, True, True),
    (4, 13, 2, 208, 210, True, True),
    (4, 11, 2, 213, 11, True, True),
    (4, 21, 2, 148, 155, False, False),
    (4, 25, 3, 5, 218, False, True),
    (2, 4, 1, 176, 187, True, False),
    (4, 23, 2, 199, 108, True, True),
    (4, 25, 2, 26, 209, True, True),
    (4, 12, 0, 42, 255, True, True),
    (4, 16, 2, 0, 27, True, True),
    (4, 13, 2, 98, 220, True, True),
    (4, 11, 1, 151, 173, True, True),
    (4, 16, 2, 0, 98, False, False),
    (2, 4, 2, 172, 38, False, True),
    (4, 10, 0, 149, 127, True, True),
    (4, 14, 2, 0, 8, True, True),
    (4, 16, 0, 227, 254, False, True),
    (4, 22, 1, 238, 65, True, False),
    (4, 65535, 3, 205, 45, True, False),
    (4, 65535, 2, 224, 89, True, True),
    (4, 17, 2, 191, 56, True, False),
    (4, 14, 1, 0, 67, True, False),
    (4, 7, 2, 225, 85, True, False),
    (4, 12, 3, 48, 15, True, False),
    (4, 14, 0, 0, 39, True, True),
    (4, 26, 0, 27, 227, True, True),
    (4, 11, 2, 139, 150, False, True),
    (4, 8, 1, 231, 127, False, True),
    (4, 8, 3, 113, 158, True, False),
    (4, 18, 1, 190, 82, True, False),
    (4, 24, 2, 194, 21, True, True),
    (4, 14, 2, 27, 56, True, False),
    (4, 21, 2, 31, 139, True, True),
    (4, 20, 1, 170, 69, False, True),
    (4, 22, 2, 204, 229, True, True),
    (4, 24, 3, 236, 40, False, True),
    (4, 13, 2, 0, 51, False, True),
    (4, 16, 0, 212, 102, True, False),
    (4, 7, 2, 48, 132, False, True),
    (4, 11, 3, 160, 73, False, True),
    (4, 23, 3, 206, 86, True, False),
    (3, 7, 0, 105, 16, True, True),
    (4, 25, 2, 193, 128, True, True),
    (4, 22, 0, 255, 164, False, True),
    (4, 22, 2, 216, 148, True, False),
    (4, 20, 3, 104, 81, False, True),
    (4, 10, 3, 79, 153, True, True),
    (4, 23, 2, 194, 68, False, True),
    (2, 5, 1, 1, 0, True, False),
    (4, 13, 0, 101, 126, False, True),
    (4, 22, 2, 59, 29, False, False),
    (4, 24, 0, 206, 32, True, True),
    (4, 10, 1, 135, 63, True, True),
    (4, 8, 1, 19, 185, True, True),
    (4, 13, 2, 0, 69, False, False),
    (4, 8, 0, 30, 43, True, False),
    (4, 24, 3, 137, 138, True, False),
    (4, 7, 1, 235, 176, True, True),
    (4, 8, 0, 161, 99, False, True),
    (4, 12, 2, 196, 202, True, True),
    (4, 21, 1, 205, 217, True, True),
    (4, 12, 2, 3, 210, True, False),
)
for i, v in enumerate(frozen):
    verify("oracle_"+str(i),v,oracle(v))
base=["4","18","2","1","0","1","1"]
bad=[[],base[:-1],base+["0"],base+["not_numeric"]]
for idx,wrong in [(0,"256"),(1,"65536"),(2,"256"),(3,"256"),(4,"256"),(5,"2"),(6,"2"),(0,"-1"),(1,"4294967296"),(3,"+1"),(4,"-0"),(5,"01"),(6,"1 "),(0," 4"),(1,"018"),(2,"1e0"),(3,"0x1"),(4,""),(0,"x"),(6,"true"),(0,"999999999999999999999999")]:
    row=base.copy()
    row[idx]=wrong
    bad.append(row)
for v in bad:
    p=subprocess.run(prefix+v,capture_output=True,text=True,timeout=5)
    if not (p.returncode == 2 and p.stdout == ''):
        raise AssertionError("fixture validation failed: 65")
print(f"Zehnder typed wire CLI: {len(cases)} shared + 128 byte-oracle + {len(bad)} malformed = {len(cases)+128+len(bad)} PASS")
