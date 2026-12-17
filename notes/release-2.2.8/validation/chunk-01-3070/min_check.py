#!/usr/bin/env python3
"""Run every fx/min/{m,p}*.tcl under tclsh 8.4-9.1 and `tcl diag` fixed/base (W138/W123 per profile)."""
import subprocess, json, glob, os
from pathlib import Path
H = Path(__file__).resolve().parent
T = {"fixed": "/home/user/rc/target/debug/tcl", "base": "/tmp/claude-0/s/252694261972/scratchpad/target-eb43/debug/tcl"}
for f in sorted(glob.glob(str(H/"fx/min/[mp]0*.tcl"))):
    print("###", os.path.basename(f))
    for v in ("8.4", "8.5", "8.6", "9.0", "9.1"):
        p = subprocess.run([str(Path.home()/f".local/bin/tclsh{v}"), f], capture_output=True, text=True)
        print(f"  tclsh{v}: " + " ".join((p.stdout + p.stderr).split()))
    for b, t in T.items():
        for prof in ("tcl8.5", "tcl8.6"):
            p = subprocess.run([t, "diag", "--json", "--dialect", prof, f], capture_output=True, text=True)
            d = [x for e in json.loads(p.stdout) for x in e["diagnostics"] if x["code"] in ("W138", "W123")]
            print(f"  {b:5} {prof}: " + (", ".join(f"{x['code']}@{x['line']}:{x['column']}" for x in d) or "(none)"))
