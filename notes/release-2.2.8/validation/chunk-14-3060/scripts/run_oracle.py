#!/usr/bin/env python3
"""tclsh oracle (8.4-9.1) with Tcllib 2.0 on TCLLIBPATH. Usage: run_oracle.py FIXDIR OUT.json"""
import sys, os, json, subprocess, glob, tempfile
from concurrent.futures import ThreadPoolExecutor
fix, out = os.path.abspath(sys.argv[1]), sys.argv[2]
TCLLIB = "/home/user/tcl-lsp/tmp/tcllib-2.0/modules"
def oracle(a):
    v, f = a
    env = dict(os.environ, TCLLIBPATH=TCLLIB)
    with tempfile.TemporaryDirectory() as td:
        try:
            p = subprocess.run([os.path.expanduser(f"~/.local/bin/tclsh{v}"), f], cwd=td, env=env,
                               capture_output=True, text=True, timeout=15, stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            return {"status": "timeout", "first_err": "", "stdout": ""}
    err = [l for l in p.stderr.strip().splitlines() if not l.startswith("error reading package index")]
    return {"status": "ok" if p.returncode == 0 else "error", "exit": p.returncode, "first_err": err[0] if err else "", "stdout": p.stdout.strip()[:300]}
files = sorted(glob.glob(fix + "/*.tcl"))
res = {os.path.basename(f): {} for f in files}
jobs = [(v, f) for f in files for v in ["8.4", "8.5", "8.6", "9.0", "9.1"]]
with ThreadPoolExecutor(4) as ex:
    for (v, f), r in zip(jobs, ex.map(oracle, jobs)):
        res[os.path.basename(f)][v] = r
json.dump(res, open(out, "w"), indent=1)
