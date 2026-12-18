#!/usr/bin/env python3
"""Clean CLI run. Cross-file state leaks inside one `tcl diag a.tcl b.tcl ...` run (a class defined by one
file shows up in another: see results/leak-check-all.json), so fixtures that define anything
(oo::/proc/namespace/rename/interp alias/package ifneeded/mixin/superclass) are run one process per file;
the rest are run in one batch per binary/dialect. Usage: run_hybrid.py FIXDIR OUTDIR BINROOT"""
import sys, os, json, subprocess, glob, re
from concurrent.futures import ThreadPoolExecutor
fix, out, binroot = [os.path.abspath(a) for a in sys.argv[1:4]]
files = sorted(glob.glob(fix + "/*.tcl"))
DEF = re.compile(r"oo::|proc |namespace eval|rename|interp alias|package ifneeded|mixin|superclass")
definers = [f for f in files if DEF.search(open(f).read())]
plain = [f for f in files if f not in set(definers)]
DIALECTS = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"]
def run(b, d, fl):
    p = subprocess.run([f"{binroot}/{b}/tcl", "diag", "--json", "--dialect", d] + fl, capture_output=True, text=True, timeout=1800)
    t = p.stdout; data = json.loads(t[t.find("["):])
    return {os.path.basename(e["file"]): {"exit": p.returncode, "diags": [(x["line"], x["column"], x["severity"], x["code"], x["message"]) for x in e["diagnostics"]]} for e in data}
jobs = [(b, d, [f]) for b in ("fixed", "base") for d in DIALECTS for f in definers] + [(b, d, plain) for b in ("fixed", "base") for d in DIALECTS]
res = {"fixed": {}, "base": {}}
with ThreadPoolExecutor(6) as ex:
    for (b, d, fl), r in zip(jobs, ex.map(lambda a: run(*a), jobs)):
        for n, v in r.items():
            res[b].setdefault(n, {})[d] = v
for b in res:
    json.dump(res[b], open(f"{out}/cli-{b}.json", "w"), indent=1)
json.dump({"definers": len(definers), "plain": len(plain)}, open(f"{out}/hybrid-info.json", "w"))
print("done", len(definers), len(plain))
