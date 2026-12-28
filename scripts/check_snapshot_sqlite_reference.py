#!/usr/bin/env python3
"""Synthetic TEMP-only SQLite reference. Not either native product or an authenticated anchor."""
import copy
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

FIELDS=("store","loop","revision","fence","config","registry","clock","cursors")
CHANNELS=(1,2)
MARKER=b"snapshot-reference-v1\n"
LIMIT=(1<<63)-1  # SQLite signed integer fixture limit, not a u64 product limit.

def canonical(x):
    return json.dumps(x,sort_keys=True,separators=(",",":"),ensure_ascii=True,allow_nan=False).encode("ascii")
def digest(data):
    return hashlib.sha256(b"snapshot-reference-v1\0"+data).hexdigest()
def state_hash(x):
    return digest(canonical(x))
def valid_state(x):
    if type(x) is not dict or set(x)!=set(FIELDS):
        raise ValueError("state shape")
    for k in FIELDS[:-1]:
        if type(x[k]) is not int or not (1<=x[k]<=LIMIT):
            raise ValueError(k)
    if type(x["cursors"]) is not list or len(x["cursors"])!=len(CHANNELS):
        raise ValueError("cursor count")
    for ch,c in zip(CHANNELS,x["cursors"],strict=True):
        if type(c) is not dict or set(c)!={"channel","seq","value"} or type(c["channel"]) is not int or c["channel"]!=ch:
            raise ValueError("cursor key/order")
        if type(c["seq"]) is not int or not (0<=c["seq"]<=LIMIT):
            raise ValueError("sequence")
        if type(c["value"]) is not int or not (-1000000<=c["value"]<=1000000):
            raise ValueError("synthetic value")

def candidate(old,delta=1):
    x=copy.deepcopy(old)
    x["revision"]+=1
    x["fence"]+=1
    for c in x["cursors"]:
        c["seq"]+=delta
        c["value"]+=delta
    return x
def receipt_bytes(attempt,old,new):
    return canonical({"schema":1,"attempt":attempt,"old":state_hash(old),"new":state_hash(new),"revision":new["revision"],"fence":new["fence"]})

def db_path(directory):
    p=Path(directory).resolve(strict=True)
    if not p.name.startswith("cave-snapshot-test-") or (p/"fixture.marker").read_bytes()!=MARKER:
        raise ValueError("not a synthetic test directory")
    db=p/"fixture.sqlite"
    if db.is_symlink() or db.parent!=p:
        raise ValueError("not a fixture database")
    return db
def conn(directory,create=False,timeout=2):
    path=db_path(directory)
    uri=path.as_uri()+("?mode=rwc" if create else "?mode=rw")
    c=sqlite3.connect(uri,uri=True,timeout=timeout,isolation_level=None)
    c.execute("PRAGMA foreign_keys=ON")
    c.execute("PRAGMA synchronous=FULL")
    c.execute("PRAGMA wal_autocheckpoint=0")
    if create:
        if c.execute("PRAGMA journal_mode=WAL").fetchone()[0]!="wal":
            raise ValueError("WAL unavailable")
    elif c.execute("PRAGMA journal_mode").fetchone()[0]!="wal":
        raise ValueError("unexpected journal mode")
    return c
def bootstrap(directory):
    path=Path(directory)
    (path/"fixture.marker").write_bytes(MARKER)
    c=conn(directory,True)
    base={"store":7,"loop":1,"revision":1,"fence":1,"config":2,"registry":3,"clock":5,"cursors":[{"channel":1,"seq":80,"value":10},{"channel":2,"seq":90,"value":20}]}
    c.executescript("""
    CREATE TABLE snapshots(revision INTEGER PRIMARY KEY,digest TEXT NOT NULL UNIQUE,attempt TEXT NOT NULL UNIQUE,state BLOB NOT NULL,base_digest TEXT NOT NULL,receipt BLOB NOT NULL,receipt_digest TEXT NOT NULL);
    CREATE TABLE cursors(revision INTEGER NOT NULL REFERENCES snapshots(revision),channel INTEGER NOT NULL,seq INTEGER NOT NULL,value INTEGER NOT NULL,PRIMARY KEY(revision,channel));
    CREATE TABLE head(singleton INTEGER PRIMARY KEY CHECK(singleton=1),revision INTEGER NOT NULL REFERENCES snapshots(revision),digest TEXT NOT NULL);
    """)
    raw=canonical(base)
    c.execute("BEGIN IMMEDIATE")
    c.execute("INSERT INTO snapshots VALUES(?,?,?,?,?,?,?)",(1,state_hash(base),"bootstrap",raw,"",b"",digest(b"")))
    for q in base["cursors"]:
        c.execute("INSERT INTO cursors VALUES(?,?,?,?)",(1,q["channel"],q["seq"],q["value"]))
    c.execute("INSERT INTO head VALUES(1,?,?)",(1,state_hash(base)))
    c.execute("COMMIT")
    c.close()
    return base

def get_snapshot(c,rev):
    row=c.execute("SELECT digest,attempt,state,base_digest,receipt,receipt_digest FROM snapshots WHERE revision=?",(rev,)).fetchone()
    if row is None:
        raise ValueError("missing snapshot")
    d,attempt,raw,base,receipt,rd=row
    x=json.loads(raw)
    valid_state(x)
    if x["revision"]!=rev or canonical(x)!=raw or state_hash(x)!=d or digest(receipt)!=rd:
        raise ValueError("snapshot digest/encoding")
    rows=c.execute("SELECT channel,seq,value FROM cursors WHERE revision=? ORDER BY channel",(rev,)).fetchall()
    if rows!=[(a["channel"],a["seq"],a["value"]) for a in x["cursors"]]:
        raise ValueError("cursor row mismatch")
    if rev==1:
        if attempt!="bootstrap" or base!="" or receipt!=b"":
            raise ValueError("invalid bootstrap")
    else:
        prior=c.execute("SELECT state,digest FROM snapshots WHERE revision=?",(rev-1,)).fetchone()
        if prior is None:
            raise ValueError("missing lineage")
        old=json.loads(prior[0])
        if prior[1]!=base or state_hash(old)!=base or receipt!=receipt_bytes(attempt,old,x):
            raise ValueError("wrong receipt lineage")
        validate_transition(old,x)
    return x,attempt,receipt
def audit(c):
    if c.execute("PRAGMA quick_check").fetchall()!=[("ok",)] or c.execute("PRAGMA foreign_key_check").fetchall():
        raise ValueError("integrity")
    head=c.execute("SELECT revision,digest FROM head WHERE singleton=1").fetchone()
    if head is None or not (1<=head[0]<=32):
        raise ValueError("missing/invalid head")
    if c.execute("SELECT revision FROM snapshots ORDER BY revision").fetchall()!=[(r,) for r in range(1,head[0]+1)]:
        raise ValueError("snapshot history incomplete")
    for rev in range(1,head[0]+1):
        x,_,_=get_snapshot(c,rev)
    if state_hash(x)!=head[1]:
        raise ValueError("head mismatch")
    return x
def validate_transition(old,new):
    valid_state(old)
    valid_state(new)
    for k in ("store","loop","config","registry","clock"):
        if old[k]!=new[k]:
            raise ValueError("identity/generation")
    if new["revision"]!=old["revision"]+1 or new["fence"]!=old["fence"]+1:
        raise ValueError("revision/fence")
    if any(n["seq"]<=o["seq"] for o,n in zip(old["cursors"],new["cursors"],strict=True)):
        raise ValueError("cursor replay")

def crash(stage,point):
    if stage==point:
        os._exit(73)  # process crash only, not a power-loss test.
def apply(directory,attempt,old,new,old_hash,new_hash,stage="",timeout=2):
    if type(attempt) is not str or not attempt or len(attempt)>64 or attempt=="bootstrap":
        raise ValueError("attempt")
    validate_transition(old,new)
    if state_hash(old)!=old_hash or state_hash(new)!=new_hash:
        raise ValueError("unbound supplied digest")
    c=conn(directory,timeout=timeout)
    try:
        try:
            c.execute("BEGIN IMMEDIATE")
        except sqlite3.OperationalError as ex:
            if getattr(ex,"sqlite_errorcode",None) in (sqlite3.SQLITE_BUSY,sqlite3.SQLITE_LOCKED):
                return "busy",None
            raise
        current=audit(c)
        found=c.execute("SELECT revision FROM snapshots WHERE attempt=?",(attempt,)).fetchone()
        if found:
            installed,_,receipt=get_snapshot(c,found[0])
            if canonical(installed)!=canonical(new) or receipt!=receipt_bytes(attempt,old,new):
                raise ValueError("attempt collision")
            c.execute("ROLLBACK")
            return "historical-receipt",receipt  # not proof it is still current; no write.
        if canonical(current)!=canonical(old) or old_hash!=state_hash(current):
            c.execute("ROLLBACK")
            return "stale",None
        crash(stage,"after-compare")
        receipt=receipt_bytes(attempt,old,new)
        c.execute("INSERT INTO snapshots VALUES(?,?,?,?,?,?,?)",(new["revision"],new_hash,attempt,canonical(new),old_hash,receipt,digest(receipt)))
        crash(stage,"after-snapshot")
        for i,q in enumerate(new["cursors"]):
            c.execute("INSERT INTO cursors VALUES(?,?,?,?)",(new["revision"],q["channel"],q["seq"],q["value"]))
            if i==0: crash(stage,"mid-cursor")
        if c.execute("UPDATE head SET revision=?,digest=? WHERE singleton=1 AND revision=? AND digest=?",(new["revision"],new_hash,old["revision"],old_hash)).rowcount!=1:
            raise ValueError("CAS mismatch")
        crash(stage,"after-head")
        c.execute("COMMIT")
        crash(stage,"after-commit")
        return "committed",receipt
    finally:
        if c.in_transaction:
            c.execute("ROLLBACK")
        c.close()

def inspect(directory,external_anchor):
    # The independent anchor is supplied by the test, not authenticated here.
    c=conn(directory)
    try:
        c.execute("BEGIN")
        x=audit(c)
        c.execute("ROLLBACK")
        if state_hash(x)!=external_anchor:
            raise ValueError("local/anchor disagreement")
        return x
    finally:
        c.close()

def recover(directory,attempt,old,new):
    c=conn(directory)
    try:
        c.execute("BEGIN")
        audit(c)
        row=c.execute("SELECT revision FROM snapshots WHERE attempt=?",(attempt,)).fetchone()
        if row is None:
            return None
        x,_,receipt=get_snapshot(c,row[0])
        if canonical(x)!=canonical(new) or receipt!=receipt_bytes(attempt,old,new):
            raise ValueError("receipt mismatch")
        return receipt
    finally:
        c.close()

def submit(directory,attempt,old,new,stage="",timeout=2):
    return apply(directory,attempt,old,new,state_hash(old),state_hash(new),stage,timeout)

class Reference(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(prefix="cave-snapshot-test-")
        self.addCleanup(self.temp.cleanup)
        self.d=self.temp.name
        self.old=bootstrap(self.d)
        self.new=candidate(self.old)
    def state(self):
        c=conn(self.d)
        try:
            return audit(c)
        finally:
            c.close()
    def worker(self,attempt,new,stage=""):
        payload=canonical({"attempt":attempt,"old":self.old,"new":new,"stage":stage}).decode("ascii")
        return subprocess.Popen([sys.executable,__file__,"--fixture-worker",self.d,payload],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    def wait(self,p,code=0):
        out,err=p.communicate(timeout=10)
        self.assertEqual(p.returncode,code,(out,err))
        return out.strip()
    def counts(self):
        c=conn(self.d)
        try:
            return (c.execute("SELECT count(*) FROM snapshots").fetchone()[0],
                    c.execute("SELECT count(*) FROM cursors").fetchone()[0],
                    c.execute("SELECT count(*) FROM head").fetchone()[0])
        finally:
            c.close()
    def test_commit_and_exact_recovery(self):
        status,receipt=submit(self.d,"A",self.old,self.new)
        self.assertEqual(status,"committed")
        self.assertEqual(inspect(self.d,state_hash(self.new)),self.new)
        self.assertEqual(recover(self.d,"A",self.old,self.new),receipt)
        self.assertEqual(submit(self.d,"A",self.old,self.new),("historical-receipt",receipt))
        self.assertEqual(self.counts(),(2,4,1))
    def test_attempt_collision(self):
        submit(self.d,"A",self.old,self.new)
        with self.assertRaises(ValueError): submit(self.d,"A",self.old,candidate(self.old,2))
        self.assertEqual(self.state(),self.new)
    def test_stale(self):
        submit(self.d,"A",self.old,self.new)
        self.assertEqual(submit(self.d,"B",self.old,candidate(self.old,2)),("stale",None))
        self.assertIsNone(recover(self.d,"B",self.old,candidate(self.old,2)))
        self.assertEqual(self.counts(),(2,4,1))
    def test_later_revision_not_missing_attempt(self):
        submit(self.d,"B",self.old,self.new)
        self.assertIsNone(recover(self.d,"A",self.old,self.new))
    def test_wrong_digest(self):
        with self.assertRaises(ValueError): apply(self.d,"A",self.old,self.new,"0"*64,state_hash(self.new))
        self.assertEqual(self.state(),self.old)
    def test_bad_cursor_set(self):
        for rows in [self.new["cursors"][:1],self.new["cursors"]+[self.new["cursors"][0]],self.new["cursors"][::-1],[self.new["cursors"][0]]*2]:
            bad=copy.deepcopy(self.new);bad["cursors"]=rows
            with self.assertRaises(ValueError): submit(self.d,"A",self.old,bad)
        self.assertEqual(self.counts(),(1,2,1))
    def test_replay_sequence(self):
        bad=copy.deepcopy(self.new);bad["cursors"][1]["seq"]=self.old["cursors"][1]["seq"]
        with self.assertRaises(ValueError): submit(self.d,"A",self.old,bad)
        self.assertEqual(self.state(),self.old)
    def test_generation_fence_clock(self):
        for key in ("config","registry","clock","fence","loop","store","revision"):
            bad=copy.deepcopy(self.new);bad[key]+=1
            with self.assertRaises(ValueError): submit(self.d,"A",self.old,bad)
        self.assertEqual(self.state(),self.old)
    def test_crash_before_commit(self):
        for point in ("after-compare","after-snapshot","mid-cursor","after-head"):
            self.wait(self.worker("A",self.new,point),73)
            self.assertEqual(inspect(self.d,state_hash(self.old)),self.old)
            self.assertEqual(self.counts(),(1,2,1))
            self.assertIsNone(recover(self.d,"A",self.old,self.new))
    def test_crash_after_commit(self):
        self.wait(self.worker("A",self.new,"after-commit"),73)
        self.assertEqual(inspect(self.d,state_hash(self.new)),self.new)
        self.assertEqual(recover(self.d,"A",self.old,self.new),receipt_bytes("A",self.old,self.new))
        self.assertEqual(self.counts(),(2,4,1))
    def test_concurrent_competing_candidates(self):
        other=candidate(self.old,2)
        p=self.worker("A",self.new);q=self.worker("B",other)
        statuses=[self.wait(p),self.wait(q)]
        self.assertEqual(sorted(statuses),["committed","stale"])
        self.assertIn(self.state(),[self.new,other])
        self.assertEqual(self.counts(),(2,4,1))
    def test_concurrent_identical_attempt(self):
        p=self.worker("A",self.new);q=self.worker("A",self.new)
        self.assertEqual(sorted([self.wait(p),self.wait(q)]),["committed","historical-receipt"])
        self.assertEqual(self.counts(),(2,4,1))
        self.assertEqual(recover(self.d,"A",self.old,self.new),receipt_bytes("A",self.old,self.new))
    def test_busy_is_not_stale(self):
        c=conn(self.d)
        c.execute("BEGIN IMMEDIATE")
        try: self.assertEqual(submit(self.d,"A",self.old,self.new,timeout=0),("busy",None))
        finally: c.execute("ROLLBACK");c.close()
        self.assertEqual(self.state(),self.old)
        self.assertEqual(submit(self.d,"B",self.old,self.new)[0],"committed")
        self.assertEqual(submit(self.d,"A",self.old,self.new),("stale",None))
    def test_wrong_anchor(self):
        submit(self.d,"A",self.old,self.new)
        with self.assertRaises(ValueError): inspect(self.d,state_hash(self.old))
    def test_old_consistent_backup(self):
        backup=sqlite3.connect(str(Path(self.d)/"old-backup.sqlite"))
        c=conn(self.d);c.backup(backup);c.close();backup.close()
        submit(self.d,"A",self.old,self.new)
        restored=sqlite3.connect(str(Path(self.d)/"old-backup.sqlite"))
        c=conn(self.d);restored.backup(c);restored.close();c.close()
        self.assertEqual(self.state(),self.old)
        with self.assertRaises(ValueError): inspect(self.d,state_hash(self.new))
    def test_corrupt_cursor(self):
        submit(self.d,"A",self.old,self.new)
        c=conn(self.d);c.execute("UPDATE cursors SET seq=1 WHERE revision=2 AND channel=1");c.close()
        with self.assertRaises(ValueError): inspect(self.d,state_hash(self.new))
    def test_corrupt_receipt(self):
        submit(self.d,"A",self.old,self.new)
        c=conn(self.d);c.execute("UPDATE snapshots SET receipt=? WHERE revision=2",(b"forged",));c.close()
        with self.assertRaises(ValueError): recover(self.d,"A",self.old,self.new)
    def test_missing_head(self):
        c=conn(self.d);c.execute("DELETE FROM head");c.close()
        with self.assertRaises(ValueError): submit(self.d,"A",self.old,self.new)
    def test_missing_database(self):
        db_path(self.d).unlink()
        with self.assertRaises(sqlite3.Error): inspect(self.d,state_hash(self.old))
        self.assertFalse(db_path(self.d).exists())
if __name__=="__main__":
    if len(sys.argv)==4 and sys.argv[1]=="--fixture-worker":
        x=json.loads(sys.argv[3])
        status,_=submit(sys.argv[2],x["attempt"],x["old"],x["new"],x["stage"])
        print(status,flush=True)
    else:
        unittest.main(verbosity=2)
