#!/usr/bin/env python3
"""run_tclsh.py DIR OUT.json: run each fixture under the five pinned tclsh (argv empty)."""
import json, subprocess, sys, glob, os
from concurrent.futures import ThreadPoolExecutor
H = os.path.expanduser("~/.local/bin")
V = ["8.4", "8.5", "8.6", "9.0", "9.1"]
def one(j):
    v, f = j
    try:
        p = subprocess.run([f"{H}/tclsh{v}", f], capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL)
        return dict(v=v, file=f, rc=p.returncode, out=p.stdout[:200], err=p.stderr[:200])
    except subprocess.TimeoutExpired:
        return dict(v=v, file=f, rc=-9, out="", err="TIMEOUT")
d, o = sys.argv[1:3]
files = sorted(glob.glob(d + "/*.tcl"))
with ThreadPoolExecutor(4) as ex: r = list(ex.map(one, [(v, f) for f in files for v in V]))
json.dump(r, open(o, "w")); print(len(r))
