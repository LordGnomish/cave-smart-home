#!/usr/bin/env python3
"""Actual native process, one synthetic IPv4 localhost peer per exchange."""
import json
import pathlib
import socket
import struct
import subprocess
import sys
import threading
import time

binary=str(pathlib.Path(sys.argv[1]).resolve())
base=[binary]+sys.argv[2:]
fixtures=json.loads((pathlib.Path(__file__).resolve().parents[1]/"fixtures"/"zehnder-envelope-v1.json").read_text())
count=0
def exchange(name,fc,address,parts,expected,hold=0.0):
    global count
    with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1",0))
        listener.listen(1)
        listener.settimeout(2)
        port=listener.getsockname()[1]
        received=[]
        errors=[]
        def peer():
            try:
                conn,_=listener.accept()
                with conn:
                    conn.settimeout(1)
                    data=b""
                    while len(data)<12:
                        block=conn.recv(12-len(data))
                        if not block: break
                        data+=block
                    received.append(data)
                    for delay,part in parts:
                        time.sleep(delay)
                        try: conn.sendall(part)
                        except (BrokenPipeError,ConnectionResetError):
                            break
                    if hold: time.sleep(hold)
                    try: conn.shutdown(socket.SHUT_WR)
                    except OSError: pass
            except Exception as exc:
                errors.append(repr(exc))
        t=threading.Thread(target=peer,daemon=True)
        t.start()
        started=time.monotonic()
        p=subprocess.run(base+[str(port),str(fc),str(address)],capture_output=True,text=True,timeout=2)
        elapsed=time.monotonic()-started
        t.join(2)
        want_request=struct.pack(">HHHBBHH",0x1234,0,6,1,fc,address,1)
        if not (not t.is_alive() and (not errors) and (received == [want_request])):
            raise AssertionError("fixture validation failed: 53")
        if not (elapsed < 1.5):
            raise AssertionError("fixture validation failed: 54")
        if expected is None:
            if not (p.returncode == 1 and p.stdout == ''):
                raise AssertionError("fixture validation failed: 56")
        else:
            if not (p.returncode == 0 and p.stderr == '' and (len(p.stdout.splitlines()) == 1)):
                raise AssertionError("fixture validation failed: 58")
            got=json.loads(p.stdout)
            want=dict(zip(["code","kind","negative","magnitude"],expected, strict=True),mode="loopback_fixture_only")
            if not (got == want and all((type(got[k]) is type(want[k]) for k in want))):
                raise AssertionError("fixture validation failed: 61")
        count+=1

for c in fixtures["response_cases"]:
    fc,address,length,frame,profile,fresh=c["input"]
    if not profile or not fresh or not ((fc==2 and address==4) or (fc==4 and 7<=address<=26)):
        continue
    natural=10 if fc==2 else 11
    data=bytes(frame[:min(length,11)])
    if length>11:
        data=bytes(frame)+b"\x00"
    if fc==2 and length==10 and frame[10]!=0:
        data=bytes(frame)
    # A fixture whose synthetic buffer padding is never transmitted is tested as an extra byte.
    expected=c["expected"] if c["expected"][0]==0 else None
    exchange(c["name"],fc,address,[(0,data)],expected)

for fc,address,raw,want in [(2,4,bytes([18,52,0,0,0,4,1,2,1,1]),[0,2,False,1]),(4,8,bytes([18,52,0,0,0,5,1,4,2,255,255]),[0,1,True,1])]:
    exchange("fragment_"+str(fc),fc,address,[(0,raw[:3]),(.015,raw[3:7]),(.015,raw[7:])],want)
    exchange("slow_total_"+str(fc),fc,address,[(.12,raw[:5]),(.12,raw[5:])],None)
    exchange("held_open_"+str(fc),fc,address,[(0,raw)],None,.30)
    exchange("extra_"+str(fc),fc,address,[(0,raw+b"\x00")],None)

with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as s:
    s.bind(("127.0.0.1",0))
    reserved=s.getsockname()[1]
    # Bound but not listening, so no successful connection possible.
    proc=subprocess.run(base+[str(reserved),"4","18"],capture_output=True,text=True,timeout=2)
    if not (proc.returncode == 1 and proc.stdout == ''):
        raise AssertionError("fixture validation failed: 89")
    count+=1

bad=[[],["0","4","18"],["65536","4","18"],["PORTx","4","18"],["PORT","3","18"],["PORT","5","4"],["PORT","6","7"],["PORT","15","4"],["PORT","16","8"],["PORT","255","0"],["PORT","4","6"],["PORT","4","27"],["PORT","2","3"],["PORT","2","5"],["PORT","4","65536"],["PORT","256","18"],["PORT","4"],["PORT","4","18",""],["PORT","4","18","bad"],["PORT","04","18"],["PORT","4","+18"],["PORT","4","018"],["PORT","4","-1"],["PORT","4","1e1"]]
# Socket listens during all rejected argv; no SYN/accept allowed.
with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as listener:
    listener.bind(("127.0.0.1",0))
    listener.listen(16)
    port=listener.getsockname()[1]
    for args in bad:
        args=[str(port) if x=="PORT" else x for x in args]
        p=subprocess.run(base+args,capture_output=True,text=True,timeout=2)
        if not (p.returncode == 2 and p.stdout == ''):
            raise AssertionError("fixture validation failed: 101")
        count+=1
    listener.settimeout(.05)
    try:
        conn,_=listener.accept()
    except socket.timeout:
        pass
    else:
        conn.close()
        raise AssertionError("invalid input attempted connection")
print(f"Zehnder fixed loopback: {count} actual process cases PASS, exact request, EOF and deadline")
