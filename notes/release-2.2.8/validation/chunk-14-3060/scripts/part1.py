#!/usr/bin/env python3
"""Part 1 replay: CLI (1-based) on fixed and base for the receipts' cases, plus tclsh oracle. Prints markdown rows."""
import subprocess, json, os, sys
B = "/tmp/claude-0/s/252694261972/scratchpad/v3060/bin"
D = os.path.join(os.path.dirname(__file__), "..", "part1")
env = dict(os.environ, TCLLIBPATH="/home/user/tcl-lsp/tmp/tcllib-2.0/modules")
rows = []
for case in ["repro", "forms2", "c-noname", "c-norequire"]:
    f = os.path.join(D, case + ".tcl")
    for d in ["tcl8.6", "tcl9.0", "tcl9.1"]:
        o = subprocess.run([os.path.expanduser(f"~/.local/bin/tclsh{d[3:]}"), f], capture_output=True, text=True, env=env, cwd="/tmp", stdin=subprocess.DEVNULL, timeout=20)
        orc = "ok" if o.returncode == 0 else "error: " + (o.stderr.strip().splitlines() or [""])[0]
        cells = []
        for b in ("fixed", "base"):
            p = subprocess.run([f"{B}/{b}/tcl", "diag", "--json", "--dialect", d, f], capture_output=True, text=True)
            j = json.loads(p.stdout[p.stdout.find("["):])[0]["diagnostics"]
            cells.append("; ".join(f"{x['code']}@{x['line']}:{x['column']}" for x in j if x["severity"] in ("error", "warning")) or "clear")
        print(f"| {case} | {d} | {cells[0]} | {cells[1]} | {orc} |")
