#!/usr/bin/env python3
"""run_lsp.py FXDIR LIST.txt OUT.json DIALECT : settled LSP W210 (0-based) on b0/b1/fixed servers for each fixture in LIST."""
import json, subprocess, sys, os, shutil, tempfile
from concurrent.futures import ThreadPoolExecutor
fxdir, lst, out, dialect = sys.argv[1:5]
S = "/tmp/claude-0/s/252694261972/scratchpad/v3112"
servers = {"b0": f"{S}/target-b0/debug/tcl-lsp-server", "b1": f"{S}/target-b1/debug/tcl-lsp-server", "fixed": "/home/user/rc/target/debug/tcl-lsp-server"}
probe = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
servers = {k: v for k, v in servers.items() if k in os.environ.get("SERVERS", "b0,b1,fixed").split(",")}
names = [l.strip() for l in open(lst) if l.strip()]
def one(job):
    name, b = job
    d = tempfile.mkdtemp(prefix="lsp")
    try:
        f = os.path.join(d, name + ".tcl"); shutil.copy(os.path.join(fxdir, name + ".tcl"), f)
        p = subprocess.run([sys.executable, probe, "lsp", "diagnostics", f, "--json", "--settle", "--language-id", dialect,
                            "--server-bin", servers[b], "--server-dir", d], capture_output=True, text=True, timeout=120, cwd="/home/user/tcl-lsp")
        data = json.loads(p.stdout)
        assert data["result"]["publish"] == "settled"
        return name, b, sorted((x["line0"], x["col0"]) for x in data["result"]["diagnostics"] if x["code"] == "W210")
    except Exception as e:
        return name, b, f"ERR {e!r}"[:100]
    finally:
        shutil.rmtree(d, ignore_errors=True)
res = {}
with ThreadPoolExecutor(3) as ex:
    for name, b, r in ex.map(one, [(n, b) for n in names for b in servers]):
        res.setdefault(name, {})[b] = r
json.dump(dict(dialect=dialect, results=res), open(out, "w"))
print(len(res), "fixtures")
