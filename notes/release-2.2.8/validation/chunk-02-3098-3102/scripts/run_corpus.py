#!/usr/bin/env python3
"""run_corpus.py OUT.json LABEL BINARY : W210 rows over the on-disk corpora (paths listed, not copied)."""
import json, subprocess, sys, glob, os, re
out, label, binary = sys.argv[1:4]
T = "/home/user/tcl-lsp/tmp"
sets = {
 "tcllib-2.0/tcl8.6": ("tcl8.6", sorted(glob.glob(f"{T}/tcllib-2.0/**/*.test", recursive=True))),
 "tcl9.1.0-tests/tcl9.1": ("tcl9.1", sorted(glob.glob(f"{T}/tcl9.1.0/tests/*.test"))),
 "tcl8.6.18-tests/tcl8.6": ("tcl8.6", sorted(glob.glob(f"{T}/tcl8.6.18/tests/*.test"))),
}
res = {}; timeouts = []
from concurrent.futures import ThreadPoolExecutor
MAXKB = 400
def work(job):
    key, dialect, chunk = job
    try:
        p = subprocess.run([binary, "diag", "--json", "--show-suppressed", "--dialect", dialect, *chunk], capture_output=True, text=True, timeout=300)
    except subprocess.TimeoutExpired:
        return key, chunk, None
    if p.returncode not in (0, 1):
        return key, chunk, None
    return key, chunk, json.loads(p.stdout)
jobs = []
for key, (dialect, files) in sets.items():
    files = [f for f in files if os.path.getsize(f) <= MAXKB*1024]
    for i in range(0, len(files), 8):
        jobs.append((key, dialect, files[i:i+8]))
with ThreadPoolExecutor(int(os.environ.get("W", "4"))) as ex:
  for key, chunk, data in ex.map(work, jobs):
    if data is None:
        timeouts.extend(chunk); continue
    if True:
        for ent in data:
            rows = []
            for kind, lst in (("active", ent["diagnostics"]), ("suppressed", ent.get("suppressed", []))):
                for r in lst:
                    codes = r.get("codes") or ([r["code"]] if r.get("code") else [])
                    if "W210" in codes:
                        m = re.search(r"Variable '(.*?)' is", r.get("message") or "")
                        rows.append(dict(kind=kind, line1=r.get("line"), col1=r.get("column"), var=m and m[1]))
            res[f"{key}::{ent['file']}"] = rows
json.dump(dict(label=label, binary=binary, timeouts=timeouts, results=res), open(out, "w"))
print(label, len(res), "files", sum(len(v) for v in res.values()), "W210 rows")
