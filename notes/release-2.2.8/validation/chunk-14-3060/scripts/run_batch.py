#!/usr/bin/env python3
"""Batch CLI runs (one tcl diag per binary/dialect over all fixtures, fast), then verify against
single-file runs on a sample to prove no cross-file leakage. Usage: run_batch.py FIXDIR OUTDIR BINROOT [SAMPLE_EVERY]"""
import sys, os, json, subprocess, glob
from concurrent.futures import ThreadPoolExecutor
fix, out, binroot = sys.argv[1:4]
every = int(sys.argv[4]) if len(sys.argv) > 4 else 12
files = sorted(glob.glob(os.path.join(fix, "*.tcl")))
DIALECTS = os.environ.get("DIALECTS", "tcl8.4,tcl8.5,tcl8.6,tcl9.0,tcl9.1,jim").split(",")
SUF = os.environ.get("SUFFIX", "")
def run(b, d, fl):
    p = subprocess.run([f"{binroot}/{b}/tcl", "diag", "--json", "--dialect", d] + fl, capture_output=True, text=True, timeout=1800)
    t = p.stdout; data = json.loads(t[t.find("["):])
    r = {}
    for e in data:
        r[os.path.basename(e["file"])] = {"exit": p.returncode, "diags": [(x["line"], x["column"], x["severity"], x["code"], x["message"]) for x in e["diagnostics"]]}
    return r
def job(a):
    b, d = a; return (b, d, run(b, d, files))
res = {b: {} for b in ("fixed", "base")}
with ThreadPoolExecutor(4) as ex:
    for b, d, r in ex.map(job, [(b, d) for b in res for d in DIALECTS]):
        for n, v in r.items():
            res[b].setdefault(n, {})[d] = v
for b in res:
    json.dump(res[b], open(f"{out}/cli{SUF}-{b}.json", "w"), indent=1)
# leakage check
sample = files[::every]
mism = []
def chk(a):
    b, d, f = a
    return (b, d, os.path.basename(f), run(b, d, [f]))
with ThreadPoolExecutor(4) as ex:
    for b, d, n, r in ex.map(chk, [(b, d, f) for b in res for d in ("tcl9.0",) for f in sample]):
        if r.get(n, {}).get("diags") != res[b][n][d]["diags"]:
            mism.append((b, d, n))
json.dump({"sampled": len(sample), "mismatches": mism}, open(f"{out}/leak-check{SUF}.json", "w"), indent=1)
print("done; leak mismatches:", len(mism))
