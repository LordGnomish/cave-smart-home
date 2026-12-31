"""One part of the planted mistakes, on a machine of GitHub. job.json says what is planted where."""
import json, os, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
here = Path(__file__).resolve().parent
job, shard, shards = json.loads((here / "job.json").read_text()), int(sys.argv[1]), int(sys.argv[2])
folder = (here.parent / job["folder"]).resolve()
cases = [["nothing planted", "", ""], *job["cases"]]
def one(case):
    name, old, new = case
    with tempfile.TemporaryDirectory(prefix="plant-") as t:
        copy = Path(t) / "x"
        shutil.copytree(folder, copy, ignore=shutil.ignore_patterns("__pycache__", ".git", ".plant"), symlinks=True)
        path = copy / job["program"]; text = path.read_text()
        if old:
            if text.count(old) != 1: return f"??     {name}: stands {text.count(old)} times"
            path.write_text(text.replace(old, new))
        try:
            done = subprocess.run([sys.executable, "-B", "-m", "unittest", *job["tests"]], cwd=copy / job["cwd"], capture_output=True, text=True, timeout=job["seconds"], stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            return f"red    {name} | (too long)"
        bad = sorted({l.split(" (")[0].split(": ")[1] for l in done.stderr.splitlines() if l.startswith(("FAIL:", "ERROR:"))})
        if not old and done.returncode: print(done.stderr[-3000:], flush=True)
        return ("GREEN  " if done.returncode == 0 else "red    ") + name + " | " + ", ".join(bad)[:150]
with ThreadPoolExecutor(job["parallel"]) as pool:
    for line in pool.map(one, cases[shard::shards]): print("PLANT " + line, flush=True)
