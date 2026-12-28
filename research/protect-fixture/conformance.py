import json,subprocess,sys
from pathlib import Path
fixtures=json.loads((Path(__file__).parent/"fixtures.json").read_text())
exe=Path(sys.argv[1]).resolve(strict=True)
wire=[json.dumps(x["input"],separators=(",",":")).encode()+b"\n" for x in fixtures]
expect=[x["expected"] for x in fixtures]
names=[x["name"] for x in fixtures]
valid=wire[0]
extra=[
 ("malformed",b"{\n"),
 ("invalid-utf8",b"\xff\n"),
 ("oversized",b"x"*8193+b"\n"),
 ("duplicate-top",valid.replace(b'{"source":',b'{"source":"synthetic-protect-v1","source":',1)),
 ("duplicate-record",valid.replace(b'"operation":',b'"operation":"status","operation":',1)),
 ("partial-eof",valid[:-1]),
]
wire.extend(x[1] for x in extra);expect.extend([1]*len(extra));names.extend(x[0] for x in extra)
p=subprocess.run([str(exe)],input=b"".join(wire),capture_output=True,timeout=10,env={"LANG":"C.UTF-8"})
out=[json.loads(line) for line in p.stdout.splitlines()]
if p.returncode or p.stderr or len(out)!=len(expect): raise RuntimeError(f"framing failure: {p.returncode}, answers={len(out)}, expected={len(expect)}")
failures=[{"case":n,"expected":v,"actual":a} for n,v,a in zip(names,expect,out, strict=True) if a!={"decision":v}]
print(json.dumps({"total":len(expect),"pass":len(expect)-len(failures),"failures":failures},indent=2))
sys.exit(bool(failures))
