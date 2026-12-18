#!/usr/bin/env python3
"""run_minrepro.py MINDIR OUT.md : CLI W210 (1-based) on b0/b1/fixed, tclsh outcome, for each dialect; LSP (0-based) from run_lsp if present."""
import subprocess, sys, glob, os, re, json
mind, out = sys.argv[1:3]
S = "/tmp/claude-0/s/252694261972/scratchpad/v3112"
B = {"b0": f"{S}/target-b0/debug/tcl", "b1": f"{S}/target-b1/debug/tcl", "fixed": "/home/user/rc/target/debug/tcl"}
D = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
sh = dict(zip(D, ["tclsh8.4", "tclsh8.5", "tclsh8.6", "tclsh9.0", "tclsh9.1"]))
files = sorted(glob.glob(os.path.join(mind, "*.tcl")))
cli = {}
for b, exe in B.items():
    for d in D:
        p = subprocess.run([exe, "diag", "--json", "--show-suppressed", "--dialect", d, *files], capture_output=True, text=True)
        for ent in json.loads(p.stdout):
            rows = [f"{(re.search(r'Variable .(.*?). is', r['message']) or [0,'?'])[1]}@{r['line']}:{r['column']}" for r in ent["diagnostics"] if r.get("code") == "W210"]
            cli[(os.path.basename(ent["file"]), b, d)] = ",".join(rows) or "-"
home = os.path.expanduser("~/.local/bin")
L = ["# Minimal repros: CLI W210 positions are 1-based line:col; tclsh = pinned shells\n"]
for f in files:
    n = os.path.basename(f)
    L.append(f"## {n[:-4]}\n```tcl\n{open(f).read().rstrip()}\n```")
    L.append("| dialect | b0 (67b9a2b7) | b1 (899dcbed) | fixed (504254ba) | tclsh |\n|---|---|---|---|---|")
    for d in D:
        wd = f"/tmp/claude-0/s/252694261972/scratchpad/v3112/mrwd"; os.makedirs(wd, exist_ok=True)
        p = subprocess.run([os.path.join(home, sh[d]), f], capture_output=True, text=True, cwd=wd, stdin=subprocess.DEVNULL, timeout=30)
        txt = (p.stdout + "\n" + "\n".join(l for l in p.stderr.splitlines() if "pkgIndex" not in l))
        m = re.search(r"(can't read \"[^\"]*\": [a-z' ]+)", txt)
        verdict = f"rc={p.returncode} " + (m[1] if m else ("ok" if p.returncode == 0 else txt.strip().splitlines()[-1][:80] if txt.strip() else ""))
        L.append(f"| {d} | {cli[(n,'b0',d)]} | {cli[(n,'b1',d)]} | {cli[(n,'fixed',d)]} | {verdict} |")
    L.append("")
open(out, "w").write("\n".join(L))
print("wrote", out)
