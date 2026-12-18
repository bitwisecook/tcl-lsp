#!/usr/bin/env python3
"""Corpus differential (resumable): tcl diag --json on third-party Tcl sources under /home/user/tcl-lsp/tmp (not copied).
run_corpus.py OUT.jsonl [budget_secs]. Records only S100/S101/S102 (CLI = 1-based line:col). 2 files per process."""
import json, subprocess, sys, glob, os, time
from concurrent.futures import ThreadPoolExecutor
BIN = "/tmp/claude-0/s/252694261972/scratchpad/v940/bin"
T = "/home/user/tcl-lsp/tmp"
SETS = [
 ("tcl9.1.0", "tcl9.1", ["tcl9.1.0/library"]),
 ("tcl9.0.5", "tcl9.0", ["tcl9.0.5/library"]),
 ("tcl8.6.18", "tcl8.6", ["tcl8.6.18/library"]),
 ("tcl8.5.19", "tcl8.5", ["tcl8.5.19/library"]),
 ("tcl8.4.20", "tcl8.4", ["tcl8.4.20/library"]),
 ("tk8.6.18", "tcl8.6", ["tk8.6.18/library"]),
 ("tcllib-2.0-smallest40", "tcl8.6", ["tcllib-2.0"]),
]
S = ("S100", "S101", "S102")
out = sys.argv[1]; budget = int(sys.argv[2]) if len(sys.argv) > 2 else 500; t0 = time.time()
done = set()
if os.path.exists(out):
    for l in open(out):
        x = json.loads(l); done.add((x["bin"], x["set"], x["chunk"]))
jobs = []
for name, d, dirs in SETS:
    files = sorted(f for x in dirs for f in glob.glob(f"{T}/{x}/**/*.tcl", recursive=True))
    # relevance filter: files with an empty-literal initialiser and a lappend, < 40 KB (the #940 shape), smallest first
    import re
    def rel(f):
        t = open(f, errors="ignore").read()
        return os.path.getsize(f) < 40000 and re.search(r'set \w+ (\{\}|"")', t) and "lappend" in t
    files = sorted((f for f in files if rel(f)), key=os.path.getsize)
    if "smallest40" in name: files = files[:40]
    open(os.path.join(os.path.dirname(os.path.abspath(out)), "corpus_files.txt"), "a").write("\n".join(f"{name}\t{f}" for f in files) + "\n") if not os.path.exists(out) else None
    for k in range(0, len(files), 2):
        for b in ("base", "fixed"):
            if (b, name, k) not in done: jobs.append((b, name, d, k, files[k:k+2]))
PRIO = {'tcllib-2.0-smallest40': 0, 'tk8.6.18': 1, 'tcl8.6.18': 2}
jobs.sort(key=lambda j: PRIO.get(j[1], 3))
def run(j):
    if time.time() - t0 > budget: return 0
    b, name, d, k, fl = j
    p = subprocess.run([f"{BIN}/tcl-{b}", "diag", "--dialect", d, "--json", "--fail-on", "none", *fl], capture_output=True, text=True, timeout=1500)
    o = p.stdout; i = o.find("[")
    rows = [[e["file"], [[x["line"], x["column"], x["severity"], x["code"], x["message"]] for x in e["diagnostics"] if x["code"] in S]] for e in json.loads(o[i:])]
    open(out, "a").write(json.dumps(dict(bin=b, set=name, dialect=d, chunk=k, nfiles=len(fl), rows=rows)) + "\n")
    return 1
with ThreadPoolExecutor(4) as ex: n = sum(ex.map(run, jobs))
print("ran", n, "of", len(jobs), "remaining", len(jobs) - n)
