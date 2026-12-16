#!/usr/bin/env python3
"""W210 check: tcl diag --json (1-based line:column) on fixtures, releases 8.6 and 9.1."""
import json, os, subprocess, sys
H = os.path.dirname(os.path.abspath(__file__)); B = "/home/user/rc/target/debug/tcl"
out = {}
for f in sorted(os.listdir(H + "/fx")):
    if not f.endswith(".tcl"): continue
    for rel in ("8.6", "9.1"):
        p = subprocess.run([B, "diag", "--json", "--dialect", "tcl" + rel, H + "/fx/" + f], capture_output=True, text=True)
        d = json.loads(p.stdout)
        out[f"{f[:-4]}@{rel}"] = [(x["code"], x["line"], x["column"]) for e in d for x in e["diagnostics"]]
json.dump(out, open(H + "/w210.json", "w"), indent=1)
for k, v in out.items(): print(k, [x for x in v if x[0] == "W210"])
