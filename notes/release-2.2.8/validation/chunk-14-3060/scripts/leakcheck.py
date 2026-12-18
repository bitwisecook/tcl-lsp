#!/usr/bin/env python3
"""Compare batch results with single-file runs. Usage: leakcheck.py FIXDIR RESULTS BINROOT EVERY [OUT]"""
import sys, os, json, subprocess, glob
from concurrent.futures import ThreadPoolExecutor
fix, res, binroot, every = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
out = sys.argv[5] if len(sys.argv) > 5 else res + "/leak-check-all.json"
DIALECTS = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"]
files = sorted(glob.glob(fix + "/*.tcl"))[::every]
R = {b: json.load(open(f"{res}/cli-{b}.json")) for b in ("fixed", "base")}
def run(a):
    b, d, f = a
    p = subprocess.run([f"{binroot}/{b}/tcl", "diag", "--json", "--dialect", d, f], capture_output=True, text=True, timeout=300)
    t = p.stdout; data = json.loads(t[t.find("["):])
    return a, [(x["line"], x["column"], x["severity"], x["code"], x["message"]) for x in data[0]["diagnostics"]]
mism = []; n = 0
with ThreadPoolExecutor(4) as ex:
    for (b, d, f), diags in ex.map(run, [(b, d, f) for b in R for d in DIALECTS for f in files]):
        n += 1
        bn = os.path.basename(f)
        if [list(x) for x in diags] != [list(x) for x in R[b][bn][d]["diags"]]:
            mism.append((b, d, bn, diags, R[b][bn][d]["diags"]))
json.dump({"runs": n, "mismatches": mism}, open(out, "w"), indent=1)
print("runs", n, "mismatches", len(mism))
