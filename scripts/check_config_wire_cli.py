#!/usr/bin/env python3
"""Synthetic process parity oracle, exact owned executable supplied by isolated test runner."""
import hashlib
import json
import random
import struct
import subprocess
import sys

HEADER=struct.Struct("<8sHHIQQQ")
ROW=struct.Struct("<6QH4BHQ")
MAX=(1<<64)-1

def pack(rows, previous=7, generation=8, registry=90):
    return HEADER.pack(b"CAVECFG1",1,len(rows),0,previous,generation,registry)+b"".join(ROW.pack(*r) for r in rows)

def row(i=0, kind=1):
    return (i+1,10,20+i,70+i,8,30+i,3,kind,1,7 if kind<=3 else 0,0,0,60)

def changed(blob, offset, raw):
    return blob[:offset]+raw+blob[offset+len(raw):]

def digest(blob): return hashlib.sha256(blob).hexdigest()

def validate(program,prefix,arguments,code=None,generation=0,count=0):
    p=subprocess.run([program,*prefix,*arguments],capture_output=True,timeout=5,check=False,text=True)
    if code is None:
        assert (p.returncode,p.stdout,p.stderr)==(2,"",""),(p.returncode,p.stdout,p.stderr)
    else:
        expected={"code":code,"generation":generation,"count":count,"trusted":False,"mode":"synthetic_config_digest_only"}
        assert p.returncode==0 and p.stderr=="" and len(p.stdout.splitlines())==1,(p.returncode,p.stdout,p.stderr)
        assert json.loads(p.stdout)==expected,(json.loads(p.stdout),expected)

def main():
    if len(sys.argv) not in (2,3) or (len(sys.argv)==3 and sys.argv[2]!="cfg-wire"):
        raise SystemExit("usage: script isolated-program [cfg-wire]")
    program=sys.argv[1]
    prefix=sys.argv[2:]
    total=0
    def data(blob,code=0,generation=8,count=0,previous=7,registry=90,expected=None):
        nonlocal total
        validate(program,prefix,[blob.hex(),digest(blob) if expected is None else expected,str(previous),str(registry)],code,generation if code==0 else 0,count if code==0 else 0)
        total+=1
    def malformed(args):
        nonlocal total
        validate(program,prefix,args)
        total+=1
    for n in range(1,17):
        data(pack([row(i,1+i%5) for i in range(n)]),count=n)
    data(pack([row()],0,1,90),count=1,generation=1,previous=0)
    data(pack([row()],MAX-1,MAX,MAX),count=1,generation=MAX,previous=MAX-1,registry=MAX)
    data(pack([row()],MAX,0,90),3,previous=MAX)
    rng=random.Random(137)
    for n in range(1,17):
        rr=[]
        for i in range(n):
            x=list(row(i,rng.randrange(1,6)))
            x[1]=rng.randrange(1,MAX)
            x[4]=rng.randrange(1,MAX)
            x[6]=rng.randrange(1,65536)
            x[12]=rng.randrange(1,86401)
            rr.append(tuple(x))
        data(pack(rr),count=n)
    valid=pack([row(0),row(1,4)])
    valid_hash=digest(valid)
    for i in range(len(valid)):
        mutated=bytearray(valid);mutated[i]^=1
        data(bytes(mutated),10 if i in (*range(8),10,11) else 11,expected=valid_hash)
    scalar_cases=[
      (8,struct.pack("<H",2),2),(12,struct.pack("<I",1),2),
      (16,struct.pack("<Q",6),3),(24,struct.pack("<Q",9),3),
      (32,struct.pack("<Q",91),2),(10,struct.pack("<H",0),10),
      (10,struct.pack("<H",17),10),(40,struct.pack("<Q",0),5),
      (48,struct.pack("<Q",0),5),(56,struct.pack("<Q",0),5),
      (64,struct.pack("<Q",0),5),(72,struct.pack("<Q",0),5),
      (80,struct.pack("<Q",0),5),(88,struct.pack("<H",0),6),
      (90,b"\x00",6),(90,b"\x06",6),(91,b"\x02",6),
      (92,b"\x00",6),(92,b"\x08",6),(93,b"\x01",6),
      (94,b"\x01",10),(95,b"\x01",10),(96,struct.pack("<Q",0),6),
      (96,struct.pack("<Q",86401),6),(104,struct.pack("<Q",1),5),
      (120,struct.pack("<Q",20),7),(144,struct.pack("<Q",30),7),
      (128,struct.pack("<Q",70),8),
    ]
    for offset,raw,code in scalar_cases: data(changed(valid,offset,raw),code)
    data(changed(valid,0,b"X"),10)
    data(valid[:-1],10)
    data(valid+b"\x00",10)
    data(b"",10)
    data(valid,3,previous=6)
    data(valid,2,registry=91)
    data(pack([row()],7,8,0),2,registry=0)
    data(valid,11,expected="0"*64)
    args=[valid.hex(),valid_hash,"7","90"]
    for bad in [args[:0],args[:1],args[:2],args[:3],args+["extra"],
                ["f",*args[1:]],["g0",*args[1:]],["AA",*args[1:]],["00"*1065,*args[1:]],
                [args[0],"0"*63,*args[2:]],[args[0],"0"*65,*args[2:]],[args[0],"A"*64,*args[2:]],
                [args[0],"g"*64,*args[2:]]]:
        malformed(bad)
    for n in ["","07","+7","-7"," 7","7 ","18446744073709551616","999999999999999999999","７"]:
        malformed([args[0],args[1],n,args[3]])
        malformed([args[0],args[1],args[2],n])
    print(f"{total} synthetic config CLI cases PASS; supplied digest is not authenticated")

if __name__=="__main__":
    main()
