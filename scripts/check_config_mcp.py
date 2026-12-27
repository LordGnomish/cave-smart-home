"""Actual synthetic MCP stdio process, no real data or network."""
import hashlib
import json
import pathlib
import struct
import subprocess
import sys
binpath=pathlib.Path(sys.argv[1]).resolve()

def req(i,m,p):return {"jsonrpc":"2.0","id":i,"method":m,"params":p}
def run(messages):
    data="\n".join(json.dumps(m,separators=(",",":")) for m in messages)+"\n"
    p=subprocess.run([str(binpath)],input=data,text=True,capture_output=True,timeout=10)
    assert p.returncode==0 and not p.stderr,(p.returncode,p.stderr[:250])
    out={}
    for line in p.stdout.splitlines():
        r=json.loads(line)
        assert "id" in r and r["id"] not in out
        out[r["id"]]=r
    return out

h=struct.pack("<8sHHIQQQ",b"CAVECFG1",1,1,0,7,8,90)
r=struct.pack("<6QH4BHQ",1,10,20,70,8,30,3,1,1,7,0,0,60)
blob=h+r
valid={"wire_hex":blob.hex(),"sha256":hashlib.sha256(blob).hexdigest(),"previous":"7","registry":"90"}
def call(i,args,meta=None,name="config_wire_check"):
    p={"name":name,"arguments":args}
    if meta:p["_meta"]=meta
    return req(i,"tools/call",p)

def check_response(row,code,generation=0,count=0):
    assert "error" not in row
    result=row["result"]
    assert not result.get("isError",False)
    assert len(result["content"])==1 and result["content"][0]["type"]=="text"
    assert json.loads(result["content"][0]["text"])=={"code":code,"generation":generation,"count":count,"trusted":False,"mode":"synthetic_config_digest_only"}

def denied(row):
    assert "error" in row or row.get("result",{}).get("isError") is True
    assert valid["wire_hex"] not in json.dumps(row)

def verify_tools(out,idx):
    tools=out[idx]["result"]["tools"]
    assert [t["name"] for t in tools]==["config_wire_check","shadow_fixture_check"]
    assert tools[1]["annotations"]["readOnlyHint"] is True and tools[1]["annotations"]["destructiveHint"] is False
    assert tools[1]["inputSchema"]["additionalProperties"] is False and tools[1]["inputSchema"]["required"]==["scenario"]
    a=tools[0]["annotations"]
    assert a["readOnlyHint"] is True and a["destructiveHint"] is False
    schema=tools[0]["inputSchema"]
    assert schema.get("additionalProperties") is False
    assert set(schema["required"])=={"wire_hex","sha256","previous","registry"}

def suite(base,meta):
    params={"_meta":meta} if meta else {}
    msgs=[req(base,"tools/list",params),call(base+1,valid,meta),call(base+2,dict(valid,sha256="0"*64),meta),call(base+3,dict(valid,previous="6"),meta),
          call(base+4,dict(valid,unexpected=True),meta),call(base+5,dict(valid,previous=7),meta),call(base+6,dict(valid,sha256="F"*64),meta),
          call(base+7,dict(valid,wire_hex="00"*1065),meta),call(base+8,{},meta),call(base+9,valid,meta,"activate"),call(base+10,valid,meta)]
    return msgs
def verify(out,base):
    verify_tools(out,base)
    check_response(out[base+1],0,8,1)
    check_response(out[base+2],11)
    check_response(out[base+3],3)
    for i in range(base+4,base+10):denied(out[i])
    check_response(out[base+10],0,8,1)

legacy=[req(1,"initialize",{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"research-test","version":"0"}}),{"jsonrpc":"2.0","method":"notifications/initialized"}]
legacy+=suite(10,None)
out=run(legacy)
assert out[1]["result"]["protocolVersion"]=="2025-11-25"
verify(out,10)
meta={"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}
verify(run(suite(30,meta)),30)
print("22 actual synthetic config MCP request cases PASS; legacy and modern, no authenticated config or device I/O")

# This C boundary additionally rejects duplicate JSON members and closes overlong input.
dup='{"jsonrpc":"2.0","id":9,"method":"tools/list","method":"activate","params":{}}\n'
p=subprocess.run([str(binpath)],input=dup,text=True,capture_output=True,timeout=5)
assert p.returncode==0 and not p.stderr
line=json.loads(p.stdout)
assert line["error"]["code"]==-32700 and line["id"] is None
p=subprocess.run([str(binpath)],input="x"*4097+"\n",text=True,capture_output=True,timeout=5)
assert p.returncode==3 and p.stdout=="" and p.stderr==""
print("2 additional transport boundary cases PASS (duplicate keys and overlong frame)")

# Actual native fixture gate requests, not a static health announcement.
shadow_cases=[["hue_on",1,1,2,1020],["hue_revoked",24,0,0,0],["ventilation_boost",1,1,2,1003],["ventilation_stale_safety",33,2,0,0],["ventilation_stove_hold",18,2,0,0],["real_read",34,0,0,0]]
shadow_bad=[{},{"scenario":1},{"scenario":None},{"scenario":"HUE_ON"},{"scenario":"hue_on\u0000"},{"scenario":"../hue_on"},{"scenario":"x"*129},{"scenario":"hue_on","telemetry":{"co2":9000}}]
def shadow_suite(base,meta):
    return [call(base+i,{"scenario":name},meta,"shadow_fixture_check") for i,(name,*_) in enumerate(shadow_cases)]+[call(base+6+i,a,meta,"shadow_fixture_check") for i,a in enumerate(shadow_bad)]+[call(base+14,{"scenario":"hue_on"},meta,"shadow_fixture_check")]
def shadow_verify(out,base):
    for i,(name,status,domain,op,expires) in enumerate(shadow_cases):
        row=out[base+i]
        assert "error" not in row and not row["result"].get("isError",False),row
        assert json.loads(row["result"]["content"][0]["text"])=={"scenario":name,"status":status,"domain_status":domain,"op":op,"expires":expires,"source":"none" if name=="real_read" else "synthetic_fixture","trusted":False,"control_enabled":False,"real_read_enabled":False,"clock":"fixture_logical"},row
    for i in range(base+6,base+14):
        if i==base+10:
            # Jansson rejects embedded NUL at JSON parse boundary, before reading request ID.
            assert i not in out and out[None]["error"]["code"]==-32700 and out[None]["id"] is None
        else:denied(out[i])
    assert json.loads(out[base+14]["result"]["content"][0]["text"])==json.loads(out[base]["result"]["content"][0]["text"])
shadow_verify(run(legacy[:2]+shadow_suite(50,None)),50)
shadow_verify(run(shadow_suite(70,meta)),70)
print("30 additional actual native shadow MCP request cases PASS; fixture only, real_read disabled")
