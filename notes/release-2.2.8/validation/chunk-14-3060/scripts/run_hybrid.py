#!/usr/bin/env python3
"""Clean CLI run with an on-disk cache (resumable). Cross-file state leaks inside one `tcl diag a.tcl b.tcl ...`
run (a class defined by one file shows up in another: see results/leak-check-all.json), so fixtures that define
anything (oo::/proc/namespace/rename/interp alias/package ifneeded/mixin/superclass) are run one process per
file; the rest are run in one batch per binary/dialect.
Usage: run_hybrid.py FIXDIR OUTDIR BINROOT [dialects,comma]   (cache: OUTDIR/hybrid-cache/)"""
import sys, os, json, subprocess, glob, re, hashlib
from concurrent.futures import ThreadPoolExecutor
fix, out, binroot = [os.path.abspath(a) for a in sys.argv[1:4]]
DIALECTS = (sys.argv[4] if len(sys.argv) > 4 else "tcl9.0,tcl8.6,tcl9.1,tcl8.5,tcl8.4,jim").split(",")
cache = out + "/hybrid-cache"; os.makedirs(cache, exist_ok=True)
files = sorted(glob.glob(fix + "/*.tcl"))
DEF = re.compile(r"oo::|proc |namespace eval|rename|interp alias|package ifneeded|mixin|superclass")
definers = [f for f in files if DEF.search(open(f).read())]
plain = [f for f in files if f not in set(definers)]
def run(a):
    b, d, fl = a
    key = hashlib.md5((b + d + "|".join(fl)).encode()).hexdigest()
    cf = f"{cache}/{key}.json"
    if os.path.exists(cf): return json.load(open(cf))
    p = subprocess.run([f"{binroot}/{b}/tcl", "diag", "--json", "--dialect", d] + fl, capture_output=True, text=True, timeout=1800)
    t = p.stdout; data = json.loads(t[t.find("["):])
    r = {os.path.basename(e["file"]): {"exit": p.returncode, "diags": [(x["line"], x["column"], x["severity"], x["code"], x["message"]) for x in e["diagnostics"]]} for e in data}
    json.dump(r, open(cf, "w"))
    return r
jobs = [(b, d, fl) for d in DIALECTS for b in ("fixed", "base") for fl in [plain]] + \
       [(b, d, [f]) for d in DIALECTS for b in ("fixed", "base")
        for f in (definers if d in ("tcl9.0", "tcl8.6") else definers[::3])]   # other dialects: every 3rd definer (time budget)
def collect():
    res = {"fixed": {}, "base": {}}
    for b, d, fl in jobs:
        key = hashlib.md5((b + d + "|".join(fl)).encode()).hexdigest()
        cf = f"{cache}/{key}.json"
        if os.path.exists(cf):
            for n, v in json.load(open(cf)).items(): res[b].setdefault(n, {})[d] = v
    for b in res: json.dump(res[b], open(f"{out}/cli-{b}.json", "w"), indent=1)
with ThreadPoolExecutor(5) as ex:
    for i, _ in enumerate(ex.map(run, jobs)):
        if i % 100 == 0: collect(); print("progress", i, "/", len(jobs), flush=True)
collect()
print("done", len(definers), len(plain), flush=True)
