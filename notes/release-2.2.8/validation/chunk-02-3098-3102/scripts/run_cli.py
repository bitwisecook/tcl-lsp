#!/usr/bin/env python3
"""run_cli.py FXDIR OUT.json LABEL BINARY  -> W210 rows for each fixture x dialect (CLI, 1-based)."""
import json, subprocess, sys, glob, os, re
fxdir, out, label, binary = sys.argv[1:5]
dialects = ["tcl8.4","tcl8.5","tcl8.6","tcl9.0","tcl9.1"]
files = sorted(glob.glob(os.path.join(fxdir, "*.tcl")))
res = {}
for d in dialects:
    for i in range(0, len(files), 150):
        chunk = files[i:i+150]
        p = subprocess.run([binary, "diag", "--json", "--show-suppressed", "--dialect", d, *chunk],
                           capture_output=True, text=True, timeout=3000)
        if p.returncode not in (0, 1):
            print("ERR", d, i, p.returncode, p.stderr[:300], file=sys.stderr); continue
        data = json.loads(p.stdout)
        for ent in data:
            name = os.path.basename(ent["file"])[:-4]
            rows = []
            for kind, lst in (("active", ent["diagnostics"]), ("suppressed", ent.get("suppressed", []))):
                for r in lst:
                    codes = r.get("codes") or ([r["code"]] if r.get("code") else [])
                    if "W210" in codes:
                        m = re.search(r"Variable '(.*?)' is", r.get("message") or "")
                        rows.append(dict(kind=kind, line1=r.get("line"), col1=r.get("column"), var=m and m[1]))
            res.setdefault(name, {})[d] = rows
json.dump(dict(label=label, binary=binary, results=res), open(out, "w"))
print(label, len(res), "fixtures")
