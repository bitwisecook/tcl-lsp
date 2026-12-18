#!/usr/bin/env python3
"""run_cli.py DIR OUT.json : tcl diag --json, one process per (binary,dialect) over all files in DIR.
Then re-time every file individually on --time-individual list (names from argv[3:]).
Positions are 1-based line:col (CLI)."""
import json, subprocess, sys, time, os, glob
from concurrent.futures import ThreadPoolExecutor
BIN = "/tmp/claude-0/s/252694261972/scratchpad/v940/bin"
DIALECTS = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
def batch(job):
    b, d, files = job
    t = time.time()
    p = subprocess.run([f"{BIN}/tcl-{b}", "diag", "--dialect", d, "--json", "--fail-on", "none", *files],
                       capture_output=True, text=True, timeout=3000)
    secs = time.time() - t
    out = p.stdout; i = out.find("[")
    data = json.loads(out[i:])
    rows = []
    for e in data:
        rows.append(dict(bin=b, dialect=d, file=e["file"], diags=[[x["line"], x["column"], x["severity"], x["code"], x["message"]] for x in e["diagnostics"]]))
    return dict(bin=b, dialect=d, rc=p.returncode, secs=secs, nfiles=len(files), got=len(rows), rows=rows, err=p.stderr[:300])
def single(job):
    b, d, f = job
    t = time.time()
    p = subprocess.run([f"{BIN}/tcl-{b}", "diag", "--dialect", d, "--json", "--fail-on", "none", f], capture_output=True, text=True, timeout=300)
    return dict(bin=b, dialect=d, file=f, rc=p.returncode, secs=round(time.time() - t, 2))
if __name__ == "__main__":
    d, outp = sys.argv[1], sys.argv[2]
    files = sorted(glob.glob(os.path.join(d, "*.tcl")))
    jobs = [(b, di, files) for di in DIALECTS for b in ("base", "fixed")]
    with ThreadPoolExecutor(3) as ex: res = list(ex.map(batch, jobs))
    json.dump(res, open(outp, "w"))
    for r in res: print(r["bin"], r["dialect"], "rc", r["rc"], "secs %.1f" % r["secs"], r["got"], "/", r["nfiles"])
