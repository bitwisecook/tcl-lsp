#!/usr/bin/env python3
"""run_corpus_subset.py LIST OUT.json LABEL BINARY : like run_corpus.py but only the listed files (dialect picked from the path)."""
import json, subprocess, sys, re
from concurrent.futures import ThreadPoolExecutor
lst, out, label, binary = sys.argv[1:5]
files = [l.strip() for l in open(lst) if l.strip()]
def dialect(f): return "tcl9.1" if "/tcl9.1.0/" in f else "tcl8.6"
def work(f):
    try:
        p = subprocess.run([binary, "diag", "--json", "--show-suppressed", "--dialect", dialect(f), f], capture_output=True, text=True, timeout=240)
        return f, json.loads(p.stdout)[0] if p.returncode in (0, 1) else None
    except Exception:
        return f, None
res = {}; to = []
with ThreadPoolExecutor(4) as ex:
    for f, ent in ex.map(work, files):
        if ent is None: to.append(f); continue
        rows = []
        for kind, l in (("active", ent["diagnostics"]), ("suppressed", ent.get("suppressed", []))):
            for r in l:
                codes = r.get("codes") or ([r["code"]] if r.get("code") else [])
                if "W210" in codes:
                    m = re.search(r"Variable '(.*?)' is", r.get("message") or "")
                    rows.append(dict(kind=kind, line1=r.get("line"), col1=r.get("column"), var=m and m[1]))
        res[f"subset::{f}"] = rows
json.dump(dict(label=label, binary=binary, timeouts=to, results=res), open(out, "w"))
print(label, len(res), "files", len(to), "timeouts")
