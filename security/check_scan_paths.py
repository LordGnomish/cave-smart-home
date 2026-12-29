import hashlib
import json
from pathlib import Path
import re
import stat
import subprocess
import sys
class CoverageError(ValueError): pass
def need(condition, reason):
    if not condition: raise CoverageError(reason)
def path(raw):
    need(type(raw) is str and raw and all(32 <= ord(c) < 127 for c in raw) and "\\" not in raw, "PATH_TYPE")
    if raw.startswith("/src/"): raw=raw[5:]
    need(not raw.startswith("/") and not any(p in ("",".","..") for p in raw.split("/")) and raw.endswith(".py"), "PATH_CANONICAL")
    return raw
def exact(values, expected=None):
    need(type(values) is list and bool(values), "PATH_SET_EMPTY")
    normal=[path(x) for x in values]; seen=set(normal)
    need(len(seen)==len(normal),"PATH_DUPLICATE")
    if expected is not None: need(seen==expected,"PATH_SET_MISMATCH")
    return seen
def clean(doc,rc):
    need(type(rc) is int and rc==0,"SCANNER_EXIT")
    need(type(doc) is dict,"REPORT_TYPE")
    for k in ("errors","results"): need(type(doc.get(k)) is list and not doc[k],"REPORT_FINDINGS_ERRORS")
def semgrep(doc,rc,trusted):
    clean(doc,rc); expected=exact(trusted)
    p=doc.get("paths");need(type(p) is dict,"SEMGREP_PATHS")
    exact(p.get("scanned"),expected)
    for k in ("skipped",):
        if k in p: need(type(p[k]) is list and not p[k],"SEMGREP_SKIPPED_PATHS")
    if "skipped_rules" in doc: need(type(doc["skipped_rules"]) is list and not doc["skipped_rules"],"SEMGREP_SKIPPED_RULES")
    return len(expected)
fields={"loc","nosec"}|{prefix+"."+name for prefix in ("SEVERITY","CONFIDENCE") for name in ("HIGH","MEDIUM","LOW","UNDEFINED")}
def metric(value):
    need(type(value) is dict and fields<=set(value),"BANDIT_METRIC_SHAPE")
    need(all(type(v) is int and v>=0 for v in value.values()),"BANDIT_METRIC_TYPE")
    need(all(value[k]==0 for k in fields-{"loc"}),"BANDIT_FINDINGS_SUPPRESSIONS")
    if "skipped_tests" in value: need(value["skipped_tests"]==0,"BANDIT_SKIPPED_TESTS")
    return value
def bandit(doc,rc,trusted):
    clean(doc,rc); expected=exact(trusted)
    m=doc.get("metrics");need(type(m) is dict and "_totals" in m,"BANDIT_TOTALS")
    names=[k for k in m if k!="_totals"]; exact(names,expected)
    total=metric(m["_totals"]); per=[metric(m[k]) for k in names]
    need(all(set(x)==set(total) for x in per),"BANDIT_METRIC_KEYS")
    need(all(sum(x[k] for x in per)==total[k] for k in total),"BANDIT_METRIC_TOTALS")
    return len(expected)
def read_json(raw):
    def pairs(xs):
        result={}
        for k,v in xs:
            need(k not in result,"DUPLICATE_JSON_MEMBER");result[k]=v
        return result
    need(type(raw) is bytes and 0<len(raw)<=16*1024*1024,"REPORT_BYTE_BOUNDS")
    def invalid(_):raise CoverageError("NONFINITE_JSON")
    try:return json.loads(raw,object_pairs_hook=pairs,parse_constant=invalid)
    except (UnicodeError,json.JSONDecodeError,RecursionError) as e:raise CoverageError("INVALID_JSON") from e

EXPECTED = ["adapter_envelope.py","goe_reference.py","homeassistant_reference.py","hue_reference.py","idm_reference.py","mcp_reference.py","reconcile.py","research/hue-event-parity/build_vectors.py","research/hue-event-parity/oracle.py","research/hue-event-parity/test_oracle.py","research/hue_direct/check_native_fixture.py","research/hue_direct/test_hue_chain.py","research/hue_direct/test_hue_tls.py","research/protect-fixture/conformance.py","scripts/check_config_mcp.py","scripts/check_config_wire_cli.py","scripts/check_config_wire_reference.py","scripts/check_hue_shadow_cli.py","scripts/check_hue_wire_room_client.py","scripts/check_judo_shadow_cli.py","scripts/check_room_client.py","scripts/check_snapshot_sqlite_reference.py","scripts/check_zehnder_loopback.py","scripts/check_zehnder_shadow_cli.py","scripts/check_zehnder_wire_cli.py","security/check_repository.py","security/check_scan_paths.py","security/test_check_scan_paths.py","security/test_repository_guard.py","sma_reference.py","tests/admission_support.py","tests/test_config_bounds.py","tests/test_goe_decoder_contract.py","tests/test_homeassistant_observation_contract.py","tests/test_hue_decoder_contract.py","tests/test_hue_reference.py","tests/test_idm_decoder_contract.py","tests/test_idm_mcp_projection.py","tests/test_malformed_startup_rejection.py","tests/test_mcp_readonly_smoke.py","tests/test_mcp_stdio_framing.py","tests/test_planner_safety_guards.py","tests/test_reference.py","tests/test_sma_decoder_contract.py","tests/test_zehnder_decoder_contract.py","tests/test_zehnder_mcp_projection.py","tests/test_zehnder_room_humidity_projection.py","zehnder_reference.py"]
CONFIG = "security/semgrep.yml"
CONFIG_BLOB = "9bcc8feb11e256ce2c127e94e97c0808bd59ac17"
def inventory(root, expected=EXPECTED, config_blob=CONFIG_BLOB):
    root=root.resolve(strict=True)
    raw=subprocess.run(["git","-C",str(root),"ls-files","--stage","-z"],check=True,capture_output=True,timeout=15).stdout
    need(0<len(raw)<=1024*1024,"TRACKED_METADATA_BOUNDS")
    entries={}
    for row in raw.split(b"\x00"):
        if not row: continue
        meta,name=row.split(b"\t",1); mode,blob,stage=meta.decode("ascii").split()
        name=name.decode("utf-8",errors="strict")
        if not (name.lower().endswith((".py",".pyi",".pyw")) or name==CONFIG): continue
        if name!=CONFIG: need(path(name)==name,"TRACKED_CANONICAL")
        need(mode in ("100644","100755") and stage=="0" and re.fullmatch(r"[a-f0-9]{40}",blob) is not None,"TRACKED_MODE")
        need(name not in entries,"TRACKED_DUPLICATE")
        f=root/name
        need(f.resolve(strict=True)==f and stat.S_ISREG(f.lstat().st_mode),"TRACKED_NONREGULAR")
        need(0<f.stat().st_size<=1048576,"TRACKED_SIZE")
        data=f.read_bytes();need(len(data)<=1048576,"TRACKED_SIZE")
        git_blob=hashlib.sha1(b"blob "+str(len(data)).encode()+b"\x00"+data,usedforsecurity=False).hexdigest()
        need(git_blob==blob,"TRACKED_CONTENT_CHANGED")
        if name==CONFIG:need(blob==config_blob,"SCANNER_CONFIG_CHANGED")
        entries[name]={"blob":blob,"sha256":hashlib.sha256(data).hexdigest()}
    need(set(entries)==set(expected)|{CONFIG},"TRACKED_SCOPE_MISMATCH")
    return entries

KNOWN_SEMGREP = ("cave-reference-no-dynamic-code", "cave-reference-no-process-execution",
                 "cave-reference-no-network-import", "cave-reference-no-unsafe-deserialization")
def diagnostic(doc, tool, trusted):
    """Fixed aggregate only, never raw finding text, file names or unknown rule IDs."""
    summary={"tool":tool,"expected":len(trusted),"findings":None,"errors":None,
             "rule_counts":{},"scanned":None,"missing":None,"extra":None,"duplicates":None}
    if type(doc) is not dict: return summary
    for field in ("results","errors"):
        if type(doc.get(field)) is list:
            summary["findings" if field=="results" else "errors"]=len(doc[field])
    counts={}
    if type(doc.get("results")) is list:
        for item in doc["results"]:
            rule=item.get("check_id" if tool=="semgrep" else "test_id") if type(item) is dict else None
            if tool=="semgrep" and type(rule) is str:
                key=next((x for x in KNOWN_SEMGREP if rule==x or rule.endswith("."+x)),"OTHER")
            elif tool=="bandit" and type(rule) is str and re.fullmatch(r"B[0-9]{3}",rule):
                key=rule
            else: key="OTHER"
            counts[key]=counts.get(key,0)+1
        summary["rule_counts"]=counts
    names=None
    if tool=="semgrep" and type(doc.get("paths")) is dict and type(doc["paths"].get("scanned")) is list:
        names=doc["paths"]["scanned"]
    elif tool=="bandit" and type(doc.get("metrics")) is dict:
        names=[k for k in doc["metrics"] if k!="_totals"]
    if names is not None:
        try:
            canon=[path(n) for n in names]; seen=set(canon); want=set(trusted)
            summary.update(scanned=len(seen),missing=len(want-seen),extra=len(seen-want),duplicates=len(canon)-len(seen))
        except CoverageError: pass
    return summary

def main(argv):
    root=Path(__file__).resolve().parents[1]
    if argv==["prepare"]:
        print(json.dumps(inventory(root),sort_keys=True,separators=(",",":")))
    elif len(argv)==2 and argv[0]=="targets":
        before=read_json(Path(argv[1]).read_bytes());need(before==inventory(root),"INVENTORY_DRIFT")
        sys.stdout.buffer.write(b"".join(("/src/"+n).encode()+b"\x00" for n in EXPECTED))
    elif len(argv)==6 and argv[0]=="verify":
        before=read_json(Path(argv[1]).read_bytes());need(before==inventory(root),"INVENTORY_DRIFT")
        semgrep_report=read_json(Path(argv[3]).read_bytes())
        bandit_report=read_json(Path(argv[5]).read_bytes())
        print(json.dumps(diagnostic(semgrep_report,"semgrep",EXPECTED),sort_keys=True))
        print(json.dumps(diagnostic(bandit_report,"bandit",EXPECTED),sort_keys=True))
        need(argv[2]=="0" and argv[4]=="0","SCANNER_EXIT")
        s=semgrep(semgrep_report,0,EXPECTED)
        b=bandit(bandit_report,0,EXPECTED)
        print(json.dumps({"scope":len(EXPECTED),"semgrep":s,"bandit":b,"config_sha256":before[CONFIG]["sha256"],"inventory_sha256":hashlib.sha256(json.dumps(before,sort_keys=True,separators=(",",":")).encode()).hexdigest()},sort_keys=True))
    else: raise CoverageError("USAGE")

if __name__=="__main__":
    try: main(sys.argv[1:])
    except (CoverageError,OSError,UnicodeError,ValueError,TypeError,KeyError,subprocess.SubprocessError) as exc:
        # Never emit scanner content or untrusted paths.
        print("Scanner coverage HOLD: "+(str(exc) if type(exc) is CoverageError else type(exc).__name__),file=sys.stderr)
        raise SystemExit(1)
