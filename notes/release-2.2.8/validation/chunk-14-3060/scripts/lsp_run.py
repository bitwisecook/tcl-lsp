#!/usr/bin/env python3
"""LSP settled diagnostics for fixtures. Usage: lsp_run.py OUT.json BINROOT BINNAME FIXDIR dialect[,dialect] name1 name2 ...
Each fixture is copied into its own temp workspace; tcl_probe.py lsp diagnostics --settle --json."""
import sys, os, json, subprocess, tempfile, shutil
from concurrent.futures import ThreadPoolExecutor
out, binroot, binname, fix, dialects = sys.argv[1:6]
names = sys.argv[6:]
P = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
def one(a):
    n, d = a
    with tempfile.TemporaryDirectory() as td:
        f = os.path.join(td, n + ".tcl")
        shutil.copy(os.path.join(fix, n + ".tcl"), f)
        p = subprocess.run(["python3", P, "lsp", "diagnostics", f, "--settle", "--language-id", d,
                            "--server-bin", f"{binroot}/{binname}/tcl-lsp-server", "--json"],
                           capture_output=True, text=True, timeout=180)
        try:
            j = json.loads(p.stdout)
            ds = [(x["line0"], x["col0"], x.get("severity"), x.get("code"), x["message"])
                  for x in j["result"]["diagnostics"]]
            return (n, d, {"exit": p.returncode, "publish": j["result"]["publish"], "diags": ds})
        except Exception as e:
            return (n, d, {"exit": p.returncode, "error": (p.stdout + p.stderr)[:300], "diags": None})
jobs = [(n, d) for n in names for d in dialects.split(",")]
res = {}
with ThreadPoolExecutor(6) as ex:
    for n, d, r in ex.map(one, jobs):
        res.setdefault(n, {})[d] = r
json.dump(res, open(out, "w"), indent=1)
print("lsp done", len(jobs))
