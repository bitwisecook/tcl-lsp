#!/usr/bin/env python3
"""Re-score `minify --compact` from results/out/*/minc (written by minc2.py) and patch results/scores.json."""
import os, re, json, glob, subprocess, time
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
env = dict(os.environ, LC_ALL="C.UTF-8")
home = os.path.expanduser("~/.local/bin")
S = json.load(open(ROOT + "/results/scores.json")); O = json.load(open(ROOT + "/results/orig.json"))
comp = {}
for f in glob.glob(ROOT + "/results/minc2_*.json"):
    comp.update(json.load(open(f))["compacted"])
def tcl(v, path):
    t0 = time.time()
    try:
        p = subprocess.run([f"{home}/tclsh{v}", path], capture_output=True, env=env, timeout=15, stdin=subprocess.DEVNULL, cwd=os.path.dirname(path))
        so = p.stdout.decode("utf-8", "replace"); se = p.stderr.decode("utf-8", "replace"); rc = p.returncode
    except subprocess.TimeoutExpired:
        so, se, rc = "", "", "TIMEOUT"
    return {"out": so, "err1": se.split("\n")[0].replace(path, "F"), "rc": rc, "t": round(time.time() - t0, 2)}
jobs = []
for p in glob.glob(ROOT + "/results/out/*/minc/*/fx_*.tcl"):
    m = re.search(r"out/(\w+)/minc/(8\.\d|9\.\d)/fx_(\d+)\.tcl", p)
    b, d, i = m.group(1), m.group(2), int(m.group(3))
    jobs.append((i, b, d, p))
with ThreadPoolExecutor(6) as ex: runs = list(ex.map(lambda j: tcl(j[2], j[3]), jobs))
n = 0
for (i, b, d, p), r in zip(jobs, runs):
    o = O[f"{i}|{d}"]
    why = [w for w, bad in (("stdout", r["out"] != o["out"]), ("exit", r["rc"] != o["rc"]), ("stderr", r["err1"] != o["err1"])) if bad]
    S[f"{i}|{b}|minc|{d}"] = {"status": "MATCH" if not why else "MISMATCH", "why": why, "codes": [], "t": r["t"],
        "orig": {k: o[k] for k in ("out", "err1", "rc")}, "got": {k: r[k] for k in ("out", "err1", "rc")},
        "compacted": comp.get(f"{i}|{b}|{d}", "unknown")}
    n += 1
json.dump(S, open(ROOT + "/results/scores.json", "w"), ensure_ascii=False)
print("rescored", n)
