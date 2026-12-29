import unittest
from check_scan_paths import *
T=["a/x.py","tests/y.py"]
def sg():return {"paths":{"scanned":["/src/a/x.py","tests/y.py"]},"results":[],"errors":[]}
def bm():
    a={k:0 for k in fields};a["loc"]=5;b=dict(a);b["loc"]=2
    return {"metrics":{"a/x.py":a,"/src/tests/y.py":b,"_totals":{k:a[k]+b[k] for k in a}},"results":[],"errors":[]}
class Test(unittest.TestCase):
    def test_exact(self):self.assertEqual((semgrep(sg(),0,T),bandit(bm(),0,T)),(2,2))
    def test_rc(self):
        for rc in (False,True,1,"0"):
            with self.assertRaises(CoverageError):semgrep(sg(),rc,T)
            with self.assertRaises(CoverageError):bandit(bm(),rc,T)
    def test_sg_coverage(self):
        for names in ([],["a/x.py"],["a/x.py","/src/a/x.py","tests/y.py"],T+["extra.py"]):
            s=sg();s["paths"]["scanned"]=names
            with self.assertRaises(CoverageError):semgrep(s,0,T)
    def test_skipped(self):
        for s in ({**sg(),"paths":{"scanned":T,"skipped":[{}]}},{**sg(),"skipped_rules":[{}]}):
            with self.assertRaises(CoverageError):semgrep(s,0,T)
    def test_findings_errors(self):
        for k in ("results","errors"):
            for fn,data in ((semgrep,sg()),(bandit,bm())):
                data[k]=[{"secret":"never output"}]
                with self.assertRaisesRegex(CoverageError,"REPORT_FINDINGS_ERRORS"):fn(data,0,T)
    def test_canonical(self):
        for p in ("../x.py","/src/a//x.py","/srcx/a.py","a\\x.py","a/./x.py","a/\x00.py","/tmp/x.py"):
            with self.assertRaises(CoverageError):path(p)
    def test_bandit_total_only(self):
        d=bm();del d["metrics"]["a/x.py"];del d["metrics"]["/src/tests/y.py"]
        with self.assertRaises(CoverageError):bandit(d,0,T)
    def test_bandit_inconsistent_metrics(self):
        for k,v in (("loc",1),("nosec",1),("SEVERITY.HIGH",1),("CONFIDENCE.HIGH",True)):
            d=bm();d["metrics"]["a/x.py"][k]=v
            with self.assertRaises(CoverageError):bandit(d,0,T)
        d=bm();d["metrics"]["a/x.py"]={}
        with self.assertRaises(CoverageError):bandit(d,0,T)
    def test_duplicate_json(self):
        with self.assertRaises(CoverageError):read_json(b'{"x":0,"x":1}')
        with self.assertRaises(CoverageError):read_json(b'{"x":NaN}')
    def test_missing_empty_report(self):
        for raw in (b"",b"not-json"):
            with self.assertRaises(CoverageError):read_json(raw)
    def test_diagnostic_never_emits_raw(self):
        s=sg();s["results"]=[{"check_id":"security.cave-reference-no-network-import","secret":"synthetic-secret-evidence"},
            {"check_id":"synthetic-secret-evidence"}]
        d=diagnostic(s,"semgrep",T)
        self.assertEqual(d["rule_counts"],{"cave-reference-no-network-import":1,"OTHER":1})
        self.assertEqual(d["scanned"],2)
        self.assertNotIn("synthetic-secret-evidence",json.dumps(d))
        self.assertNotIn("a/x.py",json.dumps(d))
        with self.assertRaises(CoverageError):semgrep(s,0,T)
    def test_trusted_empty_duplicate(self):
        for trusted in ([],["a/x.py","/src/a/x.py"]):
            with self.assertRaises(CoverageError):semgrep(sg(),0,trusted)


class InventoryTest(unittest.TestCase):
    def test_exact_git_index_and_mutation(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); (root/"security").mkdir(); (root/"a.py").write_text("x=1\n"); (root/CONFIG).write_text("rules: []\n")
            run_program([GIT,"init","-q",str(root)],check=True,timeout=15)
            run_program([GIT,"-C",str(root),"add","--","a.py",CONFIG],check=True,timeout=15)
            blob=run_program([GIT,"-C",str(root),"hash-object",CONFIG],check=True,capture_output=True,text=True,timeout=15).stdout.strip()
            self.assertEqual(set(inventory(root,["a.py"],blob)),{"a.py",CONFIG})
            (root/"a.py").write_text("x=2\n")
            with self.assertRaisesRegex(CoverageError,"TRACKED_CONTENT_CHANGED"):inventory(root,["a.py"],blob)
    def test_new_path_and_symlink_are_held(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); (root/"security").mkdir(); (root/"a.py").write_text("x=1\n"); (root/"extra.py").write_text("x=2\n"); (root/CONFIG).write_text("rules: []\n")
            run_program([GIT,"init","-q",str(root)],check=True,timeout=15)
            run_program([GIT,"-C",str(root),"add","--","a.py","extra.py",CONFIG],check=True,timeout=15)
            blob=run_program([GIT,"-C",str(root),"hash-object",CONFIG],check=True,capture_output=True,text=True,timeout=15).stdout.strip()
            with self.assertRaisesRegex(CoverageError,"TRACKED_SCOPE_MISMATCH"):inventory(root,["a.py"],blob)
            (root/"extra.py").unlink();(root/"extra.py").symlink_to(root/"a.py")
            run_program([GIT,"-C",str(root),"add","--","extra.py"],check=True,timeout=15)
            with self.assertRaisesRegex(CoverageError,"TRACKED_MODE"):inventory(root,["a.py","extra.py"],blob)

if __name__=="__main__":unittest.main()
