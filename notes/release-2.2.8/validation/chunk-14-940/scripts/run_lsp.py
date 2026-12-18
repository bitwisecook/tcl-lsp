#!/usr/bin/env python3
"""run_lsp.py OUT.json id1 id2 ... : settled publishDiagnostics via tcl_probe.py lsp diagnostics --settle.
Languages tcl8.6 and tcl9.0; positions recorded 0-based (LSP: line0/col0)."""
import json, subprocess, sys, os, shutil
from concurrent.futures import ThreadPoolExecutor
ROOT = "/home/user/audit/notes/release-2.2.8/validation/chunk-14-940"
BIN = "/tmp/claude-0/s/252694261972/scratchpad/v940/bin"
PROBE = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
out, ids = sys.argv[1], sys.argv[2:]
sub = f"{ROOT}/lsp-subset"
shutil.rmtree(sub, ignore_errors=True); os.makedirs(sub)
for i in ids: shutil.copy(f"{ROOT}/part1-cases/{i}.tcl" if i.startswith("P1-") is False and os.path.exists(f"{ROOT}/part1-cases/{i}.tcl") else f"{ROOT}/fixtures/{i}.tcl", sub)
def one(j):
    b, lang, i = j
    p = subprocess.run(["python3", PROBE, "lsp", "diagnostics", "--settle", "--language-id", lang, "--server-bin", f"{BIN}/tcl-lsp-server-{b}", "--json", f"{sub}/{i}.tcl"], capture_output=True, text=True, timeout=300)
    try:
        d = json.loads(p.stdout)["result"]["diagnostics"]
        return dict(bin=b, lang=lang, id=i, rc=p.returncode, diags=[[x["line0"], x["col0"], x["severity"], x["code"], x["message"]] for x in d])
    except Exception as e:
        return dict(bin=b, lang=lang, id=i, rc=p.returncode, diags=None, err=(p.stdout + p.stderr)[:300])
jobs = [(b, l, i) for i in ids for l in ("tcl8.6", "tcl9.0") for b in ("base", "fixed")]
with ThreadPoolExecutor(3) as ex: res = list(ex.map(one, jobs))
json.dump(res, open(out, "w")); print(len(res), "bad:", [r for r in res if r["diags"] is None][:3])
