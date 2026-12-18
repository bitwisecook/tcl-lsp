#!/usr/bin/env python3
"""LSP rename (tcl_probe) and semantic tokens (lsp_client) on non-ASCII fixtures, 8.4 and 8.6, fixed vs base."""
import os, sys, subprocess, shutil, time, json
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "/home/user/tcl-lsp"
L = ROOT + "/lsp"
SRV = {"fixed": "/home/user/rc4/target/debug/tcl-lsp-server", "base": "/home/user/rc3/target/debug/tcl-lsp-server"}
sel = [l.rstrip("\n").split("\t") for l in open(L + "/SEL.txt") if l.strip()]
sel += [["w_m2.tcl", "م", "witness-m2"], ["w_c23.tcl", "م", "witness-c23"]]
env = dict(os.environ, LC_ALL="C.UTF-8")
os.makedirs(L + "/results", exist_ok=True)
for d in ("84", "86"):
    os.makedirs(f"{L}/ws{d}", exist_ok=True)
    for f, N, t in sel:
        txt = open(f"{L}/ws/{f}", encoding="utf-8").read()
        open(f"{L}/ws{d}/{f}", "w", encoding="utf-8").write(f"# tcl-dialect: tcl8.{d[1]}\n" + txt)
jobs = []
for b in ("fixed", "base"):
    for dia in ("8.4", "8.6"):
        for f, N, t in sel:
            jobs.append((b, dia, f, N))
def run(j):
    b, dia, f, N = j
    d = dia.replace(".", "")
    base = f"{L}/results/{b}_{dia}_{f}"
    if os.path.exists(base + ".done"): return
    t0 = time.time()
    needle = f"set {N} 3" if not f.startswith("w_") else (f"set {N} 3" if f == "w_m2.tcl" else f"set {N} prefix")
    cmd = ["nice", "python3", REPO + "/.claude/skills/tcl-probe/tcl_probe.py", "lsp", "--language-id", "tcl" + dia,
           "--new-name", "zz", "--server-bin", SRV[b], "--server-dir", f"{L}/ws{d}", "rename", f"{L}/ws{d}/{f}", "--at", needle, "--offset", "4"]
    p = subprocess.run(cmd, capture_output=True, env=env, timeout=600, cwd=REPO)
    open(base + ".rename.txt", "wb").write(p.stdout + p.stderr)
    t1 = time.time()
    cmd = ["nice", "python3", REPO + "/.claude/skills/lsp-client/lsp_client.py", "--server-bin", SRV[b], "--server-dir", f"{L}/ws{d}",
           "semantic-tokens", f"{L}/ws{d}/{f}"]
    p = subprocess.run(cmd, capture_output=True, env=env, timeout=600, cwd=REPO)
    open(base + ".tokens.txt", "wb").write(p.stdout + p.stderr)
    open(base + ".done", "w").write("rename %.1fs tokens %.1fs\n" % (t1 - t0, time.time() - t1))
    print(base, open(base + ".done").read().strip(), flush=True)
with ThreadPoolExecutor(2) as ex: list(ex.map(run, jobs))
print("ALLDONE")
