#!/usr/bin/env python3
"""Corpus differential: tcl diag --json on third-party Tcl sources under /home/user/tcl-lsp/tmp (not copied).
Records only S100/S101/S102 (1-based line:col)."""
import json, subprocess, sys, glob, os, time
from concurrent.futures import ThreadPoolExecutor
BIN = "/tmp/claude-0/s/252694261972/scratchpad/v940/bin"
T = "/home/user/tcl-lsp/tmp"
SETS = [
 ("tcllib-2.0/tcl8.6", "tcl8.6", ["tcllib-2.0"]),
 ("tcllib-2.0/tcl8.5", "tcl8.5", ["tcllib-2.0"]),
 ("tcl8.4.20+tk8.4.20", "tcl8.4", ["tcl8.4.20/library", "tk8.4.20/library"]),
 ("tcl8.5.19+tk8.5.19", "tcl8.5", ["tcl8.5.19/library", "tk8.5.19/library"]),
 ("tcl8.6.18+tk8.6.18", "tcl8.6", ["tcl8.6.18/library", "tk8.6.18/library"]),
 ("tcl9.0.5", "tcl9.0", ["tcl9.0.5/library"]),
 ("tcl9.1.0", "tcl9.1", ["tcl9.1.0/library"]),
]
S = ("S100", "S101", "S102")
def run(j):
    b, name, d, files = j
    t = time.time()
    # chunks of 100 files per process
    rows = []
    for k in range(0, len(files), 100):
        p = subprocess.run([f"{BIN}/tcl-{b}", "diag", "--dialect", d, "--json", "--fail-on", "none", *files[k:k+100]], capture_output=True, text=True, timeout=3000)
        o = p.stdout; i = o.find("[")
        for e in json.loads(o[i:]):
            rows.append([e["file"], [[x["line"], x["column"], x["severity"], x["code"], x["message"]] for x in e["diagnostics"] if x["code"] in S]])
    return dict(bin=b, set=name, dialect=d, nfiles=len(files), secs=round(time.time() - t, 1), rows=rows)
jobs = []
for name, d, dirs in SETS:
    files = sorted(f for x in dirs for f in glob.glob(f"{T}/{x}/**/*.tcl", recursive=True))
    for b in ("base", "fixed"): jobs.append((b, name, d, files))
with ThreadPoolExecutor(2) as ex: res = list(ex.map(run, jobs))
json.dump(res, open(sys.argv[1], "w"))
for r in res: print(r["bin"], r["set"], r["nfiles"], r["secs"], sum(len(x[1]) for x in r["rows"]))
